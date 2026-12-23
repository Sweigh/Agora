//! Live searches: the trade site's "Live search", one websocket per search.
//!
//! Protocol (as the trade site and community clients use it, Dec 2026):
//! - `wss://www.pathofexile.com/api/trade2/live/<league>/<query id>` (PoE2
//!   leagues are "poe2/<name>"); PoE1 uses `/api/trade/live/...`. The query id
//!   is the query itself, gzipped ("H4sI…", `encode_query_id`), as the trade
//!   site does (observed Dec 11 2026); only a very long query still gets a
//!   short id from a normal search POST.
//! - Handshake with the account's `POESESSID` cookie and the trade site's
//!   Origin. Live search needs a logged-in account.
//! - Server messages: `{"auth": true}` once accepted; new listings as
//!   `{"result": "<JWT>", "count": n}` (PoE2: one token per message, valid ~10 s)
//!   or `{"new": ["<listing id>", ...]}`; `{"error": {"message": ...}}`. Tokens are
//!   fetched one per request (`/fetch/<token>?query=<query id>`, logged in), ids
//!   up to 10 at a time, through the rate limiter like any fetch.
//! - Agora sends NO websocket pings (the server closes with 1008 on a client
//!   ping); server pings are answered automatically. A dropped
//!   connection reconnects with exponential backoff (2 s … 60 s, 8 tries).
//!
//! Sessions: the hidden trade webview's POESESSID cookie (the session the user
//! logged in with for purchases) first, then the one saved in Settings. Neither
//! is stored here or sent anywhere but pathofexile.com.

use futures_util::StreamExt;
use once_cell::sync::Lazy;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use tokio_tungstenite::tungstenite::{self, client::IntoClientRequest, http::HeaderValue, Message};

use super::{browser_bridge, http, rate_limit_service, trade_api};

/// GGG doesn't publish a limit on open live searches; the trade site warns at
/// around 20 per account. Stay well below it.
pub const MAX_LIVE_SEARCHES: usize = 10;
/// Reconnect when nothing (not even a server ping) arrived for this long
const IDLE_RECONNECT: Duration = Duration::from_secs(600);
/// GGG's live server can take long to answer the handshake: 15-40 s measured on
/// Dec 22 2026, both games (TCP and TLS were done in 0.1 s). It was 15 s, so
/// Agora hung up before the answer, every time.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(90);
/// Say why it's taking so long after this
const SLOW_CONNECT: Duration = Duration::from_secs(6);
const MAX_RECONNECTS: u32 = 8;
/// Ids taken from one "new" message (a burst beyond this is ignored)
const MAX_IDS_PER_MESSAGE: usize = 50;
/// Listings a live search may have waiting to be fetched. A listing's token is
/// valid for only ~10 s (observed Dec 11 2026), and GGG's account fetch rule
/// (6 per 4 s; Agora uses 5) allows ~12 in that time, so more would only wait
/// to expire. Past this the oldest go (`push_newest`) and the user is told.
/// Was 40.
const MAX_QUEUED: usize = 12;

/// Longest self-contained query id (`encode_query_id`) used for a live search:
/// it goes in the websocket URL and in every fetch URL. A larger query gets a
/// short id from a search instead (as before Dec 11 2026).
const MAX_INLINE_ID: usize = 2000;

/// The id a live search connects and fetches with: the query itself, gzipped
/// (as the trade site does: no search request), unless it's too long for URLs.
fn inline_query_id(query: &serde_json::Value) -> Option<String> {
    let id = crate::services::saved_search_service::encode_query_id(query);
    (id.len() <= MAX_INLINE_ID).then_some(id)
}

/// What a live search needs to run: its query id, the trade site link, the
/// columns. From the query alone when it fits (`inline_query_id`), else from
/// one search, logged in (`post_search_as`). The listing count is only known
/// after a search.
async fn live_query(
    app: &AppHandle,
    request: &serde_json::Value,
    query: &serde_json::Value,
    is_poe2: bool,
    league: &str,
) -> Result<(String, String, Vec<trade_api::ResultColumn>, Option<String>), String> {
    if let Some(id) = inline_query_id(query) {
        let base = if is_poe2 { "trade2" } else { "trade" };
        let url = format!("https://www.pathofexile.com/{}/search/{}/{}", base, league, id);
        return Ok((id, url, trade_api::result_columns(request, is_poe2), None));
    }
    let session = session_candidates(app).await.into_iter().next();
    let r = trade_api::post_search_as(request.clone(), is_poe2, league, session.as_deref()).await?;
    Ok((r.query_id, r.trade_url, r.columns, Some(r.total.to_string())))
}
/// Whether several tokens can be fetched in one request
/// (`fetch/<t1>,<t2>?query=`): 0 = not known yet, 1 = yes, 2 = no.
/// Starts at "no": GGG rejected it every time it was tried (400 "Token is
/// invalid", Dec 2 and Dec 10 2026), and the probe cost a request each session.
static TOKEN_BATCH: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(2);

#[derive(Clone, Debug, Serialize)]
pub struct LiveSearchInfo {
    pub id: String,
    pub name: String,
    pub is_poe2: bool,
    pub league: String,
    /// The search on the trade site (also gives the purchase flow its query id)
    pub trade_url: String,
    pub saved_search_id: Option<String>,
    /// "connecting" | "live" | "reconnecting" | "error" | "stopped"
    pub status: String,
    pub message: Option<String>,
    pub started_at: u64,
    /// New listings received since it started
    pub item_count: u32,
    /// The trade query (shown as a summary in the Live tab)
    pub query: serde_json::Value,
    /// What the query filters on: the feed's columns (trade_api::result_columns)
    pub columns: Vec<trade_api::ResultColumn>,
}

#[derive(Clone, Serialize)]
struct LiveItemsEvent {
    search_id: String,
    items: Vec<trade_api::TradeResultItem>,
}

