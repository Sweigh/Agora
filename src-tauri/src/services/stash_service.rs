// Stash Tab Service - Fetches stash tabs via POESESSID cookie authentication
// with the character-window/get-stash-items endpoint.
// Analyzes item mod tiers and provides auto-polling with in-memory caching.

use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use tokio::sync::RwLock;

use super::config_service;
use super::{filter_service, trade_api, stat_tier_service, base_service};
use super::poe2_listings_service::{lines_of, ParsedMod};
use crate::parser::ItemFlag;

/// Tier-analysis debug log (size-capped — it used to grow forever).
fn stash_log(message: &str) {
    if cfg!(test) {
        return;
    }
    let appdata = std::env::var("APPDATA").unwrap_or_default();
    let path = std::path::PathBuf::from(&appdata).join("Agora").join("stash_tier_log.txt");
    let ts = chrono::Local::now().format("%H:%M:%S%.3f");
    super::fs_util::append_capped_log(&path, &format!("[{}] {}", ts, message));
}

// ============================================================
// API Response Types (from character-window/get-stash-items)
// ============================================================

/// Response from get-stash-items with tabs=1
#[derive(Debug, Clone, Deserialize)]
pub struct CharWindowStashResponse {
    #[allow(dead_code)]
    #[serde(rename = "numTabs", default)]
    pub num_tabs: u32,
    #[serde(default)]
    pub tabs: Option<Vec<CharWindowTab>>,
    #[serde(default)]
    pub items: Vec<CharWindowItem>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CharWindowTab {
    pub n: String,       // tab name
    pub i: u32,          // tab index (0-based)
    #[serde(default)]
    pub id: String,      // tab id
    #[serde(rename = "type", default)]
    pub tab_type: String,
    pub hidden: Option<bool>,
    pub children: Option<Vec<CharWindowTab>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CharWindowItem {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(rename = "typeLine", default)]
    pub type_line: String,
    #[serde(rename = "baseType", default)]
    pub base_type: String,
    #[serde(rename = "frameType", default)]
    pub frame_type: u32, // 0=Normal, 1=Magic, 2=Rare, 3=Unique
    pub ilvl: Option<i32>,
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    pub identified: bool,
    /// Explicit / crafted / fractured: parsed whole (`mod_entries`), so GGG's
    /// tier and prefix / suffix come with the text when the records carry them
    #[serde(rename = "explicitMods", default, deserialize_with = "mod_entries")]
    pub(crate) explicit_mods: Vec<ParsedMod>,
    #[serde(rename = "implicitMods", default, deserialize_with = "mod_lines")]
    pub implicit_mods: Vec<String>,
    #[serde(rename = "craftedMods", default, deserialize_with = "mod_entries")]
    pub(crate) crafted_mods: Vec<ParsedMod>,
    #[serde(rename = "fracturedMods", default, deserialize_with = "mod_entries")]
    pub(crate) fractured_mods: Vec<ParsedMod>,
    /// Unrevealed (veiled) mods take an affix slot of unknown side
    #[serde(rename = "veiledMods", default)]
    pub veiled_mods: Option<Vec<serde_json::Value>>,
    #[serde(default)]
    pub w: u32,
    #[serde(default)]
    pub h: u32,
    /// Stackable items (currency, fragments...)
    #[serde(rename = "stackSize", default)]
    pub stack_size: Option<u32>,
}

/// A list of mod lines: plain strings (the old format) or objects with a
/// `description` (the format GGG moved PoE1 stash items to by Dec 2026, like
/// PoE2's trade fetch: "invalid type: map, expected a string" skipped every
/// item with mods). Markup ("[EnergyShield|Energy Shield]") is stripped; an
/// object without a description is dropped and its keys logged once.
fn mod_lines<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    let values: Option<Vec<serde_json::Value>> = Option::deserialize(d)?;
    Ok(values.unwrap_or_default().into_iter().filter_map(mod_line_text).collect())
}

/// Mod entries in either form, parsed like PoE2's (`poe2_listings_service::
/// parse_mod_entry`: text, GGG's tier "P1" / "S3", affix names). The first
/// record's shape is logged once per session (keys and the tier format, no
/// item text), to see what GGG sends.
fn mod_entries<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<ParsedMod>, D::Error> {
    let values: Option<Vec<serde_json::Value>> = Option::deserialize(d)?;
    let values = values.unwrap_or_default();
    static LOGGED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if let Some(obj) = values.iter().find_map(|v| v.as_object()) {
        if !LOGGED.swap(true, std::sync::atomic::Ordering::Relaxed) {
            let keys: Vec<&String> = obj.keys().collect();
            let first = obj.get("mods").and_then(|m| m.as_array()).and_then(|a| a.first());
            let mod_keys: Vec<String> = first.and_then(|m| m.as_object()).map(|m| m.keys().cloned().collect()).unwrap_or_default();
            let tier = first.and_then(|m| m.get("tier")).map(|t| t.to_string()).unwrap_or_else(|| "none".into());
            stash_log(&format!("Mod record shape: keys {:?}; mods[0] keys {:?}; tier {}", keys, mod_keys, tier));
        }
    }
    Ok(values.iter().filter_map(super::poe2_listings_service::parse_mod_entry).collect())
}

/// Prefixes and suffixes an item uses, counted from GGG's own data
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AffixCount {
    pub prefixes: u32,
    pub suffixes: u32,
}

/// The item's prefixes and suffixes (explicit, crafted and fractured mods),
/// each affix once (a hybrid feeds two lines; one line can have two affixes).
/// None unless every mod says its side: plain-text mods, a record without a
/// tier, an unnamed source or unrevealed mods make the count unknown.
fn count_affixes(lists: &[&[ParsedMod]], veiled: bool) -> Option<AffixCount> {
    if veiled {
        return None;
    }
    let mut seen: HashSet<(char, String)> = HashSet::new();
    let mut count = AffixCount { prefixes: 0, suffixes: 0 };
    for m in lists.iter().flat_map(|l| l.iter()) {
        if m.sources.is_empty() {
            return None;
        }
        for (name, _, side) in &m.sources {
            let (Some(side), Some(name)) = (side, name) else { return None };
            if seen.insert((*side, name.clone())) {
                if *side == 'P' { count.prefixes += 1 } else { count.suffixes += 1 }
            }
        }
    }
    Some(count)
}

fn mod_line_text(v: serde_json::Value) -> Option<String> {
    match v {
        serde_json::Value::String(s) => Some(s),
        serde_json::Value::Object(map) => {
            let text = map.get("description").or_else(|| map.get("text")).and_then(|t| t.as_str());
            match text {
                Some(t) => Some(super::poe2_listings_service::strip_markup(t)),
                None => {
                    static LOGGED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
                    if !LOGGED.swap(true, std::sync::atomic::Ordering::Relaxed) {
                        let keys: Vec<&String> = map.keys().collect();
                        stash_log(&format!("A mod line object without a description (keys: {:?})", keys));
                    }
                    None
                }
            }
        }
        _ => None,
    }
}

// ============================================================
// Frontend Types (sent to UI)
// ============================================================

