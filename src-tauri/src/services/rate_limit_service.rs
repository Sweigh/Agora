//! Rate Limiting Service for PoE Trade API
//!
//! Implements a sliding window rate limiter with:
//! - Multi-rule tracking (one SlidingWindow per API rule, e.g. 12:4:10 + 16:12:300)
//! - Burst protection (100ms minimum between requests)
//! - Progressive delays at high usage (80%+)
//! - 429 detection with emergency stop and countdown
//! - Adaptive limits from API response headers (X-Rate-Limit-*)
//! - Real-time UI updates via Tauri events (including wait countdown)
//! - Shared reqwest::Client for connection reuse

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use tokio::sync::Mutex;
use once_cell::sync::Lazy;
use serde::Serialize;
use chrono::{DateTime, Utc};
use tauri::Emitter;

// ============================================================
// Constants
// ============================================================

const DEFAULT_MAX_REQUESTS: u32 = 10;
const DEFAULT_WINDOW_SIZE_MS: u64 = 10_000; // 10 seconds
const BURST_PROTECTION_MS: u64 = 100; // Minimum gap between requests

// ============================================================
// Types
// ============================================================

/// Endpoint types tracked by the rate limiter.
/// Each endpoint has its own set of sliding windows since the PoE API
/// uses different rate limit rules per endpoint type.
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

/// Status payload emitted to frontend via Tauri events.
/// Reports the most restrictive window across all API rules.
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
}

/// Parsed rate limit rule from a single comma-separated segment of API response headers.
/// Example: header "12:4:10,16:12:300" yields two RateLimitRule entries.
struct RateLimitRule {
    max_hits: u32,
    window_seconds: u32,
    current_usage: u32,
    penalty_seconds: u32,
}

// ============================================================
// Sliding Window
// ============================================================

struct SlidingWindow {
    /// Timestamps of confirmed requests within the current window
    requests: VecDeque<DateTime<Utc>>,
    /// Maximum requests allowed in the window
    max_requests: u32,
    /// Window duration in milliseconds
    window_size_ms: u64,
    /// Timestamp of last request (for burst protection)
    last_request_time: Option<DateTime<Utc>>,
    /// Current usage reported by API headers (if available)
    api_reported_usage: Option<u32>,
    /// Max hits reported by API headers (if available)
    api_reported_max: Option<u32>,
}

impl SlidingWindow {
    fn new(max_requests: u32, window_size_ms: u64) -> Self {
        Self {
            requests: VecDeque::new(),
            max_requests,
            window_size_ms,
            last_request_time: None,
            api_reported_usage: None,
            api_reported_max: None,
        }
    }

    /// Remove requests older than the window
    fn clean_old_requests(&mut self) {
        let cutoff = Utc::now() - chrono::Duration::milliseconds(self.window_size_ms as i64);
        while self.requests.front().map_or(false, |t| *t < cutoff) {
            self.requests.pop_front();
        }
    }

    /// Record a new request
    fn record_request(&mut self) {
        let now = Utc::now();
        self.requests.push_back(now);
        self.last_request_time = Some(now);
    }

    /// Get the number of requests in the current window
    fn current_count(&mut self) -> u32 {
        self.clean_old_requests();
        self.requests.len() as u32
    }

    /// Get usage as a percentage (0-100).
    /// Uses local count (including synthetic entries from update_from_api) which
    /// decays naturally, rather than the frozen API snapshot.
    fn get_usage_percentage(&mut self) -> f64 {
        self.clean_old_requests();
        if self.max_requests == 0 {
            return 0.0;
        }
        (self.requests.len() as f64 / self.max_requests as f64) * 100.0
    }

    /// Get the effective usage count based on local tracking (including synthetic entries).
    ///
    /// `update_from_api()` adds synthetic entries to the local VecDeque to match
    /// the API-reported usage, so local count already reflects the API's view.
    /// Those synthetics then decay naturally via `clean_old_requests()`.
    /// We intentionally do NOT use the frozen `api_reported_usage` snapshot here,
    /// because it never decreases and would prevent the natural decay that makes
    /// the countdown timer work correctly.
    fn get_effective_usage_count(&mut self) -> u32 {
        self.clean_old_requests();
        self.requests.len() as u32
    }

