//! Cloudflare browser-check fallback: send trade API requests through a real,
//! cleared browser view.
//!
//! pathofexile.com sits behind Cloudflare, which sometimes answers Agora's
//! requests with a browser check ("Just a moment...", header
//! `cf-mitigated: challenge`). A browser passes it by running JavaScript (or the
//! user clicking a box); Agora's native HTTP client can't, and must not pretend
//! to be a browser. Instead:
//!
//! 1. A challenged request calls `on_challenge()`. State → **Needed**: the UI
//!    shows a banner whose button opens the trade site in the Trade Site tab,
//!    where the user passes the check. Trade requests fail fast meanwhile (no
//!    request is sent, so nothing prolongs the check).
//! 2. A hidden pathofexile.com page (`trade-bridge` webview, same WebView2
//!    profile, so it shares the cleared session) is probed every few seconds.
//!    Once a probe gets through, state → **Active**: searches and fetches go
//!    through that page's `fetch()` (`request`), and live searches open their
//!    websocket there (`open_socket` / `poll_socket`). It is the browser making
//!    the requests, exactly like the trade site; they still go through Agora's
//!    rate limiter.
//! 3. Every 10 min a native request is tried again; when Cloudflare no longer
//!    checks it, state → **Native**. The page stays open: if a direct request
//!    is checked again, it is resent through the still-cleared page after a
//!    quick probe (no banner unless the clearance ran out too).
//!
//! Results come back via WebView2 `ExecuteScript` (the page stores them in
//! `window.__agora`, Rust polls). The page gets no IPC access at all: the trade
//! webviews' ACL lockdown (no `remote` capability) is unchanged.

use once_cell::sync::OnceCell;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

const BRIDGE_LABEL: &str = "trade-bridge";
/// A small, script-free page on the trade origin (same-origin fetch, no site scripts)
const BRIDGE_URL: &str = "https://www.pathofexile.com/robots.txt";
const ORIGIN: &str = "https://www.pathofexile.com";
/// Cheap request used to see whether the check is passed
const PROBE_PATH: &str = "/api/trade2/data/leagues";
const PROBE_EVERY: Duration = Duration::from_secs(3);
const NATIVE_RETRY_EVERY: Duration = Duration::from_secs(600);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const POLL_EVERY: Duration = Duration::from_millis(25);

const NATIVE: u8 = 0;
const NEEDED: u8 = 1;
const ACTIVE: u8 = 2;

static APP: OnceCell<AppHandle> = OnceCell::new();
static STATE: AtomicU8 = AtomicU8::new(NATIVE);
static PROBING: AtomicBool = AtomicBool::new(false);
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

pub fn init(app: &AppHandle) {
    let _ = APP.set(app.clone());
}

/// "native" | "needed" | "active"
pub fn state_name() -> &'static str {
    match STATE.load(Ordering::SeqCst) {
        NEEDED => "needed",
        ACTIVE => "active",
        _ => "native",
    }
}

/// Waiting for the user to pass Cloudflare's check
pub fn is_needed() -> bool {
    STATE.load(Ordering::SeqCst) == NEEDED
}

/// Trade requests go through the browser view
pub fn is_active() -> bool {
    STATE.load(Ordering::SeqCst) == ACTIVE
}