struct Entry {
    info: LiveSearchInfo,
    /// The full search request (`{"query": ..., "sort": ...}`)
    request: serde_json::Value,
    query_id: String,
    searched_keys: HashSet<String>,
    task: Option<tauri::async_runtime::JoinHandle<()>>,
    /// New listings (ids or tokens) waiting to be fetched (see MAX_QUEUED)
    queue: Vec<String>,
    /// A task is draining `queue`
    draining: bool,
    /// The POESESSID the live connection was accepted with (used for fetching
    /// its tokens without looking the session up again)
    session: Option<String>,
}

static LIVE: Lazy<Mutex<HashMap<String, Entry>>> = Lazy::new(|| Mutex::new(HashMap::new()));

/// A JWT ("header.payload.signature"): how PoE2 live search announces a new
/// listing (`{"result": "<JWT>"}`, Dec 1 2026), instead of a listing id
fn is_token(s: &str) -> bool {
    s.split('.').count() == 3
}

/// A token's expiry (its `exp` claim, Unix seconds), if it can be read. A
/// listing announced as a token can only be fetched until then: one that
/// waited too long in the queue (a broad search beyond GGG's fetch limit) is
/// skipped instead of spending a request on a 400 "Token is invalid".
fn token_expiry(token: &str) -> Option<u64> {
    use base64::Engine;
    let payload = token.split('.').nth(1)?;
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(payload.trim_end_matches('='))
        .ok()?;
    serde_json::from_slice::<serde_json::Value>(&bytes).ok()?.get("exp")?.as_u64()
}

/// Add new listings to a search's queue; past `max`, the OLDEST go (returned
/// count): the newest listing is the one worth seeing (an old one is likelier
/// sold, and its token closer to expiring). Was: the new ones were dropped.
fn push_newest(queue: &mut Vec<String>, ids: Vec<String>, max: usize) -> usize {
    queue.extend(ids);
    let over = queue.len().saturating_sub(max);
    queue.drain(..over);
    over
}
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn log(line: &str) {
    if let Some(dir) = dirs::config_dir() {
        let stamp = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
        super::fs_util::append_capped_log(&dir.join("Agora").join("live_search_log.txt"), &format!("[{}] {}", stamp, line));
    }
    println!("[LiveSearch] {}", line);
}

fn is_running(status: &str) -> bool {
    !matches!(status, "stopped" | "error")
}

/// The search request a live search posts for a stored query
fn request_for(query: &serde_json::Value) -> serde_json::Value {
    serde_json::json!({ "query": query, "sort": { "price": "asc" } })
}

/// `poe2/Rise of the Abyssal` → `poe2/Rise%20of%20the%20Abyssal` (the slash is
/// part of the path)
fn encode_league(league: &str) -> String {
    league.split('/').map(|seg| urlencoding::encode(seg).into_owned()).collect::<Vec<_>>().join("/")
}

fn live_url(is_poe2: bool, league: &str, query_id: &str) -> String {
    let base = if is_poe2 { "trade2" } else { "trade" };
    format!("wss://www.pathofexile.com/api/{}/live/{}/{}", base, encode_league(league), urlencoding::encode(query_id))
}

pub fn list() -> Vec<LiveSearchInfo> {
    let mut v: Vec<LiveSearchInfo> = LIVE.lock().map(|m| m.values().map(|e| e.info.clone()).collect()).unwrap_or_default();
    v.sort_by_key(|i| i.started_at);
    v
}

/// The request a live search posted (the purchase fallback searches by seller
/// with the same filters)
pub fn request_of(id: &str) -> Option<serde_json::Value> {
    LIVE.lock().ok()?.get(id).map(|e| e.request.clone())
}

fn update_status(app: &AppHandle, id: &str, status: &str, message: Option<String>) {
    let info = {
        let Ok(mut m) = LIVE.lock() else { return };
        let Some(e) = m.get_mut(id) else { return };
        e.info.status = status.to_string();
        e.info.message = message;
        e.info.clone()
    };
    let _ = app.emit_to("main", "live-search-status", &info);
}

/// Start a live search for a trade query (the Trade tab's current search, or a
/// saved search). The same query in the same league is never opened twice: a
/// running one is returned, a stopped one restarted.
pub async fn start(
    app: AppHandle,
    name: String,
    query: serde_json::Value,
    is_poe2: bool,
    league: String,
    saved_search_id: Option<String>,
) -> Result<LiveSearchInfo, String> {
    if !query.is_object() {
        return Err("Not a trade query".into());
    }
    let request = request_for(&query);
    let existing = LIVE.lock().ok().and_then(|m| {
        m.values()
            .find(|e| e.info.is_poe2 == is_poe2 && e.info.league == league && e.request == request)
            .map(|e| e.info.clone())
    });
    if let Some(info) = existing {
        if is_running(&info.status) {
            return Ok(info);
        }
        return restart(app, &info.id);
    }
    let running = LIVE.lock().map(|m| m.values().filter(|e| is_running(&e.info.status)).count()).unwrap_or(0);
    if running >= MAX_LIVE_SEARCHES {
        return Err(format!("At most {} live searches can run at once. Stop one first.", MAX_LIVE_SEARCHES));
    }

    // The query as its own id (no search request), else one search, logged in
    let (query_id, trade_url, columns, total) = live_query(&app, &request, &query, is_poe2, &league).await?;
    let id = format!("live-{}", NEXT_ID.fetch_add(1, Ordering::SeqCst));
    let name = {
        let n = name.trim();
        if n.is_empty() { "Live search".to_string() } else { n.chars().take(100).collect() }
    };
    let info = LiveSearchInfo {
        id: id.clone(),
        name,
        is_poe2,
        league,
        trade_url,
        saved_search_id,
        status: "connecting".into(),
        message: None,
        started_at: now_secs(),
        item_count: 0,
        query: query.clone(),
        columns,
    };
    log(&format!("start {} \"{}\" ({})", id, info.name, total.map(|t| format!("{} existing listings", t)).unwrap_or_else(|| "no search: the query is its own id".into())));
    let searched_keys = trade_api::searched_stat_keys(&request);
    LIVE.lock()
        .map_err(|_| "Live search state unavailable".to_string())?
        .insert(id.clone(), Entry { info: info.clone(), request, query_id, searched_keys, task: None, queue: Vec::new(), draining: false, session: None });
    spawn(app, &id);
    Ok(info)
}