    /// Get milliseconds until the oldest request in the window expires.
    /// Returns 0 if no requests or the oldest has already expired.
    fn get_time_until_window_reset_ms(&self) -> u64 {
        if let Some(oldest) = self.requests.front() {
            let window_end = *oldest + chrono::Duration::milliseconds(self.window_size_ms as i64);
            let now = Utc::now();
            if window_end > now {
                return (window_end - now).num_milliseconds().max(0) as u64 + 100; // +100ms safety buffer
            }
        }
        0
    }

    /// Calculate how long until enough requests expire to bring usage below 95% of max.
    ///
    /// Unlike `get_time_until_window_reset_ms()` which only waits for the oldest single
    /// request to expire, this finds the Nth oldest request that needs to expire to bring
    /// us below the threshold — giving one continuous countdown instead of multiple short ones.
    ///
    /// Falls back to `get_time_until_window_reset_ms()` if API-reported usage exceeds
    /// local tracking (we don't have timestamps for requests we didn't make).
    fn get_time_until_below_threshold_ms(&self, effective_count: u32) -> u64 {
        let threshold = ((self.max_requests as f64) * 0.95).floor() as u32;

        let need_to_expire = if effective_count > threshold {
            (effective_count - threshold) as usize
        } else {
            return 0;
        };

        let local_count = self.requests.len();

        if need_to_expire > local_count {
            // API reports more usage than we have locally tracked timestamps for.
            // Fall back to waiting for the oldest known request to expire.
            return self.get_time_until_window_reset_ms();
        }

        // Sort timestamps oldest-first. Necessary because synthetic entries from
        // update_from_api() may not be in chronological order within the VecDeque.
        let mut sorted: Vec<DateTime<Utc>> = self.requests.iter().copied().collect();
        sorted.sort();

        // The request at index [need_to_expire - 1] is the last one that must expire.
        let target = sorted[need_to_expire - 1];
        let expiry = target + chrono::Duration::milliseconds(self.window_size_ms as i64);
        let now = Utc::now();

        if expiry > now {
            (expiry - now).num_milliseconds().max(0) as u64 + 100 // +100ms safety buffer
        } else {
            0
        }
    }

    /// Calculate how long to wait before the next request can be sent.
    /// Returns 0 if a request can be sent immediately.
    ///
    /// KEY BEHAVIOR: At >=95% usage, force-waits for the entire window to reset.
    /// This prevents 429 errors by blocking requests until there's safe capacity.
    fn get_wait_time_ms(&mut self) -> u64 {
        self.clean_old_requests();
        let now = Utc::now();
        let mut wait_ms: u64 = 0;

        // Burst protection: minimum gap between requests
        if let Some(last) = self.last_request_time {
            let elapsed = (now - last).num_milliseconds().max(0) as u64;
            if elapsed < BURST_PROTECTION_MS {
                wait_ms = BURST_PROTECTION_MS - elapsed;
            }
        }

        // Get effective usage (higher of local vs API-reported)
        let effective_count = self.get_effective_usage_count();
        let max = self.max_requests;
        if max == 0 {
            return wait_ms;
        }

        let usage_pct = (effective_count as f64 / max as f64) * 100.0;

        // CRITICAL: At >=95% usage, force-wait until enough requests expire to drop below threshold.
        // Calculates the full wait time so the UI shows one continuous countdown.
        if usage_pct >= 95.0 || effective_count >= max {
            let reset_wait = self.get_time_until_below_threshold_ms(effective_count);
            wait_ms = wait_ms.max(reset_wait);
        }
        // Progressive delay at 80-94% usage (0-200ms)
        else if usage_pct > 80.0 {
            let progressive = ((usage_pct - 80.0) / 15.0 * 200.0) as u64;
            wait_ms = wait_ms.max(progressive);
        }

        wait_ms
    }