/// Wait (briefly) for the check to be passed, e.g. by the browser view itself
/// when Cloudflare's check needs no click, or because the view is still cleared
pub async fn wait_until_active(timeout: Duration) -> bool {
    let deadline = std::time::Instant::now() + timeout;
    while !is_active() {
        if std::time::Instant::now() > deadline {
            return false;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    true
}

pub fn needed_message() -> String {
    "pathofexile.com wants a quick browser check before Agora can continue (this is Cloudflare, not GGG's rate limit). \
     Use the banner at the top to open the check; Agora carries on as soon as it's passed."
        .to_string()
}

/// The app handle, once initialised (also for `search_view`)
pub(super) fn app() -> Option<&'static AppHandle> {
    APP.get()
}

pub(super) fn log(line: &str) {
    if let Some(dir) = dirs::config_dir() {
        let stamp = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
        super::fs_util::append_capped_log(&dir.join("Agora").join("rate_limit_log.txt"), &format!("[{}] [Cloudflare] {}\n", stamp, line));
    }
    println!("[Cloudflare] {}", line);
}

fn emit_state() {
    if let Some(app) = APP.get() {
        let _ = app.emit_to("main", "cloudflare-check", state_name());
    }
}

/// A request (native or through the browser view) got Cloudflare's check
pub fn on_challenge() {
    let prev = STATE.swap(NEEDED, Ordering::SeqCst);
    if prev != NEEDED {
        log(if prev == ACTIVE {
            "the browser view's clearance ran out: check needed again"
        } else {
            "browser check needed: trade requests paused until it's passed"
        });
        emit_state();
    }
    if !PROBING.swap(true, Ordering::SeqCst) {
        tauri::async_runtime::spawn(async {
            probe_until_cleared().await;
            PROBING.store(false, Ordering::SeqCst);
        });
    }
}

async fn probe_until_cleared() {
    while is_needed() {
        if let Ok(r) = request("GET", &format!("{}{}", ORIGIN, PROBE_PATH), None, Duration::from_secs(8)).await {
            if (200..300).contains(&r.status) && !super::rate_limit_service::is_cloudflare_challenge(&r.headers) {
                if STATE.compare_exchange(NEEDED, ACTIVE, Ordering::SeqCst, Ordering::SeqCst).is_ok() {
                    log("check passed: trade requests now go through the browser view");
                    emit_state();
                    tauri::async_runtime::spawn(retry_native_periodically());
                }
                return;
            }
        }
        tokio::time::sleep(PROBE_EVERY).await;
    }
}

/// While Active, see every 10 min whether Agora's own requests get through again
async fn retry_native_periodically() {
    loop {
        tokio::time::sleep(NATIVE_RETRY_EVERY).await;
        if !is_active() {
            return;
        }
        let resp = super::http::client().get(format!("{}{}", ORIGIN, PROBE_PATH)).send().await;
        let Ok(resp) = resp else { continue };
        if resp.status().is_success() && !super::rate_limit_service::is_cloudflare_challenge(resp.headers()) {
            if STATE.compare_exchange(ACTIVE, NATIVE, Ordering::SeqCst, Ordering::SeqCst).is_ok() {
                // The view stays open (still cleared): if Cloudflare checks a
                // direct request again, the probe gets through at once and the
                // request is resent there (trade_api::trade_request). Live
                // searches on it notice and reconnect directly.
                log("Cloudflare no longer checks Agora's requests: back to direct requests");
                emit_state();
            }
            return;
        }
    }
}

/// The hidden page requests run in (created on demand, off-screen)
fn ensure_bridge() -> Result<tauri::Webview, String> {
    let app = APP.get().ok_or("not initialised")?;
    if let Some(w) = app.get_webview(BRIDGE_LABEL) {
        return Ok(w);
    }
    let window = app.get_window("main").ok_or("main window not found")?;
    let url: tauri::Url = BRIDGE_URL.parse().map_err(|e| format!("{}", e))?;
    let builder = tauri::webview::WebviewBuilder::new(BRIDGE_LABEL, tauri::WebviewUrl::External(url))
        // Only the trade origin (Cloudflare's check page is served on it)
        .on_navigation(|u| u.scheme() == "https" && u.host_str() == Some("www.pathofexile.com"));
    window
        .add_child(builder, tauri::LogicalPosition::new(-10000.0, -10000.0), tauri::LogicalSize::new(400.0, 300.0))
        .map_err(|e| format!("couldn't create the browser view: {}", e))
}

/// A response received through the browser view
pub struct BridgeResponse {
    pub status: u16,
    pub headers: reqwest::header::HeaderMap,
    pub body: String,
}

#[derive(Deserialize)]
struct RawResponse {
    #[serde(default)]
    status: u16,
    #[serde(default)]
    headers: std::collections::HashMap<String, String>,
    #[serde(default)]
    body: String,
    #[serde(default)]
    error: Option<String>,
}

fn js_str(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into())
}

/// The path of a trade API URL ("/api/..."); nothing else may go through the page
pub(super) fn api_path(url: &str) -> Result<&str, String> {
    let path = url.strip_prefix(ORIGIN).ok_or("not a pathofexile.com URL")?;
    if !path.starts_with("/api/") {
        return Err("not a trade API path".into());
    }
    Ok(path)
}

