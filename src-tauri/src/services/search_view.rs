//! Verified search view: Agora's logged-out searches and fetches, made by a real
//! browser view that has passed Cloudflare's check.
//!
//! Why: Cloudflare refuses Agora's direct, logged-out trade requests from the
//! 31st one (searches and fetches together) within 10-15 minutes: 429,
//! Retry-After 600, no X-Rate-Limit headers, long before GGG's posted limits
//! (Dec 22 2026, see "Cloudflare's Unposted Limit" in
//! fixed-trade-and-network.md). A browser on the same connection isn't refused.
//!
//! - The view has its own WebView2 profile (`Agora/search-view` in the local app
//!   data), separate from the Trade Site tab, so searches never carry the
//!   user's login.
//! - Verified = the trade page (`CHECK_PATH`) loads in it. The API can't tell:
//!   it answers unverified requests too, and quietly counts them.
//! - The USER passes the check, in the view itself (`show`). Agora never answers
//!   it, never copies its cookie into its own client, and never poses as a
//!   browser.
//! - Not verified: requests go directly, inside a budget that stops short of
//!   Cloudflare's limit (`rate_limit_service::direct_room`).
//!
//! Either way GGG's posted limits are kept by the rate limiter.

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use once_cell::sync::Lazy;
use tauri::{Emitter, Manager};

use super::browser_bridge::{self, BridgeResponse};
use super::{config_service, rate_limit_service};

const LABEL: &str = "search-view";
/// A small, script-free page on the trade origin (same-origin fetch)
const IDLE_URL: &str = "https://www.pathofexile.com/robots.txt";
/// Cloudflare asks unverified visitors for its check here (not on the API)
const CHECK_PATH: &str = "/trade";
const CHECK_URL: &str = "https://www.pathofexile.com/trade";
/// A pass is looked at again after this long, before the next search
const RECHECK_EVERY: Duration = Duration::from_secs(300);
/// Not verified: look again (after a search) at most this often
const RETRY_EVERY: Duration = Duration::from_secs(60);
const CHECK_TIMEOUT: Duration = Duration::from_secs(8);
/// A search waits at most this long for a pass to be looked at again
const RECHECK_WAIT: Duration = Duration::from_secs(4);
const POLL_WHILE_SHOWN: Duration = Duration::from_secs(2);
/// Has Cloudflare's check page made way for the trade page? (Reads the page on
/// screen, so waiting for the user sends nothing.)
const PASSED_JS: &str = "document.readyState==='complete'&&!window._cf_chl_opt&&location.pathname.startsWith('/trade')";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

const UNKNOWN: u8 = 0;
const VERIFIED: u8 = 1;
const NEEDED: u8 = 2;

static STATE: AtomicU8 = AtomicU8::new(UNKNOWN);
/// Searches are held back until the check is passed (the direct budget is used up)
static PAUSED: AtomicBool = AtomicBool::new(false);
/// The view is on screen, for the user to pass the check
static SHOWN: AtomicBool = AtomicBool::new(false);
static LAST_CHECK: Lazy<Mutex<Option<Instant>>> = Lazy::new(|| Mutex::new(None));
/// One check at a time
static CHECKING: Lazy<tokio::sync::Mutex<()>> = Lazy::new(|| tokio::sync::Mutex::new(()));

/// "off" | "unknown" | "verified" | "needed" | "paused" (for the banner)
pub fn state_name() -> &'static str {
    if !config_service::get_verified_searches() {
        return "off";
    }
    match STATE.load(Ordering::SeqCst) {
        VERIFIED => "verified",
        NEEDED if PAUSED.load(Ordering::SeqCst) => "paused",
        NEEDED => "needed",
        _ => "unknown",
    }
}

pub fn emit_state() {
    if let Some(app) = browser_bridge::app() {
        let _ = app.emit_to("main", "search-check", state_name());
    }
}

fn set_state(next: u8) {
    if next == VERIFIED {
        PAUSED.store(false, Ordering::SeqCst);
    }
    if STATE.swap(next, Ordering::SeqCst) != next {
        browser_bridge::log(match next {
            VERIFIED => "search view verified: searches go through it",
            NEEDED => "search view not verified: searches go directly, inside the direct budget",
            _ => "search view: state unknown, searches go directly",
        });
        emit_state();
    }
}