#[derive(Debug, Clone, Serialize)]
pub struct StashTab {
    pub id: String,
    pub name: String,
    pub tab_type: String,
    pub index: u32,
    pub children: Option<Vec<StashTab>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StashItem {
    pub id: String,
    pub name: String,
    pub type_line: String,
    pub base_type: String,
    pub rarity: Option<String>,
    pub ilvl: i32,
    pub icon: String,
    pub identified: bool,
    pub explicit_mods: Vec<String>,
    pub implicit_mods: Vec<String>,
    pub crafted_mods: Vec<String>,
    pub fractured_mods: Vec<String>,
    pub w: u32,
    pub h: u32,
    pub mod_tiers: Vec<ModTierResult>,
    pub tier_score: u32,
    pub tab_id: String,
    pub tab_name: String,
    /// Equipment slot from the base type (`base_service::get_item_tag`: "ring",
    /// "body_armour", "sword", "jewel" …; "" = unknown). Older caches lack it:
    /// re-derived on load (`with_slot`).
    #[serde(default)]
    pub slot: String,
    /// Prefixes / suffixes used, from GGG's data (None: unknown, see `count_affixes`)
    #[serde(default)]
    pub affixes: Option<AffixCount>,
    /// `ANALYSIS_VERSION` of the analysis in `mod_tiers` (0 = before versions):
    /// a scan redoes older ones
    #[serde(default)]
    pub analysis: u32,
    /// Has unrevealed (veiled) mods: they take a slot of unknown side
    #[serde(skip)]
    pub(crate) veiled: bool,
    /// GGG's records of the explicit mods (tiers, sides), for `analyze_item_tiers`;
    /// not cached: the analysis keeps what it needs in `mod_tiers`
    #[serde(skip)]
    pub(crate) explicit_api: Vec<ParsedMod>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModTierResult {
    pub mod_text: String,
    pub stat_id: Option<String>,
    pub tier: Option<i32>,
    pub values: Vec<f64>,
    pub mod_group: Option<String>,
    pub min: Option<i32>,
    pub max: Option<i32>,
    /// "prefix" / "suffix" when GGG says (its "P1" / "S3"); None = unknown
    #[serde(default)]
    pub affix: Option<String>,
}

// ============================================================
// In-memory cache
// ============================================================

/// Cached items per tab: tab_id -> (tab_name, items keyed by `tier_cache_key`).
/// The key is item id + a fingerprint of its mod lines: PoE item ids survive
/// crafting, so an id-only key kept showing the pre-craft tier analysis.
static STASH_CACHE: Lazy<Arc<RwLock<HashMap<String, (String, HashMap<String, StashItem>)>>>> =
    Lazy::new(|| Arc::new(RwLock::new(HashMap::new())));

/// Current tab positions, per league (lowercased): tab_id -> (index, name).
/// Refreshed from every `tabs=1` response (the tab list call AND every item
/// fetch), so a tab reordered in game is fetched by its current index.
static TAB_INDEX: Lazy<Arc<RwLock<HashMap<String, HashMap<String, (u32, String)>>>>> =
    Lazy::new(|| Arc::new(RwLock::new(HashMap::new())));

// ============================================================
// Conversion helpers
// ============================================================

impl From<&CharWindowTab> for StashTab {
    fn from(api: &CharWindowTab) -> Self {
        StashTab {
            id: api.id.clone(),
            name: api.n.clone(),
            tab_type: api.tab_type.clone(),
            index: api.i,
            children: api.children.as_ref().map(|c| c.iter().map(StashTab::from).collect()),
        }
    }
}

fn frame_type_to_rarity(frame_type: u32) -> Option<String> {
    match frame_type {
        0 => Some("Normal".to_string()),
        1 => Some("Magic".to_string()),
        2 => Some("Rare".to_string()),
        3 => Some("Unique".to_string()),
        _ => None,
    }
}

/// 64-bit FNV-1a over the fields that determine an item's tier analysis.
/// Stable across Rust versions (unlike DefaultHasher), so keys rebuilt from
/// StashCache.json always match.
fn mods_fingerprint(lists: [&[String]; 4], ilvl: i32, base_type: &str) -> u64 {
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;
    let mut h = OFFSET;
    let mut feed = |bytes: &[u8]| {
        for &b in bytes {
            h ^= b as u64;
            h = h.wrapping_mul(PRIME);
        }
    };
    for list in lists {
        for line in list {
            feed(line.as_bytes());
            feed(&[0x1F]); // unit separator between lines
        }
        feed(&[0x1E]); // record separator between lists
    }
    feed(&ilvl.to_le_bytes());
    feed(base_type.as_bytes());
    h
}

/// Cache key for a stash item's tier analysis: id + mod fingerprint.
fn tier_cache_key(item: &StashItem) -> String {
    let fp = mods_fingerprint(
        [&item.explicit_mods, &item.implicit_mods, &item.crafted_mods, &item.fractured_mods],
        item.ilvl,
        &item.base_type,
    );
    format!("{}#{:016x}", item.id, fp)
}

/// Find a tab by id in a (possibly nested) tab list. Returns (index, name).
fn find_tab_by_id(tabs: &[CharWindowTab], tab_id: &str) -> Option<(u32, String)> {
    for tab in tabs {
        if tab.id == tab_id {
            return Some((tab.i, tab.n.clone()));
        }
        if let Some(children) = &tab.children {
            if let Some(found) = find_tab_by_id(children, tab_id) {
                return Some(found);
            }
        }
    }
    None
}

/// Flatten a (possibly nested) tab list into tab_id -> (index, name).
fn build_tab_index(tabs: &[CharWindowTab]) -> HashMap<String, (u32, String)> {
    fn walk(tabs: &[CharWindowTab], map: &mut HashMap<String, (u32, String)>) {
        for tab in tabs {
            if !tab.id.is_empty() {
                map.insert(tab.id.clone(), (tab.i, tab.n.clone()));
            }
            if let Some(children) = &tab.children {
                walk(children, map);
            }
        }
    }
    let mut map = HashMap::new();
    walk(tabs, &mut map);
    map
}

async fn update_tab_index(league: &str, tabs: &[CharWindowTab]) {
    let map = build_tab_index(tabs);
    TAB_INDEX.write().await.insert(league.to_lowercase(), map);
}

async fn lookup_tab_index(league: &str, tab_id: &str) -> Option<u32> {
    TAB_INDEX
        .read()
        .await
        .get(&league.to_lowercase())
        .and_then(|m| m.get(tab_id))
        .map(|(i, _)| *i)
}

fn is_analyzable_item(item: &CharWindowItem) -> bool {
    // Only analyze identified rare items, and only gear and jewels
    item.frame_type == 2 && item.identified && !item.explicit_mods.is_empty() && !is_non_gear_base(&item.base_type)
}

/// Rare items that aren't gear: maps (their mods make a map harder to run, not
/// more valuable: the Mods view handles them), Heist contracts / blueprints,
/// Expedition logbooks, invitations. Only for bases with no gear slot.
fn is_non_gear_base(base_type: &str) -> bool {
    if base_service::get_item_tag(base_type).is_some() {
        return false;
    }
    let b = base_type.trim();
    b.ends_with(" Map")
        || b == "Map"
        || b.starts_with("Map (")
        || b.contains(" Map (")
        || b.starts_with("Contract")
        || b.starts_with("Blueprint")
        || b.ends_with("Logbook")
        || b.ends_with("Invitation")
}

/// The item with its `slot` filled in (from the base type)
fn with_slot(mut item: StashItem) -> StashItem {
    if item.slot.is_empty() {
        item.slot = base_service::get_item_tag(&item.base_type).unwrap_or_default();
    }
    item
}

fn convert_api_item(api: &CharWindowItem, tab_id: &str, tab_name: &str) -> StashItem {
    StashItem {
        id: api.id.clone(),
        name: api.name.clone(),
        type_line: api.type_line.clone(),
        base_type: api.base_type.clone(),
        rarity: frame_type_to_rarity(api.frame_type),
        ilvl: api.ilvl.unwrap_or(0),
        icon: api.icon.clone(),
        identified: api.identified,
        explicit_mods: lines_of(&api.explicit_mods),
        implicit_mods: api.implicit_mods.clone(),
        crafted_mods: lines_of(&api.crafted_mods),
        fractured_mods: lines_of(&api.fractured_mods),
        w: api.w,
        h: api.h,
        mod_tiers: Vec::new(),
        tier_score: 0,
        tab_id: tab_id.to_string(),
        tab_name: tab_name.to_string(),
        slot: base_service::get_item_tag(&api.base_type).unwrap_or_default(),
        analysis: 0,
        affixes: count_affixes(
            &[&api.explicit_mods, &api.crafted_mods, &api.fractured_mods],
            api.veiled_mods.as_ref().is_some_and(|v| !v.is_empty()),
        ),
        explicit_api: api.explicit_mods.clone(),
        veiled: api.veiled_mods.as_ref().is_some_and(|v| !v.is_empty()),
    }
}

// ============================================================
// Direct HTTP fetch using POESESSID cookie
// ============================================================

/// Build the POESESSID cookie header. It is set per request on the shared
/// client (which has no cookie store and no default auth headers), and marked
/// sensitive to keep it out of Debug output / logs.
pub(crate) fn session_cookie(session_id: &str) -> Result<reqwest::header::HeaderValue, String> {
    let mut cookie_header = reqwest::header::HeaderValue::from_str(&format!("POESESSID={}", session_id))
        .map_err(|e| format!("Invalid session ID: {}", e))?;
    cookie_header.set_sensitive(true);
    Ok(cookie_header)
}

/// Send a GET to the character-window stash endpoint through the rate limiter.
/// acquire_slot(StashFetch) -> HTTP -> record_response (or clear_in_flight on
/// network error). On 429, triggers the emergency stop and returns an Err
/// starting with "Rate limited" so the frontend can stop scanning.
/// Every exit path releases the StashFetch in-flight flag.
async fn send_stash_request(
    cookie: &reqwest::header::HeaderValue,
    url: &str,
) -> Result<reqwest::Response, String> {
    use super::rate_limit_service::{self, EndpointType};

    rate_limit_service::acquire_slot(EndpointType::StashFetch).await?;

    let request = super::http::client()
        .get(url)
        .header(reqwest::header::COOKIE, cookie.clone());
    let response = match request.send().await {
        Ok(resp) => resp,
        Err(e) => {
            rate_limit_service::clear_in_flight(EndpointType::StashFetch).await;
            return Err(format!("HTTP request failed: {}", e));
        }
    };

    rate_limit_service::record_response(EndpointType::StashFetch, &response).await;

    if response.status().as_u16() == 429 {
        let retry_after = response.headers()
            .get("Retry-After")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(60);
        rate_limit_service::handle_rate_limited(EndpointType::StashFetch, retry_after).await;
        return Err(format!(
            "Rate limited (429) by stash API. Please wait {}s before scanning again.",
            retry_after
        ));
    }

    Ok(response)
}

/// The prefix of every "this session can't read the stash" error (the Stash
/// view opens its session form on it and stops a scan)
const SESSION_REFUSED: &str = "Session expired or invalid";

/// Where a session came from, for the error message
#[derive(Clone, Copy, PartialEq, Debug)]
enum SessionSource {
    TradeSite,
    Saved,
}

/// The sessions to read the stash with (`poe_session`): the Trade Site login
/// first, then the saved POESESSID, the one that worked last time ahead of both
/// (so a Trade Site login of another account costs one refused request, once)
fn stash_sessions(app: &tauri::AppHandle) -> Vec<(String, SessionSource)> {
    let mut out: Vec<(String, SessionSource)> = Vec::new();
    if let Some(s) = super::poe_session::trade_site_session(app) {
        out.push((s, SessionSource::TradeSite));
    }
    if let Some(s) = config_service::get_poe_session_id() {
        let s = s.trim().to_string();
        if !s.is_empty() && !out.iter().any(|(v, _)| *v == s) {
            out.push((s, SessionSource::Saved));
        }
    }
    let last = LAST_GOOD_SESSION.lock().ok().and_then(|g| g.clone());
    if let Some(last) = last {
        if let Some(i) = out.iter().position(|(v, _)| *v == last) {
            let good = out.remove(i);
            out.insert(0, good);
        }
    }
    out
}

/// The session that last read the stash (memory only; never written anywhere)
static LAST_GOOD_SESSION: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// The error when no session reads `account`'s stash
fn session_error(account: &str, tried: &[SessionSource]) -> String {
    let has = |s| tried.contains(&s);
    match (has(SessionSource::TradeSite), has(SessionSource::Saved)) {
        (false, false) => "Not signed in: sign in on the Trade Site tab, or paste a POESESSID.".to_string(),
        (true, true) => format!(
            "{}: neither your Trade Site login nor the saved POESESSID can read {}'s stash.",
            SESSION_REFUSED, account
        ),
        (true, false) => format!("{}: your Trade Site login can't read {}'s stash.", SESSION_REFUSED, account),
        (false, true) => format!("{}: the saved POESESSID can't read {}'s stash.", SESSION_REFUSED, account),
    }
}

/// One stash page with the first session pathofexile.com accepts (`stash_sessions`).
/// A refused session (403) costs one request; any other error ends the attempt.
async fn get_stash_page_any(
    app: &tauri::AppHandle,
    league: &str,
    account: &str,
    tab_index: u32,
) -> Result<CharWindowStashResponse, String> {
    let sessions = stash_sessions(app);
    let mut tried: Vec<SessionSource> = Vec::new();
    for (sid, source) in &sessions {
        let cookie = session_cookie(sid)?;
        match get_stash_page(&cookie, league, account, tab_index).await {
            Err(e) if e.starts_with(SESSION_REFUSED) => {
                stash_log(&format!("{:?} session refused (403) for the stash", source));
                tried.push(*source);
            }
            Ok(data) => {
                if let Ok(mut g) = LAST_GOOD_SESSION.lock() {
                    *g = Some(sid.clone());
                }
                return Ok(data);
            }
            Err(e) => return Err(e),
        }
    }
    Err(session_error(account, &tried))
}

fn stash_account() -> Result<String, String> {
    config_service::get_poe_account_name()
        .map(|a| a.trim().to_string())
        .filter(|a| !a.is_empty())
        .ok_or_else(|| "No account name configured: enter it in the Stash view.".to_string())
}

/// Fetch the stash tab list (character-window API, `tabs=1` on the first tab),
/// with the Trade Site login or the saved POESESSID (`get_stash_page_any`).
pub async fn fetch_tabs(app: &tauri::AppHandle, league: &str) -> Result<Vec<StashTab>, String> {
    let account = stash_account()?;
    println!("[StashService] Fetching tab list (league {})", league);
    let data = get_stash_page_any(app, league, &account, 0).await?;

    let tabs = data.tabs.unwrap_or_default();
    update_tab_index(league, &tabs).await;
    let result: Vec<StashTab> = tabs.iter()
        .filter(|t| !t.hidden.unwrap_or(false))
        .map(StashTab::from)
        .collect();

    println!("[StashService] Loaded {} tabs", result.len());
    Ok(result)
}

/// GET one stash tab (with `tabs=1`, so the response also carries the current
/// tab list) and parse it.
async fn get_stash_page(
    cookie: &reqwest::header::HeaderValue,
    league: &str,
    account: &str,
    tab_index: u32,
) -> Result<CharWindowStashResponse, String> {
    let url = format!(
        "https://www.pathofexile.com/character-window/get-stash-items?league={}&tabs=1&tabIndex={}&accountName={}",
        urlencoding::encode(league),
        tab_index,
        urlencoding::encode(account)
    );

    let response = send_stash_request(cookie, &url).await?;

    let status = response.status();
    if !status.is_success() {
        let body = response.text().await.unwrap_or_default();
        if status.as_u16() == 403 {
            return Err(format!("{}.", SESSION_REFUSED));
        }
        return Err(format!("HTTP {}: {}", status.as_u16(), body));
    }

    // Redirected off the stash endpoint (e.g. to the login page): this session
    // isn't accepted here, so the next candidate is tried
    let final_path = response.url().path().to_string();
    if !final_path.starts_with("/character-window/") {
        stash_log(&format!("Stash request redirected to {} (session not accepted)", final_path));
        return Err(format!("{}.", SESSION_REFUSED));
    }

    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    let body = response.text().await.map_err(|e| format!("Couldn't read the stash data: {}", e))?;
    parse_stash_page(&body).map_err(|e| {
        // The start of the answer goes to the local log (never the session id:
        // it's only in the request), to see what pathofexile.com sent instead
        let start: String = body.chars().take(400).collect::<String>().replace(['\r', '\n'], " ");
        stash_log(&format!(
            "Unreadable stash answer (HTTP {}, {}, {} bytes): {} | starts: {}",
            status.as_u16(), content_type, body.len(), e, start
        ));
        if body.trim_start().starts_with('<') {
            "pathofexile.com answered with a web page instead of stash data. Try Load Tabs again; \
             if it keeps happening, open the Trade Site tab once (a browser check or sign-in page may be waiting)."
                .to_string()
        } else {
            format!("Couldn't read the stash data ({}). Details: %APPDATA%\\Agora\\stash_tier_log.txt", e)
        }
    })
}

/// "string", "object", "array of object" … (for the log)
fn json_kind(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::Null => "null".into(),
        serde_json::Value::Bool(_) => "bool".into(),
        serde_json::Value::Number(_) => "number".into(),
        serde_json::Value::String(_) => "string".into(),
        serde_json::Value::Object(_) => "object".into(),
        serde_json::Value::Array(a) => format!("array of {}", a.first().map(json_kind).unwrap_or_else(|| "nothing".into())),
    }
}

/// Parses a get-stash-items answer. Lenient where GGG can add shapes: an item
/// or tab that doesn't fit the expected fields is skipped (and logged), not a
/// reason to lose the whole tab; only a body that isn't that JSON object fails.
fn parse_stash_page(body: &str) -> Result<CharWindowStashResponse, String> {
    #[derive(Deserialize)]
    struct Raw {
        #[serde(rename = "numTabs", default)]
        num_tabs: serde_json::Value,
        #[serde(default)]
        tabs: Option<Vec<serde_json::Value>>,
        #[serde(default)]
        items: Vec<serde_json::Value>,
    }
    let raw: Raw = serde_json::from_str(body).map_err(|e| e.to_string())?;
    let mut skipped_items = 0usize;
    let items: Vec<CharWindowItem> = raw
        .items
        .into_iter()
        .filter_map(|v| match serde_json::from_value::<CharWindowItem>(v.clone()) {
            Ok(item) => Some(item),
            Err(e) => {
                if skipped_items == 0 {
                    // serde doesn't say which field: list the item's fields and their kinds
                    let shape: Vec<String> = v
                        .as_object()
                        .map(|m| m.iter().map(|(k, val)| format!("{}:{}", k, json_kind(val))).collect())
                        .unwrap_or_default();
                    stash_log(&format!("Skipped a stash item that doesn't fit: {} | fields: {}", e, shape.join(", ")));
                }
                skipped_items += 1;
                None
            }
        })
        .collect();
    if skipped_items > 1 {
        stash_log(&format!("Skipped {} stash items that don't fit", skipped_items));
    }
    let tabs = raw.tabs.map(|tabs| {
        tabs.into_iter()
            .filter_map(|v| match serde_json::from_value::<CharWindowTab>(v) {
                Ok(tab) => Some(tab),
                Err(e) => {
                    stash_log(&format!("Skipped a stash tab that doesn't fit: {}", e));
                    None
                }
            })
            .collect()
    });
    Ok(CharWindowStashResponse {
        num_tabs: raw.num_tabs.as_u64().unwrap_or(0) as u32,
        tabs,
        items,
    })
}

/// Fetch items from a specific stash tab using character-window API.
///
/// `tab_index` from the frontend may be stale (tabs reordered in game since the
/// tab list was loaded). The index is resolved from `tab_id` via TAB_INDEX, and
/// every response's tab list (`tabs=1`) is checked: if the tab at the requested
/// index is not `tab_id`, the request is repeated once with the current index.
/// Otherwise the wrong tab's items were stored under `tab_id` and the `retain`
/// below wiped the real ones. Normal case: still one request per tab.
/// One stack in a stash tab (portfolio valuation)
#[derive(Debug, Clone, Serialize)]
pub struct StashStack {
    pub type_line: String,
    pub stack_size: u32,
}

/// Every stackable item of one tab (PoE1 currency / fragment tabs), summed per
/// type: the portfolio values them with the currency prices. One stash request.
pub async fn fetch_tab_stacks(app: &tauri::AppHandle, league: &str, tab_index: u32, tab_id: &str) -> Result<Vec<StashStack>, String> {
    let account = stash_account()?;
    let index = lookup_tab_index(league, tab_id).await.unwrap_or(tab_index);
    let data = get_stash_page_any(app, league, &account, index).await?;
    if let Some(tabs) = data.tabs.as_ref() {
        update_tab_index(league, tabs).await;
        match find_tab_by_id(tabs, tab_id) {
            Some((current, _)) if current == index => {}
            Some(_) => return Err("The stash tab moved: reload the tab list and try again.".to_string()),
            None => return Err("That stash tab no longer exists: reload the tab list.".to_string()),
        }
    }
    Ok(sum_stacks(&data.items))
}

fn sum_stacks(items: &[CharWindowItem]) -> Vec<StashStack> {
    let mut totals: std::collections::BTreeMap<String, u32> = std::collections::BTreeMap::new();
    for item in items {
        let name = item.type_line.trim();
        if name.is_empty() {
            continue;
        }
        *totals.entry(name.to_string()).or_default() += item.stack_size.unwrap_or(1).max(1);
    }
    totals.into_iter().map(|(type_line, stack_size)| StashStack { type_line, stack_size }).collect()
}

pub async fn fetch_tab_items(
    app: &tauri::AppHandle,
    league: &str,
    tab_index: u32,
    tab_id: &str,
    tab_name: &str,
    is_poe2: bool,
) -> Result<Vec<StashItem>, String> {
    let account = stash_account()?;

    let mut index = lookup_tab_index(league, tab_id).await.unwrap_or(tab_index);
    let mut tab_name = tab_name.to_string();
    let mut refetched = false;
    let data = loop {
        println!("[StashService] Fetching tab {} (index {})", tab_name, index);
        let data = get_stash_page_any(app, league, &account, index).await?;

        let Some(tabs) = data.tabs.as_ref() else {
            // No tab list to verify against (unexpected with tabs=1) — trust the index
            stash_log(&format!("WARN: no tab list in response for tab '{}' — index {} unverified", tab_name, index));
            break data;
        };
        update_tab_index(league, tabs).await;

        match find_tab_by_id(tabs, tab_id) {
            Some((current_index, current_name)) if current_index == index => {
                tab_name = current_name;
                break data;
            }
            Some((current_index, current_name)) if !refetched => {
                println!(
                    "[StashService] Tab '{}' moved: index {} -> {}, refetching",
                    current_name, index, current_index
                );
                index = current_index;
                tab_name = current_name;
                refetched = true;
            }
            Some(_) => {
                return Err(format!(
                    "Stash tab \"{}\" keeps moving — reload the tab list and try again.",
                    tab_name
                ));
            }
            None => {
                // The tab was deleted: drop its cached items too
                STASH_CACHE.write().await.remove(tab_id);
                save_cache_to_disk(league).await;
                return Err(format!(
                    "Stash tab \"{}\" no longer exists — reload the tab list.",
                    tab_name
                ));
            }
        }
    };
    let tab_name = tab_name.as_str();

    // Filter to analyzable items (identified rares)
    let analyzable: Vec<&CharWindowItem> = data.items.iter()
        .filter(|i| is_analyzable_item(i))
        .collect();

    // Check cache for existing analyses (keyed by id + mod fingerprint, so a
    // crafted/rerolled item is re-analyzed even though its id is unchanged)
    let cache = STASH_CACHE.clone();
    let cached_keys: HashSet<String> = {
        let guard = cache.read().await;
        guard.get(tab_id)
            .map(|(_, items)| {
                items.iter().filter(|(_, i)| i.analysis >= ANALYSIS_VERSION).map(|(k, _)| k.clone()).collect()
            })
            .unwrap_or_default()
    };

    let mut new_items: Vec<(String, StashItem)> = Vec::new();
    let mut all_keys: HashSet<String> = HashSet::new();

    for api_item in &analyzable {
        let mut item = convert_api_item(api_item, tab_id, tab_name);
        let key = tier_cache_key(&item);
        all_keys.insert(key.clone());
        if !cached_keys.contains(&key) {
            analyze_item_tiers(&mut item, is_poe2);
            new_items.push((key, item));
        }
    }

    // Update cache: add new items, remove items no longer in tab (or changed)
    {
        let mut guard = cache.write().await;
        let entry = guard.entry(tab_id.to_string())
            .or_insert_with(|| (tab_name.to_string(), HashMap::new()));
        entry.0 = tab_name.to_string();

        for (key, item) in &new_items {
            entry.1.insert(key.clone(), item.clone());
        }

        entry.1.retain(|key, _| all_keys.contains(key));
    }
    let new_items: Vec<StashItem> = new_items.into_iter().map(|(_, item)| item).collect();

    println!("[StashService] Tab {}: {} analyzable, {} new", tab_name, analyzable.len(), new_items.len());

    // Persist cache to disk after every tab scan
    save_cache_to_disk(league).await;

    Ok(new_items)
}

// ============================================================
// Cache operations
// ============================================================

/// Get all cached items across all tabs, optionally filtered by minimum tier score
pub async fn get_cached_items(min_score: u32) -> Vec<StashItem> {
    let cache = STASH_CACHE.clone();
    let guard = cache.read().await;
    let mut items: Vec<StashItem> = guard.values()
        .flat_map(|(_, items)| items.values().cloned())
        .filter(|i| i.tier_score >= min_score)
        .collect();
    items.sort_by(|a, b| b.tier_score.cmp(&a.tier_score));
    items
}

/// Clear the item cache (e.g., on league change)
pub async fn clear_cache() {
    let cache = STASH_CACHE.clone();
    let mut guard = cache.write().await;
    guard.clear();
}

// ============================================================
// Disk persistence
// ============================================================

/// On-disk format for stash cache
#[derive(Serialize, Deserialize)]
struct StashCacheData {
    league: String,
    saved_at: String,
    tabs: HashMap<String, (String, Vec<StashItem>)>,
}

fn get_cache_path() -> Option<std::path::PathBuf> {
    dirs::config_dir().map(|p| p.join("Agora").join("Data").join("StashCache.json"))
}

/// Save the in-memory cache to disk for the given league
pub async fn save_cache_to_disk(league: &str) {
    let cache = STASH_CACHE.clone();
    let guard = cache.read().await;

    if guard.is_empty() {
        return;
    }

    // Convert HashMap<String, HashMap<String, StashItem>> to Vec format for serialization
    let tabs: HashMap<String, (String, Vec<StashItem>)> = guard.iter()
        .map(|(tab_id, (tab_name, items))| {
            (tab_id.clone(), (tab_name.clone(), items.values().cloned().collect()))
        })
        .collect();

    let data = StashCacheData {
        league: league.to_string(),
        saved_at: chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        tabs,
    };

    if let Some(path) = get_cache_path() {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        match serde_json::to_string(&data) {
            Ok(json) => {
                match super::fs_util::write_atomic(&path, json.as_bytes()) {
                    Ok(_) => println!("[StashService] Cache saved to disk ({} tabs)", data.tabs.len()),
                    Err(e) => eprintln!("[StashService] Failed to save cache: {}", e),
                }
            }
            Err(e) => eprintln!("[StashService] Failed to serialize cache: {}", e),
        }
    }
}

/// Load cached items from disk into memory, filtered by league.
/// Returns all cached items if the league matches, empty vec otherwise.
pub async fn load_cache_from_disk(league: &str) -> Vec<StashItem> {
    // First check in-memory cache
    {
        let cache = STASH_CACHE.clone();
        let guard = cache.read().await;
        if !guard.is_empty() {
            // In-memory cache exists, return from it
            let mut items: Vec<StashItem> = guard.values()
                .flat_map(|(_, items)| items.values().cloned())
                .collect();
            items.sort_by(|a, b| b.tier_score.cmp(&a.tier_score));
            return items;
        }
    }

    // No in-memory cache — try disk
    let path = match get_cache_path() {
        Some(p) if p.exists() => p,
        _ => return Vec::new(),
    };

    let contents = match std::fs::read_to_string(&path) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("[StashService] Failed to read cache file: {}", e);
            return Vec::new();
        }
    };

    let clean = contents.trim_start_matches('\u{feff}');
    let data: StashCacheData = match serde_json::from_str(clean) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("[StashService] Failed to parse cache file: {}", e);
            return Vec::new();
        }
    };

    // League mismatch — don't load stale data
    if !data.league.eq_ignore_ascii_case(league) {
        println!("[StashService] Cache league '{}' != requested '{}', skipping disk load", data.league, league);
        return Vec::new();
    }

    // Populate in-memory cache from disk data
    let cache = STASH_CACHE.clone();
    let mut guard = cache.write().await;
    let mut all_items: Vec<StashItem> = Vec::new();

    for (tab_id, (tab_name, items)) in data.tabs {
        let mut items_map: HashMap<String, StashItem> = HashMap::new();
        // Caches from before Dec 5 2026 hold maps and no slots
        for item in items.into_iter().filter(|i| !is_non_gear_base(&i.base_type)).map(with_slot) {
            all_items.push(item.clone());
            items_map.insert(tier_cache_key(&item), item);
        }
        guard.insert(tab_id, (tab_name, items_map));
    }

    all_items.sort_by(|a, b| b.tier_score.cmp(&a.tier_score));
    println!("[StashService] Loaded {} items from disk cache (league: {})", all_items.len(), league);
    all_items
}