fn spawn(app: AppHandle, id: &str) {
    let task_id = id.to_string();
    let handle = tauri::async_runtime::spawn(async move { run(app, task_id).await });
    if let Ok(mut m) = LIVE.lock() {
        if let Some(e) = m.get_mut(id) {
            if let Some(old) = e.task.replace(handle) {
                old.abort();
            }
        }
    }
}

/// Replace a live search's query (Edit in the Live tab: the filters were changed
/// in the editor). Takes the new query's id (`live_query`: no search unless the
/// query is too long), keeps the id and its listings,
/// and reconnects with the new query.
pub async fn update(app: AppHandle, id: &str, name: Option<String>, query: serde_json::Value) -> Result<LiveSearchInfo, String> {
    if !query.is_object() {
        return Err("Not a trade query".into());
    }
    let (is_poe2, league) = LIVE
        .lock()
        .ok()
        .and_then(|m| m.get(id).map(|e| (e.info.is_poe2, e.info.league.clone())))
        .ok_or("No such live search")?;
    let request = request_for(&query);
    let (query_id, trade_url, columns, total) = live_query(&app, &request, &query, is_poe2, &league).await?;
    {
        let mut m = LIVE.lock().map_err(|_| "Live search state unavailable".to_string())?;
        let e = m.get_mut(id).ok_or("No such live search")?;
        e.searched_keys = trade_api::searched_stat_keys(&request);
        e.request = request;
        e.query_id = query_id;
        e.queue.clear();
        e.info.query = query;
        e.info.trade_url = trade_url;
        e.info.columns = columns;
        if let Some(n) = name.map(|n| n.trim().chars().take(100).collect::<String>()).filter(|n| !n.is_empty()) {
            e.info.name = n;
        }
    }
    log(&format!("update {} ({})", id, total.map(|t| format!("{} existing listings", t)).unwrap_or_else(|| "no search: the query is its own id".into())));
    restart(app, id)
}

pub fn stop(app: &AppHandle, id: &str) -> Result<(), String> {
    {
        let mut m = LIVE.lock().map_err(|_| "Live search state unavailable".to_string())?;
        let e = m.get_mut(id).ok_or("No such live search")?;
        if let Some(t) = e.task.take() {
            t.abort();
        }
    }
    log(&format!("stop {}", id));
    update_status(app, id, "stopped", None);
    Ok(())
}

/// Reconnect a stopped/failed live search (same query id; a fresh one is
/// fetched automatically if the old one expired)
pub fn restart(app: AppHandle, id: &str) -> Result<LiveSearchInfo, String> {
    {
        let m = LIVE.lock().map_err(|_| "Live search state unavailable".to_string())?;
        let e = m.get(id).ok_or("No such live search")?;
        let running = m.values().filter(|o| o.info.id != id && is_running(&o.info.status)).count();
        if !is_running(&e.info.status) && running >= MAX_LIVE_SEARCHES {
            return Err(format!("At most {} live searches can run at once. Stop one first.", MAX_LIVE_SEARCHES));
        }
    }
    update_status(&app, id, "connecting", None);
    spawn(app, id);
    list().into_iter().find(|i| i.id == id).ok_or_else(|| "No such live search".into())
}

pub fn remove(id: &str) -> Result<(), String> {
    let mut m = LIVE.lock().map_err(|_| "Live search state unavailable".to_string())?;
    if let Some(mut e) = m.remove(id) {
        if let Some(t) = e.task.take() {
            t.abort();
        }
    }
    log(&format!("remove {}", id));
    Ok(())
}

/// How one connection ended
#[derive(Debug, PartialEq)]
enum Outcome {
    /// The connection dropped (after or before auth): reconnect
    Dropped(String),
    /// 429 on connect: wait this many seconds
    RateLimited(u64),
    /// The query id is no longer valid (expired search): search again
    QueryGone,
    /// This session isn't accepted (not logged in / expired): try the next one
    Rejected(String),
    /// The server reported an error: stop
    Fatal(String),
    /// Cloudflare wants a browser check (see rate_limit_service::is_challenge_header)
    Challenged,
}

/// Classify a failed websocket handshake by its HTTP status
fn classify_handshake(status: u16, retry_after: Option<u64>) -> Outcome {
    match status {
        429 => Outcome::RateLimited(retry_after.unwrap_or(60).clamp(5, 1800)),
        401 | 403 => Outcome::Rejected(format!("refused ({})", status)),
        400 | 404 | 410 => Outcome::QueryGone,
        s => Outcome::Dropped(format!("HTTP {}", s)),
    }
}

/// What to do with one text message from the server
#[derive(Debug, PartialEq)]
enum ServerMsg {
    Auth(bool),
    New(Vec<String>),
    Error(String),
    Other,
}

