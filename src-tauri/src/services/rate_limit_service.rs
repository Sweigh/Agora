//! Rate Limiting Service for PoE Trade API
//!
//! Sliding-window rate limiter driven by the PoE API's response headers plus a
//! local log of our own request send times.
//!
//! Model (per endpoint):
//! - `hit_log` records the send time of every request we make (acquire_slot) or
//!   expect the embedded webview to make (reserve_slot).
//! - `endpoint_rules` stores the latest rule snapshot from the API headers
//!   (`max:window` and the reported `usage` at response time).
//! - Hits reported by the API that our local log can't account for (other
//!   clients, the trade website, etc.) are conservatively assumed to have
//!   happened at the response time.
//! - Before each request, for every rule we compute the earliest time at which
//!   `hits_in_window + 1 + headroom <= max`, and wait until the latest of those.
//!
//! Features:
//! - Per-endpoint tracking (search, fetch, stash have different limits)
//! - Multi-rule, multi-family support (Ip / Account / Client rules are merged)
//! - Per-endpoint in-flight serialization (including phantom webview requests)
//! - 429 / penalty detection with emergency stop and countdown
//! - Real-time UI updates via Tauri events
//! - Shared reqwest::Client for connection reuse

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{Mutex, Notify};
use once_cell::sync::Lazy;
use serde::Serialize;
use chrono::{DateTime, Utc};
use tauri::Emitter;

// ============================================================
// Tuning constants
// ============================================================

/// Free slots to keep in every rule window beyond the request being made.
/// Phantom webview requests are reserved explicitly (reserve_slot), so a single
/// slot of safety margin is enough.
const WAIT_HEADROOM: u32 = 1;

/// Extra time added to each hit's expiry. Our log records the *send* time; the
/// server records the *receive* time, so its window expires slightly later.
const EXPIRY_MARGIN: Duration = Duration::from_millis(1000);

/// How long to keep entries in the local hit log (longer than any PoE window).
const HIT_LOG_RETENTION: Duration = Duration::from_secs(3600);

/// Hard cap on hit log length per endpoint.
const HIT_LOG_MAX: usize = 2000;

// ============================================================
// Types
// ============================================================

/// Endpoint types tracked by the rate limiter.
/// Each endpoint has its own rate limit rules from the PoE API.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EndpointType {
    TradeSearch,
    TradeFetch,
    StashFetch,
}

impl EndpointType {
    pub fn as_str(&self) -> &'static str {
        match self {
            EndpointType::TradeSearch => "trade_search",
            EndpointType::TradeFetch => "trade_fetch",
            EndpointType::StashFetch => "stash_fetch",
        }
    }
}

/// Usage level for color-coding in the UI
#[derive(Debug, Clone, Copy, PartialEq)]
enum UsageLevel {
    Safe,     // 0-49%
    Warning,  // 50-69%
    High,     // 70-89%
    Critical, // 90-100%
}

impl UsageLevel {
    fn from_percentage(pct: f64) -> Self {
        if pct >= 90.0 {
            UsageLevel::Critical
        } else if pct >= 70.0 {
            UsageLevel::High
        } else if pct >= 50.0 {
            UsageLevel::Warning
        } else {
            UsageLevel::Safe
        }
    }

    fn as_str(&self) -> &'static str {
        match self {
            UsageLevel::Safe => "safe",
            UsageLevel::Warning => "warning",
            UsageLevel::High => "high",
            UsageLevel::Critical => "critical",
        }
    }
}

/// A single rate limit rule snapshot for the frontend tooltip.
#[derive(Debug, Clone, Serialize)]
pub struct RuleSnapshot {
    pub current_usage: u32,
    pub max_hits: u32,
    pub window_seconds: u32,
}

/// Per-endpoint rate limit detail for the frontend tooltip.
#[derive(Debug, Clone, Serialize)]
pub struct EndpointDetail {
    pub endpoint: String,
    pub rules: Vec<RuleSnapshot>,
}

/// Status payload emitted to frontend via Tauri events.
#[derive(Debug, Clone, Serialize)]
pub struct RateLimitStatus {
    pub usage_percent: f64,
    pub usage_level: String,
    pub requests_used: u32,
    pub requests_max: u32,
    pub is_blocked: bool,
    pub blocked_until_secs: f64,
    pub emergency_stop: bool,
    pub is_waiting: bool,
    pub wait_secs: f64,
    pub endpoints: Vec<EndpointDetail>,
}

/// A snapshot of one rate limit rule from the API response.
#[derive(Debug, Clone)]
struct ApiRule {
    max_hits: u32,
    window_seconds: u32,
    current_usage: u32,
    recorded_at: Instant,
}

