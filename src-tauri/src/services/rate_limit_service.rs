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
//!   `hits_in_window + 1 + reserve <= max`, and wait until the latest of those.
//!   Foreground requests (price checks, purchase, webview) use reserve = 1.
//!   Background requests (PoE2 listing scans) use
//!   reserve = max(1, ceil(max * BACKGROUND_RESERVE_FRACTION)), leaving ~40% of
//!   every window for price checks and the user's own browser on the same IP.
//!
//! Background vs foreground (no starvation of price checks):
//! - A foreground request claims `in_flight` first and then waits (holding it).
//! - A background request never holds `in_flight` while it waits: it only
//!   claims it — atomically with recording the hit — once the endpoint is idle,
//!   no foreground caller is queued (`FOREGROUND_WAITERS`), and its reserve-aware
//!   wait is 0. Otherwise it re-checks every <= 1s. So a price check never waits
//!   behind a scan's limiter wait, only behind at most one in-flight HTTP call.
//!
//! Persistence: per-endpoint rule snapshots, the hit log, the global emergency
//! stop and isolated stops are saved (wall-clock ms) to
//! `%APPDATA%\Agora\RateLimitState.json` (at most once per second, immediately
//! on stop changes) and restored in `init`, so a restart doesn't forget GGG's
//! last reported usage or an active penalty.
//!
//! Features:
//! - Per-endpoint tracking (search, fetch, stash have different limits)
//! - Multi-rule, multi-family support (Ip / Account / Client rules are merged)
//! - Per-endpoint in-flight serialization (including phantom webview requests)
//! - 429 / penalty detection with emergency stop and countdown
//! - Real-time UI updates via Tauri events
//! - Shared reqwest::Client (services::http) for connection reuse

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{Mutex, Notify};
use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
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

/// Share of every rule's window that BACKGROUND requests leave unused
/// (reserve = max(1, ceil(max * fraction))). Keeps room for price checks and
/// for other traffic on the same IP (browser, webview) the limiter can't see.
pub const BACKGROUND_RESERVE_FRACTION: f64 = 0.4;

/// Share of every TRADE FETCH rule that even foreground requests leave unused.
/// GGG enforces a fetch limit it doesn't publish: three times so far a fetch
/// got 429 + Retry-After 600 (code 3) with NO X-Rate-Limit headers while every
/// published rule had room (Nov 30 2026 twice, scans; Dec 5 2026: a repeated
/// quick check, 13 fetches in ~14 s, GGG's own state 11/16 per 12 s and 4/12
/// per 4 s). It was 40% (16/12 s -> 9, 12/4 s -> 7, 100/300 s -> 60), which
/// held a busy live search to ~12 listings a minute; the user's decision (Dec
/// 10 2026): use up to ~90% of the published rules (16/12 s -> 14, 12/4 s ->
/// 10, 6/4 s -> 5, 100/300 s -> 90) and watch for the unpublished limit during
/// the 1.0 league (a 429 with Retry-After 600 lands in rate_limit_log.txt).
/// Background fetches keep their larger margin. Searches keep the published
/// limits.
pub const FOREGROUND_FETCH_RESERVE_FRACTION: f64 = 0.1;

/// Background fetches leave more still, so a scan or a live search's
/// re-checks can't use the room price checks need.
const BACKGROUND_FETCH_RESERVE_FRACTION: f64 = 0.55;

/// Cloudflare refuses Agora's direct, logged-out trade requests from the 31st
/// (searches + fetches together) within 10-15 minutes: 429, Retry-After 600, no
/// X-Rate-Limit headers (measured Dec 22 2026). Requests outside the verified
/// view (`search_view`) stay under it: 28, counted over the longer window.
const DIRECT_MAX: usize = 28;
const DIRECT_WINDOW: Duration = Duration::from_secs(900);

/// Minimum interval between throttled state-file writes.
const PERSIST_MIN_INTERVAL: Duration = Duration::from_secs(1);

/// State file (in `%APPDATA%\Agora\`).
const STATE_FILE_NAME: &str = "RateLimitState.json";

/// Background requests re-check at least this often while waiting (so a
/// queued price check or a cancel is noticed quickly).
const BACKGROUND_POLL: Duration = Duration::from_millis(1000);

/// Minimum gap between two requests on one endpoint when the later one is
/// BACKGROUND. The published rules allow bursts (6 fetches in 1.2 s, 3 searches
/// in 0.5 s), yet a scan got 429 + Retry-After 600 with no X-Rate-Limit headers
/// right after such a burst (Nov 2026). Spacing costs ~1 min per scan.
const BACKGROUND_MIN_GAP: Duration = Duration::from_millis(1500);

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
    /// PoE2 sold-items history (`/api/trade2/history`). Very strict, per-ACCOUNT
    /// limits (e.g. 5:60, 10:600, 15:10800) — callers must check
    /// `peek_wait_ms` first and refuse rather than wait for hours.
    TradeHistory,
}

impl EndpointType {
    pub fn as_str(&self) -> &'static str {
        match self {
            EndpointType::TradeSearch => "trade_search",
            EndpointType::TradeFetch => "trade_fetch",
            EndpointType::StashFetch => "stash_fetch",
            EndpointType::TradeHistory => "trade_history",
        }
    }

    const ALL: [EndpointType; 4] = [
        EndpointType::TradeSearch,
        EndpointType::TradeFetch,
        EndpointType::StashFetch,
        EndpointType::TradeHistory,
    ];

    fn from_key(key: &str) -> Option<EndpointType> {
        Self::ALL.iter().copied().find(|e| e.as_str() == key)
    }

    fn index(self) -> usize {
        match self {
            EndpointType::TradeSearch => 0,
            EndpointType::TradeFetch => 1,
            EndpointType::StashFetch => 2,
            EndpointType::TradeHistory => 3,
        }
    }
}

/// Request priority (see module docs).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Priority {
    /// Interactive: price checks, purchase, webview. Headroom 1.
    Foreground,
    /// Long-running, non-interactive (listing scans). Keeps
    /// BACKGROUND_RESERVE_FRACTION of every window free and yields to foreground.
    Background,
}

impl Priority {
    /// Share of each rule this priority leaves free on `endpoint` (trade
    /// fetches keep a margin even in the foreground: see
    /// FOREGROUND_FETCH_RESERVE_FRACTION)
    fn reserve_fraction(self, endpoint: EndpointType) -> f64 {
        match (self, endpoint) {
            (Priority::Foreground, EndpointType::TradeFetch) => FOREGROUND_FETCH_RESERVE_FRACTION,
            (Priority::Background, EndpointType::TradeFetch) => BACKGROUND_FETCH_RESERVE_FRACTION,
            (Priority::Foreground, _) => 0.0,
            (Priority::Background, _) => BACKGROUND_RESERVE_FRACTION,
        }
    }
}

/// Foreground callers currently waiting to claim / waiting in the limiter, per
/// endpoint. A background request never claims while this is non-zero.
static FOREGROUND_WAITERS: [AtomicU32; 4] = [
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
];

fn foreground_waiting(endpoint: EndpointType) -> bool {
    FOREGROUND_WAITERS[endpoint.index()].load(Ordering::SeqCst) > 0
}

/// RAII registration of a foreground waiter (also released if the future is dropped).
struct ForegroundGuard(EndpointType);

impl ForegroundGuard {
    fn new(endpoint: EndpointType) -> Self {
        FOREGROUND_WAITERS[endpoint.index()].fetch_add(1, Ordering::SeqCst);
        ForegroundGuard(endpoint)
    }
}

impl Drop for ForegroundGuard {
    fn drop(&mut self) {
        FOREGROUND_WAITERS[self.0.index()].fetch_sub(1, Ordering::SeqCst);
    }
}

/// Per-rule budget for background work (see `background_budget`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RuleBudget {
    pub window_secs: u32,
    pub max_hits: u32,
    /// Hits background work may have in this window (max - reserve).
    pub usable: u32,
    /// Background requests that may be sent now within this window.
    pub available: u32,
    /// Seconds until `min(needed, usable)` requests are available (0 = now).
    pub secs_until_enough: u64,
}