fn parse_server_msg(text: &str) -> ServerMsg {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(text) else { return ServerMsg::Other };
    if let Some(a) = v.get("auth").and_then(|a| a.as_bool()) {
        return ServerMsg::Auth(a);
    }
    // {"new": [ids]} (documented by community clients); {"result": "<id or
    // token>"} / {"result": [...]} accepted too, in case the format changed
    let listed = v.get("new").or_else(|| v.get("result"));
    if let Some(listed) = listed {
        let raw: Vec<&str> = match listed {
            serde_json::Value::Array(a) => a.iter().filter_map(|x| x.as_str()).collect(),
            serde_json::Value::String(s) => vec![s.as_str()],
            _ => Vec::new(),
        };
        if !raw.is_empty() || listed.is_array() {
            let ids: Vec<String> = raw
                .into_iter()
                // listing ids are hex (tokens: base64url + dots); never pass
                // anything else into a URL
                .filter(|s| {
                    !s.is_empty()
                        && s.len() <= 4096
                        && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
                })
                .take(MAX_IDS_PER_MESSAGE)
                .map(String::from)
                .collect();
            return ServerMsg::New(ids);
        }
    }
    if let Some(e) = v.get("error") {
        let msg = e.get("message").and_then(|m| m.as_str()).map(String::from).unwrap_or_else(|| e.to_string());
        return ServerMsg::Error(msg);
    }
    ServerMsg::Other
}

/// Seconds before reconnect attempt `attempt` (1-based): 2, 4, 8 … capped at 60
fn backoff_secs(attempt: u32) -> u64 {
    (2u64.saturating_mul(1u64 << attempt.saturating_sub(1).min(6))).min(60)
}

/// POESESSID candidates: the Trade Site login, then the saved one
/// (`poe_session::candidates`)
async fn session_candidates(app: &AppHandle) -> Vec<String> {
    super::poe_session::candidates(app)
}

async fn run(app: AppHandle, id: String) {
    let mut attempt: u32 = 0;
    let mut refreshed_query = false;
    // Set once a connection was accepted: a later refusal is GGG throttling
    // (seen Dec 1 2026: 429s, a 1013 close, then 401 on reconnect while the
    // user was logged in), not a logged-out session
    let mut authed_once = false;
    loop {
        let Some((url, name)) = LIVE.lock().ok().and_then(|m| {
            m.get(&id).map(|e| (live_url(e.info.is_poe2, &e.info.league, &e.query_id), e.info.name.clone()))
        }) else {
            return;
        };
        let sessions = session_candidates(&app).await;
        if sessions.is_empty() {
            update_status(&app, &id, "error", Some("Not logged in. Log in on the Trade Site tab (or save your POESESSID in Settings), then press Restart.".into()));
            return;
        }

        let mut outcome = Outcome::Rejected(String::new());
        for sid in &sessions {
            outcome = connect_and_listen(&app, &id, &url, sid, &mut attempt, &mut authed_once).await;
            if !matches!(outcome, Outcome::Rejected(_)) {
                break;
            }
        }
        log(&format!("{} \"{}\": {:?}", id, name, outcome));

        let (wait, why) = match outcome {
            Outcome::Rejected(why) if authed_once => {
                attempt += 1;
                if attempt > MAX_RECONNECTS {
                    update_status(&app, &id, "error", Some(format!(
                        "pathofexile.com keeps refusing to reconnect ({}). Check that you're still logged in on the Trade Site tab, then press Restart.",
                        why
                    )));
                    return;
                }
                (backoff_secs(attempt).max(30), format!("pathofexile.com refused to reconnect ({})", why))
            }
            Outcome::Rejected(why) => {
                update_status(&app, &id, "error", Some(format!(
                    "pathofexile.com didn't accept the live search ({}). Check that you're logged in on the Trade Site tab, then press Restart.",
                    if why.is_empty() { "not logged in".to_string() } else { why }
                )));
                return;
            }
            Outcome::Fatal(msg) => {
                update_status(&app, &id, "error", Some(msg));
                return;
            }
            Outcome::QueryGone => {
                if refreshed_query {
                    update_status(&app, &id, "error", Some("The trade site no longer accepts this search. Remove it and start it again.".into()));
                    return;
                }
                refreshed_query = true;
                update_status(&app, &id, "connecting", Some("Refreshing the search…".into()));
                let Some((request, is_poe2, league)) = LIVE.lock().ok().and_then(|m| {
                    m.get(&id).map(|e| (e.request.clone(), e.info.is_poe2, e.info.league.clone()))
                }) else {
                    return;
                };
                let session = session_candidates(&app).await.into_iter().next();
                match trade_api::post_search_as(request, is_poe2, &league, session.as_deref()).await {
                    Ok(r) => {
                        if let Ok(mut m) = LIVE.lock() {
                            if let Some(e) = m.get_mut(&id) {
                                e.query_id = r.query_id;
                                e.info.trade_url = r.trade_url;
                            }
                        }
                        continue;
                    }
                    Err(e) => {
                        update_status(&app, &id, "error", Some(format!("Couldn't refresh the search: {}", e)));
                        return;
                    }
                }
            }
            Outcome::RateLimited(secs) => (secs, "the trade site asked Agora to slow down".to_string()),
            Outcome::Challenged => {
                // Wait for the user to pass the check (banner), then connect
                // again: through the browser view once it's passed
                browser_bridge::on_challenge();
                update_status(&app, &id, "reconnecting", Some(
                    "Waiting for the pathofexile.com browser check (see the banner at the top)".into(),
                ));
                while browser_bridge::is_needed() {
                    tokio::time::sleep(Duration::from_secs(1)).await;
                    if LIVE.lock().map(|m| !m.contains_key(&id)).unwrap_or(true) {
                        return;
                    }
                }
                continue;
            }
            Outcome::Dropped(why) => {
                attempt += 1;
                if attempt > MAX_RECONNECTS {
                    update_status(&app, &id, "error", Some(format!("Disconnected ({}). Press Restart to try again.", why)));
                    return;
                }
                (backoff_secs(attempt) + (now_secs() % 2), "disconnected".to_string())
            }
        };
        update_status(&app, &id, "reconnecting", Some(format!("Reconnecting in {} s: {}", wait, why)));
        tokio::time::sleep(Duration::from_secs(wait)).await;
    }
}