    /// Update limits from API response headers and reconcile local tracking.
    /// If the API reports higher usage than local tracking, adds synthetic entries
    /// to sync up (handles shared quota from other sessions/clients).
    fn update_from_api(&mut self, max_hits: u32, window_seconds: u32, current_usage: u32) {
        self.api_reported_usage = Some(current_usage);
        self.api_reported_max = Some(max_hits);

        // Apply adaptive limits (use 95% of API limit as safety margin)
        let safe_max = ((max_hits as f64) * 0.95).floor() as u32;
        if safe_max > 0 {
            self.max_requests = safe_max;
        }
        if window_seconds > 0 {
            self.window_size_ms = (window_seconds as u64) * 1000;
        }

        // Reconcile: if API reports MORE usage than local tracking, sync up
        self.clean_old_requests();
        if current_usage > self.requests.len() as u32 {
            let now = Utc::now();
            let deficit = current_usage as usize - self.requests.len();
            let window_ms = self.window_size_ms as i64;
            for i in 0..deficit {
                // Spread entries evenly across the window so they expire one by one
                // as the sliding window advances, producing gradual meter decay.
                // i=0 lands at `now`, i=deficit-1 lands near the start of the window.
                let age_ms = if deficit > 1 {
                    window_ms * i as i64 / deficit as i64
                } else {
                    0
                };
                self.requests.push_back(now - chrono::Duration::milliseconds(age_ms));
            }
            // Sort so clean_old_requests() (front-pop, oldest-first) works correctly.
            self.requests.make_contiguous().sort();
        }
    }
}

// ============================================================
// Rate Limiter
// ============================================================

/// Rate limiter with per-endpoint sliding windows. Each endpoint type
/// (search, fetch, stash) has its own set of windows since the PoE API
/// uses different rate limit rules per endpoint.
struct RateLimiter {
    /// Per-endpoint sliding windows. Each endpoint gets its own vec of windows
    /// matching the API's rate limit rules for that endpoint type.
    endpoint_windows: HashMap<EndpointType, Vec<SlidingWindow>>,
    emergency_stop: bool,
    emergency_stop_until: Option<DateTime<Utc>>,
    app_handle: Option<tauri::AppHandle>,
    /// Tracks whether a request is currently waiting for a slot
    is_waiting: bool,
    /// Remaining wait seconds (for UI countdown)
    wait_secs: f64,
}

impl RateLimiter {
    fn new() -> Self {
        Self {
            endpoint_windows: HashMap::new(),
            emergency_stop: false,
            emergency_stop_until: None,
            app_handle: None,
            is_waiting: false,
            wait_secs: 0.0,
        }
    }

    /// Get or create windows for an endpoint
    fn get_windows(&mut self, endpoint: EndpointType) -> &mut Vec<SlidingWindow> {
        self.endpoint_windows
            .entry(endpoint)
            .or_insert_with(|| vec![SlidingWindow::new(DEFAULT_MAX_REQUESTS, DEFAULT_WINDOW_SIZE_MS)])
    }

    /// Check if emergency stop is currently active
    fn is_emergency_stop_active(&self) -> bool {
        if !self.emergency_stop {
            return false;
        }
        match self.emergency_stop_until {
            Some(until) => Utc::now() < until,
            None => false,
        }
    }

    /// Get remaining seconds of emergency stop
    fn emergency_stop_remaining_secs(&self) -> f64 {
        match self.emergency_stop_until {
            Some(until) => {
                let remaining = (until - Utc::now()).num_milliseconds().max(0) as f64;
                remaining / 1000.0
            }
            None => 0.0,
        }
    }

    /// Get the maximum wait time across the specified endpoint's windows.
    fn get_max_wait_ms(&mut self, endpoint: EndpointType) -> u64 {
        self.get_windows(endpoint)
            .iter_mut()
            .map(|w| w.get_wait_time_ms())
            .max()
            .unwrap_or(0)
    }

    /// Record a request in the specified endpoint's windows.
    fn record_request(&mut self, endpoint: EndpointType) {
        for w in self.get_windows(endpoint) {
            w.record_request();
        }
    }