// ============================================================
// Tier analysis
// ============================================================

/// Extract numeric values from a mod text string.
/// E.g., "+120 to maximum Life" -> [120.0]
/// E.g., "Adds 10 to 15 Cold Damage" -> [10.0, 15.0]
pub(crate) fn extract_mod_values(mod_text: &str) -> Vec<f64> {
    let mut values = Vec::new();
    let mut chars = mod_text.chars().peekable();
    while let Some(&c) = chars.peek() {
        if c == '-' || c == '+' || c.is_ascii_digit() {
            let mut num_str = String::new();
            if c == '-' || c == '+' {
                num_str.push(c);
                chars.next();
            }
            while let Some(&d) = chars.peek() {
                if d.is_ascii_digit() || d == '.' {
                    num_str.push(d);
                    chars.next();
                } else {
                    break;
                }
            }
            if let Ok(v) = num_str.parse::<f64>() {
                values.push(v);
            }
        } else {
            chars.next();
        }
    }
    values
}

/// Convert an item tag (from base_service) to a PoE item class name for qualifier matching.
fn item_tag_to_item_class(tag: &str) -> &'static str {
    match tag {
        "dagger" => "Daggers",
        "claw" => "Claws",
        "wand" => "Wands",
        "sceptre" => "Sceptres",
        "bow" => "Bows",
        "staff" => "Staves",
        "sword" => "Swords",
        "axe" => "Axes",
        "mace" => "Maces",
        "body_armour" => "Body Armours",
        "helmet" => "Helmets",
        "gloves" => "Gloves",
        "boots" => "Boots",
        "shield" => "Shields",
        "quiver" => "Quivers",
        "focus" => "Focii",
        "ring" => "Rings",
        "amulet" => "Amulets",
        "belt" => "Belts",
        "jewel" => "Jewels",
        _ => "",
    }
}