/// `fut` with a time limit (None = too slow), calling `on_slow` once if it isn't
/// done after `slow`
async fn with_slow_notice<F: std::future::Future>(fut: F, slow: Duration, limit: Duration, on_slow: impl FnOnce()) -> Option<F::Output> {
    tokio::pin!(fut);
    if let Ok(out) = tokio::time::timeout(slow, &mut fut).await {
        return Some(out);
    }
    on_slow();
    tokio::time::timeout(limit.saturating_sub(slow), fut).await.ok()
}

async fn connect_and_listen(
    app: &AppHandle,
    id: &str,
    url: &str,
    session: &str,
    attempt: &mut u32,
    authed_once: &mut bool,
) -> Outcome {
    if browser_bridge::is_needed() {
        return Outcome::Challenged;
    }
    if browser_bridge::is_active() {
        return listen_via_browser(app, id, url, attempt, authed_once).await;
    }
    update_status(app, id, if *attempt == 0 { "connecting" } else { "reconnecting" }, None);
    let mut req = match url.into_client_request() {
        Ok(r) => r,
        Err(e) => return Outcome::Fatal(format!("Bad live search address: {}", e)),
    };
    let Ok(cookie) = HeaderValue::from_str(&format!("POESESSID={}", session)) else {
        return Outcome::Rejected("the saved session id isn't valid".into());
    };
    let h = req.headers_mut();
    h.insert("Cookie", cookie);
    h.insert("Origin", HeaderValue::from_static("https://www.pathofexile.com"));
    h.insert("User-Agent", HeaderValue::from_static(http::USER_AGENT));

    let started = std::time::Instant::now();
    let status = if *attempt == 0 { "connecting" } else { "reconnecting" };
    let answer = with_slow_notice(tokio_tungstenite::connect_async(req), SLOW_CONNECT, CONNECT_TIMEOUT, || {
        update_status(app, id, status, Some("The trade site's live search is slow to answer; this can take a minute.".into()));
    })
    .await;
    if started.elapsed() >= SLOW_CONNECT {
        log(&format!("{}: the live server took {} s to answer", id, started.elapsed().as_secs()));
    }
    let ws = match answer {
        None => return Outcome::Dropped(format!("no answer in {} s", CONNECT_TIMEOUT.as_secs())),
        Some(Err(tungstenite::Error::Http(resp))) => {
            if rate_limit_service::is_challenge_header(resp.headers().get("cf-mitigated").and_then(|v| v.to_str().ok())) {
                return Outcome::Challenged;
            }
            let retry_after = resp.headers().get("retry-after").and_then(|v| v.to_str().ok()).and_then(|s| s.trim().parse().ok());
            return classify_handshake(resp.status().as_u16(), retry_after);
        }
        Some(Err(e)) => return Outcome::Dropped(e.to_string()),
        Some(Ok((ws, _))) => ws,
    };

    // NO client pings: pathofexile.com closes the socket with 1008 (policy
    // violation) when the client sends one (browsers never do; verified Dec 1
    // 2026, every connection died exactly at our 25 s ping). The server's own
    // pings are answered by tungstenite while reading. The write half is kept
    // alive (not used) so those answers can be sent.
    let (_write, mut read) = ws.split();
    let opened = std::time::Instant::now();
    let mut authed = false;
    // Diagnostics: the first messages of a connection and anything unrecognised
    // go to live_search_log.txt (truncated), so a protocol change shows up there
    let mut logged = 0u32;
    let mut log_msg = |kind: &str, text: &str| {
        if logged < 25 {
            logged += 1;
            let short: String = text.chars().take(300).collect();
            log(&format!("{}: {} message: {}", id, kind, short));
        }
    };
    let mut text_count = 0u32;
    loop {
        let msg = match tokio::time::timeout(IDLE_RECONNECT, read.next()).await {
            Ok(m) => m,
            // Nothing at all (not even a server ping) for a long time: the
            // connection may be dead without us being told. Reconnect quietly.
            Err(_) => return dropped(authed, format!("no traffic for {} min", IDLE_RECONNECT.as_secs() / 60)),
        };
        let lived = || format!(" after {} s", opened.elapsed().as_secs());
        match msg {
            None => return dropped(authed, format!("connection closed{}", lived())),
            Some(Err(e)) => return dropped(authed, format!("{}{}", e, lived())),
            Some(Ok(Message::Close(frame))) => {
                // 1013 "Try Again Later": GGG is throttling us; don't reconnect at once
                if frame.as_ref().is_some_and(|f| u16::from(f.code) == 1013) {
                    return Outcome::RateLimited(60);
                }
                let why = frame
                    .map(|f| format!("closed: {} {}", u16::from(f.code), f.reason))
                    .unwrap_or_else(|| "closed".into());
                return dropped(authed, format!("{}{}", why.trim_end(), lived()));
            }
            Some(Ok(Message::Text(t))) => {
                text_count += 1;
                let parsed = parse_server_msg(t.as_str());
                if text_count <= 1 {
                    log_msg("server", t.as_str());
                } else if parsed == ServerMsg::Other {
                    log_msg("unrecognised", t.as_str());
                }
                match parsed {
                ServerMsg::Auth(true) => {
                    authed = true;
                    *authed_once = true;
                    if let Ok(mut m) = LIVE.lock() {
                        if let Some(e) = m.get_mut(id) {
                            e.session = Some(session.to_string());
                        }
                    }
                    *attempt = 0;
                    log(&format!("{}: connected", id));
                    update_status(app, id, "live", None);
                }
                ServerMsg::Auth(false) => return Outcome::Rejected("not logged in".into()),
                ServerMsg::New(ids) if !ids.is_empty() => enqueue(app, id, ids),
                ServerMsg::Error(m) => return Outcome::Fatal(format!("Trade site: {}", m)),
                _ => {}
                }
            }
            Some(Ok(Message::Binary(b))) => log_msg("binary", &format!("{} bytes", b.len())),
            Some(Ok(_)) => {} // ping (answered automatically) / pong
        }
    }
}