    /// Build current status for UI — reports the most restrictive window across ALL endpoints
    fn build_status(&mut self) -> RateLimitStatus {
        // Find the window with highest usage percentage across all endpoints
        let (pct, used, max) = self
            .endpoint_windows
            .values_mut()
            .flat_map(|windows| windows.iter_mut())
            .map(|w| {
                let pct = w.get_usage_percentage();
                let used = w.current_count();
                let max = w.max_requests;
                (pct, used, max)
            })
            .max_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal))
            .unwrap_or((0.0, 0, 0));

        let level = UsageLevel::from_percentage(pct);

        let is_blocked = self.is_emergency_stop_active();
        let blocked_secs = if is_blocked {
            self.emergency_stop_remaining_secs()
        } else {
            // Clear emergency stop if expired
            if self.emergency_stop {
                self.emergency_stop = false;
                self.emergency_stop_until = None;
            }
            0.0
        };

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
        }
    }

    /// Emit current status to frontend
    fn emit_status(&mut self) {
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
/// Must be called during app setup.
pub fn init(app_handle: tauri::AppHandle) {
    // Use try_lock to avoid blocking the setup thread
    // If it fails, spawn an async task to do it
    let limiter = RATE_LIMITER.clone();
    tauri::async_runtime::spawn(async move {
        let mut rl = limiter.lock().await;
        rl.app_handle = Some(app_handle);
        println!("[RateLimit] Initialized with app handle");
    });

    // Background polling task: emit status every 1s so natural sliding window
    // decay (old requests expiring) is always reflected in the UI without
    // needing to wait for the next trade search to trigger an update.
    let limiter = RATE_LIMITER.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(tokio::time::Duration::from_secs(1)).await;
            let mut rl = limiter.lock().await;
            rl.emit_status();
        }
    });
}

/// Get the shared HTTP client for making API requests.
pub fn get_http_client() -> &'static reqwest::Client {
    &HTTP_CLIENT
}

/// Acquire a request slot for the given endpoint.
/// This will block (via tokio::sleep) if rate limiting requires a delay.
/// At >=95% usage on ANY window, blocks until that window resets.
/// Emits wait countdown events so the UI can show "Waiting (Xs)".
/// Returns Err if emergency stop is active.
pub async fn acquire_slot(endpoint: EndpointType) -> Result<(), String> {
    let limiter = RATE_LIMITER.clone();

    // Check emergency stop
    {
        let rl = limiter.lock().await;
        if rl.is_emergency_stop_active() {
            let remaining = rl.emergency_stop_remaining_secs();
            return Err(format!(
                "Rate limited - please wait {:.0}s before searching again",
                remaining.ceil()
            ));
        }
    }

    // Wait loop: keep waiting until we have a safe slot.
    // Re-checks after each wait because the window state may have changed.
    // Max 5 iterations to prevent infinite loop.
    // IMPORTANT: is_waiting stays true for the entire loop to avoid UI flicker
    // between iterations (which would show "Trade Site" briefly before restarting countdown).
    let mut ever_waited = false;
    for attempt in 0..5u32 {
        let wait_ms = {
            let mut rl = limiter.lock().await;
            rl.get_max_wait_ms(endpoint)
        };

        if wait_ms > 0 {
            let wait_secs_total = wait_ms as f64 / 1000.0;
            println!(
                "[RateLimit] {} - waiting {}ms before request (attempt {})",
                endpoint.as_str(),
                wait_ms,
                attempt + 1
            );

            // Mark as waiting and emit status (stays true across all iterations)
            {
                let mut rl = limiter.lock().await;
                rl.is_waiting = true;
                rl.wait_secs = wait_secs_total;
                rl.emit_status();
            }
            ever_waited = true;

            // For long waits (>1s), emit countdown updates every second
            if wait_ms > 1000 {
                let countdown_limiter = limiter.clone();
                let mut remaining_ms = wait_ms;

                while remaining_ms > 1000 {
                    tokio::time::sleep(tokio::time::Duration::from_secs(1)).await;
                    remaining_ms = remaining_ms.saturating_sub(1000);
                    {
                        let mut rl = countdown_limiter.lock().await;
                        rl.wait_secs = remaining_ms as f64 / 1000.0;
                        rl.emit_status();
                    }
                }
                // Sleep the remaining sub-second portion
                if remaining_ms > 0 {
                    tokio::time::sleep(tokio::time::Duration::from_millis(remaining_ms)).await;
                }
            } else {
                tokio::time::sleep(tokio::time::Duration::from_millis(wait_ms)).await;
            }
            // DON'T clear is_waiting here — next iteration may also need a wait
        } else {
            break; // No wait needed, safe to proceed
        }
    }

    // Clear waiting state after all waits are done
    if ever_waited {
        let mut rl = limiter.lock().await;
        rl.is_waiting = false;
        rl.wait_secs = 0.0;
        rl.emit_status();
    }

    // Record the request in this endpoint's windows and emit status
    {
        let mut rl = limiter.lock().await;
        rl.record_request(endpoint);
        rl.emit_status();
    }

    Ok(())
}

