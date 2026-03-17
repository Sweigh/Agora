//! Rate Limiting Service for PoE Trade API
//!
//! Reactive rate limiter that trusts the PoE API's response headers.
//! After each response, if the API reports we're at a limit, computes
//! when the next slot should free up and stores a wait_until timestamp.
//! Before each request, sleeps until that timestamp if needed.
//!
//! Features:
//! - Per-endpoint tracking (search, fetch, stash have different limits)
//! - Multi-rule support (API sends multiple overlapping windows per endpoint)
//! - 429 detection with emergency stop and countdown
//! - Real-time UI updates via Tauri events
//! - Shared reqwest::Client for connection reuse

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{Mutex, Notify};
use once_cell::sync::Lazy;
use serde::Serialize;
use chrono::{DateTime, Utc};
use tauri::Emitter;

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

    /// Conservative usage estimate for rate limit decisions (reserve_slot threshold).
    /// Returns full current_usage until the entire window expires, then 0.
    /// NOT decayed — keeps the rate limiter conservative to avoid 429s.
    fn estimated_usage(&self) -> u32 {
        if self.recorded_at.elapsed().as_secs() >= self.window_seconds as u64 {
            0
        } else {
            self.current_usage
        }
    }

    /// Decayed usage estimate for UI display only. NOT used for rate limit decisions.
    /// Linearly decays from current_usage to 0 over the window period.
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
// Rate Limiter
// ============================================================

struct RateLimiter {
    /// Per-endpoint rule snapshots (for UI display)
    endpoint_rules: HashMap<EndpointType, Vec<ApiRule>>,
    /// Per-endpoint: earliest time the next request is allowed.
    /// Set by record_response() when a rule is at the limit.
    wait_until: HashMap<EndpointType, Instant>,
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
            wait_until: HashMap::new(),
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