/// Options for a background request.
pub struct BackgroundOptions<'a> {
    /// Refuse (Err) instead of waiting longer than this.
    pub max_wait_ms: u64,
    /// Checked while waiting; true -> Err("Cancelled").
    pub cancelled: &'a (dyn Fn() -> bool + Send + Sync),
    /// Called with the remaining wait (ms) while waiting, and with 0 once the
    /// request is allowed after having waited.
    pub on_wait: &'a (dyn Fn(u64) + Send + Sync),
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

fn rule_expiry(rule: &ApiRule) -> Duration {
    Duration::from_secs(rule.window_seconds as u64) + EXPIRY_MARGIN
}

/// Hits (sorted, oldest first) that still count against `rule` at `now`: our
/// own hits inside the window, plus hits the server reported that our log
/// can't account for (`usage - local hits in (recorded_at - W, recorded_at]`),
/// which are treated as having happened at `recorded_at` (conservative).
fn active_hits_for_rule(now: Instant, hits: &VecDeque<Instant>, rule: &ApiRule) -> Vec<Instant> {
    let window = Duration::from_secs(rule.window_seconds as u64);
    let expiry = rule_expiry(rule);

    let mut active: Vec<Instant> = hits
        .iter()
        .copied()
        .filter(|h| *h + expiry > now)
        .collect();

    if rule.recorded_at + expiry > now {
        let snapshot_start = rule.recorded_at.checked_sub(window);
        let local_in_snapshot = hits
            .iter()
            .filter(|h| **h <= rule.recorded_at && snapshot_start.map_or(true, |s| **h > s))
            .count() as u32;
        let unaccounted = rule.current_usage.saturating_sub(local_in_snapshot);
        active.extend(std::iter::repeat(rule.recorded_at).take(unaccounted as usize));
    }
    active.sort();
    active
}

/// Slots kept free in a rule of `max_hits`: `headroom`, or for background
/// work max(headroom, 1, ceil(max * reserve_fraction)).
fn rule_reserve(max_hits: u32, headroom: u32, reserve_fraction: f64) -> u32 {
    if reserve_fraction <= 0.0 {
        return headroom;
    }
    // -1e-9 guards against float noise (15 * 0.4 must be 6, not 7)
    let frac = ((max_hits as f64) * reserve_fraction - 1e-9).ceil().max(0.0) as u32;
    headroom.max(frac).max(1)
}

/// Max hits that may already be active in the window before sending one more.
/// Tiny rules (max <= reserve + 1): foreground drops the headroom rather than
/// block forever (old behaviour); background allows one hit per window.
fn allowed_active(max_hits: u32, headroom: u32, reserve_fraction: f64) -> usize {
    let reserve = rule_reserve(max_hits, headroom, reserve_fraction);
    if max_hits > reserve + 1 {
        (max_hits - 1 - reserve) as usize
    } else if reserve_fraction > 0.0 {
        0
    } else {
        max_hits.saturating_sub(1) as usize
    }
}

/// Compute the earliest instant at which one more request may be sent without
/// any rule exceeding `max - reserve` hits in its window, where reserve is
/// `headroom` (foreground, `reserve_fraction == 0.0`) or
/// max(headroom, 1, ceil(max * reserve_fraction)) (background).
///
/// - `hits`: our own request send times for this endpoint (any order).
/// - `rules`: latest rule snapshots from the API (all header families merged).
///   See `active_hits_for_rule` for how unexplained server-side hits count.
///
/// Returns `None` if a request may be sent at `now`.
fn compute_next_allowed(
    now: Instant,
    hits: &VecDeque<Instant>,
    rules: &[ApiRule],
    headroom: u32,
    reserve_fraction: f64,
) -> Option<Instant> {
    let mut latest: Option<Instant> = None;

    for rule in rules {
        if rule.max_hits == 0 || rule.window_seconds == 0 {
            continue;
        }
        let active = active_hits_for_rule(now, hits, rule);
        let allowed = allowed_active(rule.max_hits, headroom, reserve_fraction);

        if active.len() <= allowed {
            continue;
        }

        // Need (active - allowed) of the oldest hits to expire.
        let idx = active.len() - allowed - 1;
        let until = active[idx] + rule_expiry(rule);
        latest = Some(match latest {
            Some(l) if l > until => l,
            _ => until,
        });
    }

    latest
}

/// Per-rule background budget: how many background requests fit right now
/// (keeping the background reserve) and how long until `needed` of them
/// (capped at the rule's usable count) fit.
fn compute_background_budget(
    now: Instant,
    hits: &VecDeque<Instant>,
    rules: &[ApiRule],
    needed: u32,
) -> Vec<RuleBudget> {
    let mut out = Vec::new();
    for rule in rules {
        if rule.max_hits == 0 || rule.window_seconds == 0 {
            continue;
        }
        let active = active_hits_for_rule(now, hits, rule);
        let usable = allowed_active(rule.max_hits, WAIT_HEADROOM, BACKGROUND_RESERVE_FRACTION) as u32 + 1;
        let available = usable.saturating_sub(active.len() as u32);
        let want = needed.min(usable).max(1);
        let secs_until_enough = if available >= want {
            0
        } else {
            // Must expire so that active - k + want <= usable
            let k = (active.len() as i64 + want as i64 - usable as i64).max(1) as usize;
            let until = active[k.min(active.len()) - 1] + rule_expiry(rule);
            let ms = until.saturating_duration_since(now).as_millis() as u64;
            (ms + 999) / 1000
        };
        out.push(RuleBudget {
            window_secs: rule.window_seconds,
            max_hits: rule.max_hits,
            usable,
            available,
            secs_until_enough,
        });
    }
    out
}