/// Record a phantom request — one made outside our HTTP client (e.g., webview page load)
/// that still counts against the PoE API rate limit bucket.
/// Record a completed response and update adaptive limits from API headers.
/// Call this after receiving a response (before consuming the body).
/// Parses ALL comma-separated rules and updates each corresponding window.
pub async fn record_response(endpoint: EndpointType, response: &reqwest::Response) {
    let rules = parse_rate_limit_headers(response);
    if rules.is_empty() {
        return;
    }

    let mut rl = RATE_LIMITER.lock().await;

    // Get or create this endpoint's windows, resize to match number of rules
    {
        let windows = rl.get_windows(endpoint);
        while windows.len() < rules.len() {
            windows.push(SlidingWindow::new(DEFAULT_MAX_REQUESTS, DEFAULT_WINDOW_SIZE_MS));
        }
        windows.truncate(rules.len());

        // Update each window with its corresponding rule
        for (i, rule) in rules.iter().enumerate() {
            windows[i].update_from_api(rule.max_hits, rule.window_seconds, rule.current_usage);
        }
    }

    // Check for active penalties (separate scope to avoid borrow conflict)
    for (i, rule) in rules.iter().enumerate() {
        if rule.penalty_seconds > 0 {
            let penalty_secs = rule.penalty_seconds as u64;
            println!(
                "[RateLimit] {} - rule {} has active penalty: {}s",
                endpoint.as_str(),
                i + 1,
                penalty_secs
            );
            if !rl.is_emergency_stop_active() {
                rl.emergency_stop = true;
                rl.emergency_stop_until =
                    Some(Utc::now() + chrono::Duration::seconds(penalty_secs as i64));
            }
        }
    }

    // Log all rules for debugging
    for (i, rule) in rules.iter().enumerate() {
        println!(
            "[RateLimit] {} - rule {}: {}/{} (window: {}s, penalty: {}s)",
            endpoint.as_str(),
            i + 1,
            rule.current_usage,
            rule.max_hits,
            rule.window_seconds,
            rule.penalty_seconds
        );
    }

    rl.emit_status();
}