/// Analyze all explicit mods on an item and populate mod_tiers + tier_score.
/// Uses the trade_api matching pipeline (normalize → filter lookup → fallback chain →
/// select_best_candidate → bridge tier lookup) for accurate tier detection,
/// falling back to stat_tier_service::determine_tier() if the pipeline fails.
pub(crate) fn analyze_item_tiers(item: &mut StashItem, is_poe2: bool) {
    // Derive weapon/armour flags from base_service for candidate selection
    let item_tag = base_service::get_item_tag(&item.base_type);
    let is_weapon = matches!(
        item_tag.as_deref(),
        Some("dagger" | "claw" | "sword" | "axe" | "mace" | "bow" | "staff" | "wand" | "sceptre")
    );
    let is_armour = matches!(
        item_tag.as_deref(),
        Some("body_armour" | "helmet" | "gloves" | "boots" | "shield")
    );
    let flag = ItemFlag {
        weapon: is_weapon,
        armour: is_armour,
        rare: true,
        identified: true,
        ..Default::default()
    };

    stash_log(&format!("=== Analyzing: {} (base_type={}, tag={:?}, weapon={}, armour={}, ilvl={}) ===",
        item.name, item.base_type, item_tag, is_weapon, is_armour, item.ilvl));

    let mut tier_results = Vec::new();
    let mut t1_t2_count = 0u32;

    for (line_index, mod_text) in item.explicit_mods.iter().enumerate() {
        let values = extract_mod_values(mod_text);

        // Step 1: Use trade_api matching pipeline to find filter entry
        let lookup_key = trade_api::normalize_mod_to_lookup_key(mod_text);
        let mut candidates = filter_service::lookup_by_normalized_text(&lookup_key, is_poe2);

        stash_log(&format!("  Mod: '{}' | values={:?} | key='{}' | initial candidates={}",
            mod_text, values, lookup_key, candidates.len()));

        // Fallback: antonym swap (increased <-> reduced, more <-> less)
        if candidates.is_empty() {
            if let Some(swapped) = trade_api::swap_mod_antonyms(&lookup_key) {
                candidates = filter_service::lookup_by_normalized_text(&swapped, is_poe2);
                stash_log(&format!("    antonym swap '{}' -> candidates={}", swapped, candidates.len()));
            }
        }
        // Fallback: plural/singular swap
        if candidates.is_empty() {
            if let Some(swapped) = trade_api::swap_plural_singular(&lookup_key) {
                candidates = filter_service::lookup_by_normalized_text(&swapped, is_poe2);
                stash_log(&format!("    plural swap '{}' -> candidates={}", swapped, candidates.len()));
            }
        }

        // Log all candidates
        for (i, c) in candidates.iter().enumerate() {
            stash_log(&format!("    candidate[{}]: id='{}' type='{}' text='{}'",
                i, c.entry.id, c.entry.entry_type, c.entry.text));
        }

        // Step 2: Select best candidate and look up tier via bridge
        let mut chosen_id: Option<String> = None;
        let tier_match = if !candidates.is_empty() {
            let item_class_str = item_tag.as_deref()
                .map(|t| item_tag_to_item_class(t))
                .unwrap_or("");
            let best = trade_api::select_best_candidate(
                &candidates, "Explicit", &flag, item_class_str, &lookup_key
            );
            if let Some(entry) = best {
                stash_log(&format!("    selected: id='{}' text='{}'", entry.entry.id, entry.entry.text));
                chosen_id = Some(entry.entry.id.clone());
                // Step 3: Bridge lookup using the filter's stat ID
                let tm = stat_tier_service::determine_tier_from_stat_id(
                    &entry.entry.id, &values, item.ilvl, is_poe2, &item.base_type
                );
                stash_log(&format!("    bridge result: {:?}", tm.as_ref().map(|t| (t.tier, &t.mod_group))));
                tm
            } else {
                stash_log("    select_best_candidate returned None");
                None
            }
        } else {
            stash_log("    NO candidates found");
            None
        };

        // Step 4: Fall back to old determine_tier if pipeline failed
        let tier_match = tier_match.or_else(|| {
            let fallback = stat_tier_service::determine_tier(
                mod_text, &values, item.ilvl, is_poe2, &item.base_type
            );
            stash_log(&format!("    FALLBACK result: {:?}", fallback.as_ref().map(|t| (t.tier, &t.mod_group))));
            fallback
        });

        let mut result = ModTierResult {
            mod_text: mod_text.clone(),
            stat_id: chosen_id.clone(),
            tier: tier_match.as_ref().map(|m| m.tier),
            values: values.clone(),
            mod_group: tier_match.as_ref().map(|m| m.mod_group.clone()),
            min: tier_match.as_ref().map(|m| m.min),
            max: tier_match.as_ref().map(|m| m.max),
            // Set below, only when it can be trusted
            affix: None,
        };

        // GGG's own tier and side win over the text match when its record has them
        if let Some(api) = api_line(&item.explicit_api, line_index) {
            if let Some(t) = api.tier {
                if result.tier != Some(t) {
                    stash_log(&format!("    GGG tier {}{} (text match said {:?})", api.affix.unwrap_or('T'), t, result.tier));
                }
                result.tier = Some(t);
                result.affix = api.affix.map(super::poe2_listings_service::affix_word);
                if api.name.is_some() {
                    result.mod_group = api.name.clone();
                }
                if let (Some((lo, hi)), true) = (api.range, result.min.is_none()) {
                    if api.lines.first() == Some(mod_text) {
                        result.min = Some(lo.min(hi).round() as i32);
                        result.max = Some(lo.max(hi).round() as i32);
                    }
                }
            }
        }

        // The side (StatTiers.json `affix`, from mods.dat) only when it can be
        // trusted: the exact stat lookup matched (the fuzzy fallback can pick
        // another family with the same words: a weapon jewel's attack speed for
        // a ring's, Dec 5 2026), and every player family of that stat on this
        // item class agrees. A matched hybrid family's own side also counts.
        // (The exact link alone decides: the tier may come from the text
        // fallback, which doesn't know the family, and still be right.)
        if result.affix.is_none() {
            result.affix = chosen_id.as_deref().and_then(|id| stat_tier_service::affix_for_stat_id(id, is_poe2, &item.base_type, false));
        }

        if matches!(result.tier, Some(t) if t <= 2) {
            t1_t2_count += 1;
        }

        tier_results.push(result);
    }

    // Prefixes / suffixes from the text when GGG's records didn't give them
    if item.affixes.is_none() && !item.veiled {
        item.affixes = text_affix_count(&tier_results, &item.crafted_mods, &item.fractured_mods, is_poe2, &item.base_type);
    }

    tier_results.sort_by_key(|r| r.tier.unwrap_or(99));

    item.mod_tiers = tier_results;
    item.tier_score = t1_t2_count;
    item.analysis = ANALYSIS_VERSION;
}

