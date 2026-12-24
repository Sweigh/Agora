//! Verified search view: Agora's logged-out searches and fetches, made by a real
//! browser view that has passed Cloudflare's check.
//!
//! Why: Cloudflare refuses Agora's direct, logged-out trade requests from the
//! 31st one (searches and fetches together) within 10-15 minutes: 429,
//! Retry-After 600, no X-Rate-Limit headers, long before GGG's posted limits
//! (Dec 22 2026, see "Cloudflare's Unposted Limit" in
//! fixed-trade-and-network.md). A browser on the same connection isn't refused.
//!
//! - The view has its own WebView2 profile (`search-view` in the app's local
//!   data), separate from the Trade Site tab. Whether searches run as the user's
//!   account is their choice (`search_account`, recommended: GGG allows a
//!   signed-in session about twice as much): yes = the Trade Site tab's login is
//!   copied into this view (`copy_login`), no = it is removed from it. Only
//!   Cloudflare's page is ever shown here, so nobody signs in by accident.
//! - Verified = the trade page (`CHECK_PATH`) loads in it. The API can't tell:
//!   it answers unverified requests too, and quietly counts them.
//! - The USER passes the check, in the view itself (`show`). Agora never answers
//!   it, never copies its cookie into its own client, and never poses as a
//!   browser.
//! - Not verified: requests go directly, inside a budget that stops short of
//!   Cloudflare's limit (`rate_limit_service::direct_room`).
//!
//! Either way GGG's posted limits are kept by the rate limiter.

use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use once_cell::sync::Lazy;
use tauri::{Emitter, Manager};

use super::browser_bridge::{self, BridgeResponse};
use super::{config_service, poe_session, rate_limit_service};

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
const POLL_WHILE_SHOWN: Duration = Duration::from_millis(250);
/// While the check is open, the trade page is asked for at most this often
const LOOK_WHILE_SHOWN: Duration = Duration::from_secs(2);
/// A page that hasn't loaded by then is shown as it is (e.g. an error page)
const SHOW_ANYWAY: Duration = Duration::from_secs(10);
/// What the view holds while the check is open (reads the page: sends nothing)
const PAGE_JS: &str = "(()=>{if(!location.pathname.startsWith('/trade'))return 'loading';\
    if(window._cf_chl_opt)return document.body&&document.body.innerText.trim()?'check':'loading';\
    return document.readyState==='complete'?'trade':'loading'})()";
const IDLE_JS: &str = "location.pathname==='/robots.txt'&&document.readyState==='complete'";
const OFF_SCREEN: tauri::LogicalPosition<f64> = tauri::LogicalPosition { x: -10000.0, y: -10000.0 };
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

const UNKNOWN: u8 = 0;
const VERIFIED: u8 = 1;
const NEEDED: u8 = 2;

static STATE: AtomicU8 = AtomicU8::new(UNKNOWN);
/// Searches are held back until the check is passed (the direct budget is used up)
static PAUSED: AtomicBool = AtomicBool::new(false);
/// The check is open in the UI (the view itself may still be loading off-screen)
static SHOWN: AtomicBool = AtomicBool::new(false);
/// The view is on screen: only while it holds Cloudflare's page
static ON_SCREEN: AtomicBool = AtomicBool::new(false);
/// Where the UI wants the view (x, y, width, height in logical pixels)
static AREA: Mutex<(f64, f64, f64, f64)> = Mutex::new((0.0, 0.0, 400.0, 300.0));
/// Counts openings, so an earlier opening's watcher ends
static OPENED: AtomicU64 = AtomicU64::new(0);
static LAST_CHECK: Lazy<Mutex<Option<Instant>>> = Lazy::new(|| Mutex::new(None));
/// Did GGG answer the last request through the view as a signed-in one?
static SIGNED_IN: AtomicU8 = AtomicU8::new(ACCOUNT_UNKNOWN);
const ACCOUNT_UNKNOWN: u8 = 0;
const ACCOUNT_IN: u8 = 1;
const ACCOUNT_OUT: u8 = 2;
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

#[derive(Clone, serde::Serialize)]
pub struct AccountState {
    /// The user's choice (None = not asked yet)
    choice: Option<bool>,
    /// What GGG said last (None = no answer since the last change)
    signed_in: Option<bool>,
}

pub fn account_state() -> AccountState {
    AccountState {
        choice: config_service::get_search_account(),
        signed_in: match SIGNED_IN.load(Ordering::SeqCst) {
            ACCOUNT_IN => Some(true),
            ACCOUNT_OUT => Some(false),
            _ => None,
        },
    }
}

fn emit_account() {
    if let Some(app) = browser_bridge::app() {
        let _ = app.emit_to("main", "search-account", account_state());
    }
}

/// `X-Rate-Limit-Rules` names an "Account" rule only for a signed-in request.
/// None: not GGG's answer (Cloudflare's have no such header).
fn signed_in_by_rules(headers: &reqwest::header::HeaderMap) -> Option<bool> {
    let rules = headers.get("x-rate-limit-rules")?.to_str().ok()?;
    Some(rules.split(',').any(|r| r.trim().eq_ignore_ascii_case("account")))
}