impl ApiRule {
    /// Usage as a percentage for UI display. Uses linear decay.
    fn usage_percent(&self) -> f64 {
        if self.max_hits == 0 {
            return 0.0;
        }
        (self.display_usage() as f64 / self.max_hits as f64) * 100.0
    }

    /// Decayed usage estimate for UI display only. NOT used for rate limit decisions
    /// (see `compute_next_allowed`). Linearly decays from current_usage to 0 over the window.
    fn display_usage(&self) -> u32 {
        let elapsed = self.recorded_at.elapsed().as_secs_f64();
        let window = self.window_seconds as f64;
        if elapsed >= window {
            0
        } else {
            let decay = (1.0 - elapsed / window).max(0.0);
            (self.current_usage as f64 * decay).round() as u32
        }
    }
}

// ============================================================
// Pure wait computation
// ============================================================

/// Compute the earliest instant at which one more request may be sent without
/// any rule exceeding `max - headroom` hits in its window.
///
/// - `hits`: our own request send times for this endpoint (any order).
/// - `rules`: latest rule snapshots from the API (all header families merged).
///   For a snapshot still inside its window, hits reported by the API that our
///   log can't account for (`usage - local hits in (recorded_at - W, recorded_at]`)
///   are treated as having happened at `recorded_at` (conservative).
///
/// Returns `None` if a request may be sent at `now`.
fn compute_next_allowed(
    now: Instant,
    hits: &VecDeque<Instant>,
    rules: &[ApiRule],
    headroom: u32,
) -> Option<Instant> {
    let mut latest: Option<Instant> = None;

    for rule in rules {
        if rule.max_hits == 0 || rule.window_seconds == 0 {
            continue;
        }
        let window = Duration::from_secs(rule.window_seconds as u64);
        let expiry = window + EXPIRY_MARGIN;

        // Our own hits that are still active in this rule's window
        let mut active: Vec<Instant> = hits
            .iter()
            .copied()
            .filter(|h| *h + expiry > now)
            .collect();

        // Hits the server reported that our log doesn't explain
        if rule.recorded_at + expiry > now {
            let snapshot_start = rule.recorded_at.checked_sub(window);
            let local_in_snapshot = hits
                .iter()
                .filter(|h| {
                    **h <= rule.recorded_at && snapshot_start.map_or(true, |s| **h > s)
                })
                .count() as u32;
            let unaccounted = rule.current_usage.saturating_sub(local_in_snapshot);
            active.extend(std::iter::repeat(rule.recorded_at).take(unaccounted as usize));
        }

        // Max hits allowed to remain in the window before sending one more.
        // Tiny rules (max <= headroom + 1) drop the headroom rather than block forever.
        let allowed: usize = if rule.max_hits > headroom + 1 {
            (rule.max_hits - 1 - headroom) as usize
        } else {
            (rule.max_hits - 1) as usize
        };

        if active.len() <= allowed {
            continue;
        }

        // Need (active - allowed) of the oldest hits to expire.
        active.sort();
        let idx = active.len() - allowed - 1;
        let until = active[idx] + expiry;
        latest = Some(match latest {
            Some(l) if l > until => l,
            _ => until,
        });
    }

    latest
}

// ============================================================
// Rate Limiter
// ============================================================

struct RateLimiter {
    /// Per-endpoint rule snapshots from the latest response (all families merged)
    endpoint_rules: HashMap<EndpointType, Vec<ApiRule>>,
    /// Per-endpoint log of our own request send times (incl. phantom webview requests)
    hit_log: HashMap<EndpointType, VecDeque<Instant>>,
    /// Per-endpoint: is a request currently in-flight?
    /// Prevents concurrent requests from bypassing rate limit checks.
    in_flight: HashMap<EndpointType, bool>,
    /// Notifier to wake waiting acquire_slot calls when in-flight completes.
    flight_notify: Arc<Notify>,
    emergency_stop: bool,
    emergency_stop_until: Option<DateTime<Utc>>,
    app_handle: Option<tauri::AppHandle>,
    is_waiting: bool,
    wait_secs: f64,
}

impl RateLimiter {
    fn new() -> Self {
        Self {
            endpoint_rules: HashMap::new(),
            hit_log: HashMap::new(),
            in_flight: HashMap::new(),
            flight_notify: Arc::new(Notify::new()),
            emergency_stop: false,
            emergency_stop_until: None,
            app_handle: None,
            is_waiting: false,
            wait_secs: 0.0,
        }
    }