/// Sides from the text (StatTiers.json `affix`): only through exact links
/// (`repoe_stats_service`, checked by `stat_tier_service::affix_for_stat_id`).
/// The word-matched bridge linked "#% increased Attack Speed" on a ring to the
/// weapon-jewel attack speed families (a prefix) and flat life regeneration to
/// a prefix family (user's stash, Dec 5 2026, test `real_stash_sides`); a
/// word-matched line gets no side, and the item no affix count.

/// Bumped when the analysis changes, so cached items are analysed again at the
/// next scan. 1: GGG's own tiers and prefix / suffix; 2: sides from Agora's tier
/// data (StatTiers.json `affix`) for the PoE1 stash, whose records have none;
/// 3: exact trade stat links and value units (`repoe_stats_service`) (Dec 5 2026).
const ANALYSIS_VERSION: u32 = 3;

/// Trade-filter candidates for a mod line (with the analysis' antonym and plural fallbacks)
fn line_candidates(mod_text: &str, is_poe2: bool) -> Vec<String> {
    let key = trade_api::normalize_mod_to_lookup_key(mod_text);
    let mut c = filter_service::lookup_by_normalized_text(&key, is_poe2);
    if c.is_empty() {
        if let Some(k) = trade_api::swap_mod_antonyms(&key) {
            c = filter_service::lookup_by_normalized_text(&k, is_poe2);
        }
    }
    if c.is_empty() {
        if let Some(k) = trade_api::swap_plural_singular(&key) {
            c = filter_service::lookup_by_normalized_text(&k, is_poe2);
        }
    }
    c.into_iter().map(|e| e.entry.id.clone()).collect()
}