/// An answer through the view: was it a signed-in one?
pub fn note_account(headers: &reqwest::header::HeaderMap) {
    let Some(signed_in) = signed_in_by_rules(headers) else { return };
    let now = if signed_in { ACCOUNT_IN } else { ACCOUNT_OUT };
    if SIGNED_IN.swap(now, Ordering::SeqCst) != now {
        browser_bridge::log(if signed_in { "searches run signed in" } else { "searches run signed out" });
        emit_account();
    }
    // The user chose signed out: take the login away again
    if signed_in && config_service::get_search_account() == Some(false) {
        tauri::async_runtime::spawn(async {
            if let Err(e) = remove_login().await {
                eprintln!("[SearchView] signing out failed: {}", e);
            }
        });
    }
}

/// If the user wants searches to run as their account: give the view the Trade
/// Site tab's login, unless it has it already. (Not wanted, or not asked yet:
/// does nothing, however often it's called.)
/// The login only moves between Agora's two browser profiles, both on this
/// computer; the view sends it to pathofexile.com only (`on_navigation`,
/// `browser_bridge::api_path`), and it isn't written anywhere else.
pub async fn copy_login() -> Result<(), String> {
    if !config_service::get_verified_searches() || config_service::get_search_account() != Some(true) {
        return Ok(());
    }
    let login = poe_session::trade_site_login(browser_bridge::app().ok_or("not initialised")?).await;
    let view = ensure_view()?;
    if login.is_empty() || poe_session::same_login(&poe_session::login_in(&view).await?, &login) {
        return Ok(());
    }
    let names = poe_session::names(&login);
    poe_session::replace_login(&view, login).await?;
    browser_bridge::log(&format!("search view: Trade Site login copied ({})", names));
    account_changed();
    Ok(())
}

/// Sign the view out. Only when the user chooses it, or when GGG still answers
/// as signed in: a signed-out view has a session of its own, which stays.
async fn remove_login() -> Result<(), String> {
    if !config_service::get_verified_searches() {
        return Ok(());
    }
    let view = ensure_view()?;
    let names = poe_session::names(&poe_session::login_in(&view).await?);
    poe_session::replace_login(&view, Vec::new()).await?;
    browser_bridge::log(&format!("search view: login removed ({})", names));
    account_changed();
    Ok(())
}

fn account_changed() {
    SIGNED_IN.store(ACCOUNT_UNKNOWN, Ordering::SeqCst);
    emit_account();
}