    fn is_emergency_stop_active(&self) -> bool {
        if !self.emergency_stop {
            return false;
        }
        match self.emergency_stop_until {
            Some(until) => Utc::now() < until,
            None => false,
        }
    }

    fn emergency_stop_remaining_secs(&self) -> f64 {
        match self.emergency_stop_until {
            Some(until) => {
                let remaining = (until - Utc::now()).num_milliseconds().max(0) as f64;
                remaining / 1000.0
            }
            None => 0.0,
        }
    }

    fn rate_limited_message(&self) -> String {
        format!(
            "Rate limited - please wait {:.0}s before searching again",
            self.emergency_stop_remaining_secs().ceil()
        )
    }

    /// Start or extend the emergency stop. Never shortens an active stop:
    /// stores max(existing_until, now + secs).
    fn extend_emergency_stop(&mut self, secs: u64) {
        let new_until = Utc::now() + chrono::Duration::seconds(secs as i64);
        let until = match self.emergency_stop_until {
            Some(existing) if self.is_emergency_stop_active() && existing > new_until => existing,
            _ => new_until,
        };
        self.emergency_stop = true;
        self.emergency_stop_until = Some(until);
    }

    /// Record a request send time in the endpoint's hit log (pruning old entries).
    fn record_hit(&mut self, endpoint: EndpointType, at: Instant) {
        let log = self.hit_log.entry(endpoint).or_default();
        log.push_back(at);
        if let Some(cutoff) = at.checked_sub(HIT_LOG_RETENTION) {
            while log.front().map_or(false, |h| *h < cutoff) {
                log.pop_front();
            }
        }
        while log.len() > HIT_LOG_MAX {
            log.pop_front();
        }
    }

    /// Clear in-flight and wake waiters.
    fn release_in_flight(&mut self, endpoint: EndpointType) {
        self.in_flight.insert(endpoint, false);
        self.flight_notify.notify_waiters();
    }

    /// Get ms to wait before the next request for this endpoint.
    /// Returns 0 if safe to proceed immediately.
    fn get_wait_ms(&self, endpoint: EndpointType) -> u64 {
        let now = Instant::now();
        let empty = VecDeque::new();
        let hits = self.hit_log.get(&endpoint).unwrap_or(&empty);
        let rules = self
            .endpoint_rules
            .get(&endpoint)
            .map(|r| r.as_slice())
            .unwrap_or(&[]);
        compute_next_allowed(now, hits, rules, WAIT_HEADROOM)
            .map(|until| until.saturating_duration_since(now).as_millis() as u64)
            .unwrap_or(0)
    }

    /// Build current status for UI — reports the most restrictive rule across all endpoints
    fn build_status(&self) -> RateLimitStatus {
        let (pct, used, max) = self
            .endpoint_rules
            .values()
            .flat_map(|rules| rules.iter())
            .map(|r| (r.usage_percent(), r.display_usage(), r.max_hits))
            .max_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal))
            .unwrap_or((0.0, 0, 0));

        let level = UsageLevel::from_percentage(pct);

        let is_blocked = self.is_emergency_stop_active();
        let blocked_secs = if is_blocked {
            self.emergency_stop_remaining_secs()
        } else {
            0.0
        };

        // Build per-endpoint rule detail for tooltip
        let mut endpoints = Vec::new();
        for (ep, rules) in &self.endpoint_rules {
            let label = match ep {
                EndpointType::TradeSearch => "Search",
                EndpointType::TradeFetch => "Fetch",
                EndpointType::StashFetch => "Stash",
            };
            let snapshots: Vec<RuleSnapshot> = rules.iter().map(|r| RuleSnapshot {
                current_usage: r.display_usage(),
                max_hits: r.max_hits,
                window_seconds: r.window_seconds,
            }).collect();
            if !snapshots.is_empty() {
                endpoints.push(EndpointDetail {
                    endpoint: label.to_string(),
                    rules: snapshots,
                });
            }
        }
        // Sort so Search comes before Fetch
        endpoints.sort_by(|a, b| a.endpoint.cmp(&b.endpoint));

        RateLimitStatus {
            usage_percent: pct,
            usage_level: level.as_str().to_string(),
            requests_used: used,
            requests_max: max,
            is_blocked,
            blocked_until_secs: blocked_secs,
            emergency_stop: is_blocked,
            is_waiting: self.is_waiting,
            wait_secs: self.wait_secs,
            endpoints,
        }
    }

    fn emit_status(&self) {
        let status = self.build_status();
        if let Some(app) = &self.app_handle {
            let _ = app.emit("rate-limit-status", &status);
        }
    }
}

// ============================================================
// Global State
// ============================================================