/// How long ago the last check was (None = never)
fn check_age() -> Option<Duration> {
    LAST_CHECK.lock().ok().and_then(|t| t.map(|t| t.elapsed()))
}

/// Is a check due, given the state and the age of the last one?
fn check_due(state: u8, age: Option<Duration>) -> bool {
    age.map_or(true, |a| a >= if state == VERIFIED { RECHECK_EVERY } else { RETRY_EVERY })
}

fn ensure_view() -> Result<tauri::Webview, String> {
    let app = browser_bridge::app().ok_or("not initialised")?;
    if let Some(w) = app.get_webview(LABEL) {
        return Ok(w);
    }
    let window = app.get_window("main").ok_or("main window not found")?;
    let profile = app.path().app_local_data_dir().map_err(|e| e.to_string())?.join(LABEL);
    let url: tauri::Url = IDLE_URL.parse().map_err(|e| format!("{}", e))?;
    let builder = tauri::webview::WebviewBuilder::new(LABEL, tauri::WebviewUrl::External(url))
        .data_directory(profile)
        .on_navigation(|u| u.scheme() == "https" && u.host_str() == Some("www.pathofexile.com"));
    window
        .add_child(builder, tauri::LogicalPosition::new(-10000.0, -10000.0), tauri::LogicalSize::new(400.0, 300.0))
        .map_err(|e| format!("couldn't create the search view: {}", e))
}

/// What the trade page's answer says about the view
fn judge(status: u16, challenged: bool) -> u8 {
    if challenged {
        NEEDED
    } else if (200..300).contains(&status) {
        VERIFIED
    } else {
        UNKNOWN
    }
}

/// Load the trade page in the view: does Cloudflare still ask for its check?
async fn look() -> u8 {
    let Ok(view) = ensure_view() else { return UNKNOWN };
    let answer = browser_bridge::fetch_in(&view, "GET", CHECK_PATH, None, CHECK_TIMEOUT).await;
    if let Ok(mut t) = LAST_CHECK.lock() {
        *t = Some(Instant::now());
    }
    match answer {
        Ok(r) => judge(r.status, rate_limit_service::is_cloudflare_challenge(&r.headers)),
        Err(e) => {
            eprintln!("[SearchView] check failed: {}", e);
            UNKNOWN
        }
    }
}

async fn check() {
    let _one = CHECKING.lock().await;
    // While the user is passing it, `watch_shown` looks
    if SHOWN.load(Ordering::SeqCst) || !check_due(STATE.load(Ordering::SeqCst), check_age()) {
        return;
    }
    // A view just created (or reloading) needs a moment before it can answer
    let mut state = look().await;
    for _ in 0..3 {
        if state != UNKNOWN {
            break;
        }
        tokio::time::sleep(Duration::from_millis(700)).await;
        state = look().await;
    }
    // Opened by the user meanwhile: `watch_shown` decides
    if !SHOWN.load(Ordering::SeqCst) {
        set_state(state);
    }
}

/// Should a logged-out request go through the view now? A pass that is due
/// another look is checked first; while not verified, the look happens in the
/// background and this request goes directly, so a search never waits for it.
pub async fn ready() -> bool {
    if !config_service::get_verified_searches() || SHOWN.load(Ordering::SeqCst) {
        return false;
    }
    let state = STATE.load(Ordering::SeqCst);
    if check_due(state, check_age()) {
        if state != VERIFIED {
            tauri::async_runtime::spawn(check());
            return false;
        }
        if tokio::time::timeout(RECHECK_WAIT, check()).await.is_err() {
            lost();
        }
    }
    STATE.load(Ordering::SeqCst) == VERIFIED
}

pub async fn send(method: &str, url: &str, json_body: Option<&str>) -> Result<BridgeResponse, String> {
    let view = ensure_view()?;
    let answer = browser_bridge::fetch_in(&view, method, browser_bridge::api_path(url)?, json_body, REQUEST_TIMEOUT).await;
    if answer.is_err() {
        lost();
    }
    answer
}

/// The view stopped answering: go directly until it has been looked at again
fn lost() {
    if let Ok(mut t) = LAST_CHECK.lock() {
        *t = None;
    }
    set_state(UNKNOWN);
}

/// A request through the view was asked for the check: the pass ran out
pub fn on_challenge() {
    set_state(NEEDED);
}