/// A crafted or fractured line's side: the stat's families must agree across
/// every matching trade stat (None when unknown or mixed)
fn line_side(mod_text: &str, is_poe2: bool, base_type: &str, crafted: bool) -> Option<String> {
    let mut side: Option<String> = None;
    for id in line_candidates(mod_text, is_poe2) {
        if let Some(s) = stat_tier_service::affix_for_stat_id(&id, is_poe2, base_type, crafted) {
            match &side {
                None => side = Some(s),
                Some(prev) if *prev != s => return None,
                _ => {}
            }
        }
    }
    side
}

/// Prefixes / suffixes counted from the mod text and Agora's tier data (the
/// PoE1 stash gives no sides). Every line must have a side, or the count is
/// unknown. Explicit lines matched to one tier family count once per family
/// (a hybrid's two lines are one affix); other lines count one each, so a
/// crafted hybrid counts twice and the open slots are understated, never
/// overstated. Known limit: a line summing two affixes of one stat (life from a
/// life prefix and a hybrid) that still fits one tier counts as one.
fn text_affix_count(
    explicit: &[ModTierResult],
    crafted: &[String],
    fractured: &[String],
    is_poe2: bool,
    base_type: &str,
) -> Option<AffixCount> {
    let mut seen: HashSet<(String, String)> = HashSet::new();
    for (i, m) in explicit.iter().enumerate() {
        let side = m.affix.clone()?;
        let key = match (&m.tier, &m.mod_group) {
            (Some(_), Some(group)) => group.clone(),
            _ => format!("line {}", i),
        };
        seen.insert((side, key));
    }
    for (i, text) in crafted.iter().enumerate() {
        seen.insert((line_side(text, is_poe2, base_type, true)?, format!("crafted {}", i)));
    }
    for (i, text) in fractured.iter().enumerate() {
        seen.insert((line_side(text, is_poe2, base_type, false)?, format!("fractured {}", i)));
    }
    let count = AffixCount {
        prefixes: seen.iter().filter(|(s, _)| s == "prefix").count() as u32,
        suffixes: seen.iter().filter(|(s, _)| s == "suffix").count() as u32,
    };
    // More than a rare can have: the text was misread somewhere, so no count
    let max = if base_service::get_item_tag(base_type).as_deref() == Some("jewel") { 2 } else { 3 };
    (count.prefixes <= max && count.suffixes <= max).then_some(count)
}

/// GGG's record for display line `index` of the explicit mods (records can
/// hold several lines: a hybrid's two stats)
fn api_line(api: &[ParsedMod], index: usize) -> Option<&ParsedMod> {
    let mut i = 0usize;
    for m in api {
        if index < i + m.lines.len() {
            return Some(m);
        }
        i += m.lines.len();
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stash_item(id: &str, explicit: &[&str]) -> StashItem {
        StashItem {
            id: id.to_string(),
            name: "Doom Loop".to_string(),
            type_line: "Gold Ring".to_string(),
            base_type: "Gold Ring".to_string(),
            rarity: Some("Rare".to_string()),
            ilvl: 84,
            icon: String::new(),
            identified: true,
            explicit_mods: explicit.iter().map(|s| s.to_string()).collect(),
            implicit_mods: vec!["+12% to all Elemental Resistances".to_string()],
            crafted_mods: Vec::new(),
            fractured_mods: Vec::new(),
            w: 1,
            h: 1,
            mod_tiers: Vec::new(),
            tier_score: 0,
            tab_id: "t1".to_string(),
            tab_name: "Dump".to_string(),
            slot: String::new(),
            affixes: None,
            analysis: 0,
            explicit_api: Vec::new(),
            veiled: false,
        }
    }

    #[test]
    fn tier_cache_key_changes_when_item_is_crafted() {
        let before = stash_item("abc", &["+70 to maximum Life", "+40% to Fire Resistance"]);
        let same = stash_item("abc", &["+70 to maximum Life", "+40% to Fire Resistance"]);
        let crafted = stash_item("abc", &["+70 to maximum Life", "+45% to Cold Resistance"]);
        assert_eq!(tier_cache_key(&before), tier_cache_key(&same));
        assert_ne!(tier_cache_key(&before), tier_cache_key(&crafted));
        assert!(tier_cache_key(&before).starts_with("abc#"));

        // Moving a line between lists changes the key (list separators)
        let mut moved = stash_item("abc", &["+70 to maximum Life"]);
        moved.crafted_mods = vec!["+40% to Fire Resistance".to_string()];
        assert_ne!(tier_cache_key(&before), tier_cache_key(&moved));
    }

    #[test]
    fn mods_fingerprint_is_stable() {
        // FNV-1a of nothing but separators/ilvl must never change between
        // builds — keys rebuilt from StashCache.json depend on it.
        let empty: [&[String]; 4] = [&[], &[], &[], &[]];
        assert_eq!(mods_fingerprint(empty, 0, ""), mods_fingerprint(empty, 0, ""));
        assert_ne!(mods_fingerprint(empty, 0, ""), mods_fingerprint(empty, 1, ""));
    }

    #[test]
    fn find_tab_by_id_resolves_current_index_including_children() {
        let json = r#"{"numTabs":3,"tabs":[
            {"n":"Dump","i":1,"id":"aaa","type":"PremiumStash"},
            {"n":"Folder","i":0,"id":"fff","type":"Folder","children":[
                {"n":"Maps","i":2,"id":"mmm","type":"MapStash"}
            ]}
        ],"items":[]}"#;
        let resp: CharWindowStashResponse = serde_json::from_str(json).unwrap();
        let tabs = resp.tabs.unwrap();
        assert_eq!(find_tab_by_id(&tabs, "aaa"), Some((1, "Dump".to_string())));
        assert_eq!(find_tab_by_id(&tabs, "mmm"), Some((2, "Maps".to_string())));
        assert_eq!(find_tab_by_id(&tabs, "zzz"), None);
        let index = build_tab_index(&tabs);
        assert_eq!(index.len(), 3);
        assert_eq!(index["mmm"].0, 2);
    }

    #[test]
    fn session_cookie_is_sensitive() {
        let cookie = session_cookie("abc123").unwrap();
        assert!(cookie.is_sensitive());
        assert_eq!(cookie.to_str().unwrap(), "POESESSID=abc123");
        assert!(session_cookie("bad\nvalue").is_err());
    }
}

#[cfg(test)]
mod stack_tests {
    use super::*;

    #[test]
    fn stacks_are_summed_per_type() {
        let items: Vec<CharWindowItem> = serde_json::from_str(
            r#"[{"typeLine":"Divine Orb","stackSize":7},{"typeLine":"Divine Orb","stackSize":10},
                {"typeLine":"Chaos Orb","stackSize":3},{"typeLine":"Some Map"},{"typeLine":"  "}]"#,
        )
        .unwrap();
        let stacks = sum_stacks(&items);
        let get = |n: &str| stacks.iter().find(|s| s.type_line == n).map(|s| s.stack_size);
        assert_eq!(get("Divine Orb"), Some(17));
        assert_eq!(get("Chaos Orb"), Some(3));
        assert_eq!(get("Some Map"), Some(1), "unstacked items count once");
        assert_eq!(stacks.len(), 3);
    }
}

#[cfg(test)]
mod session_error_tests {
    use super::*;

    #[test]
    fn session_errors_name_what_was_tried() {
        // The Stash view opens its session form on these (isSessionError) and a
        // scan stops on them: refused ones keep the SESSION_REFUSED prefix
        let none = session_error("Name#1234", &[]);
        assert!(none.starts_with("Not signed in"), "{none}");
        let both = session_error("Name#1234", &[SessionSource::TradeSite, SessionSource::Saved]);
        assert!(both.starts_with(SESSION_REFUSED) && both.contains("Trade Site login") && both.contains("saved POESESSID"), "{both}");
        let site = session_error("Name#1234", &[SessionSource::TradeSite]);
        assert!(site.starts_with(SESSION_REFUSED) && site.contains("Name#1234's stash") && !site.contains("saved"), "{site}");
        let saved = session_error("Name#1234", &[SessionSource::Saved]);
        assert!(saved.starts_with(SESSION_REFUSED) && !saved.contains("Trade Site"), "{saved}");
    }

