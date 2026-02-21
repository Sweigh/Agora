//! Rate Limiting Service for PoE Trade API
//!
//! Implements a sliding window rate limiter with:
//! - Per-endpoint tracking (Search, Fetch)
//! - Burst protection (100ms minimum between requests)
//! - Progressive delays at high usage (80%+)
//! - 429 detection with emergency stop and countdown
//! - Adaptive limits from API response headers (X-Rate-Limit-*)
//! - Real-time UI updates via Tauri events
//! - Shared reqwest::Client for connection reuse

use std::collections::VecDeque;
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

/// Endpoint types tracked independently by the rate limiter
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EndpointType {
    TradeSearch,
    TradeFetch,
}

impl EndpointType {
    pub fn as_str(&self) -> &'static str {
        match self {
            EndpointType::TradeSearch => "trade_search",
            EndpointType::TradeFetch => "trade_fetch",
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

/// Status payload emitted to frontend via Tauri events
#[derive(Debug, Clone, Serialize)]
pub struct RateLimitStatus {
    pub search_usage_percent: f64,
    pub search_usage_level: String,
    pub search_requests_used: u32,
    pub search_requests_max: u32,
    pub fetch_usage_percent: f64,
    pub fetch_usage_level: String,
    pub fetch_requests_used: u32,
    pub fetch_requests_max: u32,
    pub is_blocked: bool,
    pub blocked_until_secs: f64,
    pub emergency_stop: bool,
}

/// Parsed rate limit info from API response headers
struct RateLimitHeaders {
    max_hits: u32,
    window_seconds: u32,
    current_usage: u32,
    _penalty_seconds: u32,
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

    /// Get usage as a percentage (0-100)
    fn get_usage_percentage(&mut self) -> f64 {
        self.clean_old_requests();

        // Prefer API-reported values if available
        if let (Some(usage), Some(max)) = (self.api_reported_usage, self.api_reported_max) {
            if max > 0 {
                return (usage as f64 / max as f64) * 100.0;
            }
        }

        // Fall back to local tracking
        if self.max_requests == 0 {
            return 0.0;
        }
        (self.requests.len() as f64 / self.max_requests as f64) * 100.0
    }

    /// Calculate how long to wait before the next request can be sent.
    /// Returns 0 if a request can be sent immediately.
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

        // Rate limit: if at capacity, wait until oldest request expires
        if self.requests.len() as u32 >= self.max_requests {
            if let Some(oldest) = self.requests.front() {
                let window_end = *oldest + chrono::Duration::milliseconds(self.window_size_ms as i64);
                let until_expire = (window_end - now).num_milliseconds().max(0) as u64;
                // Add 50ms buffer to avoid edge cases
                let rate_wait = until_expire + 50;
                wait_ms = wait_ms.max(rate_wait);
            }
        }

        // Progressive delay at 80%+ usage
        let usage = self.get_usage_percentage();
        if usage > 80.0 {
            let progressive = ((usage - 80.0) / 20.0 * 100.0) as u64; // 0-100ms
            wait_ms = wait_ms.max(progressive);
        }

        wait_ms
    }

    /// Update limits from API response headers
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
    }
}

// ============================================================
// Rate Limiter
// ============================================================

struct RateLimiter {
    search_window: SlidingWindow,
    fetch_window: SlidingWindow,
    emergency_stop: bool,
    emergency_stop_until: Option<DateTime<Utc>>,
    app_handle: Option<tauri::AppHandle>,
}

impl RateLimiter {
    fn new() -> Self {
        Self {
            search_window: SlidingWindow::new(DEFAULT_MAX_REQUESTS, DEFAULT_WINDOW_SIZE_MS),
            fetch_window: SlidingWindow::new(DEFAULT_MAX_REQUESTS, DEFAULT_WINDOW_SIZE_MS),
            emergency_stop: false,
            emergency_stop_until: None,
            app_handle: None,
        }
    }