/// Same-origin `fetch()` in the browser view (the browser's cookies, incl. the
/// login and Cloudflare clearance, go with it automatically)
pub async fn request(method: &str, url: &str, json_body: Option<&str>, timeout: Duration) -> Result<BridgeResponse, String> {
    let path = api_path(url)?;
    fetch_in(&ensure_bridge()?, method, path, json_body, timeout).await
}

/// Same-origin `fetch()` of `path` in a webview on the trade origin
pub(super) async fn fetch_in(webview: &tauri::Webview, method: &str, path: &str, json_body: Option<&str>, timeout: Duration) -> Result<BridgeResponse, String> {
    let id = NEXT_ID.fetch_add(1, Ordering::SeqCst);
    let init = match json_body {
        Some(b) => format!("{{method:{},credentials:'include',headers:{{'Content-Type':'application/json'}},body:{}}}", js_str(method), js_str(b)),
        None => format!("{{method:{},credentials:'include'}}", js_str(method)),
    };
    let start = format!(
        "(()=>{{const A=(window.__agora=window.__agora||{{}});A[{id}]=0;\
         fetch({path},{init}).then(async r=>{{const h={{}};r.headers.forEach((v,k)=>{{h[k]=v}});\
         A[{id}]={{status:r.status,headers:h,body:await r.text()}}}}).catch(e=>{{A[{id}]={{error:String(e)}}}});return 1}})()",
        id = id,
        path = js_str(path),
        init = init
    );
    execute_script(webview, start).await?;
    let poll = format!(
        "(()=>{{const A=window.__agora;if(!A||!({id} in A))return -1;const v=A[{id}];if(!v)return 0;delete A[{id}];return JSON.stringify(v)}})()",
        id = id
    );
    let deadline = std::time::Instant::now() + timeout;
    loop {
        tokio::time::sleep(POLL_EVERY).await;
        let out = execute_script(webview, poll.clone()).await?;
        match serde_json::from_str::<serde_json::Value>(&out) {
            Ok(serde_json::Value::String(json)) => {
                let raw: RawResponse = serde_json::from_str(&json).map_err(|e| format!("bad response from the browser view: {}", e))?;
                if let Some(e) = raw.error {
                    return Err(format!("browser view request failed: {}", e));
                }
                let mut headers = reqwest::header::HeaderMap::new();
                for (k, v) in raw.headers {
                    if let (Ok(name), Ok(value)) = (
                        reqwest::header::HeaderName::from_bytes(k.as_bytes()),
                        reqwest::header::HeaderValue::from_str(&v),
                    ) {
                        headers.append(name, value);
                    }
                }
                return Ok(BridgeResponse { status: raw.status, headers, body: raw.body });
            }
            Ok(serde_json::Value::Number(n)) if n.as_i64() == Some(-1) => {
                return Err("the browser view reloaded during the request".into());
            }
            _ => {}
        }
        if std::time::Instant::now() > deadline {
            return Err("the browser view didn't answer in time".into());
        }
    }
}

/// `request` with the default timeout
pub async fn send(method: &str, url: &str, json_body: Option<&str>) -> Result<BridgeResponse, String> {
    request(method, url, json_body, REQUEST_TIMEOUT).await
}

// ---- Live search websockets in the browser view ----------------------------

/// Open a websocket in the browser view; returns its id for `poll_socket`
pub async fn open_socket(url: &str) -> Result<u64, String> {
    if !url.starts_with("wss://www.pathofexile.com/api/") {
        return Err("not a trade live search address".into());
    }
    let webview = ensure_bridge()?;
    let id = NEXT_ID.fetch_add(1, Ordering::SeqCst);
    let js = format!(
        "(()=>{{const L=(window.__agoraLive=window.__agoraLive||{{}});const s={{q:[],closed:null}};L[{id}]=s;\
         const ws=new WebSocket({url});s.ws=ws;ws.onmessage=e=>{{if(typeof e.data==='string')s.q.push(e.data)}};\
         ws.onclose=e=>{{s.closed={{code:e.code,reason:e.reason||''}}}};return 1}})()",
        id = id,
        url = js_str(url)
    );
    execute_script(&webview, js).await?;
    Ok(id)
}

#[derive(Deserialize, Default)]
pub struct SocketPoll {
    /// Text messages since the last poll
    #[serde(default)]
    pub messages: Vec<String>,
    /// Set once the socket closed: (code, reason)
    #[serde(default)]
    pub closed: Option<SocketClose>,
    /// The page reloaded: the socket is gone
    #[serde(default)]
    pub gone: bool,
}