/// The direct budget is used up: the error for the request that can't be sent.
/// With a check to pass, the wording ("browser check") makes the UI run the
/// search again once it's passed (`resumeAfterCheck`).
pub fn pause(wait_secs: u64) -> String {
    let mins = wait_secs.div_ceil(60).max(1);
    if config_service::get_verified_searches() && STATE.load(Ordering::SeqCst) == NEEDED {
        PAUSED.store(true, Ordering::SeqCst);
        emit_state();
        format!(
            "Pass the browser check (banner at the top) to keep searching, or wait about {} min. \
             Without it, Cloudflare blocks Agora for 10 minutes after 30 requests.",
            mins
        )
    } else {
        format!(
            "Agora is pausing for about {} min, because Cloudflare blocks unverified apps for 10 minutes \
             after 30 requests.",
            mins
        )
    }
}

/// Direct requests fit again: searches aren't held back any more
pub fn resumed() {
    if PAUSED.swap(false, Ordering::SeqCst) {
        emit_state();
    }
}

/// Show the view over the given area (logical pixels) so the user can pass the
/// check, or move it while it's shown.
pub async fn show(x: f64, y: f64, width: f64, height: f64) -> Result<(), String> {
    let view = ensure_view()?;
    if !SHOWN.swap(true, Ordering::SeqCst) {
        let url: tauri::Url = CHECK_URL.parse().map_err(|e| format!("{}", e))?;
        if let Err(e) = view.navigate(url) {
            SHOWN.store(false, Ordering::SeqCst);
            return Err(format!("Failed to open the check: {}", e));
        }
        tauri::async_runtime::spawn(watch_shown());
    }
    view.set_position(tauri::LogicalPosition::new(x, y)).map_err(|e| e.to_string())?;
    view.set_size(tauri::LogicalSize::new(width, height)).map_err(|e| e.to_string())
}

/// Move the view off-screen and back to its idle page
pub fn hide() {
    if !SHOWN.swap(false, Ordering::SeqCst) {
        return;
    }
    if let Some(view) = browser_bridge::app().and_then(|a| a.get_webview(LABEL)) {
        let _ = view.set_position(tauri::LogicalPosition::new(-10000.0, -10000.0));
        if let Ok(url) = IDLE_URL.parse() {
            let _ = view.navigate(url);
        }
    }
}

/// While the check is on screen: see whether it's passed
async fn watch_shown() {
    while SHOWN.load(Ordering::SeqCst) {
        tokio::time::sleep(POLL_WHILE_SHOWN).await;
        let Ok(view) = ensure_view() else { continue };
        if !matches!(browser_bridge::execute_script(&view, PASSED_JS.into()).await.as_deref(), Ok("true")) {
            continue;
        }
        if look().await != VERIFIED || !SHOWN.load(Ordering::SeqCst) {
            continue;
        }
        hide();
        // Requests need the idle page loaded: look again from there
        let _one = CHECKING.lock().await;
        for _ in 0..5 {
            tokio::time::sleep(Duration::from_millis(700)).await;
            if look().await == VERIFIED {
                set_state(VERIFIED);
                return;
            }
        }
        lost();
        return;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_loaded_trade_page_counts_as_verified() {
        assert_eq!(judge(200, false), VERIFIED);
        assert_eq!(judge(403, true), NEEDED);
        assert_eq!(judge(200, true), NEEDED);
        assert_eq!(judge(503, false), UNKNOWN, "a site error says nothing about the check");
    }

    /// The UI runs a search again after the check when its error says "browser
    /// check": a plain pause (nothing to pass) must not say it.
    #[test]
    fn a_plain_pause_doesnt_ask_for_the_check() {
        STATE.store(UNKNOWN, Ordering::SeqCst);
        let msg = pause(61);
        assert!(msg.contains("2 min") && !msg.to_lowercase().contains("browser check"), "{}", msg);
    }

    #[test]
    fn a_pass_is_looked_at_again_every_five_minutes() {
        let secs = |s| Some(Duration::from_secs(s));
        assert!(check_due(UNKNOWN, None));
        assert!(!check_due(VERIFIED, secs(299)));
        assert!(check_due(VERIFIED, secs(300)));
        assert!(!check_due(NEEDED, secs(59)));
        assert!(check_due(NEEDED, secs(60)));
    }
}