pub async fn set_account(use_account: bool) -> Result<(), String> {
    config_service::set_search_account(use_account)?;
    account_changed();
    if use_account { copy_login().await } else { remove_login().await }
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
        .on_navigation(|u| u.scheme() == "https" && u.host_str() == Some("www.pathofexile.com"))
        // Another page starts to load (the check was passed): off the screen
        // until `watch_shown` has seen what it is
        .on_page_load(|view, payload| {
            if matches!(payload.event(), tauri::webview::PageLoadEvent::Started) && ON_SCREEN.load(Ordering::SeqCst) {
                tauri::async_runtime::spawn(async move { take_off(&view) });
            }
        });
    window
        .add_child(builder, OFF_SCREEN, tauri::LogicalSize::new(400.0, 300.0))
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
    // The Trade Site login may have changed (or expired) since
    if let Err(e) = copy_login().await {
        eprintln!("[SearchView] copying the login failed: {}", e);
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

/// Open the check over the given area (logical pixels), or move it while it's
/// open. The view comes on screen once Cloudflare's page has loaded in it
/// (`watch_shown`): it was put there at once, so its idle page (robots.txt, raw
/// text) flashed by first.
pub async fn show(x: f64, y: f64, width: f64, height: f64) -> Result<(), String> {
    let view = ensure_view()?;
    if let Ok(mut a) = AREA.lock() {
        *a = (x, y, width, height);
    }
    if SHOWN.swap(true, Ordering::SeqCst) {
        if ON_SCREEN.load(Ordering::SeqCst) {
            place(&view);
        }
        return Ok(());
    }
    // Its size already now, so the page is laid out when it appears
    let _ = view.set_size(tauri::LogicalSize::new(width, height));
    let url: tauri::Url = CHECK_URL.parse().map_err(|e| format!("{}", e))?;
    if let Err(e) = view.navigate(url) {
        SHOWN.store(false, Ordering::SeqCst);
        return Err(format!("Failed to open the check: {}", e));
    }
    tauri::async_runtime::spawn(watch_shown(OPENED.fetch_add(1, Ordering::SeqCst) + 1));
    Ok(())
}

fn place(view: &tauri::Webview) {
    let (x, y, width, height) = AREA.lock().map(|a| *a).unwrap_or((0.0, 0.0, 400.0, 300.0));
    ON_SCREEN.store(true, Ordering::SeqCst);
    let _ = view.set_size(tauri::LogicalSize::new(width, height));
    let _ = view.set_position(tauri::LogicalPosition::new(x, y));
    // Closed meanwhile
    if !SHOWN.load(Ordering::SeqCst) {
        take_off(view);
    }
}

fn take_off(view: &tauri::Webview) {
    ON_SCREEN.store(false, Ordering::SeqCst);
    let _ = view.set_position(OFF_SCREEN);
}

/// Close the check: the view goes off-screen and back to its idle page
pub fn hide() {
    if !SHOWN.swap(false, Ordering::SeqCst) {
        return;
    }
    if let Some(view) = browser_bridge::app().and_then(|a| a.get_webview(LABEL)) {
        take_off(&view);
        if let Ok(url) = IDLE_URL.parse() {
            let _ = view.navigate(url);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Page {
    Loading,
    Check,
    /// The trade site itself: the check is (or looks) passed
    Trade,
}

fn page_of(answer: Result<String, String>) -> Page {
    match answer.as_deref() {
        Ok("\"check\"") => Page::Check,
        Ok("\"trade\"") => Page::Trade,
        _ => Page::Loading,
    }
}

/// Does this page belong on screen? `still_checked`: Cloudflare said the page
/// taken for the trade site is its check after all.
fn belongs_on_screen(page: Page, loading_for: Duration, still_checked: bool) -> bool {
    match page {
        Page::Check => true,
        Page::Trade => still_checked,
        Page::Loading => loading_for >= SHOW_ANYWAY,
    }
}

/// While the check is open: keep the view on screen only for Cloudflare's page,
/// and close it as soon as it's passed
async fn watch_shown(opening: u64) {
    let open = || SHOWN.load(Ordering::SeqCst) && OPENED.load(Ordering::SeqCst) == opening;
    let mut loading_since = Instant::now();
    let mut last_look: Option<Instant> = None;
    let mut still_checked = false;
    while open() {
        tokio::time::sleep(POLL_WHILE_SHOWN).await;
        let Ok(view) = ensure_view() else { continue };
        let page = page_of(browser_bridge::execute_script(&view, PAGE_JS.into()).await);
        if !open() {
            return;
        }
        if page != Page::Loading {
            loading_since = Instant::now();
        }
        if page != Page::Trade {
            still_checked = false;
        }
        let wanted = belongs_on_screen(page, loading_since.elapsed(), still_checked);
        if wanted != ON_SCREEN.load(Ordering::SeqCst) {
            if wanted { place(&view) } else { take_off(&view) }
        }
        if page != Page::Trade || last_look.is_some_and(|t| t.elapsed() < LOOK_WHILE_SHOWN) {
            continue;
        }
        last_look = Some(Instant::now());
        match look().await {
            VERIFIED if open() => return passed().await,
            state => still_checked = state == NEEDED,
        }
    }
}

/// The check is passed: requests need the idle page, then searches go through
async fn passed() {
    let _one = CHECKING.lock().await;
    hide();
    let mut ready = false;
    if let Ok(view) = ensure_view() {
        for _ in 0..50 {
            tokio::time::sleep(Duration::from_millis(100)).await;
            if matches!(browser_bridge::execute_script(&view, IDLE_JS.into()).await.as_deref(), Ok("true")) {
                ready = true;
                break;
            }
        }
    }
    if ready {
        set_state(VERIFIED);
    } else {
        lost();
    }
    // The dialog closes on this, also when the state was the same before
    emit_state();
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

    #[test]
    fn an_account_rule_means_signed_in() {
        let rules = |v: &str| {
            let mut h = reqwest::header::HeaderMap::new();
            h.insert("x-rate-limit-rules", v.parse().unwrap());
            h
        };
        assert_eq!(signed_in_by_rules(&rules("Account,Ip")), Some(true));
        assert_eq!(signed_in_by_rules(&rules("Ip")), Some(false));
        assert_eq!(signed_in_by_rules(&reqwest::header::HeaderMap::new()), None, "Cloudflare's answers say nothing");
    }

    /// The idle page (raw text) and the trade site itself must never flash by
    #[test]
    fn only_cloudflares_page_comes_on_screen() {
        let at = |s| Duration::from_secs(s);
        assert!(belongs_on_screen(Page::Check, at(0), false));
        assert!(!belongs_on_screen(Page::Loading, at(0), false));
        assert!(!belongs_on_screen(Page::Trade, at(0), false));
        assert!(belongs_on_screen(Page::Trade, at(0), true), "still the check after all");
        assert!(belongs_on_screen(Page::Loading, at(10), false), "an error page beats waiting forever");
        assert_eq!(page_of(Ok("\"check\"".into())), Page::Check);
        assert_eq!(page_of(Ok("\"trade\"".into())), Page::Trade);
        assert_eq!(page_of(Err("reloading".into())), Page::Loading);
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