static RATE_LIMITER: Lazy<Arc<Mutex<RateLimiter>>> =
    Lazy::new(|| Arc::new(Mutex::new(RateLimiter::new())));

/// Shared HTTP client for connection reuse
static HTTP_CLIENT: Lazy<reqwest::Client> = Lazy::new(|| {
    reqwest::Client::builder()
        .user_agent("AgoraTauri/0.1")
        .pool_max_idle_per_host(2)
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .expect("Failed to create HTTP client")
});

// ============================================================
// Public API
// ============================================================

/// Initialize the rate limiter with the Tauri AppHandle for event emission.
pub fn init(app_handle: tauri::AppHandle) {
    let limiter = RATE_LIMITER.clone();
    tauri::async_runtime::spawn(async move {
        let mut rl = limiter.lock().await;
        rl.app_handle = Some(app_handle);
        println!("[RateLimit] Initialized with app handle");
    });

    // Background polling: emit status every 1s so UI reflects changes
    let limiter = RATE_LIMITER.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(tokio::time::Duration::from_secs(1)).await;
            let mut rl = limiter.lock().await;
            // Clear expired emergency stop (only once now >= emergency_stop_until)
            if rl.emergency_stop && !rl.is_emergency_stop_active() {
                rl.emergency_stop = false;
                rl.emergency_stop_until = None;
            }
            rl.emit_status();
        }
    });
}

/// Get the shared HTTP client for making API requests.
pub fn get_http_client() -> &'static reqwest::Client {
    &HTTP_CLIENT
}

/// Sleep for `wait_ms` with 1-second UI countdown updates.
async fn countdown_wait(endpoint: EndpointType, wait_ms: u64, label: &str) {
    let limiter = RATE_LIMITER.clone();

    println!(
        "[RateLimit] {} - {} waiting {}ms before request",
        endpoint.as_str(),
        label,
        wait_ms,
    );

    // Mark as waiting and emit status
    {
        let mut rl = limiter.lock().await;
        rl.is_waiting = true;
        rl.wait_secs = wait_ms as f64 / 1000.0;
        rl.emit_status();
    }

    // Countdown with 1s UI updates
    let mut remaining_ms = wait_ms;
    while remaining_ms > 1000 {
        tokio::time::sleep(tokio::time::Duration::from_secs(1)).await;
        remaining_ms = remaining_ms.saturating_sub(1000);
        {
            let mut rl = limiter.lock().await;
            rl.wait_secs = remaining_ms as f64 / 1000.0;
            rl.emit_status();
        }
    }
    if remaining_ms > 0 {
        tokio::time::sleep(tokio::time::Duration::from_millis(remaining_ms)).await;
    }

    // Clear waiting state
    {
        let mut rl = limiter.lock().await;
        rl.is_waiting = false;
        rl.wait_secs = 0.0;
        rl.emit_status();
    }
}

/// Wait for any in-flight request on this endpoint to finish, then atomically
/// claim in_flight = true. Check and set happen in the SAME lock acquisition
/// to prevent TOCTOU races. Returns Err (without claiming) on emergency stop.
async fn claim_in_flight(endpoint: EndpointType, label: &str) -> Result<(), String> {
    loop {
        let notify = {
            let mut rl = RATE_LIMITER.lock().await;
            if rl.is_emergency_stop_active() {
                return Err(rl.rate_limited_message());
            }
            if !*rl.in_flight.get(&endpoint).unwrap_or(&false) {
                rl.in_flight.insert(endpoint, true);
                return Ok(());
            }
            rl.flight_notify.clone()
        }; // lock released

        println!(
            "[RateLimit] {} - {} waiting for in-flight request to complete",
            endpoint.as_str(),
            label
        );
        // Timeout guards against lost wakeups: notify_waiters() only wakes
        // tasks already in .notified().await. 200ms re-poll guarantees progress.
        let _ = tokio::time::timeout(Duration::from_millis(200), notify.notified()).await;
    }
}

/// While owning in_flight: wait until the sliding-window model allows one more
/// request, then record the hit. Re-checks after each wait. On emergency stop,
/// releases in_flight and returns Err.
async fn wait_and_record_hit(endpoint: EndpointType, label: &str) -> Result<(), String> {
    loop {
        let wait_ms = {
            let mut rl = RATE_LIMITER.lock().await;
            if rl.is_emergency_stop_active() {
                let msg = rl.rate_limited_message();
                rl.release_in_flight(endpoint);
                return Err(msg);
            }
            let wait_ms = rl.get_wait_ms(endpoint);
            if wait_ms == 0 {
                rl.record_hit(endpoint, Instant::now());
            }
            wait_ms
        };
        if wait_ms == 0 {
            return Ok(());
        }
        countdown_wait(endpoint, wait_ms, label).await;
    }
}