    #[test]
    fn stash_page_parse_skips_odd_items_and_rejects_web_pages() {
        let body = r#"{"numTabs":2,"tabs":[{"n":"Dump","i":0,"id":"a1","type":"QuadStash"},{"n":"Odd"}],
            "items":[{"id":"x","typeLine":"Ruby Ring","frameType":2,"w":1,"h":1},{"id":"y","frameType":"weird"}]}"#;
        let page = parse_stash_page(body).expect("parses");
        assert_eq!(page.num_tabs, 2);
        assert_eq!(page.items.len(), 1, "the item with a wrong field is skipped, not the tab");
        assert_eq!(page.tabs.as_ref().map(|t| t.len()), Some(1), "a tab without an index is skipped");
        assert!(parse_stash_page("<!DOCTYPE html><html>sign in</html>").is_err());
    }

    #[test]
    fn mod_lines_accept_strings_and_objects() {
        let body = r#"{"items":[
            {"id":"a","typeLine":"Ruby Ring","frameType":2,"explicitMods":["+20 to maximum Life"]},
            {"id":"b","typeLine":"Ruby Ring","frameType":2,
             "explicitMods":[{"description":"+85 to maximum [EnergyShield|Energy Shield]","mods":[{"name":"Dazzling","tier":"P4"}]}],
             "implicitMods":[{"description":"+25% to [Resistances|Fire Resistance]"}],
             "craftedMods":[{"mods":[]}]}
        ]}"#;
        let page = parse_stash_page(body).expect("parses");
        assert_eq!(page.items.len(), 2, "no item skipped");
        assert_eq!(lines_of(&page.items[0].explicit_mods), vec!["+20 to maximum Life"]);
        assert_eq!(lines_of(&page.items[1].explicit_mods), vec!["+85 to maximum Energy Shield"]);
        assert_eq!(page.items[1].explicit_mods[0].tier, Some(4));
        assert_eq!(page.items[1].explicit_mods[0].affix, Some('P'));
        assert_eq!(page.items[1].implicit_mods, vec!["+25% to Fire Resistance"]);
        assert!(page.items[1].crafted_mods.is_empty(), "an object without text is dropped");
        // The first item's string mods: side unknown, so no affix count
        let a = &page.items[0];
        assert_eq!(count_affixes(&[&a.explicit_mods, &a.crafted_mods, &a.fractured_mods], false), None);
    }
}

#[cfg(test)]
mod non_gear_tests {
    use super::*;

    #[test]
    fn maps_and_other_non_gear_are_left_out() {
        // No base data installed in tests: every name below has no gear slot
        for base in ["Nightmare Map", "Map (Tier 16)", "Blighted Cemetery Map", "Contract: Bunker", "Blueprint: Mansion", "Expedition Logbook", "Maven's Invitation"] {
            assert!(is_non_gear_base(base), "{base}");
        }
        for base in ["Titan Plate", "Unset Ring", "Harpy Rapier", "Cobalt Jewel", "Mapmaker's Ring"] {
            assert!(!is_non_gear_base(base), "{base}");
        }
    }
}

#[cfg(test)]
mod affix_tests {
    use super::*;

    fn entries(json: &str) -> Vec<ParsedMod> {
        let v: Vec<serde_json::Value> = serde_json::from_str(json).unwrap();
        v.iter().filter_map(crate::services::poe2_listings_service::parse_mod_entry).collect()
    }

    #[test]
    fn affixes_are_counted_once_per_affix_on_their_own_side() {
        // A hybrid (Dazzling feeds two lines), a line fed by a prefix and a suffix,
        // a crafted suffix
        let explicit = entries(r#"[
            {"description":"+85 to maximum Energy Shield","mods":[{"name":"Dazzling","tier":"P4"},{"name":"Archon's","tier":"P2"}]},
            {"description":"+30 to maximum Mana","mods":[{"name":"Dazzling","tier":"P4"}]},
            {"description":"+200 to Accuracy Rating","mods":[{"name":"Lucent","tier":"P3"},{"name":"of Shining","tier":"S2"}]}
        ]"#);
        let crafted = entries(r#"[{"description":"+30% to Cold Resistance","mods":[{"name":"of the Crafter","tier":"S1"}]}]"#);
        let count = count_affixes(&[&explicit, &crafted, &[]], false);
        assert_eq!(count, Some(AffixCount { prefixes: 3, suffixes: 2 }));
        // Unrevealed mods, or a source without a side: unknown
        assert_eq!(count_affixes(&[&explicit], true), None);
        let no_side = entries(r#"[{"description":"+30 to Strength","mods":[{"name":"of the Brute","tier":"3"}]}]"#);
        assert_eq!(count_affixes(&[&no_side], false), None);
    }

    #[test]
    fn ggg_tier_and_side_win_over_the_text_match() {
        let api = entries(r#"[
            {"description":"+85 to maximum Energy Shield\n+30 to maximum Mana","mods":[{"name":"Dazzling","tier":"P2"}]},
            {"description":"+40% to Fire Resistance","mods":[{"name":"of the Furnace","tier":"S1"}]}
        ]"#);
        assert_eq!(api_line(&api, 1).and_then(|m| m.name.clone()).as_deref(), Some("Dazzling"));
        assert_eq!(api_line(&api, 2).and_then(|m| m.affix), Some('S'));
        assert!(api_line(&api, 3).is_none());
    }
}

#[cfg(test)]
mod text_affix_tests {
    use super::*;

    fn line(text: &str, tier: Option<i32>, group: Option<&str>, affix: Option<&str>) -> ModTierResult {
        ModTierResult {
            mod_text: text.into(), stat_id: None, tier, values: vec![], mod_group: group.map(Into::into),
            min: None, max: None, affix: affix.map(Into::into),
        }
    }

    #[test]
    fn text_count_counts_a_hybrid_once_and_needs_every_side() {
        let lines = vec![
            line("+120 to Armour", Some(2), Some("LocalBaseArmourAndLife"), Some("prefix")),
            line("+30 to maximum Life", Some(2), Some("LocalBaseArmourAndLife"), Some("prefix")),
            line("+70 to maximum Life", Some(3), Some("IncreasedLife"), Some("prefix")),
            line("+40% to Fire Resistance", Some(1), Some("FireResist"), Some("suffix")),
            // No tier match but a side: counts as its own affix
            line("+12% to Chaos Resistance", None, None, Some("suffix")),
        ];
        assert_eq!(text_affix_count(&lines, &[], &[], false, "Titan Plate"), Some(AffixCount { prefixes: 2, suffixes: 2 }));
        let mut unknown = lines.clone();
        unknown.push(line("Something new", None, None, None));
        assert_eq!(text_affix_count(&unknown, &[], &[], false, "Titan Plate"), None);
    }
}

#[cfg(test)]
mod real_data_check {
    use super::*;

    /// Runs the analysis over the user's cached stash items with the real data
    /// files (AppData). Not a unit test: `cargo test real_stash_sides -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn real_stash_sides() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        rt.block_on(filter_service::load_filter_data(false)).expect("filters");
        base_service::load_base_data().expect("bases");
        // The RePoE file downloaded for the check (REPOE_ST=<path>), else Agora's cache
        match std::env::var("REPOE_ST") {
            Ok(p) => println!("RePoE links: {}", super::super::repoe_stats_service::load_from_file(std::path::Path::new(&p), false)),
            Err(_) => println!("RePoE cache loaded: {}", super::super::repoe_stats_service::load_from_disk(false)),
        }
        stat_tier_service::init(false).expect("stat tiers");
        let path = dirs::config_dir().unwrap().join("Agora").join("Data").join("StashCache.json");
        let data: StashCacheData = serde_json::from_str(std::fs::read_to_string(path).unwrap().trim_start_matches('\u{feff}')).unwrap();
        let (mut known, mut total, mut lines, mut sided) = (0, 0, 0, 0);
        for (_, (_, items)) in data.tabs {
            for mut item in items.into_iter().filter(|i| !is_non_gear_base(&i.base_type)).map(with_slot) {
                item.affixes = None;
                analyze_item_tiers(&mut item, false);
                total += 1;
                if item.affixes.is_some() { known += 1; }
                let labels: Vec<String> = item.mod_tiers.iter().map(|m| {
                    lines += 1;
                    if m.affix.is_some() { sided += 1; }
                    format!("{}{} {}", m.affix.as_deref().map(|a| if a == "prefix" { "P" } else { "S" }).unwrap_or("T"), m.tier.map(|t| t.to_string()).unwrap_or("?".into()), m.mod_text)
                }).collect();
                println!("{} ({}) {:?}\n    {}", item.name, item.base_type, item.affixes, labels.join("\n    "));
            }
        }
        println!("\n{} of {} lines have a side; {} of {} items have a full count", sided, lines, known, total);
    }
}

#[cfg(test)]
mod advanced_copy_check {
    use super::*;
    use std::collections::HashMap;

    /// One affix line of an advanced copy (Ctrl+Alt+C): the game's own side and tier
    #[derive(Debug, Clone)]
    struct Truth {
        line: String,
        side: char,
        tier: i32,
        name: String,
        crafted: bool,
        fractured: bool,
    }

    /// "+209(201-300) to Evasion Rating" -> "+209 to Evasion Rating"
    fn plain(line: &str) -> String {
        let re = regex::Regex::new(r"\(-?[\d.]+--?[\d.]+\)|\(-?[\d.]+\)").unwrap();
        re.replace_all(line, "").replace(" — Unscalable Value", "").trim().to_string()
    }