#[derive(Deserialize, Default, Serialize)]
pub struct SocketClose {
    pub code: u16,
    #[serde(default)]
    pub reason: String,
}

pub async fn poll_socket(id: u64) -> Result<SocketPoll, String> {
    let webview = ensure_bridge()?;
    let js = format!(
        "(()=>{{const L=window.__agoraLive;const s=L&&L[{id}];if(!s)return JSON.stringify({{gone:true}});\
         const m=s.q;s.q=[];return JSON.stringify({{messages:m,closed:s.closed}})}})()",
        id = id
    );
    let out = execute_script(&webview, js).await?;
    match serde_json::from_str::<serde_json::Value>(&out) {
        Ok(serde_json::Value::String(json)) => serde_json::from_str(&json).map_err(|e| format!("bad socket poll: {}", e)),
        _ => Ok(SocketPoll { gone: true, ..Default::default() }),
    }
}

pub async fn close_socket(id: u64) {
    let Ok(webview) = ensure_bridge() else { return };
    let js = format!(
        "(()=>{{const L=window.__agoraLive;const s=L&&L[{id}];if(s){{try{{s.ws.close()}}catch(e){{}}delete L[{id}]}}return 1}})()",
        id = id
    );
    let _ = execute_script(&webview, js).await;
}

// ---- ExecuteScript --------------------------------------------------------

/// Run a script in the webview and return its result as JSON (WebView2
/// `ExecuteScript`; promises are not awaited, hence the polling above).
#[cfg(windows)]
pub(super) async fn execute_script(webview: &tauri::Webview, js: String) -> Result<String, String> {
    use std::sync::{Arc, Mutex};
    use webview2_com::ExecuteScriptCompletedHandler;
    use windows_core::{HSTRING, PCWSTR};

    type Reply = tokio::sync::oneshot::Sender<Result<String, String>>;
    let (tx, rx) = tokio::sync::oneshot::channel::<Result<String, String>>();
    let slot: Arc<Mutex<Option<Reply>>> = Arc::new(Mutex::new(Some(tx)));
    let reply = move |slot: &Arc<Mutex<Option<Reply>>>, r: Result<String, String>| {
        if let Some(t) = slot.lock().ok().and_then(|mut g| g.take()) {
            let _ = t.send(r);
        }
    };
    let slot_main = slot.clone();
    webview
        .with_webview(move |pw| {
            // Runs on the webview's (main) thread
            unsafe {
                let core = match pw.controller().CoreWebView2() {
                    Ok(c) => c,
                    Err(e) => return reply(&slot_main, Err(format!("browser view unavailable: {}", e))),
                };
                let slot_done = slot_main.clone();
                let handler = ExecuteScriptCompletedHandler::create(Box::new(move |res, json: String| {
                    reply(&slot_done, res.map(|_| json).map_err(|e| e.to_string()));
                    Ok(())
                }));
                let script = HSTRING::from(js.as_str());
                if let Err(e) = core.ExecuteScript(PCWSTR(script.as_ptr()), &handler) {
                    reply(&slot_main, Err(format!("script failed: {}", e)));
                }
            }
        })
        .map_err(|e| format!("browser view unavailable: {}", e))?;
    match tokio::time::timeout(Duration::from_secs(10), rx).await {
        Ok(Ok(r)) => r,
        Ok(Err(_)) => Err("the browser view dropped the script".into()),
        Err(_) => Err("the browser view didn't run the script in time".into()),
    }
}

#[cfg(not(windows))]
pub(super) async fn execute_script(_webview: &tauri::Webview, _js: String) -> Result<String, String> {
    Err("the browser view fallback is only available on Windows".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_trade_api_paths_go_through_the_page() {
        assert_eq!(api_path("https://www.pathofexile.com/api/trade2/search/poe2/X").unwrap(), "/api/trade2/search/poe2/X");
        assert!(api_path("https://www.pathofexile.com/login").is_err());
        assert!(api_path("https://evil.example/api/x").is_err());
    }

    #[test]
    fn js_strings_are_escaped() {
        assert_eq!(js_str("a\"b</script>"), "\"a\\\"b</script>\"");
    }
}