/// Acquire a request slot for the given endpoint.
/// Serializes concurrent requests per-endpoint: if a request is already
/// in-flight, waits for it to complete before proceeding. Then waits until
/// every known rule has room for this request (plus headroom) and records
/// the hit in the local log.
/// Sets in_flight = true on success — caller MUST call record_response() or
/// clear_in_flight() when done.
/// Returns Err if emergency stop (429) is active.
pub async fn acquire_slot(endpoint: EndpointType) -> Result<(), String> {
    claim_in_flight(endpoint, "acquire_slot").await?;
    wait_and_record_hit(endpoint, "acquire_slot").await
}

/// Reserve a slot for a phantom request (e.g., webview loading a trade URL).
/// Participates in in-flight serialization and the sliding-window wait like
/// acquire_slot, and records the phantom hit in the local log — but releases
/// in_flight before returning, since no record_response/clear_in_flight follows.
pub async fn reserve_slot(endpoint: EndpointType) -> Result<(), String> {
    claim_in_flight(endpoint, "reserve_slot").await?;
    wait_and_record_hit(endpoint, "reserve_slot").await?;
    let mut rl = RATE_LIMITER.lock().await;
    rl.release_in_flight(endpoint);
    Ok(())
}

/// Record a completed response and update rate limit state from API headers.
/// Always clears in_flight for the endpoint.
pub async fn record_response(endpoint: EndpointType, response: &reqwest::Response) {
    let parsed = parse_rate_limit_headers(response.headers());
    let mut rl = RATE_LIMITER.lock().await;

    if parsed.is_empty() {
        // Still must clear in_flight even without headers, otherwise the
        // endpoint is permanently locked.
        rl.release_in_flight(endpoint);
        return;
    }

    let now = Instant::now();

    for (i, p) in parsed.iter().enumerate() {
        println!(
            "[RateLimit] {} - rule {}: {}/{} (window: {}s, penalty: {}s)",
            endpoint.as_str(),
            i + 1,
            p.current_usage,
            p.max_hits,
            p.window_seconds,
            p.penalty_seconds
        );
    }

    // Active penalty: start or extend (never shorten) the emergency stop
    let max_penalty = parsed.iter().map(|p| p.penalty_seconds).max().unwrap_or(0);
    if max_penalty > 0 {
        println!(
            "[RateLimit] {} - active penalty: {}s",
            endpoint.as_str(),
            max_penalty
        );
        rl.extend_emergency_stop(max_penalty as u64);
    }

    let rules: Vec<ApiRule> = parsed
        .iter()
        .map(|p| ApiRule {
            max_hits: p.max_hits,
            window_seconds: p.window_seconds,
            current_usage: p.current_usage,
            recorded_at: now,
        })
        .collect();
    rl.endpoint_rules.insert(endpoint, rules);

    let next_wait = rl.get_wait_ms(endpoint);
    if next_wait > 0 {
        println!(
            "[RateLimit] {} - near limit, next request allowed in {}ms",
            endpoint.as_str(),
            next_wait
        );
    }

    // Clear in-flight and wake any waiting acquire_slot calls
    rl.release_in_flight(endpoint);
    rl.emit_status();
}

/// Clear the in-flight flag for an endpoint without recording a response.
/// Call this when the HTTP request itself fails (network error, timeout, etc.)
/// so the endpoint isn't permanently locked.
pub async fn clear_in_flight(endpoint: EndpointType) {
    let mut rl = RATE_LIMITER.lock().await;
    rl.release_in_flight(endpoint);
}

/// Handle a 429 Too Many Requests response.
pub async fn handle_rate_limited(endpoint: EndpointType, retry_after_secs: u64) {
    let secs = if retry_after_secs == 0 { 60 } else { retry_after_secs };
    println!(
        "[RateLimit] {} - 429 RATE LIMITED! Emergency stop for {}s",
        endpoint.as_str(),
        secs
    );

    {
        let mut rl = RATE_LIMITER.lock().await;
        rl.extend_emergency_stop(secs);
        rl.emit_status();
    }

    // Spawn countdown task. It only clears the stop once now >= emergency_stop_until,
    // so a later 429/penalty that extended the stop is respected.
    let countdown_limiter = RATE_LIMITER.clone();
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(tokio::time::Duration::from_secs(1)).await;
            let mut rl = countdown_limiter.lock().await;
            if !rl.emergency_stop {
                break;
            }
            if rl.is_emergency_stop_active() {
                rl.emit_status();
                continue;
            }
            rl.emergency_stop = false;
            rl.emergency_stop_until = None;
            println!("[RateLimit] Emergency stop cleared");
            rl.emit_status();
            break;
        }
    });
}