    fn template(line: &str) -> String {
        regex::Regex::new(r"-?\d+(\.\d+)?").unwrap().replace_all(line, "#").to_string()
    }

    fn numbers(line: &str) -> Vec<f64> {
        regex::Regex::new(r"\d+(\.\d+)?").unwrap().find_iter(line).filter_map(|m| m.as_str().parse().ok()).collect()
    }

    /// (item class, rarity, name, base, item level, affix truths)
    fn parse_items(text: &str) -> Vec<(String, String, String, String, i32, Vec<Truth>)> {
        let header = regex::Regex::new(r#"^\{ (.*?)(Prefix|Suffix) Modifier "([^"]+)" \((?:Tier|Rank): (\d+)\)"#).unwrap();
        let mut out = Vec::new();
        for block in text.split("Item Class: ").skip(1) {
            let lines: Vec<&str> = block.lines().map(|l| l.trim_end()).collect();
            let class = lines[0].trim().to_string();
            let rarity = lines.get(1).and_then(|l| l.strip_prefix("Rarity: ")).unwrap_or("").trim().to_string();
            let name = lines.get(2).unwrap_or(&"").trim().to_string();
            let base = lines.get(3).unwrap_or(&"").trim().to_string();
            let ilvl = lines.iter().find_map(|l| l.strip_prefix("Item Level: ")).and_then(|v| v.trim().parse().ok()).unwrap_or(0);
            let mut truths = Vec::new();
            let mut current: Option<(char, i32, String, bool, bool)> = None;
            for l in &lines {
                let t = l.trim();
                if t.starts_with('{') {
                    current = header.captures(t).map(|c| {
                        let pre = c.get(1).map(|m| m.as_str()).unwrap_or("");
                        (
                            if &c[2] == "Prefix" { 'P' } else { 'S' },
                            c[4].parse().unwrap_or(0),
                            c[3].to_string(),
                            pre.contains("Crafted"),
                            pre.contains("Fractured"),
                        )
                    });
                    continue;
                }
                if t.starts_with("--------") {
                    current = None;
                    continue;
                }
                if t.is_empty() || t.starts_with('(') {
                    continue;
                }
                if let Some((side, tier, n, crafted, fractured)) = &current {
                    truths.push(Truth { line: plain(t), side: *side, tier: *tier, name: n.clone(), crafted: *crafted, fractured: *fractured });
                }
            }
            out.push((class, rarity, name, base, ilvl, truths));
        }
        out
    }

    /// The explicit lines as the stash sends them: lines of one template merged (values summed)
    fn merged_lines(truths: &[Truth]) -> Vec<String> {
        let mut order: Vec<String> = Vec::new();
        let mut sums: HashMap<String, (String, Vec<f64>)> = HashMap::new();
        for t in truths.iter().filter(|t| !t.crafted && !t.fractured) {
            let k = template(&t.line);
            match sums.get_mut(&k) {
                Some((_, v)) => {
                    for (a, b) in v.iter_mut().zip(numbers(&t.line)) {
                        *a += b;
                    }
                }
                None => {
                    order.push(k.clone());
                    sums.insert(k, (t.line.clone(), numbers(&t.line)));
                }
            }
        }
        order
            .iter()
            .map(|k| {
                let (first, v) = &sums[k];
                let mut i = 0;
                regex::Regex::new(r"\d+(\.\d+)?").unwrap().replace_all(first, |_: &regex::Captures| {
                    let x = v[i];
                    i += 1;
                    if x.fract() == 0.0 { format!("{}", x as i64) } else { format!("{}", (x * 100.0).round() / 100.0) }
                }).to_string()
            })
            .collect()
    }

    /// `AGORA_ADV=<advanced copies> REPOE_ST=<RePoE file> cargo test advanced_copy_ground_truth -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn advanced_copy_ground_truth() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        rt.block_on(filter_service::load_filter_data(false)).expect("filters");
        base_service::load_base_data().expect("bases");
        match std::env::var("REPOE_ST") {
            Ok(p) => { super::super::repoe_stats_service::load_from_file(std::path::Path::new(&p), false); }
            Err(_) => { super::super::repoe_stats_service::load_from_disk(false); }
        }
        stat_tier_service::init(false).expect("stat tiers");
        let text = std::fs::read_to_string(std::env::var("AGORA_ADV").expect("AGORA_ADV")).unwrap();
        let cache_path = dirs::config_dir().unwrap().join("Agora").join("Data").join("StashCache.json");
        let cache: StashCacheData = serde_json::from_str(std::fs::read_to_string(cache_path).unwrap().trim_start_matches('\u{feff}')).unwrap();
        let cached: HashMap<String, StashItem> = cache.tabs.into_values().flat_map(|(_, items)| items).map(|i| (i.name.clone(), i)).collect();

        let (mut side_ok, mut side_wrong, mut side_none, mut tier_ok, mut tier_wrong, mut tier_none, mut merged) = (0, 0, 0, 0, 0, 0, 0);
        let (mut count_ok, mut count_wrong, mut count_none) = (0, 0, 0);
        for (class, rarity, name, base, ilvl, truths) in parse_items(&text) {
            if rarity != "Rare" {
                continue;
            }
            let simulated = merged_lines(&truths);
            let explicit = match cached.get(&name) {
                Some(c) => {
                    let mut a = c.explicit_mods.clone();
                    let mut b = simulated.clone();
                    a.sort();
                    b.sort();
                    if a != b {
                        println!("  (stash text differs from the merge simulation: {:?} vs {:?})", a, b);
                    }
                    c.explicit_mods.clone()
                }
                None => simulated,
            };
            let mut item = with_slot(StashItem {
                id: name.clone(), name: name.clone(), type_line: base.clone(), base_type: base.clone(), rarity: Some("Rare".into()),
                ilvl, icon: String::new(), identified: true, explicit_mods: explicit, implicit_mods: vec![],
                crafted_mods: truths.iter().filter(|t| t.crafted).map(|t| t.line.clone()).collect(),
                fractured_mods: truths.iter().filter(|t| t.fractured).map(|t| t.line.clone()).collect(),
                w: 1, h: 1, mod_tiers: vec![], tier_score: 0, tab_id: "t".into(), tab_name: "t".into(), slot: String::new(),
                affixes: None, analysis: 0, explicit_api: vec![], veiled: false,
            });
            analyze_item_tiers(&mut item, false);
            println!("\n{} ({}, {})", name, base, class);
            for m in &item.mod_tiers {
                let k = template(&m.mod_text);
                let sources: Vec<&Truth> = truths.iter().filter(|t| !t.crafted && !t.fractured && template(&t.line) == k).collect();
                let got_side = m.affix.as_deref().map(|a| if a == "prefix" { 'P' } else { 'S' });
                let got = format!("{}{}", got_side.unwrap_or('T'), m.tier.map(|t| t.to_string()).unwrap_or("?".into()));
                if sources.len() != 1 {
                    merged += 1;
                    let want: Vec<String> = sources.iter().map(|t| format!("{}{} {}", t.side, t.tier, t.name)).collect();
                    println!("  MERGED  got {:<4} want {:<24} {}", got, want.join(" + "), m.mod_text);
                    continue;
                }
                let t = sources[0];
                let side = match got_side { Some(s) if s == t.side => { side_ok += 1; "ok" } Some(_) => { side_wrong += 1; "WRONG" } None => { side_none += 1; "none" } };
                if got_side.is_none() {
                    let (exact, tag, fams) = stat_tier_service::debug_affix_families(m.stat_id.as_deref().unwrap_or(""), false, &item.base_type);
                    let avail: Vec<String> = fams.iter().map(|f| format!("{}={:?}{}", f.0, f.1, if f.2 { "*" } else { "" })).collect();
                    println!("      why none: stat {:?} exact {} tag {:?}; families on class: {:?}", m.stat_id, exact, tag, avail);
                }
                let tier = match m.tier { Some(x) if x == t.tier => { tier_ok += 1; "ok" } Some(_) => { tier_wrong += 1; "WRONG" } None => { tier_none += 1; "none" } };
                println!("  side {:<5} tier {:<5} got {:<4} want {}{} {:<16} {}", side, tier, got, t.side, t.tier, t.name, m.mod_text);
            }
            let mut names: std::collections::HashSet<(char, String)> = std::collections::HashSet::new();
            for t in &truths { names.insert((t.side, t.name.clone())); }
            let want = AffixCount {
                prefixes: names.iter().filter(|(s, _)| *s == 'P').count() as u32,
                suffixes: names.iter().filter(|(s, _)| *s == 'S').count() as u32,
            };
            match &item.affixes {
                Some(c) if *c == want => { count_ok += 1; println!("  count ok {}P {}S", c.prefixes, c.suffixes) }
                Some(c) => { count_wrong += 1; println!("  count WRONG got {}P {}S want {}P {}S", c.prefixes, c.suffixes, want.prefixes, want.suffixes) }
                None => { count_none += 1; println!("  count none (want {}P {}S)", want.prefixes, want.suffixes) }
            }
        }
        println!("\nSides: {} right, {} wrong, {} not given. Tiers: {} right, {} wrong, {} not given. Merged lines: {}. Counts: {} right, {} wrong, {} not given.",
            side_ok, side_wrong, side_none, tier_ok, tier_wrong, tier_none, merged, count_ok, count_wrong, count_none);
    }
}