// ============================================================
// Persistence (wall-clock snapshots of the limiter state)
// ============================================================

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct PersistedRule {
    max_hits: u32,
    window_seconds: u32,
    current_usage: u32,
    /// Unix ms (UTC)
    recorded_at_ms: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
struct PersistedEndpoint {
    #[serde(default)]
    rules: Vec<PersistedRule>,
    /// Our own request send times, Unix ms (UTC), oldest first
    #[serde(default)]
    hits_ms: Vec<i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
struct PersistedState {
    #[serde(default)]
    version: u32,
    #[serde(default)]
    saved_at_ms: i64,
    /// Keyed by `EndpointType::as_str()`
    #[serde(default)]
    endpoints: HashMap<String, PersistedEndpoint>,
    #[serde(default)]
    emergency_stop_until_ms: Option<i64>,
    #[serde(default)]
    isolated_stops_ms: HashMap<String, i64>,
    /// Direct, logged-out trade requests (see DIRECT_MAX), Unix ms, oldest first
    #[serde(default)]
    direct_ms: Vec<i64>,
}

/// How long until `needed` more direct requests fit under DIRECT_MAX (None = now)
fn direct_wait(now: Instant, sent: &VecDeque<Instant>, needed: usize) -> Option<Duration> {
    let active: Vec<Instant> = sent.iter().copied().filter(|t| *t + DIRECT_WINDOW > now).collect();
    let over = (active.len() + needed).checked_sub(DIRECT_MAX).filter(|n| *n > 0)?;
    active.get(over - 1).map(|t| (*t + DIRECT_WINDOW).saturating_duration_since(now))
}

/// Wall-clock ms of `t`, given a matching (`now_i`, `now_w_ms`) pair.
fn instant_to_wall_ms(t: Instant, now_i: Instant, now_w_ms: i64) -> i64 {
    if t <= now_i {
        now_w_ms - (now_i - t).as_millis() as i64
    } else {
        now_w_ms + (t - now_i).as_millis() as i64
    }
}

/// `Instant` of a wall-clock ms timestamp. Future timestamps (clock skew) and
/// times before the `Instant` epoch (e.g. just after a reboot) map to `now_i`
/// — later than the truth, so the hit/snapshot counts longer (conservative).
fn wall_ms_to_instant(ms: i64, now_i: Instant, now_w_ms: i64) -> Instant {
    let age = now_w_ms - ms;
    if age <= 0 {
        return now_i;
    }
    now_i.checked_sub(Duration::from_millis(age as u64)).unwrap_or(now_i)
}

fn default_state_path() -> Option<PathBuf> {
    dirs::config_dir().map(|p| p.join("Agora").join(STATE_FILE_NAME))
}

/// Read a state file. Missing or corrupt -> None (the limiter starts empty).
fn load_persisted(path: &Path) -> Option<PersistedState> {
    let contents = std::fs::read_to_string(path).ok()?;
    match serde_json::from_str(contents.trim_start_matches('\u{feff}')) {
        Ok(s) => Some(s),
        Err(e) => {
            eprintln!("[RateLimit] Ignoring unreadable {}: {}", path.display(), e);
            None
        }
    }
}

/// One serialized snapshot waiting to be written.
struct PersistJob {
    path: PathBuf,
    seq: u64,
    bytes: Vec<u8>,
}

/// Global, monotonic snapshot sequence (writes happen off-lock, possibly out
/// of order; an older snapshot never overwrites a newer one).
static PERSIST_SEQ: AtomicU64 = AtomicU64::new(0);
static PERSIST_WRITTEN_SEQ: std::sync::Mutex<u64> = std::sync::Mutex::new(0);

fn write_persist_job(job: PersistJob) {
    let mut last = PERSIST_WRITTEN_SEQ.lock().unwrap_or_else(|p| p.into_inner());
    if job.seq <= *last {
        return;
    }
    match super::fs_util::write_atomic(&job.path, &job.bytes) {
        Ok(()) => *last = job.seq,
        Err(e) => eprintln!("[RateLimit] Failed to save {}: {}", job.path.display(), e),
    }
}

fn spawn_persist(job: Option<PersistJob>) {
    if let Some(job) = job {
        tauri::async_runtime::spawn_blocking(move || write_persist_job(job));
    }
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
    /// Stops for endpoints with their OWN GGG rate-limit policy (stash, trade
    /// history). A 429/penalty there must not block price checks — see
    /// `is_isolated_endpoint`. Checked by time; no countdown task needed.
    isolated_stops: HashMap<EndpointType, DateTime<Utc>>,
    /// Direct, logged-out trade requests sent (see DIRECT_MAX)
    direct_sent: VecDeque<Instant>,
    app_handle: Option<tauri::AppHandle>,
    is_waiting: bool,
    wait_secs: f64,
    /// State file; None = don't persist (tests, or no AppData dir)
    persist_path: Option<PathBuf>,
    /// State changed since the last snapshot
    persist_dirty: bool,
    /// Write the next snapshot without throttling (stop changes)
    persist_urgent: bool,
    persist_last: Option<Instant>,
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
            isolated_stops: HashMap::new(),
            direct_sent: VecDeque::new(),
            app_handle: None,
            is_waiting: false,
            wait_secs: 0.0,
            persist_path: None,
            persist_dirty: false,
            persist_urgent: false,
            persist_last: None,
        }
    }

    // ---------------- persistence ----------------

    fn to_persisted(&self, now_i: Instant, now_w_ms: i64) -> PersistedState {
        let mut endpoints: HashMap<String, PersistedEndpoint> = HashMap::new();
        for ep in EndpointType::ALL {
            let rules: Vec<PersistedRule> = self
                .endpoint_rules
                .get(&ep)
                .map(|rules| {
                    rules
                        .iter()
                        .map(|r| PersistedRule {
                            max_hits: r.max_hits,
                            window_seconds: r.window_seconds,
                            current_usage: r.current_usage,
                            recorded_at_ms: instant_to_wall_ms(r.recorded_at, now_i, now_w_ms),
                        })
                        .collect()
                })
                .unwrap_or_default();
            let hits_ms: Vec<i64> = self
                .hit_log
                .get(&ep)
                .map(|log| log.iter().map(|h| instant_to_wall_ms(*h, now_i, now_w_ms)).collect())
                .unwrap_or_default();
            if !rules.is_empty() || !hits_ms.is_empty() {
                endpoints.insert(ep.as_str().to_string(), PersistedEndpoint { rules, hits_ms });
            }
        }
        let emergency_stop_until_ms = match (self.emergency_stop, self.emergency_stop_until) {
            (true, Some(until)) if until.timestamp_millis() > now_w_ms => Some(until.timestamp_millis()),
            _ => None,
        };
        let isolated_stops_ms = self
            .isolated_stops
            .iter()
            .filter(|(_, until)| until.timestamp_millis() > now_w_ms)
            .map(|(ep, until)| (ep.as_str().to_string(), until.timestamp_millis()))
            .collect();
        PersistedState {
            version: 1,
            saved_at_ms: now_w_ms,
            endpoints,
            emergency_stop_until_ms,
            isolated_stops_ms,
            direct_ms: self.direct_sent.iter().map(|t| instant_to_wall_ms(*t, now_i, now_w_ms)).collect(),
        }
    }

    /// Merge a saved state into this limiter, converting wall-clock times to
    /// `Instant`s relative to (`now_i`, `now_w_ms`). Drops rule snapshots whose
    /// window has passed, hits older than HIT_LOG_RETENTION and expired stops.
    /// Existing in-memory rules win; stops are never shortened.
    fn apply_persisted(&mut self, state: &PersistedState, now_i: Instant, now_w_ms: i64) {
        let retention_ms = HIT_LOG_RETENTION.as_millis() as i64;
        let margin_ms = EXPIRY_MARGIN.as_millis() as i64;
        for (key, saved) in &state.endpoints {
            let Some(ep) = EndpointType::from_key(key) else { continue };

            let rules: Vec<ApiRule> = saved
                .rules
                .iter()
                .filter(|r| r.max_hits > 0 && r.window_seconds > 0)
                .filter(|r| r.recorded_at_ms + r.window_seconds as i64 * 1000 + margin_ms > now_w_ms)
                .map(|r| ApiRule {
                    max_hits: r.max_hits,
                    window_seconds: r.window_seconds,
                    current_usage: r.current_usage,
                    recorded_at: wall_ms_to_instant(r.recorded_at_ms, now_i, now_w_ms),
                })
                .collect();
            if !rules.is_empty() && !self.endpoint_rules.contains_key(&ep) {
                self.endpoint_rules.insert(ep, rules);
            }

            let mut merged: Vec<Instant> = saved
                .hits_ms
                .iter()
                .filter(|&&ms| now_w_ms - ms < retention_ms)
                .map(|&ms| wall_ms_to_instant(ms, now_i, now_w_ms))
                .collect();
            if merged.is_empty() {
                continue;
            }
            let log = self.hit_log.entry(ep).or_default();
            merged.extend(log.iter().copied());
            merged.sort();
            let skip = merged.len().saturating_sub(HIT_LOG_MAX);
            *log = merged.into_iter().skip(skip).collect();
        }

        let window_ms = DIRECT_WINDOW.as_millis() as i64;
        let mut direct: Vec<Instant> = state
            .direct_ms
            .iter()
            .filter(|&&ms| now_w_ms - ms < window_ms)
            .map(|&ms| wall_ms_to_instant(ms, now_i, now_w_ms))
            .chain(self.direct_sent.iter().copied())
            .collect();
        direct.sort();
        self.direct_sent = direct.into();

        if let Some(until) = state
            .emergency_stop_until_ms
            .filter(|ms| *ms > now_w_ms)
            .and_then(DateTime::<Utc>::from_timestamp_millis)
        {
            let keep_existing = self.emergency_stop && self.emergency_stop_until.map_or(false, |e| e > until);
            if !keep_existing {
                self.emergency_stop = true;
                self.emergency_stop_until = Some(until);
            }
        }
        for (key, ms) in &state.isolated_stops_ms {
            let Some(ep) = EndpointType::from_key(key) else { continue };
            if !Self::is_isolated_endpoint(ep) || *ms <= now_w_ms {
                continue;
            }
            if let Some(until) = DateTime::<Utc>::from_timestamp_millis(*ms) {
                let entry = self.isolated_stops.entry(ep).or_insert(until);
                if until > *entry {
                    *entry = until;
                }
            }
        }
    }

    fn mark_dirty(&mut self) {
        self.persist_dirty = true;
    }

    fn mark_dirty_urgent(&mut self) {
        self.persist_dirty = true;
        self.persist_urgent = true;
    }

    /// Serialize a snapshot if one is due (dirty, and urgent or >= 1s since
    /// the last one). The caller writes it after releasing the lock.
    fn take_persist_job(&mut self, now: Instant) -> Option<PersistJob> {
        let path = self.persist_path.clone()?;
        if !self.persist_dirty {
            return None;
        }
        let due = self.persist_urgent
            || self.persist_last.map_or(true, |t| now.saturating_duration_since(t) >= PERSIST_MIN_INTERVAL);
        if !due {
            return None;
        }
        let state = self.to_persisted(now, Utc::now().timestamp_millis());
        let bytes = serde_json::to_vec(&state).ok()?;
        self.persist_dirty = false;
        self.persist_urgent = false;
        self.persist_last = Some(now);
        Some(PersistJob { path, seq: PERSIST_SEQ.fetch_add(1, Ordering::SeqCst) + 1, bytes })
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


    /// Endpoints whose GGG policy is separate from trade search/fetch (stash =
    /// backend-item-request-limit, history = trade-history-request-limit, both
    /// largely per ACCOUNT). Their 429s/penalties only pause that endpoint;
    /// trade search/fetch keep the shared global emergency stop.
    fn is_isolated_endpoint(endpoint: EndpointType) -> bool {
        matches!(endpoint, EndpointType::StashFetch | EndpointType::TradeHistory)
    }

    /// Seconds an endpoint is still blocked (global stop, or its isolated stop).
    fn blocked_secs(&self, endpoint: EndpointType) -> Option<f64> {
        if self.is_emergency_stop_active() {
            return Some(self.emergency_stop_remaining_secs());
        }
        if Self::is_isolated_endpoint(endpoint) {
            if let Some(until) = self.isolated_stops.get(&endpoint) {
                let ms = (*until - Utc::now()).num_milliseconds();
                if ms > 0 {
                    return Some(ms as f64 / 1000.0);
                }
            }
        }
        None
    }

    fn blocked_message(&self, endpoint: EndpointType) -> Option<String> {
        self.blocked_secs(endpoint).map(|secs| {
            format!("Rate limited - please wait {:.0}s before trying again", secs.ceil())
        })
    }

    /// Start/extend a stop for `endpoint`: isolated endpoints get their own stop,
    /// everything else the global emergency stop. Never shortens an active stop.
    fn extend_stop_for(&mut self, endpoint: EndpointType, secs: u64) {
        if Self::is_isolated_endpoint(endpoint) {
            let new_until = Utc::now() + chrono::Duration::seconds(secs as i64);
            let entry = self.isolated_stops.entry(endpoint).or_insert(new_until);
            if new_until > *entry {
                *entry = new_until;
            }
            self.mark_dirty_urgent();
        } else {
            self.extend_emergency_stop(secs);
        }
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
        self.mark_dirty_urgent();
    }

    /// Record a request send time in the endpoint's hit log (pruning old entries).
    fn record_hit(&mut self, endpoint: EndpointType, at: Instant) {
        self.mark_dirty();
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

    fn hits_and_rules(&self, endpoint: EndpointType) -> (Option<&VecDeque<Instant>>, &[ApiRule]) {
        let rules = self
            .endpoint_rules
            .get(&endpoint)
            .map(|r| r.as_slice())
            .unwrap_or(&[]);
        (self.hit_log.get(&endpoint), rules)
    }

    /// Get ms to wait before the next request of `priority` for this endpoint.
    /// Returns 0 if safe to proceed immediately.
    fn get_wait_ms(&self, endpoint: EndpointType, priority: Priority) -> u64 {
        let now = Instant::now();
        let empty = VecDeque::new();
        let (hits, rules) = self.hits_and_rules(endpoint);
        compute_next_allowed(now, hits.unwrap_or(&empty), rules, WAIT_HEADROOM, priority.reserve_fraction(endpoint))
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
                EndpointType::TradeHistory => "History",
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

// ============================================================
// Public API
// ============================================================

/// Initialize the rate limiter with the Tauri AppHandle for event emission,
/// and restore the state saved by the previous run (RateLimitState.json).
pub fn init(app_handle: tauri::AppHandle) {
    let path = default_state_path();
    let loaded = path.as_deref().and_then(load_persisted);

    let setup = move |rl: &mut RateLimiter| {
        rl.app_handle = Some(app_handle);
        rl.persist_path = path;
        if let Some(state) = &loaded {
            rl.apply_persisted(state, Instant::now(), Utc::now().timestamp_millis());
            let hits: usize = rl.hit_log.values().map(|l| l.len()).sum();
            println!(
                "[RateLimit] Restored saved state: {} endpoint(s) with rules, {} recent hits, emergency stop: {}",
                rl.endpoint_rules.len(),
                hits,
                rl.is_emergency_stop_active()
            );
        }
        println!("[RateLimit] Initialized with app handle");
    };
    // Nothing else holds the lock during setup; restore synchronously so the
    // very first request already sees the saved state.
    match RATE_LIMITER.try_lock() {
        Ok(mut rl) => setup(&mut rl),
        Err(_) => {
            let limiter = RATE_LIMITER.clone();
            tauri::async_runtime::spawn(async move {
                let mut rl = limiter.lock().await;
                setup(&mut rl);
            });
        }
    }

    // Background polling: emit status every 1s so UI reflects changes, and
    // flush throttled state saves.
    let limiter = RATE_LIMITER.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(tokio::time::Duration::from_secs(1)).await;
            let job = {
                let mut rl = limiter.lock().await;
                // Clear expired emergency stop (only once now >= emergency_stop_until)
                if rl.emergency_stop && !rl.is_emergency_stop_active() {
                    rl.emergency_stop = false;
                    rl.emergency_stop_until = None;
                }
                rl.emit_status();
                rl.take_persist_job(Instant::now())
            };
            spawn_persist(job);
        }
    });
}

/// Save the state now if a save is due (throttled; urgent after stop changes).
async fn persist_soon() {
    let job = RATE_LIMITER.lock().await.take_persist_job(Instant::now());
    spawn_persist(job);
}

/// Get the shared HTTP client for making API requests (the process-wide
/// client from `services::http` — one pool, one User-Agent, with timeouts).
pub fn get_http_client() -> &'static reqwest::Client {
    super::http::client()
}