/// Get current rate limit status (for Tauri command).
pub async fn get_status() -> RateLimitStatus {
    let rl = RATE_LIMITER.lock().await;
    rl.build_status()
}

// ============================================================
// Header Parsing
// ============================================================

/// Parsed rate limit rule from API headers (intermediate).
#[derive(Debug)]
struct ParsedRule {
    max_hits: u32,
    window_seconds: u32,
    current_usage: u32,
    penalty_seconds: u32,
}

/// Parse X-Rate-Limit-* headers from the PoE API response.
/// Returns rules from ALL families listed in `X-Rate-Limit-Rules` (e.g. "Ip,Account"),
/// falling back to whichever of Ip/Account/Client headers are present.
fn parse_rate_limit_headers(headers: &reqwest::header::HeaderMap) -> Vec<ParsedRule> {
    let header_str = |name: &str| headers.get(name).and_then(|v| v.to_str().ok());

    let mut families: Vec<String> = header_str("X-Rate-Limit-Rules")
        .map(|s| {
            s.split(',')
                .map(|f| f.trim().to_string())
                .filter(|f| !f.is_empty())
                .collect()
        })
        .unwrap_or_default();
    if families.is_empty() {
        families = ["Ip", "Account", "Client"].iter().map(|s| s.to_string()).collect();
    }
    let mut seen = std::collections::HashSet::new();
    families.retain(|f| seen.insert(f.to_ascii_lowercase()));

    let mut rules = Vec::new();
    for family in &families {
        let limit_val = header_str(&format!("X-Rate-Limit-{}", family));
        let state_val = header_str(&format!("X-Rate-Limit-{}-State", family));

        if let (Some(limit_text), Some(state_text)) = (limit_val, state_val) {
            let limits: Vec<&str> = limit_text.split(',').collect();
            let states: Vec<&str> = state_text.split(',').collect();
            if limits.len() != states.len() {
                continue;
            }
            for (limit_part, state_part) in limits.iter().zip(states.iter()) {
                let lp: Vec<&str> = limit_part.trim().split(':').collect();
                let sp: Vec<&str> = state_part.trim().split(':').collect();
                if lp.len() >= 3 && sp.len() >= 3 {
                    rules.push(ParsedRule {
                        max_hits: lp[0].parse().unwrap_or(0),
                        window_seconds: lp[1].parse().unwrap_or(0),
                        current_usage: sp[0].parse().unwrap_or(0),
                        penalty_seconds: sp[2].parse().unwrap_or(0),
                    });
                }
            }
        }
    }

    rules
}

// ============================================================
// Tests
// ============================================================

#[cfg(test)]
mod tests {
    use super::*;

    /// A base instant far enough in the future that subtracting test offsets never underflows.
    fn base() -> Instant {
        Instant::now() + Duration::from_secs(100_000)
    }

    fn secs(s: u64) -> Duration {
        Duration::from_secs(s)
    }

    fn rule(max: u32, window: u32, usage: u32, at: Instant) -> ApiRule {
        ApiRule { max_hits: max, window_seconds: window, current_usage: usage, recorded_at: at }
    }

    /// `n` hits evenly spaced from `now - span` up to `now` (inclusive).
    fn spaced_hits(now: Instant, n: usize, span: Duration) -> VecDeque<Instant> {
        let step = if n > 1 { span / (n as u32 - 1) } else { Duration::ZERO };
        (0..n).map(|i| now - span + step * i as u32).collect()
    }

    #[test]
    fn test_usage_level_classification() {
        assert_eq!(UsageLevel::from_percentage(0.0), UsageLevel::Safe);
        assert_eq!(UsageLevel::from_percentage(49.9), UsageLevel::Safe);
        assert_eq!(UsageLevel::from_percentage(50.0), UsageLevel::Warning);
        assert_eq!(UsageLevel::from_percentage(69.9), UsageLevel::Warning);
        assert_eq!(UsageLevel::from_percentage(70.0), UsageLevel::High);
        assert_eq!(UsageLevel::from_percentage(89.9), UsageLevel::High);
        assert_eq!(UsageLevel::from_percentage(90.0), UsageLevel::Critical);
        assert_eq!(UsageLevel::from_percentage(100.0), UsageLevel::Critical);
    }