/// Poll interval for a live socket running in the browser view
const BROWSER_POLL: Duration = Duration::from_millis(100);

/// The live websocket opened in the cleared browser view (while Cloudflare
/// checks Agora's own requests, see browser_bridge). Messages are polled every
/// 100 ms and handled exactly like a direct connection's.
async fn listen_via_browser(app: &AppHandle, id: &str, url: &str, attempt: &mut u32, authed_once: &mut bool) -> Outcome {
    update_status(app, id, if *attempt == 0 { "connecting" } else { "reconnecting" }, Some("Through the browser view".into()));
    let sock = match browser_bridge::open_socket(url).await {
        Ok(s) => s,
        Err(e) => return Outcome::Dropped(e),
    };
    let opened = std::time::Instant::now();
    let mut authed = false;
    let mut first = true;
    let outcome = loop {
        tokio::time::sleep(BROWSER_POLL).await;
        // Back to direct requests (or the check is needed again): reconnect
        if !browser_bridge::is_active() {
            break Outcome::Dropped("switching connection".into());
        }
        if LIVE.lock().map(|m| !m.contains_key(id)).unwrap_or(true) {
            break Outcome::Dropped("removed".into());
        }
        let poll = match browser_bridge::poll_socket(sock).await {
            Ok(p) => p,
            Err(e) => break dropped(authed, e),
        };
        if poll.gone {
            break dropped(authed, "the browser view reloaded".into());
        }
        let mut ended: Option<Outcome> = None;
        for text in &poll.messages {
            let parsed = parse_server_msg(text);
            if first || parsed == ServerMsg::Other {
                first = false;
                log(&format!("{}: browser-view message: {}", id, text.chars().take(300).collect::<String>()));
            }
            match parsed {
                ServerMsg::Auth(true) => {
                    authed = true;
                    *authed_once = true;
                    *attempt = 0;
                    log(&format!("{}: connected (browser view)", id));
                    update_status(app, id, "live", Some("Through the browser view (Cloudflare is checking Agora's own requests)".into()));
                }
                ServerMsg::Auth(false) => {
                    ended = Some(Outcome::Rejected("not logged in".into()));
                    break;
                }
                ServerMsg::New(ids) if !ids.is_empty() => enqueue(app, id, ids),
                ServerMsg::Error(m) => {
                    ended = Some(Outcome::Fatal(format!("Trade site: {}", m)));
                    break;
                }
                _ => {}
            }
        }
        if let Some(o) = ended {
            break o;
        }
        if let Some(c) = poll.closed {
            if c.code == 1013 {
                break Outcome::RateLimited(60);
            }
            break dropped(authed, format!("closed: {} {} after {} s", c.code, c.reason, opened.elapsed().as_secs()).trim_end().to_string());
        }
    };
    browser_bridge::close_socket(sock).await;
    outcome
}

/// A close before `{"auth": true}` means the session wasn't accepted
fn dropped(authed: bool, why: String) -> Outcome {
    if authed { Outcome::Dropped(why) } else { Outcome::Rejected(why) }
}

/// Queue new listings. The first is fetched AT ONCE (timing matters for
/// sniping); listings arriving while a fetch is in flight are fetched together
/// by the next request, so bursts batch without delaying anything.
fn enqueue(app: &AppHandle, id: &str, ids: Vec<String>) {
    let Some((start, dropped)) = LIVE.lock().ok().and_then(|mut m| {
        m.get_mut(id).map(|e| {
            let dropped = push_newest(&mut e.queue, ids, MAX_QUEUED);
            let start = !e.draining && !e.queue.is_empty();
            if start {
                e.draining = true;
            }
            (start, dropped)
        })
    }) else {
        return;
    };
    if dropped > 0 {
        log(&format!("{}: {} older waiting listings dropped (queue full)", id, dropped));
        update_status(app, id, "live", Some(format!(
            "Listings arrive faster than GGG lets Agora load them (about 20 a minute); {} older ones were skipped to show the newest. Narrow the search to see them all.",
            dropped
        )));
    }
    if start {
        let app = app.clone();
        let id = id.to_string();
        tauri::async_runtime::spawn(async move { drain(app, id).await });
    }
}

async fn drain(app: AppHandle, id: String) {
    loop {
        let batch: Vec<String> = match LIVE.lock() {
            Ok(mut m) => match m.get_mut(&id) {
                Some(e) => {
                    let n = e.queue.len().min(10);
                    let batch: Vec<String> = e.queue.drain(..n).collect();
                    if batch.is_empty() {
                        e.draining = false;
                    }
                    batch
                }
                None => return,
            },
            Err(_) => return,
        };
        if batch.is_empty() {
            return;
        }
        fetch_batch(&app, &id, batch).await;
    }
}