/// Checked while a foreground request waits in the limiter; true = give up
/// (`acquire_slot_cancellable`). Must not block: it runs under the limiter lock.
pub type CancelCheck<'a> = Option<&'a (dyn Fn() -> bool + Send + Sync)>;

/// Error of a request cancelled while it waited (`acquire_slot_cancellable`)
pub const CANCELLED: &str = "Cancelled";

fn is_cancelled(cancel: CancelCheck<'_>) -> bool {
    cancel.is_some_and(|c| c())
}

/// Sleep for `wait_ms` with 1-second UI countdown updates. Ends early once
/// `cancel` says so (the caller re-checks and gives up).
async fn countdown_wait(endpoint: EndpointType, wait_ms: u64, label: &str, cancel: CancelCheck<'_>) {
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
        if is_cancelled(cancel) {
            remaining_ms = 0;
            break;
        }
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
/// to prevent TOCTOU races. Returns Err (without claiming) on emergency stop or
/// once `cancel` says so.
async fn claim_in_flight(endpoint: EndpointType, label: &str, cancel: CancelCheck<'_>) -> Result<(), String> {
    loop {
        if is_cancelled(cancel) {
            return Err(CANCELLED.to_string());
        }
        let notify = {
            let mut rl = RATE_LIMITER.lock().await;
            if let Some(msg) = rl.blocked_message(endpoint) {
                return Err(msg);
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
/// request, then record the hit. Re-checks after each wait. On emergency stop
/// or cancellation, releases in_flight and returns Err (no hit recorded).
async fn wait_and_record_hit(endpoint: EndpointType, label: &str, cancel: CancelCheck<'_>) -> Result<(), String> {
    loop {
        let wait_ms = {
            let mut rl = RATE_LIMITER.lock().await;
            if let Some(msg) = rl.blocked_message(endpoint) {
                rl.release_in_flight(endpoint);
                return Err(msg);
            }
            if is_cancelled(cancel) {
                rl.release_in_flight(endpoint);
                return Err(CANCELLED.to_string());
            }
            let wait_ms = rl.get_wait_ms(endpoint, Priority::Foreground);
            if wait_ms == 0 {
                rl.record_hit(endpoint, Instant::now());
            }
            wait_ms
        };
        if wait_ms == 0 {
            return Ok(());
        }
        countdown_wait(endpoint, wait_ms, label, cancel).await;
    }
}

/// Acquire a request slot for the given endpoint (foreground priority).
/// Serializes concurrent requests per-endpoint: if a request is already
/// in-flight, waits for it to complete before proceeding. Then waits until
/// every known rule has room for this request (plus headroom) and records
/// the hit in the local log. Queued background requests yield to it.
/// Sets in_flight = true on success — caller MUST call record_response() or
/// clear_in_flight() when done.
/// Returns Err if emergency stop (429) is active.
pub async fn acquire_slot(endpoint: EndpointType) -> Result<(), String> {
    acquire_slot_cancellable(endpoint, None).await
}

/// `acquire_slot` that gives up with `CANCELLED` (nothing sent, no hit
/// recorded, in_flight released) once `cancel` returns true while the request
/// is queued or waiting. A superseded price check then costs nothing: before,
/// it was still sent when its turn came and only its answer was dropped.
pub async fn acquire_slot_cancellable(endpoint: EndpointType, cancel: CancelCheck<'_>) -> Result<(), String> {
    let _fg = ForegroundGuard::new(endpoint);
    claim_in_flight(endpoint, "acquire_slot", cancel).await?;
    wait_and_record_hit(endpoint, "acquire_slot", cancel).await
}

fn format_minutes(ms: u64) -> String {
    let secs = (ms + 999) / 1000;
    if secs < 120 {
        format!("{}s", secs)
    } else {
        format!("{} min", (secs + 59) / 60)
    }
}

/// Background counterpart of `acquire_slot`. Never holds in_flight while
/// waiting: claims it (and records the hit) in one lock acquisition only when
/// the endpoint is idle, no foreground caller is queued, and the
/// reserve-aware wait is 0. Errs on stop, cancel, or a wait > max_wait_ms.
/// On Ok, in_flight is set — caller MUST call record_response()/clear_in_flight().
pub async fn acquire_background(endpoint: EndpointType, opts: &BackgroundOptions<'_>) -> Result<(), String> {
    enum Step {
        Go,
        Busy(Arc<Notify>),
        Wait(u64),
        TooLong(u64),
    }
    let mut waited = false;
    loop {
        if (opts.cancelled)() {
            return Err("Cancelled".to_string());
        }
        let step = {
            let mut rl = RATE_LIMITER.lock().await;
            if let Some(msg) = rl.blocked_message(endpoint) {
                return Err(msg);
            }
            if *rl.in_flight.get(&endpoint).unwrap_or(&false) || foreground_waiting(endpoint) {
                Step::Busy(rl.flight_notify.clone())
            } else {
                let now = Instant::now();
                let gap_ms = rl
                    .hit_log
                    .get(&endpoint)
                    .and_then(|h| h.back())
                    .map(|last| (*last + BACKGROUND_MIN_GAP).saturating_duration_since(now).as_millis() as u64)
                    .unwrap_or(0);
                let wait_ms = rl.get_wait_ms(endpoint, Priority::Background).max(gap_ms);
                if wait_ms == 0 {
                    rl.in_flight.insert(endpoint, true);
                    rl.record_hit(endpoint, Instant::now());
                    Step::Go
                } else if wait_ms > opts.max_wait_ms {
                    Step::TooLong(wait_ms)
                } else {
                    Step::Wait(wait_ms)
                }
            }
        };
        match step {
            Step::Go => {
                if waited {
                    (opts.on_wait)(0);
                }
                return Ok(());
            }
            Step::Busy(notify) => {
                let _ = tokio::time::timeout(Duration::from_millis(200), notify.notified()).await;
            }
            Step::TooLong(ms) => {
                println!(
                    "[RateLimit] {} - background request refused: would wait {}ms",
                    endpoint.as_str(),
                    ms
                );
                return Err(format!(
                    "GGG's {} limit would need a wait of about {} (background work keeps {:.0}% of every window free for price checks). Try again in about {}.",
                    endpoint.as_str().replace('_', " "),
                    format_minutes(ms),
                    BACKGROUND_RESERVE_FRACTION * 100.0,
                    format_minutes(ms)
                ));
            }
            Step::Wait(ms) if ms <= BACKGROUND_MIN_GAP.as_millis() as u64 => {
                // Pacing gap only: not worth a "Pausing" message
                tokio::time::sleep(Duration::from_millis(ms)).await;
            }
            Step::Wait(ms) => {
                if !waited {
                    println!(
                        "[RateLimit] {} - background request waiting {}ms (keeping reserve)",
                        endpoint.as_str(),
                        ms
                    );
                }
                waited = true;
                (opts.on_wait)(ms);
                tokio::time::sleep(Duration::from_millis(ms).min(BACKGROUND_POLL)).await;
            }
        }
    }
}

/// Reserve a slot for a phantom request (e.g., webview loading a trade URL).
/// Participates in in-flight serialization and the sliding-window wait like
/// acquire_slot (foreground), and records the phantom hit in the local log —
/// but releases in_flight before returning, since no
/// record_response/clear_in_flight follows.
pub async fn reserve_slot(endpoint: EndpointType) -> Result<(), String> {
    {
        let _fg = ForegroundGuard::new(endpoint);
        claim_in_flight(endpoint, "reserve_slot", None).await?;
        wait_and_record_hit(endpoint, "reserve_slot", None).await?;
        let mut rl = RATE_LIMITER.lock().await;
        rl.release_in_flight(endpoint);
    }
    persist_soon().await;
    Ok(())
}

/// Requests that count towards DIRECT_MAX when sent directly
fn is_trade(endpoint: EndpointType) -> bool {
    matches!(endpoint, EndpointType::TradeSearch | EndpointType::TradeFetch)
}

/// Room for `needed` more direct, logged-out trade requests before Cloudflare's
/// unposted limit (DIRECT_MAX)? Err = seconds until there is.
pub async fn direct_room(needed: usize) -> Result<(), u64> {
    let rl = RATE_LIMITER.lock().await;
    match direct_wait(Instant::now(), &rl.direct_sent, needed) {
        None => Ok(()),
        Some(wait) => Err(wait.as_secs() + 1),
    }
}

/// Count a direct, logged-out trade request about to be sent
pub async fn record_direct() {
    let mut rl = RATE_LIMITER.lock().await;
    let now = Instant::now();
    rl.direct_sent.retain(|t| *t + DIRECT_WINDOW > now);
    rl.direct_sent.push_back(now);
    rl.mark_dirty();
}

/// Record a completed response and update rate limit state from API headers.
/// Always clears in_flight for the endpoint.
pub async fn record_response(endpoint: EndpointType, response: &reqwest::Response) {
    record_response_headers(endpoint, response.headers()).await;
}

/// `record_response` from the headers alone (responses received through the
/// browser view, see browser_bridge)
pub async fn record_response_headers(endpoint: EndpointType, headers: &reqwest::header::HeaderMap) {
    let parsed = parse_rate_limit_headers(headers);
    record_parsed_response(endpoint, parsed).await;
    persist_soon().await;
}

async fn record_parsed_response(endpoint: EndpointType, parsed: Vec<ParsedRule>) {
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
        rl.extend_stop_for(endpoint, max_penalty as u64);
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
    rl.mark_dirty();

    let next_wait = rl.get_wait_ms(endpoint, Priority::Foreground);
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

    let isolated = {
        let mut rl = RATE_LIMITER.lock().await;
        if RateLimiter::is_isolated_endpoint(endpoint) {
            // Own policy (stash/history): pause only this endpoint, keep price checks working
            rl.extend_stop_for(endpoint, secs);
            true
        } else {
            rl.extend_emergency_stop(secs);
            rl.emit_status();
            false
        }
    };
    persist_soon().await; // urgent: stop changed
    if isolated {
        return;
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

/// How long (ms) the next request on `endpoint` would have to wait under the
/// sliding-window model, without claiming anything. Returns `Err` with the
/// usual message while an emergency stop is active. Used by callers that should
/// refuse instead of waiting (e.g. sold history, whose windows are hours long).
pub async fn peek_wait_ms(endpoint: EndpointType) -> Result<u64, String> {
    let rl = RATE_LIMITER.lock().await;
    if let Some(msg) = rl.blocked_message(endpoint) {
        return Err(msg);
    }
    Ok(rl.get_wait_ms(endpoint, Priority::Foreground))
}

/// Background budget for `endpoint` from the limiter's current knowledge (incl.
/// state restored after a restart): per rule, how many background requests
/// fit now while keeping the reserve, and seconds until `needed` of them fit.
/// Err while the endpoint is stopped.
pub async fn background_budget(endpoint: EndpointType, needed: u32) -> Result<Vec<RuleBudget>, String> {
    let rl = RATE_LIMITER.lock().await;
    if let Some(msg) = rl.blocked_message(endpoint) {
        return Err(msg);
    }
    let empty = VecDeque::new();
    let (hits, rules) = rl.hits_and_rules(endpoint);
    Ok(compute_background_budget(Instant::now(), hits.unwrap_or(&empty), rules, needed))
}

/// Send one request through the limiter: acquire_slot -> HTTP -> record_response
/// (clear_in_flight on a network error). On 429 the emergency stop is started
/// via handle_rate_limited and an Err starting with "Rate limited" is returned.
/// Every exit path releases the endpoint's in-flight flag. Other non-success
/// statuses are returned as `Ok(response)` for the caller to interpret.
pub async fn send_limited(
    endpoint: EndpointType,
    request: reqwest::RequestBuilder,
) -> Result<reqwest::Response, String> {
    acquire_slot(endpoint).await?;
    if is_trade(endpoint) {
        record_direct().await;
    }
    send_acquired(endpoint, request).await
}

/// `send_limited` at background priority (listing scans): keeps
/// BACKGROUND_RESERVE_FRACTION of every window free, yields to foreground
/// requests, and refuses instead of waiting longer than `opts.max_wait_ms`.
pub async fn send_limited_background(
    endpoint: EndpointType,
    request: reqwest::RequestBuilder,
    opts: &BackgroundOptions<'_>,
) -> Result<reqwest::Response, String> {
    if is_trade(endpoint) {
        if let Err(secs) = direct_room(1).await {
            return Err(format!("Paused to stay under Cloudflare's limit. Try again in about {}.", format_minutes(secs * 1000)));
        }
    }
    acquire_background(endpoint, opts).await?;
    if is_trade(endpoint) {
        record_direct().await;
    }
    send_acquired(endpoint, request).await
}

/// HTTP -> record_response / clear_in_flight / 429 handling, for a request
/// whose slot (and in_flight) is already held.
/// pathofexile.com's Cloudflare wants a browser check ("Just a moment...",
/// header `cf-mitigated: challenge`, status 429 or 403). It is NOT a GGG rate
/// limit, and a non-browser client can't pass it (and must not try: GGG asks
/// tools to identify themselves honestly). Seen Dec 1 2026 after a day of heavy
/// live-search testing from one IP.
pub fn is_challenge_header(value: Option<&str>) -> bool {
    value.is_some_and(|v| v.trim().eq_ignore_ascii_case("challenge"))
}

pub fn is_cloudflare_challenge(headers: &reqwest::header::HeaderMap) -> bool {
    is_challenge_header(headers.get("cf-mitigated").and_then(|v| v.to_str().ok()))
}

async fn send_acquired(
    endpoint: EndpointType,
    request: reqwest::RequestBuilder,
) -> Result<reqwest::Response, String> {
    let response = match request.send().await {
        Ok(resp) => resp,
        Err(e) => {
            clear_in_flight(endpoint).await;
            return Err(format!("Request failed: {}", e));
        }
    };

    record_response(endpoint, &response).await;

    if is_cloudflare_challenge(response.headers()) {
        log_429(endpoint, response).await;
        // (Stash and scan requests don't use the browser view: while trade
        // requests go through it, this must not flip the state back)
        if !super::browser_bridge::is_active() {
            super::browser_bridge::on_challenge();
        }
        return Err(super::browser_bridge::needed_message());
    }

    if response.status().as_u16() == 429 {
        let retry_after = response
            .headers()
            .get("Retry-After")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.trim().parse::<u64>().ok())
            .unwrap_or(60);
        handle_rate_limited(endpoint, retry_after).await;
        log_429(endpoint, response).await;
        return Err(format!(
            "Rate limited (429). Please wait {}s before trying again.",
            retry_after
        ));
    }

    Ok(response)
}

/// Append a 429's full details to `%APPDATA%\Agora\rate_limit_log.txt`:
/// method-less URL path, every response header except cookies, and the start of
/// the body. GGG has returned 429 + Retry-After 600 WITHOUT any X-Rate-Limit
/// headers while its published rules were far from full - this log is how we
/// find out which (undocumented) limit fired.
/// Returns the (full) body for the caller's error message.
pub async fn log_429(endpoint: EndpointType, response: reqwest::Response) -> String {
    let url = response.url().path().to_string();
    let headers = response.headers().clone();
    let full_body = response.text().await.unwrap_or_default();
    log_429_parts(endpoint, &url, &headers, &full_body);
    full_body
}

/// `log_429` from its parts (also for responses received through the browser view)
pub fn log_429_parts(endpoint: EndpointType, url: &str, headers: &reqwest::header::HeaderMap, full_body: &str) {
    let headers: Vec<String> = headers
        .iter()
        .filter(|(k, _)| {
            let k = k.as_str();
            !k.eq_ignore_ascii_case("set-cookie") && !k.eq_ignore_ascii_case("cookie")
        })
        .map(|(k, v)| format!("    {}: {}", k, v.to_str().unwrap_or("<binary>")))
        .collect();
    let body: String = full_body.chars().take(1500).collect();
    let line = format!(
        "[{}] 429 on {} ({})\n  headers:\n{}\n  body: {}\n",
        chrono::Local::now().format("%Y-%m-%d %H:%M:%S%.3f"),
        endpoint.as_str(),
        url,
        headers.join("\n"),
        body
    );
    eprintln!("{}", line);
    if let Some(dir) = dirs::config_dir() {
        super::fs_util::append_capped_log(&dir.join("Agora").join("rate_limit_log.txt"), &line);
    }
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
        assert_eq!(rl.get_wait_ms(EndpointType::TradeSearch, Priority::Foreground), 0);
        assert_eq!(rl.get_wait_ms(EndpointType::TradeFetch, Priority::Foreground), 0);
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
        let until = compute_next_allowed(now, &hits, &rules, 1, 0.0).expect("must wait");
        assert_eq!(until, oldest + secs(300) + EXPIRY_MARGIN);
        assert!(until - now >= secs(200));
    }

    #[test]
    fn test_wait_burst_58_hits_has_room() {
        // 58 + 1 (this request) + 1 (headroom) = 60 <= 60 -> allowed now.
        let now = base();
        let hits = spaced_hits(now, 58, secs(100));
        let rules = vec![rule(60, 300, 58, now)];
        assert_eq!(compute_next_allowed(now, &hits, &rules, 1, 0.0), None);
    }

    #[test]
    fn test_wait_evenly_spaced() {
        let now = base();
        // 30 hits evenly over the last 290s on 60:300 -> plenty of room
        let hits = spaced_hits(now, 30, secs(290));
        let rules = vec![rule(60, 300, 30, now)];
        assert_eq!(compute_next_allowed(now, &hits, &rules, 1, 0.0), None);

        // 59 hits every 5s (now-290 .. now): oldest expires at now+10s(+margin)
        let hits = spaced_hits(now, 59, secs(290));
        let rules = vec![rule(60, 300, 59, now)];
        let until = compute_next_allowed(now, &hits, &rules, 1, 0.0).expect("must wait");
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
        let short_only = compute_next_allowed(now, &hits, &rules[..1], 1, 0.0).unwrap();
        let long_only = compute_next_allowed(now, &hits, &rules[1..], 1, 0.0).unwrap();
        assert_eq!(short_only, now + secs(4) + EXPIRY_MARGIN);
        assert_eq!(long_only, now + secs(10) + EXPIRY_MARGIN);
        assert_eq!(compute_next_allowed(now, &hits, &rules, 1, 0.0), Some(long_only));
    }

    #[test]
    fn test_wait_header_usage_higher_than_local_log() {
        let now = base();
        let recorded = now - secs(10);
        // Only 2 local hits, but the server says 59 (e.g. trade website use)
        let hits: VecDeque<Instant> = vec![now - secs(200), now - secs(150)].into();
        assert_eq!(
            compute_next_allowed(now, &hits, &[rule(60, 300, 2, recorded)], 1, 0.0),
            None,
            "local log alone has room"
        );
        // 57 unaccounted hits at `recorded`; 59 active -> oldest local must expire
        let until = compute_next_allowed(now, &hits, &[rule(60, 300, 59, recorded)], 1, 0.0).unwrap();
        assert_eq!(until, now - secs(200) + secs(300) + EXPIRY_MARGIN);
        // 61 reported -> must wait until the unaccounted hits (at `recorded`) expire
        let until = compute_next_allowed(now, &hits, &[rule(60, 300, 61, recorded)], 1, 0.0).unwrap();
        assert_eq!(until, recorded + secs(300) + EXPIRY_MARGIN);
    }

    #[test]
    fn test_wait_expired_snapshot_ignored() {
        let now = base();
        let hits = VecDeque::new();
        let rules = vec![rule(60, 300, 59, now - secs(302))];
        assert_eq!(compute_next_allowed(now, &hits, &rules, 1, 0.0), None);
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
            compute_next_allowed(now, &hits, &rules, 1, 0.0),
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
        assert_eq!(rl.get_wait_ms(EndpointType::TradeSearch, Priority::Foreground), 0); // 1+1+1 <= 3
        rl.record_hit(EndpointType::TradeSearch, now);
        let wait = rl.get_wait_ms(EndpointType::TradeSearch, Priority::Foreground);
        assert!(wait > 9_000 && wait <= 11_000, "got {}ms", wait);
        assert_eq!(rl.get_wait_ms(EndpointType::TradeFetch, Priority::Foreground), 0);
    }

    #[test]
    fn foreground_fetches_stay_under_the_published_rules() {
        // Foreground fetches keep ~10% of each rule free (user's decision,
        // Dec 10 2026; it was 40% after the Dec 5 unpublished-limit block):
        // 16/12 s -> at most 14, 12/4 s -> at most 10.
        let mut rl = RateLimiter::new();
        let now = Instant::now();
        rl.endpoint_rules.insert(EndpointType::TradeFetch, vec![rule(12, 4, 0, now), rule(16, 12, 0, now)]);
        rl.endpoint_rules.insert(EndpointType::TradeSearch, vec![rule(16, 12, 0, now)]);
        for i in 1..=13u64 {
            rl.record_hit(EndpointType::TradeFetch, now - Duration::from_millis(850 * i));
            rl.record_hit(EndpointType::TradeSearch, now - Duration::from_millis(850 * i));
        }
        assert_eq!(rl.get_wait_ms(EndpointType::TradeFetch, Priority::Foreground), 0, "the 14th fetch in 12 s may go");
        rl.record_hit(EndpointType::TradeFetch, now);
        rl.record_hit(EndpointType::TradeSearch, now);
        assert!(rl.get_wait_ms(EndpointType::TradeFetch, Priority::Foreground) > 0, "the 15th fetch in 12 s waits");
        // 100 per 5 min -> 90 (89 already sent, then one more)
        assert_eq!(allowed_active(100, WAIT_HEADROOM, Priority::Foreground.reserve_fraction(EndpointType::TradeFetch)), 89);
        // Searches keep the published limit (one slot of headroom)
        assert_eq!(rl.get_wait_ms(EndpointType::TradeSearch, Priority::Foreground), 0);
        // Background fetches leave more room than foreground ones
        assert!(Priority::Background.reserve_fraction(EndpointType::TradeFetch) > Priority::Foreground.reserve_fraction(EndpointType::TradeFetch));
    }

    #[test]
    fn direct_requests_stop_before_cloudflares_limit() {
        let now = Instant::now();
        let ago = |s: u64| now - Duration::from_secs(s);
        // 27 sent, the oldest 600 s ago
        let mut sent: VecDeque<Instant> = (0..27u64).map(|i| ago(600 - i * 20)).collect();
        assert_eq!(direct_wait(now, &sent, 1), None, "the 28th may go");
        assert_eq!(direct_wait(now, &sent, 2), Some(Duration::from_secs(300)), "a search needs room for its fetch too");
        sent.push_back(now);
        assert_eq!(direct_wait(now, &sent, 1), Some(Duration::from_secs(300)));
        assert_eq!(direct_wait(now, &sent, 2), Some(Duration::from_secs(320)));
        // Old ones no longer count
        let old: VecDeque<Instant> = (0..40u64).map(|i| ago(901 + i)).collect();
        assert_eq!(direct_wait(now, &old, 2), None);
    }

    #[test]
    fn direct_requests_are_remembered_across_a_restart() {
        let now = Instant::now();
        let mut rl = RateLimiter::new();
        rl.direct_sent = vec![now - Duration::from_secs(1000), now - Duration::from_secs(60), now].into();
        let saved = rl.to_persisted(now, 10_000_000);
        let mut next = RateLimiter::new();
        next.apply_persisted(&saved, now, 10_000_000);
        assert_eq!(next.direct_sent.len(), 2, "the one past the window is dropped");
    }

    #[test]
    fn test_isolated_stop_does_not_block_trade() {
        let mut rl = RateLimiter::new();
        rl.extend_stop_for(EndpointType::TradeHistory, 3600);
        assert!(rl.blocked_secs(EndpointType::TradeHistory).unwrap() > 3500.0);
        assert!(rl.blocked_secs(EndpointType::TradeSearch).is_none(), "history penalty must not block price checks");
        assert!(rl.blocked_secs(EndpointType::TradeFetch).is_none());
        assert!(rl.blocked_secs(EndpointType::StashFetch).is_none(), "stash has its own stop");
        // Isolated stops never shorten
        rl.extend_stop_for(EndpointType::TradeHistory, 10);
        assert!(rl.blocked_secs(EndpointType::TradeHistory).unwrap() > 3500.0);
        // A global (trade) stop still blocks everything
        rl.extend_stop_for(EndpointType::TradeSearch, 60);
        assert!(rl.blocked_secs(EndpointType::StashFetch).is_some());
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

    // ---------------- background priority ----------------

    const BG: f64 = BACKGROUND_RESERVE_FRACTION;

    #[test]
    fn test_background_reserve_sizes() {
        assert_eq!(rule_reserve(15, 1, BG), 6);
        assert_eq!(rule_reserve(5, 1, BG), 2);
        assert_eq!(rule_reserve(30, 1, BG), 12);
        assert_eq!(rule_reserve(600, 1, BG), 240);
        assert_eq!(rule_reserve(1, 1, BG), 1);
        assert_eq!(rule_reserve(15, 1, 0.0), 1, "foreground keeps headroom 1");
        // Tiny rules: background still gets one hit per window, never blocks forever
        assert_eq!(allowed_active(1, 1, BG), 0);
        assert_eq!(allowed_active(2, 1, BG), 0);
        assert_eq!(allowed_active(2, 1, 0.0), 1, "foreground tiny-rule behaviour unchanged");
        assert_eq!(allowed_active(15, 1, BG), 8);
        assert_eq!(allowed_active(15, 1, 0.0), 13);
    }

    #[test]
    fn test_background_reserve_15_per_60() {
        // hits_in_window + 1 <= 15 - 6 = 9
        let now = base();
        let hits9 = spaced_hits(now, 9, secs(50));
        let rules9 = vec![rule(15, 60, 9, now)];
        let until = compute_next_allowed(now, &hits9, &rules9, 1, BG).expect("9 active: background must wait");
        assert_eq!(until, *hits9.front().unwrap() + secs(60) + EXPIRY_MARGIN);
        assert_eq!(compute_next_allowed(now, &hits9, &rules9, 1, 0.0), None, "foreground may still send");

        let hits8 = spaced_hits(now, 8, secs(50));
        let rules8 = vec![rule(15, 60, 8, now)];
        assert_eq!(compute_next_allowed(now, &hits8, &rules8, 1, BG), None, "8 active: background may send");
    }

    #[test]
    fn test_background_waits_in_the_logged_429_situation() {
        // The user's log: 3/5, 13/15, 21/30, 117/600 — foreground had 1 slot
        // left on the 60s rule; background must be far below that.
        let now = base();
        let recorded = now - secs(2);
        let hits = VecDeque::new();
        let rules = vec![
            rule(5, 10, 3, recorded),
            rule(15, 60, 13, recorded),
            rule(30, 300, 21, recorded),
            rule(600, 21600, 117, recorded),
        ];
        assert_eq!(compute_next_allowed(now, &hits, &rules, 1, 0.0), None);
        let until = compute_next_allowed(now, &hits, &rules, 1, BG).expect("background must wait");
        // 21/30 on the 300s rule exceeds its background cap of 18 -> wait for the window
        assert_eq!(until, recorded + secs(300) + EXPIRY_MARGIN);
    }

    #[test]
    fn test_background_budget() {
        let now = base();
        // 30:300 rule, 10 own hits at now-290 .. now-200 (every 10s), snapshot agrees
        let hits: VecDeque<Instant> = (0..10).map(|i| now - secs(290) + secs(i * 10)).collect();
        let rules = vec![rule(30, 300, 10, now), rule(5, 10, 0, now)];
        let b = compute_background_budget(now, &hits, &rules, 12);
        assert_eq!(b.len(), 2);
        assert_eq!((b[0].window_secs, b[0].usable, b[0].available), (300, 18, 8));
        // 12 needed, 8 available -> 4 oldest must expire: now-260 + 300s (+1s margin)
        assert_eq!(b[0].secs_until_enough, 41);
        // 5:10 rule: usable 3; want = min(12, 3) = 3; fully available now
        assert_eq!((b[1].usable, b[1].available, b[1].secs_until_enough), (3, 3, 0));

        // Enough room -> 0
        let b = compute_background_budget(now, &hits, &rules[..1], 8);
        assert_eq!(b[0].secs_until_enough, 0);

        // Unaccounted server-side hits (21 at `recorded`) and a need above the cap
        let recorded = now - secs(10);
        let b = compute_background_budget(now, &VecDeque::new(), &[rule(30, 300, 21, recorded)], 21);
        assert_eq!((b[0].available, b[0].usable), (0, 18));
        assert_eq!(b[0].secs_until_enough, 291);
        assert!(compute_background_budget(now, &hits, &[], 5).is_empty());
    }

    // ---------------- persistence ----------------

    fn temp_state_path(name: &str) -> PathBuf {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("agora_rate_limit_test_{}_{}_{}", name, std::process::id(), n));
        let _ = std::fs::remove_dir_all(&dir);
        dir.join(STATE_FILE_NAME)
    }

    fn ms_between(a: Instant, b: Instant) -> u128 {
        if a > b { (a - b).as_millis() } else { (b - a).as_millis() }
    }

    #[test]
    fn test_wall_clock_conversion_round_trip() {
        let now_i = base();
        let now_w = 1_764_400_000_000i64;
        let t = now_i - secs(125);
        let ms = instant_to_wall_ms(t, now_i, now_w);
        assert_eq!(ms, now_w - 125_000);
        // "Restart" 30s later
        let back = wall_ms_to_instant(ms, now_i + secs(30), now_w + 30_000);
        assert!(ms_between(back, t) <= 1);
        // Future wall time (clock skew) -> now (conservative)
        assert_eq!(wall_ms_to_instant(now_w + 5_000, now_i, now_w), now_i);
    }

    #[test]
    fn test_persisted_state_round_trip_via_file() {
        let path = temp_state_path("roundtrip");
        let save_i = base();
        let save_w = Utc::now().timestamp_millis();

        let mut rl = RateLimiter::new();
        let hits: VecDeque<Instant> = spaced_hits(save_i - secs(5), 13, secs(50));
        rl.hit_log.insert(EndpointType::TradeSearch, hits.clone());
        rl.hit_log.get_mut(&EndpointType::TradeSearch).unwrap().push_front(save_i - secs(3599)); // too old after restart
        rl.endpoint_rules.insert(
            EndpointType::TradeSearch,
            vec![
                rule(5, 10, 3, save_i - secs(20)), // window over by restart -> dropped
                rule(15, 60, 13, save_i - secs(5)),
                rule(600, 21600, 117, save_i - secs(5)),
            ],
        );
        rl.extend_emergency_stop(600);
        rl.extend_stop_for(EndpointType::TradeHistory, 3600);

        let state = rl.to_persisted(save_i, save_w);
        super::super::fs_util::write_atomic(&path, &serde_json::to_vec(&state).unwrap()).unwrap();
        let loaded = load_persisted(&path).expect("file loads");
        assert_eq!(loaded, state);

        // Restart 2s later
        let now_i = save_i + secs(2);
        let now_w = save_w + 2_000;
        let mut restored = RateLimiter::new();
        restored.apply_persisted(&loaded, now_i, now_w);

        let rules = &restored.endpoint_rules[&EndpointType::TradeSearch];
        assert_eq!(rules.len(), 2, "expired 10s snapshot dropped");
        assert_eq!((rules[0].max_hits, rules[0].current_usage), (15, 13));
        assert!(ms_between(rules[0].recorded_at, save_i - secs(5)) <= 1);

        let log = &restored.hit_log[&EndpointType::TradeSearch];
        assert_eq!(log.len(), 13, "hit older than retention dropped");
        for (a, b) in log.iter().zip(hits.iter()) {
            assert!(ms_between(*a, *b) <= 1);
        }

        assert!(restored.is_emergency_stop_active());
        assert!(restored.emergency_stop_remaining_secs() > 500.0);
        // (blocked_secs would report the global stop first)
        let history_until = restored.isolated_stops[&EndpointType::TradeHistory];
        assert!((history_until - Utc::now()).num_seconds() > 3500);

        // The restored snapshot is respected by the first request after restart:
        // 13 of our hits in the 60s window -> foreground may send, background must wait.
        let log = restored.hit_log[&EndpointType::TradeSearch].clone();
        assert_eq!(compute_next_allowed(now_i, &log, rules, 1, 0.0), None);
        assert!(compute_next_allowed(now_i, &log, rules, 1, BG).is_some());
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn test_restored_unexplained_usage_counts() {
        // Saved snapshot only (no hits): GGG reported 14/15 a few seconds before
        // the restart -> the first foreground request must wait.
        let now_w = Utc::now().timestamp_millis();
        let state = PersistedState {
            version: 1,
            saved_at_ms: now_w - 3_000,
            endpoints: [(
                "trade_search".to_string(),
                PersistedEndpoint {
                    rules: vec![PersistedRule { max_hits: 15, window_seconds: 60, current_usage: 14, recorded_at_ms: now_w - 5_000 }],
                    hits_ms: Vec::new(),
                },
            )]
            .into_iter()
            .collect(),
            emergency_stop_until_ms: Some(now_w - 1), // expired -> ignored
            isolated_stops_ms: [("trade_search".to_string(), now_w + 60_000)].into_iter().collect(), // not isolated -> ignored
            ..Default::default()
        };
        let mut rl = RateLimiter::new();
        rl.apply_persisted(&state, Instant::now(), now_w);
        let wait = rl.get_wait_ms(EndpointType::TradeSearch, Priority::Foreground);
        assert!(wait > 50_000 && wait <= 57_000, "got {}ms", wait);
        assert!(!rl.is_emergency_stop_active());
        assert!(rl.isolated_stops.is_empty());
    }

    #[test]
    fn test_corrupt_or_missing_state_file_ignored() {
        let path = temp_state_path("corrupt");
        assert!(load_persisted(&path).is_none(), "missing file");
        super::super::fs_util::write_atomic(&path, b"{ not json").unwrap();
        assert!(load_persisted(&path).is_none(), "corrupt file");
        super::super::fs_util::write_atomic(&path, "\u{feff}{}".as_bytes()).unwrap();
        assert_eq!(load_persisted(&path), Some(PersistedState::default()), "BOM + empty object ok");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn test_persist_job_throttled_and_urgent_on_stop() {
        let path = temp_state_path("throttle");
        let mut rl = RateLimiter::new();
        let now = Instant::now();
        assert!(rl.take_persist_job(now).is_none(), "no path, nothing dirty");
        rl.persist_path = Some(path.clone());
        assert!(rl.take_persist_job(now).is_none(), "not dirty");

        rl.record_hit(EndpointType::TradeFetch, now);
        let job = rl.take_persist_job(now).expect("first save is due");
        rl.record_hit(EndpointType::TradeFetch, now);
        assert!(rl.take_persist_job(now + Duration::from_millis(300)).is_none(), "throttled");
        assert!(rl.take_persist_job(now + Duration::from_millis(1100)).is_some(), "due after 1s");

        rl.record_hit(EndpointType::TradeFetch, now);
        rl.extend_emergency_stop(60);
        let urgent = rl.take_persist_job(now + Duration::from_millis(1200)).expect("stop change is urgent");
        assert!(urgent.seq > job.seq);

        // Newer snapshot wins even if an older one is written afterwards
        write_persist_job(urgent);
        write_persist_job(job);
        let saved = load_persisted(&path).unwrap();
        assert!(saved.emergency_stop_until_ms.is_some(), "older snapshot must not overwrite newer");
        assert_eq!(saved.endpoints["trade_fetch"].hits_ms.len(), 3);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }
}