    #[test]
    fn test_usage_level_strings() {
        assert_eq!(UsageLevel::Safe.as_str(), "safe");
        assert_eq!(UsageLevel::Warning.as_str(), "warning");
        assert_eq!(UsageLevel::High.as_str(), "high");
        assert_eq!(UsageLevel::Critical.as_str(), "critical");
    }

    #[test]
    fn test_no_wait_when_no_rules() {
        let rl = RateLimiter::new();
        assert_eq!(rl.get_wait_ms(EndpointType::TradeSearch), 0);
        assert_eq!(rl.get_wait_ms(EndpointType::TradeFetch), 0);
    }

    #[test]
    fn test_wait_burst_waits_for_oldest_to_expire() {
        // 59 hits bunched in the last 100s on a 60:300 rule. After one more
        // request there'd be 60 = max with no headroom, so we must wait until
        // the oldest hit leaves the window (~200s), not a fixed ~10s.
        let now = base();
        let hits = spaced_hits(now, 59, secs(100));
        let oldest = *hits.front().unwrap();
        let rules = vec![rule(60, 300, 59, now)];
        let until = compute_next_allowed(now, &hits, &rules, 1).expect("must wait");
        assert_eq!(until, oldest + secs(300) + EXPIRY_MARGIN);
        assert!(until - now >= secs(200));
    }

    #[test]
    fn test_wait_burst_58_hits_has_room() {
        // 58 + 1 (this request) + 1 (headroom) = 60 <= 60 -> allowed now.
        let now = base();
        let hits = spaced_hits(now, 58, secs(100));
        let rules = vec![rule(60, 300, 58, now)];
        assert_eq!(compute_next_allowed(now, &hits, &rules, 1), None);
    }

    #[test]
    fn test_wait_evenly_spaced() {
        let now = base();
        // 30 hits evenly over the last 290s on 60:300 -> plenty of room
        let hits = spaced_hits(now, 30, secs(290));
        let rules = vec![rule(60, 300, 30, now)];
        assert_eq!(compute_next_allowed(now, &hits, &rules, 1), None);

        // 59 hits every 5s (now-290 .. now): oldest expires at now+10s(+margin)
        let hits = spaced_hits(now, 59, secs(290));
        let rules = vec![rule(60, 300, 59, now)];
        let until = compute_next_allowed(now, &hits, &rules, 1).expect("must wait");
        assert_eq!(until, now + secs(10) + EXPIRY_MARGIN);
    }

    #[test]
    fn test_wait_multiple_rules_takes_max() {
        let now = base();
        // 7 hits in the last 6s, plus 7 older hits spread over the last 60s
        let mut hits: VecDeque<Instant> = (0..7).map(|i| now - secs(50) + secs(i * 5)).collect();
        hits.extend((0..7).map(|i| now - secs(6) + secs(i)));
        let rules = vec![
            rule(8, 10, 7, now),   // short rule: 7 active, allowed 6 -> wait for now-6 +10
            rule(15, 60, 14, now), // long rule: 14 active, allowed 13 -> wait for now-50 +60
        ];
        let short_only = compute_next_allowed(now, &hits, &rules[..1], 1).unwrap();
        let long_only = compute_next_allowed(now, &hits, &rules[1..], 1).unwrap();
        assert_eq!(short_only, now + secs(4) + EXPIRY_MARGIN);
        assert_eq!(long_only, now + secs(10) + EXPIRY_MARGIN);
        assert_eq!(compute_next_allowed(now, &hits, &rules, 1), Some(long_only));
    }

    #[test]
    fn test_wait_header_usage_higher_than_local_log() {
        let now = base();
        let recorded = now - secs(10);
        // Only 2 local hits, but the server says 59 (e.g. trade website use)
        let hits: VecDeque<Instant> = vec![now - secs(200), now - secs(150)].into();
        assert_eq!(
            compute_next_allowed(now, &hits, &[rule(60, 300, 2, recorded)], 1),
            None,
            "local log alone has room"
        );
        // 57 unaccounted hits at `recorded`; 59 active -> oldest local must expire
        let until = compute_next_allowed(now, &hits, &[rule(60, 300, 59, recorded)], 1).unwrap();
        assert_eq!(until, now - secs(200) + secs(300) + EXPIRY_MARGIN);
        // 61 reported -> must wait until the unaccounted hits (at `recorded`) expire
        let until = compute_next_allowed(now, &hits, &[rule(60, 300, 61, recorded)], 1).unwrap();
        assert_eq!(until, recorded + secs(300) + EXPIRY_MARGIN);
    }