/// Fetch up to 10 new listings (plain ids, or tokens: see `is_token`) and send
/// them to the Live tab.
///
/// Tokens are fetched with `fetch/<token>?query=<search id>`, LOGGED IN.
/// Verified Dec 1 2026; without the session it fails with 400 "Invalid query;
/// Token is invalid". The token doesn't contain the listing id (its claims are
/// `d` (opaque), `exp`, and `iss` = the gzipped query).
///
/// FOREGROUND priority, like a price check: speed matters for live listings
/// (the user's call, Dec 1 2026). The limiter still keeps every request within
/// GGG's limits; background priority (idle-only, 1.5 s gaps, 40% headroom)
/// delayed listings by seconds.
async fn fetch_batch(app: &AppHandle, id: &str, batch: Vec<String>) {
    let Some((query_id, is_poe2, keys, cached_session)) = LIVE.lock().ok().and_then(|m| {
        m.get(id).map(|e| (e.query_id.clone(), e.info.is_poe2, e.searched_keys.clone(), e.session.clone()))
    }) else {
        return;
    };
    let tokens = batch.iter().any(|i| is_token(i));
    let session = match (tokens, cached_session) {
        (false, _) => None,
        (true, Some(s)) => Some(s),
        (true, None) => session_candidates(app).await.into_iter().next(),
    };
    // (Through the browser view its own login goes with the request)
    if tokens && session.is_none() && !browser_bridge::is_active() {
        update_status(app, id, "live", Some("New listings can only be loaded while you're logged in (Trade Site tab).".into()));
        return;
    }
    let fetch = |ids: Vec<String>| {
        let (query_id, keys, session) = (&query_id, &keys, session.as_deref());
        async move { trade_api::fetch_items_as(query_id, &ids, is_poe2, keys, session, None).await }
    };

    let mut items = Vec::new();
    let mut error: Option<String> = None;
    let batch_len = batch.len();
    let mut expired = 0usize;
    let mut failed = 0usize;
    // Tokens one at a time (GGG takes one per request), each checked for expiry first
    let one_by_one = tokens && TOKEN_BATCH.load(Ordering::Relaxed) == 2;
    if !one_by_one {
        match fetch(batch.clone()).await {
            Ok(found) => {
                if tokens && batch_len > 1 && TOKEN_BATCH.swap(1, Ordering::Relaxed) == 0 {
                    log(&format!("{}: several tokens per fetch works ({} tokens)", id, batch_len));
                }
                items = found;
            }
            // First multi-token fetch rejected: the API takes one token per request
            Err(e) if tokens && batch_len > 1 && TOKEN_BATCH.load(Ordering::Relaxed) == 0 && e.contains("error 400") => {
                TOKEN_BATCH.store(2, Ordering::Relaxed);
                log(&format!("{}: one token per fetch only ({})", id, e.chars().take(200).collect::<String>()));
                return Box::pin(fetch_batch(app, id, batch)).await;
            }
            Err(e) => error = Some(e),
        }
    } else {
        for t in batch {
            // Expired while it waited: skip it rather than spend a request on a 400
            if token_expiry(&t).is_some_and(|exp| exp <= now_secs()) {
                expired += 1;
                continue;
            }
            match fetch(vec![t]).await {
                Ok(found) => items.extend(found),
                Err(e) => {
                    failed += 1;
                    let stop = e.contains("Rate limited");
                    error = Some(e);
                    if stop {
                        break;
                    }
                }
            }
        }
    }

    if !items.is_empty() {
        let info = LIVE.lock().ok().and_then(|mut m| {
            m.get_mut(id).map(|e| {
                e.info.item_count = e.info.item_count.saturating_add(items.len() as u32);
                e.info.clone()
            })
        });
        let Some(info) = info else { return }; // removed meanwhile
        let _ = app.emit_to("main", "live-search-items", LiveItemsEvent { search_id: id.to_string(), items });
        let _ = app.emit_to("main", "live-search-status", &info);
    }
    if expired > 0 {
        log(&format!("{}: {} listing(s) expired while waiting (fetch limit)", id, expired));
        let still_live = LIVE.lock().ok().and_then(|m| m.get(id).map(|en| en.info.status == "live")).unwrap_or(false);
        if still_live {
            update_status(app, id, "live", Some(format!(
                "{} listing(s) expired before they could be loaded: they arrive faster than GGG lets Agora load them (about 20 a minute). Narrow the search to see them all.",
                expired
            )));
        }
    }
    if let Some(e) = error {
        // The count that failed (a whole batch, or the single fetches that did)
        let n = if failed > 0 { failed } else { batch_len };
        log(&format!("{}: fetching {} new listing(s) failed: {}", id, n, e));
        let still_live = LIVE.lock().ok().and_then(|m| m.get(id).map(|en| en.info.status == "live")).unwrap_or(false);
        if still_live {
            update_status(app, id, "live", Some(format!("Couldn't load {} new listing(s): {}", n, e)));
        }
    }
}

/// A background re-check waits at most this long for the limiter
const RECHECK_MAX_WAIT_MS: u64 = 30_000;