    fn get_window_mut(&mut self, endpoint: EndpointType) -> &mut SlidingWindow {
        match endpoint {
            EndpointType::TradeSearch => &mut self.search_window,
            EndpointType::TradeFetch => &mut self.fetch_window,
        }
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

    /// Build current status for UI
    fn build_status(&mut self) -> RateLimitStatus {
        let search_pct = self.search_window.get_usage_percentage();
        let fetch_pct = self.fetch_window.get_usage_percentage();
        let search_level = UsageLevel::from_percentage(search_pct);
        let fetch_level = UsageLevel::from_percentage(fetch_pct);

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
            search_usage_percent: search_pct,
            search_usage_level: search_level.as_str().to_string(),
            search_requests_used: self.search_window.current_count(),
            search_requests_max: self.search_window.max_requests,
            fetch_usage_percent: fetch_pct,
            fetch_usage_level: fetch_level.as_str().to_string(),
            fetch_requests_used: self.fetch_window.current_count(),
            fetch_requests_max: self.fetch_window.max_requests,
            is_blocked,
            blocked_until_secs: blocked_secs,
            emergency_stop: is_blocked,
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
}

/// Get the shared HTTP client for making API requests.
pub fn get_http_client() -> &'static reqwest::Client {
    &HTTP_CLIENT
}

/// Acquire a request slot for the given endpoint.
/// This will block (via tokio::sleep) if rate limiting requires a delay.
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

    // Get wait time and apply delay if needed
    let wait_ms = {
        let mut rl = limiter.lock().await;
        let window = rl.get_window_mut(endpoint);
        window.get_wait_time_ms()
    };

    if wait_ms > 0 {
        println!(
            "[RateLimit] {} - waiting {}ms before request",
            endpoint.as_str(),
            wait_ms
        );
        tokio::time::sleep(tokio::time::Duration::from_millis(wait_ms)).await;
    }

    // Record the request and emit status
    {
        let mut rl = limiter.lock().await;
        let window = rl.get_window_mut(endpoint);
        window.record_request();
        rl.emit_status();
    }

    Ok(())
}

/// Record a completed response and update adaptive limits from API headers.
/// Call this after receiving a response (before consuming the body).
pub async fn record_response(endpoint: EndpointType, response: &reqwest::Response) {
    if let Some(headers) = parse_rate_limit_headers(response) {
        let mut rl = RATE_LIMITER.lock().await;
        let window = rl.get_window_mut(endpoint);
        window.update_from_api(headers.max_hits, headers.window_seconds, headers.current_usage);
        println!(
            "[RateLimit] {} - API reports {}/{} (window: {}s)",
            endpoint.as_str(),
            headers.current_usage,
            headers.max_hits,
            headers.window_seconds
        );
        rl.emit_status();
    }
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
/// Returns the most restrictive limit across Ip, Account, and Client rules.
fn parse_rate_limit_headers(response: &reqwest::Response) -> Option<RateLimitHeaders> {
    let rules = ["Ip", "Account", "Client"];
    let mut most_restrictive_max = u32::MAX;
    let mut best_window = 0u32;
    let mut best_usage = 0u32;
    let mut best_penalty = 0u32;
    let mut found_any = false;

    for rule in &rules {
        let limit_header = format!("X-Rate-Limit-{}", rule);
        let state_header = format!("X-Rate-Limit-{}-State", rule);

        let limit_val = response
            .headers()
            .get(&limit_header)
            .and_then(|v| v.to_str().ok());
        let state_val = response
            .headers()
            .get(&state_header)
            .and_then(|v| v.to_str().ok());

        if let (Some(limit_text), Some(state_text)) = (limit_val, state_val) {
            // Format: "max_hits:period_seconds:penalty_seconds" (may have multiple comma-separated rules)
            // Take the first rule
            let limit_parts: Vec<&str> = limit_text
                .split(',')
                .next()
                .unwrap_or("")
                .split(':')
                .collect();
            let state_parts: Vec<&str> = state_text
                .split(',')
                .next()
                .unwrap_or("")
                .split(':')
                .collect();

            if limit_parts.len() >= 3 && state_parts.len() >= 3 {
                let max_hits: u32 = limit_parts[0].parse().unwrap_or(0);
                let period: u32 = limit_parts[1].parse().unwrap_or(0);
                let penalty: u32 = limit_parts[2].parse().unwrap_or(0);
                let current: u32 = state_parts[0].parse().unwrap_or(0);

                // Use the most restrictive rule (lowest max_hits)
                if max_hits > 0 && max_hits < most_restrictive_max {
                    most_restrictive_max = max_hits;
                    best_window = period;
                    best_usage = current;
                    best_penalty = penalty;
                    found_any = true;
                }
            }
        }
    }

    if !found_any {
        return None;
    }

    Some(RateLimitHeaders {
        max_hits: most_restrictive_max,
        window_seconds: best_window,
        current_usage: best_usage,
        _penalty_seconds: best_penalty,
    })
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
}