/// Handle a 429 Too Many Requests response.
/// Triggers emergency stop with countdown and spawns a background task
/// that emits status updates every second.
pub async fn handle_rate_limited(endpoint: EndpointType, retry_after_secs: u64) {
    let secs = if retry_after_secs == 0 { 60 } else { retry_after_secs };
    println!(
        "[RateLimit] {} - 429 RATE LIMITED! Emergency stop for {}s",
        endpoint.as_str(),
        secs
    );

    let limiter = RATE_LIMITER.clone();

    // Set emergency stop
    {
        let mut rl = limiter.lock().await;
        rl.emergency_stop = true;
        rl.emergency_stop_until = Some(Utc::now() + chrono::Duration::seconds(secs as i64));
        rl.emit_status();
    }

    // Spawn countdown task that emits status every second
    let countdown_limiter = RATE_LIMITER.clone();
    tokio::spawn(async move {
        for remaining in (0..=secs).rev() {
            tokio::time::sleep(tokio::time::Duration::from_secs(1)).await;
            let mut rl = countdown_limiter.lock().await;
            if !rl.emergency_stop {
                // Emergency stop was cleared externally
                break;
            }
            rl.emit_status();
            if remaining == 0 {
                // Countdown finished - clear emergency stop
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
    let mut rl = RATE_LIMITER.lock().await;
    rl.build_status()
}

// ============================================================
// Header Parsing
// ============================================================

/// Parse X-Rate-Limit-* headers from the PoE API response.
/// Returns ALL rules from the first header type that has data (Ip > Account > Client).
///
/// Example headers:
///   X-Rate-Limit-Ip: 12:4:10,16:12:300
///   X-Rate-Limit-Ip-State: 3:4:0,5:12:0
///
/// Returns vec of RateLimitRule:
///   [{ max:12, window:4s, usage:3, penalty:0 }, { max:16, window:12s, usage:5, penalty:0 }]
///
/// Key: penalty_seconds comes from the State header's 3rd field (active penalty),
/// not the limit header's 3rd field (max penalty if exceeded).
fn parse_rate_limit_headers(response: &reqwest::Response) -> Vec<RateLimitRule> {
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
                        rules.push(RateLimitRule {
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
        assert_eq!(
            UsageLevel::from_percentage(0.0),
            UsageLevel::Safe
        );
        assert_eq!(
            UsageLevel::from_percentage(49.9),
            UsageLevel::Safe
        );
        assert_eq!(
            UsageLevel::from_percentage(50.0),
            UsageLevel::Warning
        );
        assert_eq!(
            UsageLevel::from_percentage(69.9),
            UsageLevel::Warning
        );
        assert_eq!(
            UsageLevel::from_percentage(70.0),
            UsageLevel::High
        );
        assert_eq!(
            UsageLevel::from_percentage(89.9),
            UsageLevel::High
        );
        assert_eq!(
            UsageLevel::from_percentage(90.0),
            UsageLevel::Critical
        );
        assert_eq!(
            UsageLevel::from_percentage(100.0),
            UsageLevel::Critical
        );
    }

    #[test]
    fn test_sliding_window_allows_requests_within_limit() {
        let mut window = SlidingWindow::new(3, 10_000);

        // Should allow up to max_requests
        assert_eq!(window.get_wait_time_ms(), 0); // No burst protection yet (no last_request_time)
        window.record_request();
        assert_eq!(window.current_count(), 1);

        window.record_request();
        assert_eq!(window.current_count(), 2);

        window.record_request();
        assert_eq!(window.current_count(), 3);

        // At capacity - should require waiting
        assert!(window.get_wait_time_ms() > 0);
    }

    #[test]
    fn test_sliding_window_usage_percentage() {
        let mut window = SlidingWindow::new(10, 10_000);
        assert_eq!(window.get_usage_percentage(), 0.0);

        window.record_request();
        assert!((window.get_usage_percentage() - 10.0).abs() < 0.01);

        for _ in 0..4 {
            window.record_request();
        }
        assert!((window.get_usage_percentage() - 50.0).abs() < 0.01);
    }

    #[test]
    fn test_sliding_window_api_override() {
        let mut window = SlidingWindow::new(10, 10_000);
        window.record_request();
        window.record_request();

        // API says we've used 5 of 8
        window.update_from_api(8, 5, 5);

        // Usage should reflect API values
        let usage = window.get_usage_percentage();
        assert!((usage - 62.5).abs() < 0.01); // 5/8 = 62.5%

        // Max should be updated (with 95% safety margin)
        assert_eq!(window.max_requests, 7); // floor(8 * 0.95) = 7

        // Local tracking should be reconciled: API says 5, local had 2 -> 3 synthetic added
        assert_eq!(window.current_count(), 5);
    }

    #[test]
    fn test_usage_level_strings() {
        assert_eq!(UsageLevel::Safe.as_str(), "safe");
        assert_eq!(UsageLevel::Warning.as_str(), "warning");
        assert_eq!(UsageLevel::High.as_str(), "high");
        assert_eq!(UsageLevel::Critical.as_str(), "critical");
    }

    #[test]
    fn test_burst_protection() {
        let mut window = SlidingWindow::new(10, 10_000);
        window.record_request();
        // Immediately after recording, wait time should include burst protection
        let wait = window.get_wait_time_ms();
        assert!(wait > 0, "Should enforce burst protection delay");
        assert!(wait <= BURST_PROTECTION_MS, "Burst delay should be <= {}ms", BURST_PROTECTION_MS);
    }

    #[test]
    fn test_force_wait_at_capacity() {
        let mut window = SlidingWindow::new(10, 10_000);

        // Fill to capacity (10 of 10)
        for _ in 0..10 {
            window.record_request();
        }

        let wait = window.get_wait_time_ms();
        // Should force-wait for window reset (several seconds, not just milliseconds)
        // Window is 10s, so wait should be close to 10s (minus time elapsed since first request)
        assert!(
            wait > 1000,
            "Should force-wait for window reset at 100% usage, got {}ms",
            wait
        );
    }

    #[test]
    fn test_force_wait_at_95_percent_via_api() {
        let mut window = SlidingWindow::new(10, 10_000);

        // Record 5 local requests
        for _ in 0..5 {
            window.record_request();
        }

        // API reports 9 of 10 used (90% of raw limit)
        // After update_from_api: max_requests = floor(10 * 0.95) = 9
        // effective_count = max(local=9, api=9) = 9
        // usage_pct = 9/9 * 100 = 100% -> force-wait
        window.update_from_api(10, 10, 9);

        let wait = window.get_wait_time_ms();
        assert!(
            wait > 1000,
            "Should force-wait when API reports near-limit usage, got {}ms",
            wait
        );
    }

    #[test]
    fn test_effective_usage_count_with_api_reconciliation() {
        let mut window = SlidingWindow::new(10, 10_000);
        window.record_request();
        window.record_request();

        // API says 7 used - update_from_api adds synthetic entries to match
        window.update_from_api(10, 10, 7);
        assert_eq!(window.get_effective_usage_count(), 7);

        // After more local requests, local count should be higher
        for _ in 0..5 {
            window.record_request();
        }
        assert_eq!(window.get_effective_usage_count(), 12); // 7 + 5 = 12
    }

    #[test]
    fn test_progressive_delay_at_80_percent() {
        let mut window = SlidingWindow::new(10, 10_000);

        // Fill to 85% (8.5 out of 10, round to 9)
        for _ in 0..9 {
            window.record_request();
        }

        let wait = window.get_wait_time_ms();
        // At 90% usage: progressive delay = (90 - 80) / 15 * 200 = 133ms
        // Plus burst protection ~100ms
        // Should be a moderate delay, NOT a full window reset
        assert!(wait > 0, "Should have some delay at 90% usage");
        assert!(wait < 1000, "Should NOT force-wait below 95%, got {}ms", wait);
    }

    #[test]
    fn test_multi_rule_parsing() {
        // Simulate headers: "12:4:10,16:12:300" / "3:4:0,5:12:0"
        // We can't easily construct a reqwest::Response, so test the parsing logic directly
        // by testing the individual window behaviors that would result from multi-rule parsing.

        // Rule 1: 12 max in 4s window
        let mut w1 = SlidingWindow::new(12, 4_000);
        w1.update_from_api(12, 4, 3);
        assert_eq!(w1.api_reported_usage, Some(3));
        assert_eq!(w1.api_reported_max, Some(12));
        assert_eq!(w1.window_size_ms, 4_000);
        assert_eq!(w1.max_requests, 11); // floor(12 * 0.95) = 11

        // Rule 2: 16 max in 12s window
        let mut w2 = SlidingWindow::new(16, 12_000);
        w2.update_from_api(16, 12, 5);
        assert_eq!(w2.api_reported_usage, Some(5));
        assert_eq!(w2.api_reported_max, Some(16));
        assert_eq!(w2.window_size_ms, 12_000);
        assert_eq!(w2.max_requests, 15); // floor(16 * 0.95) = 15
    }

    #[test]
    fn test_multi_window_max_wait() {
        // Simulate two windows where the longer one is more restrictive
        let mut w1 = SlidingWindow::new(11, 4_000);  // 4s window, plenty of room
        for _ in 0..3 {
            w1.record_request();
        }

        let mut w2 = SlidingWindow::new(15, 12_000);  // 12s window, nearly full
        for _ in 0..15 {
            w2.record_request();
        }

        let wait1 = w1.get_wait_time_ms();
        let wait2 = w2.get_wait_time_ms();

        // w1 should have minimal wait (3/11 = 27%)
        // w2 should force-wait (15/15 = 100%)
        assert!(
            wait2 > wait1,
            "Longer window should have longer wait: w1={}ms, w2={}ms",
            wait1,
            wait2
        );
        assert!(
            wait2 > 1000,
            "Full window should force-wait for reset, got {}ms",
            wait2
        );

        // The max of the two is what the rate limiter should use
        let max_wait = wait1.max(wait2);
        assert_eq!(max_wait, wait2, "Should use the longer wait time");
    }

    #[test]
    fn test_rate_limiter_per_endpoint_record() {
        // Test that record_request only records in the specified endpoint's windows
        let mut rl = RateLimiter::new();
        rl.endpoint_windows.insert(EndpointType::TradeSearch, vec![
            SlidingWindow::new(10, 4_000),
            SlidingWindow::new(20, 12_000),
        ]);
        rl.endpoint_windows.insert(EndpointType::TradeFetch, vec![
            SlidingWindow::new(15, 4_000),
        ]);

        rl.record_request(EndpointType::TradeSearch);

        // Search windows should have 1 request each
        let search_windows = rl.endpoint_windows.get_mut(&EndpointType::TradeSearch).unwrap();
        assert_eq!(search_windows[0].current_count(), 1);
        assert_eq!(search_windows[1].current_count(), 1);

        // Fetch windows should be untouched
        let fetch_windows = rl.endpoint_windows.get_mut(&EndpointType::TradeFetch).unwrap();
        assert_eq!(fetch_windows[0].current_count(), 0);

        // Now record a fetch request
        rl.record_request(EndpointType::TradeFetch);
        let fetch_windows = rl.endpoint_windows.get_mut(&EndpointType::TradeFetch).unwrap();
        assert_eq!(fetch_windows[0].current_count(), 1);

        // Search windows should still be at 1
        let search_windows = rl.endpoint_windows.get_mut(&EndpointType::TradeSearch).unwrap();
        assert_eq!(search_windows[0].current_count(), 1);
    }

    #[test]
    fn test_rate_limiter_status_most_restrictive_across_endpoints() {
        // Test that build_status reports the most restrictive window across all endpoints
        let mut rl = RateLimiter::new();
        rl.endpoint_windows.insert(EndpointType::TradeSearch, vec![
            SlidingWindow::new(10, 4_000),
        ]);
        rl.endpoint_windows.insert(EndpointType::TradeFetch, vec![
            SlidingWindow::new(20, 12_000),
        ]);

        // Fill search window to 50% (5/10)
        let search_windows = rl.endpoint_windows.get_mut(&EndpointType::TradeSearch).unwrap();
        for _ in 0..5 {
            search_windows[0].record_request();
        }

        // Fill fetch window to 90% (18/20)
        let fetch_windows = rl.endpoint_windows.get_mut(&EndpointType::TradeFetch).unwrap();
        for _ in 0..18 {
            fetch_windows[0].record_request();
        }

        let status = rl.build_status();
        // Fetch window is more restrictive (90% vs 50%)
        assert!(
            status.usage_percent >= 85.0,
            "Should report most restrictive window: {}%",
            status.usage_percent
        );
        assert_eq!(status.usage_level, "critical"); // 90% = critical
    }
}