/// Re-check listings in a live search's feed: still listed (current price,
/// fresh hideout token) or gone (the API answers `null` for a sold or delisted
/// listing). Fetched by listing id (the `query=` parameter isn't checked
/// against the listing: verified Dec 1 2026), LOGGED IN when a session is
/// known, so the hideout token comes back for Purchase.
///
/// `background`: the feed's automatic check. Idle-only priority with headroom
/// (`send_limited_background`), never delaying a price check or a new live
/// listing; refuses instead of waiting more than 30 s. A Refresh click runs at
/// normal priority.
pub async fn refresh(app: &AppHandle, id: &str, ids: Vec<String>, background: bool) -> Result<trade_api::ListingRefresh, String> {
    trade_api::valid_listing_ids(&ids)?;
    let (query_id, is_poe2, keys, cached) = LIVE
        .lock()
        .ok()
        .and_then(|m| m.get(id).map(|e| (e.query_id.clone(), e.info.is_poe2, e.searched_keys.clone(), e.session.clone())))
        .ok_or("This live search was removed")?;
    let session = match cached {
        Some(s) => Some(s),
        None => session_candidates(app).await.into_iter().next(),
    };
    let removed = {
        let id = id.to_string();
        move || LIVE.lock().map(|m| !m.contains_key(&id)).unwrap_or(true)
    };
    let on_wait = |_ms: u64| {};
    let bg = rate_limit_service::BackgroundOptions { max_wait_ms: RECHECK_MAX_WAIT_MS, cancelled: &removed, on_wait: &on_wait };
    let result = trade_api::fetch_items_checked(&query_id, &ids, is_poe2, &keys, session.as_deref(), background.then_some(&bg)).await;
    if let Ok(r) = &result {
        if !r.gone.is_empty() {
            log(&format!("{}: {} of {} checked listing(s) gone{}", id, r.gone.len(), ids.len(), if background { " (background check)" } else { "" }));
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_live_search_uses_its_query_as_the_id() {
        let q = serde_json::json!({"status": {"option": "securable"}, "filters": {"type_filters": {"filters": {"category": {"option": "accessory.ring"}}}}});
        let id = inline_query_id(&q).expect("a small query is its own id");
        assert!(id.starts_with("H4sI"));
        assert_eq!(crate::services::saved_search_service::decode_query_id(&id).unwrap(), q);
        // Too large for URLs: a search gives the id instead
        let big: Vec<serde_json::Value> = (0..400).map(|i| serde_json::json!({"id": format!("explicit.stat_{}", 1_000_000_007u64 * i % 4_294_967_291), "value": {"min": i}})).collect();
        assert!(inline_query_id(&serde_json::json!({"stats": [{"type": "count", "filters": big}]})).is_none());
    }

    #[test]
    fn token_expiry_is_read_from_the_claims() {
        use base64::Engine;
        let enc = |v: &str| base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(v);
        let token = format!("{}.{}.sig", enc(r#"{"alg":"HS256"}"#), enc(r#"{"d":"x","exp":1796948300,"iss":"q"}"#));
        assert_eq!(token_expiry(&token), Some(1796948300));
        assert_eq!(token_expiry("not.a-token.at-all"), None);
        assert_eq!(token_expiry("a1b2c3"), None);
    }

    #[test]
    fn a_full_queue_keeps_the_newest_listings() {
        let mut q: Vec<String> = (0..38).map(|i| format!("old{i}")).collect();
        let dropped = push_newest(&mut q, vec!["new1".into(), "new2".into(), "new3".into(), "new4".into()], 40);
        assert_eq!(dropped, 2);
        assert_eq!(q.len(), 40);
        assert_eq!(q.first().map(String::as_str), Some("old2"));
        assert_eq!(q.last().map(String::as_str), Some("new4"));
        let mut q = Vec::new();
        assert_eq!(push_newest(&mut q, vec!["a".into()], 40), 0);
    }

    #[tokio::test]
    async fn a_slow_server_is_waited_for() {
        let ms = Duration::from_millis;
        let run = |takes: u64| async move {
            let mut told = false;
            let out = with_slow_notice(async { tokio::time::sleep(ms(takes)).await; 7 }, ms(100), ms(600), || told = true).await;
            (out, told)
        };
        let (quick, slow, never) = tokio::join!(run(1), run(250), run(5000));
        assert_eq!(quick, (Some(7), false));
        assert_eq!(slow, (Some(7), true), "still connects, and says why it waits");
        assert_eq!(never, (None, true));
    }

    #[test]
    fn live_urls() {
        assert_eq!(
            live_url(true, "poe2/Rise of the Abyssal", "abc123"),
            "wss://www.pathofexile.com/api/trade2/live/poe2/Rise%20of%20the%20Abyssal/abc123"
        );
        assert_eq!(live_url(false, "Standard", "Xy9"), "wss://www.pathofexile.com/api/trade/live/Standard/Xy9");
    }

    #[test]
    fn server_messages() {
        assert_eq!(parse_server_msg(r#"{"auth":true}"#), ServerMsg::Auth(true));
        assert_eq!(parse_server_msg(r#"{"auth":false}"#), ServerMsg::Auth(false));
        assert_eq!(
            parse_server_msg(r#"{"new":["a1b2","c3d4","../x","a b","",5]}"#),
            ServerMsg::New(vec!["a1b2".into(), "c3d4".into()])
        );
        assert_eq!(parse_server_msg(r#"{"error":{"code":6,"message":"Too many"}}"#), ServerMsg::Error("Too many".into()));
        assert_eq!(parse_server_msg(r#"{"result":"eyJhbGc.eyJzdWI.sig-_x"}"#), ServerMsg::New(vec!["eyJhbGc.eyJzdWI.sig-_x".into()]));
        assert_eq!(parse_server_msg(r#"{"result":["a1","b2"]}"#), ServerMsg::New(vec!["a1".into(), "b2".into()]));
        assert_eq!(parse_server_msg("not json"), ServerMsg::Other);
    }

    #[test]
    fn handshake_statuses() {
        assert_eq!(classify_handshake(429, Some(120)), Outcome::RateLimited(120));
        assert_eq!(classify_handshake(429, None), Outcome::RateLimited(60));
        assert!(matches!(classify_handshake(401, None), Outcome::Rejected(_)));
        assert_eq!(classify_handshake(404, None), Outcome::QueryGone);
        assert!(matches!(classify_handshake(502, None), Outcome::Dropped(_)));
    }

    #[test]
    fn tokens_and_ids() {
        assert!(is_token("eyJ0eXAi.eyJpc3Mi.sig-_x"));
        assert!(!is_token("0a1b2c3d"));
    }

    #[test]
    fn cloudflare_challenge_is_recognised() {
        assert!(rate_limit_service::is_challenge_header(Some("challenge")));
        assert!(rate_limit_service::is_challenge_header(Some(" Challenge ")));
        assert!(!rate_limit_service::is_challenge_header(Some("block")));
        assert!(!rate_limit_service::is_challenge_header(None));
    }

    #[test]
    fn backoff_grows_and_caps() {
        assert_eq!(backoff_secs(1), 2);
        assert_eq!(backoff_secs(2), 4);
        assert_eq!(backoff_secs(3), 8);
        assert_eq!(backoff_secs(8), 60);
    }

    #[test]
    fn same_query_same_request() {
        let q = serde_json::json!({"status": {"option": "securable"}});
        assert_eq!(request_for(&q), request_for(&q.clone()));
    }
}