    /// Get ms to wait before the next request for this endpoint.
    /// Returns 0 if safe to proceed immediately.
    fn get_wait_ms(&self, endpoint: EndpointType) -> u64 {
        match self.wait_until.get(&endpoint) {
            Some(until) => {
                let now = Instant::now();
                if now < *until {
                    (*until - now).as_millis() as u64
                } else {
                    0
                }
            }
            None => 0,
        }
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
            // Clear expired emergency stop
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

    // Clear waiting state and the wait_until (we've waited)
    {
        let mut rl = limiter.lock().await;
        rl.is_waiting = false;
        rl.wait_secs = 0.0;
        rl.wait_until.remove(&endpoint);
        rl.emit_status();
    }
}

/// Acquire a request slot for the given endpoint.
/// Serializes concurrent requests per-endpoint: if a request is already
/// in-flight, waits for it to complete before proceeding.
/// If record_response() previously set a wait_until, sleeps until that time.
/// Sets in_flight = true on success — caller MUST call record_response() or
/// clear_in_flight() when done.
/// Returns Err if emergency stop (429) is active.
pub async fn acquire_slot(endpoint: EndpointType) -> Result<(), String> {
    let limiter = RATE_LIMITER.clone();

    // Phase 1: Wait for in-flight to clear, then atomically claim the slot.
    // The check and set happen in the SAME lock acquisition to prevent TOCTOU races.
    let wait_ms = loop {
        let result = {
            let mut rl = limiter.lock().await;

            // Check emergency stop
            if rl.is_emergency_stop_active() {
                let remaining = rl.emergency_stop_remaining_secs();
                return Err(format!(
                    "Rate limited - please wait {:.0}s before searching again",
                    remaining.ceil()
                ));
            }

            let in_flight = *rl.in_flight.get(&endpoint).unwrap_or(&false);
            if in_flight {
                // Can't proceed — grab notify handle
                Err(rl.flight_notify.clone())
            } else {
                // Atomically: read wait_ms AND set in_flight = true
                let wait_ms = rl.get_wait_ms(endpoint);
                rl.in_flight.insert(endpoint, true);
                Ok(wait_ms)
            }
        }; // lock released

        match result {
            Ok(wait_ms) => break wait_ms,
            Err(notify) => {
                println!(
                    "[RateLimit] {} - waiting for in-flight request to complete",
                    endpoint.as_str()
                );
                // Timeout guards against lost wakeups: notify_waiters() only
                // wakes tasks already in .notified().await. If the notification
                // fires between lock release and here, it's lost. 200ms re-poll
                // guarantees progress.
                let _ = tokio::time::timeout(
                    Duration::from_millis(200),
                    notify.notified(),
                ).await;
                continue;
            }
        }
    };

    // Phase 2: We own in_flight. Sleep if wait_until was set.
    if wait_ms > 0 {
        countdown_wait(endpoint, wait_ms, "acquire_slot").await;
    }

    Ok(())
}

/// Reserve a slot for a phantom request (e.g., webview loading a trade URL).
/// Waits for any in-flight request on this endpoint and respects wait_until,
/// but does NOT set in_flight = true. No record_response/clear_in_flight needed.
pub async fn reserve_slot(endpoint: EndpointType) -> Result<(), String> {
    let limiter = RATE_LIMITER.clone();

    // Wait for in-flight to clear (same timeout pattern as acquire_slot)
    let wait_ms = loop {
        let result = {
            let rl = limiter.lock().await;

            if rl.is_emergency_stop_active() {
                let remaining = rl.emergency_stop_remaining_secs();
                return Err(format!(
                    "Rate limited - please wait {:.0}s before searching again",
                    remaining.ceil()
                ));
            }

            let in_flight = *rl.in_flight.get(&endpoint).unwrap_or(&false);
            if in_flight {
                Err(rl.flight_notify.clone())
            } else {
                // Do NOT set in_flight — phantom request, no response will follow
                Ok(rl.get_wait_ms(endpoint))
            }
        }; // lock released

        match result {
            Ok(wait_ms) => break wait_ms,
            Err(notify) => {
                println!(
                    "[RateLimit] {} - reserve_slot waiting for in-flight request",
                    endpoint.as_str()
                );
                let _ = tokio::time::timeout(
                    Duration::from_millis(200),
                    notify.notified(),
                ).await;
                continue;
            }
        }
    };

    if wait_ms > 0 {
        countdown_wait(endpoint, wait_ms, "reserve_slot").await;
    }

    // Set wait_until to account for this phantom request.
    // countdown_wait clears wait_until after sleeping, but reserve_slot has no
    // record_response to set a fresh one. Without this, the next acquire_slot
    // sees no wait and may send a request into a 429.
    {
        let mut rl = RATE_LIMITER.lock().await;
        let mut max_interval = Duration::ZERO;
        if let Some(rules) = rl.endpoint_rules.get(&endpoint) {
            for rule in rules {
                if rule.max_hits > 0 && rule.estimated_usage() + 3 >= rule.max_hits {
                    let interval = Duration::from_millis(
                        2 * (rule.window_seconds as u64 * 1000) / rule.max_hits as u64 + 200
                    );
                    if interval > max_interval {
                        max_interval = interval;
                    }
                }
            }
        }
        if max_interval > Duration::ZERO {
            let new_wait = Instant::now() + max_interval;
            rl.wait_until.insert(endpoint, new_wait);
            println!(
                "[RateLimit] {} - reserve_slot set wait_until {}ms for phantom request",
                endpoint.as_str(),
                max_interval.as_millis()
            );
        }
    }

    Ok(())
}

/// Record a completed response and update rate limit state from API headers.
/// If any rule is at the limit, sets a wait_until for the next acquire_slot call.
pub async fn record_response(endpoint: EndpointType, response: &reqwest::Response) {
    let parsed = parse_rate_limit_headers(response);
    if parsed.is_empty() {
        // Still must clear in_flight even without headers, otherwise the
        // endpoint is permanently locked.
        let mut rl = RATE_LIMITER.lock().await;
        rl.in_flight.insert(endpoint, false);
        rl.flight_notify.notify_waiters();
        return;
    }

    let now = Instant::now();
    let mut rl = RATE_LIMITER.lock().await;

    // Build ApiRule snapshots and find the longest wait needed
    let mut max_wait = Duration::ZERO;
    let mut rules = Vec::new();

    for p in &parsed {
        rules.push(ApiRule {
            max_hits: p.max_hits,
            window_seconds: p.window_seconds,
            current_usage: p.current_usage,
            recorded_at: now,
        });

        // Check for active penalties
        if p.penalty_seconds > 0 {
            println!(
                "[RateLimit] {} - active penalty: {}s",
                endpoint.as_str(),
                p.penalty_seconds
            );
            if !rl.is_emergency_stop_active() {
                rl.emergency_stop = true;
                rl.emergency_stop_until =
                    Some(Utc::now() + chrono::Duration::seconds(p.penalty_seconds as i64));
            }
        }

        // If approaching this rule's limit, compute wait time.
        // Headroom of 3 accounts for: next Agora request + webview search + safety.
        // Wait for 2 slot intervals so the webview's invisible request doesn't
        // consume the only slot that freed up during our wait.
        if p.max_hits > 0 && p.current_usage + 3 >= p.max_hits {
            let slot_interval = Duration::from_millis(
                2 * (p.window_seconds as u64 * 1000) / p.max_hits as u64 + 200
            );
            if slot_interval > max_wait {
                max_wait = slot_interval;
            }
        }
    }

    // Log all rules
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

    // Set wait_until if any rule was at the limit
    if max_wait > Duration::ZERO {
        let wait_until = now + max_wait;
        println!(
            "[RateLimit] {} - at limit, next request allowed in {}ms",
            endpoint.as_str(),
            max_wait.as_millis()
        );
        rl.wait_until.insert(endpoint, wait_until);
    } else {
        // Clear any previous wait
        rl.wait_until.remove(&endpoint);
    }

    rl.endpoint_rules.insert(endpoint, rules);

    // Clear in-flight and wake any waiting acquire_slot calls
    rl.in_flight.insert(endpoint, false);
    rl.flight_notify.notify_waiters();

    rl.emit_status();
}

/// Clear the in-flight flag for an endpoint without recording a response.
/// Call this when the HTTP request itself fails (network error, timeout, etc.)
/// so the endpoint isn't permanently locked.
pub async fn clear_in_flight(endpoint: EndpointType) {
    let mut rl = RATE_LIMITER.lock().await;
    rl.in_flight.insert(endpoint, false);
    rl.flight_notify.notify_waiters();
}

/// Handle a 429 Too Many Requests response.
pub async fn handle_rate_limited(endpoint: EndpointType, retry_after_secs: u64) {
    let secs = if retry_after_secs == 0 { 60 } else { retry_after_secs };
    println!(
        "[RateLimit] {} - 429 RATE LIMITED! Emergency stop for {}s",
        endpoint.as_str(),
        secs
    );

    let limiter = RATE_LIMITER.clone();

    {
        let mut rl = limiter.lock().await;
        rl.emergency_stop = true;
        rl.emergency_stop_until = Some(Utc::now() + chrono::Duration::seconds(secs as i64));
        rl.emit_status();
    }

    // Spawn countdown task
    let countdown_limiter = RATE_LIMITER.clone();
    tokio::spawn(async move {
        for remaining in (0..=secs).rev() {
            tokio::time::sleep(tokio::time::Duration::from_secs(1)).await;
            let mut rl = countdown_limiter.lock().await;
            if !rl.emergency_stop {
                break;
            }
            rl.emit_status();
            if remaining == 0 {
                rl.emergency_stop = false;
                rl.emergency_stop_until = None;
                println!("[RateLimit] Emergency stop cleared");
                rl.emit_status();
            }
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
struct ParsedRule {
    max_hits: u32,
    window_seconds: u32,
    current_usage: u32,
    penalty_seconds: u32,
}

/// Parse X-Rate-Limit-* headers from the PoE API response.
/// Returns ALL rules from the first header type that has data (Ip > Account > Client).
fn parse_rate_limit_headers(response: &reqwest::Response) -> Vec<ParsedRule> {
    let rule_types = ["Ip", "Account", "Client"];

    for rule_type in &rule_types {
        let limit_header = format!("X-Rate-Limit-{}", rule_type);
        let state_header = format!("X-Rate-Limit-{}-State", rule_type);

        let limit_val = response
            .headers()
            .get(&limit_header)
            .and_then(|v| v.to_str().ok());
        let state_val = response
            .headers()
            .get(&state_header)
            .and_then(|v| v.to_str().ok());

        if let (Some(limit_text), Some(state_text)) = (limit_val, state_val) {
            let limits: Vec<&str> = limit_text.split(',').collect();
            let states: Vec<&str> = state_text.split(',').collect();

            if limits.len() == states.len() && !limits.is_empty() {
                let mut rules = Vec::new();
                for (limit_part, state_part) in limits.iter().zip(states.iter()) {
                    let lp: Vec<&str> = limit_part.split(':').collect();
                    let sp: Vec<&str> = state_part.split(':').collect();
                    if lp.len() >= 3 && sp.len() >= 3 {
                        rules.push(ParsedRule {
                            max_hits: lp[0].parse().unwrap_or(0),
                            window_seconds: lp[1].parse().unwrap_or(0),
                            current_usage: sp[0].parse().unwrap_or(0),
                            penalty_seconds: sp[2].parse().unwrap_or(0),
                        });
                    }
                }
                if !rules.is_empty() {
                    return rules;
                }
            }
        }
    }

    Vec::new()
}

// ============================================================
// Tests
// ============================================================

#[cfg(test)]
mod tests {
    use super::*;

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
    fn test_no_wait_when_no_wait_until_set() {
        let mut rl = RateLimiter::new();
        // Rules stored but not at limit, so no wait_until
        rl.endpoint_rules.insert(EndpointType::TradeSearch, vec![
            ApiRule {
                max_hits: 5,
                window_seconds: 10,
                current_usage: 2,
                recorded_at: Instant::now(),
            },
        ]);
        assert_eq!(rl.get_wait_ms(EndpointType::TradeSearch), 0);
    }

    #[test]
    fn test_wait_when_wait_until_in_future() {
        let mut rl = RateLimiter::new();
        // Simulate record_response setting wait_until 5s from now
        rl.wait_until.insert(
            EndpointType::TradeSearch,
            Instant::now() + Duration::from_secs(5),
        );
        let wait = rl.get_wait_ms(EndpointType::TradeSearch);
        assert!(wait > 4000, "Should wait ~5s, got {}ms", wait);
        assert!(wait <= 5100, "Should not exceed 5s+buffer, got {}ms", wait);
    }

    #[test]
    fn test_no_wait_when_wait_until_passed() {
        let mut rl = RateLimiter::new();
        // wait_until is in the past
        rl.wait_until.insert(
            EndpointType::TradeSearch,
            Instant::now() - Duration::from_secs(1),
        );
        assert_eq!(rl.get_wait_ms(EndpointType::TradeSearch), 0);
    }

    #[test]
    fn test_per_endpoint_isolation() {
        let mut rl = RateLimiter::new();
        // Only search has a wait
        rl.wait_until.insert(
            EndpointType::TradeSearch,
            Instant::now() + Duration::from_secs(5),
        );
        assert!(rl.get_wait_ms(EndpointType::TradeSearch) > 0);
        assert_eq!(rl.get_wait_ms(EndpointType::TradeFetch), 0);
    }

    #[test]
    fn test_status_reports_most_restrictive_across_endpoints() {
        let mut rl = RateLimiter::new();

        rl.endpoint_rules.insert(EndpointType::TradeSearch, vec![
            ApiRule {
                max_hits: 10,
                window_seconds: 10,
                current_usage: 3, // 30%
                recorded_at: Instant::now(),
            },
        ]);

        rl.endpoint_rules.insert(EndpointType::TradeFetch, vec![
            ApiRule {
                max_hits: 10,
                window_seconds: 10,
                current_usage: 9, // 90%
                recorded_at: Instant::now(),
            },
        ]);

        let status = rl.build_status();
        assert!(status.usage_percent >= 85.0, "Should report 90%, got {}%", status.usage_percent);
        assert_eq!(status.usage_level, "critical");
    }

    #[test]
    fn test_api_rule_usage_percent_after_window_reset() {
        let rule = ApiRule {
            max_hits: 10,
            window_seconds: 1,
            current_usage: 7,
            recorded_at: Instant::now() - Duration::from_secs(2),
        };
        assert_eq!(rule.usage_percent(), 0.0);
    }
}