    #[test]
    fn test_wait_expired_snapshot_ignored() {
        let now = base();
        let hits = VecDeque::new();
        let rules = vec![rule(60, 300, 59, now - secs(302))];
        assert_eq!(compute_next_allowed(now, &hits, &rules, 1), None);
    }

    #[test]
    fn test_wait_counts_hits_after_snapshot() {
        // Snapshot says 57 (all ours); we've since sent 2 more locally -> 59 active
        let now = base();
        let mut hits = spaced_hits(now - secs(20), 57, secs(100));
        hits.push_back(now - secs(10));
        hits.push_back(now - secs(5));
        let rules = vec![rule(60, 300, 57, now - secs(20))];
        let oldest = *hits.front().unwrap();
        assert_eq!(
            compute_next_allowed(now, &hits, &rules, 1),
            Some(oldest + secs(300) + EXPIRY_MARGIN)
        );
    }

    #[test]
    fn test_get_wait_ms_uses_hit_log_and_isolates_endpoints() {
        let mut rl = RateLimiter::new();
        let now = Instant::now();
        rl.endpoint_rules.insert(EndpointType::TradeSearch, vec![rule(3, 10, 0, now)]);
        rl.endpoint_rules.insert(EndpointType::TradeFetch, vec![rule(3, 10, 0, now)]);
        rl.record_hit(EndpointType::TradeSearch, now);
        assert_eq!(rl.get_wait_ms(EndpointType::TradeSearch), 0); // 1+1+1 <= 3
        rl.record_hit(EndpointType::TradeSearch, now);
        let wait = rl.get_wait_ms(EndpointType::TradeSearch);
        assert!(wait > 9_000 && wait <= 11_000, "got {}ms", wait);
        assert_eq!(rl.get_wait_ms(EndpointType::TradeFetch), 0);
    }

    #[test]
    fn test_emergency_stop_never_shortened() {
        let mut rl = RateLimiter::new();
        rl.extend_emergency_stop(100);
        rl.extend_emergency_stop(10);
        assert!(rl.is_emergency_stop_active());
        assert!(rl.emergency_stop_remaining_secs() > 90.0);
        rl.extend_emergency_stop(500);
        assert!(rl.emergency_stop_remaining_secs() > 490.0);
    }

    #[test]
    fn test_parse_headers_merges_all_families() {
        use reqwest::header::{HeaderMap, HeaderValue};
        let mut h = HeaderMap::new();
        h.insert("x-rate-limit-rules", HeaderValue::from_static("Ip,Account"));
        h.insert("x-rate-limit-ip", HeaderValue::from_static("8:10:60,15:60:300"));
        h.insert("x-rate-limit-ip-state", HeaderValue::from_static("1:10:0,2:60:0"));
        h.insert("x-rate-limit-account", HeaderValue::from_static("5:10:600"));
        h.insert("x-rate-limit-account-state", HeaderValue::from_static("6:10:120"));
        let rules = parse_rate_limit_headers(&h);
        assert_eq!(rules.len(), 3);
        assert_eq!(rules[2].max_hits, 5);
        assert_eq!(rules[2].current_usage, 6);
        assert_eq!(rules[2].penalty_seconds, 120);
    }

    #[test]
    fn test_parse_headers_fallback_without_rules_header() {
        use reqwest::header::{HeaderMap, HeaderValue};
        let mut h = HeaderMap::new();
        h.insert("x-rate-limit-account", HeaderValue::from_static("30:60:60"));
        h.insert("x-rate-limit-account-state", HeaderValue::from_static("3:60:0"));
        h.insert("x-rate-limit-client", HeaderValue::from_static("10:5:10"));
        h.insert("x-rate-limit-client-state", HeaderValue::from_static("1:5:0"));
        let rules = parse_rate_limit_headers(&h);
        assert_eq!(rules.len(), 2);
        assert!(parse_rate_limit_headers(&HeaderMap::new()).is_empty());
    }

    #[test]
    fn test_status_reports_most_restrictive_across_endpoints() {
        let mut rl = RateLimiter::new();
        rl.endpoint_rules.insert(EndpointType::TradeSearch, vec![rule(10, 10, 3, Instant::now())]);
        rl.endpoint_rules.insert(EndpointType::TradeFetch, vec![rule(10, 10, 9, Instant::now())]);
        let status = rl.build_status();
        assert!(status.usage_percent >= 85.0, "Should report 90%, got {}%", status.usage_percent);
        assert_eq!(status.usage_level, "critical");
    }

    #[test]
    fn test_api_rule_usage_percent_after_window_reset() {
        let r = rule(10, 1, 7, Instant::now() - Duration::from_secs(2));
        assert_eq!(r.usage_percent(), 0.0);
    }
}
