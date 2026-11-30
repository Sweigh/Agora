// Stash Tab Service - Fetches stash tabs via POESESSID cookie authentication
// with the character-window/get-stash-items endpoint.
// Analyzes item mod tiers and provides auto-polling with in-memory caching.

use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use std::io::Write;
use std::fs::OpenOptions;
use tokio::sync::RwLock;

use super::config_service;
use super::{filter_service, trade_api, stat_tier_service, base_service};
use crate::parser::ItemFlag;

fn stash_log(message: &str) {
    let appdata = std::env::var("APPDATA").unwrap_or_default();
    let path = std::path::PathBuf::from(&appdata).join("Agora").join("stash_tier_log.txt");
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&path) {
        let ts = chrono::Local::now().format("%H:%M:%S%.3f");
        let _ = writeln!(file, "[{}] {}", ts, message);
    }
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
    #[serde(rename = "explicitMods", default)]
    pub explicit_mods: Vec<String>,
    #[serde(rename = "implicitMods", default)]
    pub implicit_mods: Vec<String>,
    #[serde(rename = "craftedMods", default)]
    pub crafted_mods: Vec<String>,
    #[serde(rename = "fracturedMods", default)]
    pub fractured_mods: Vec<String>,
    #[serde(default)]
    pub w: u32,
    #[serde(default)]
    pub h: u32,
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
}

#[derive(Debug, Clone, Serialize)]
pub struct StashScanStatus {
    pub last_scan_time: Option<String>,
    pub items_analyzed: u32,
    pub items_flagged: u32,
    pub is_scanning: bool,
    pub next_scan_secs: u32,
}

// ============================================================
// In-memory cache
// ============================================================

/// Cached items per tab: tab_id -> (tab_name, items_by_id)
static STASH_CACHE: Lazy<Arc<RwLock<HashMap<String, (String, HashMap<String, StashItem>)>>>> =
    Lazy::new(|| Arc::new(RwLock::new(HashMap::new())));

/// Last scan status
static SCAN_STATUS: Lazy<Arc<RwLock<StashScanStatus>>> =
    Lazy::new(|| Arc::new(RwLock::new(StashScanStatus {
        last_scan_time: None,
        items_analyzed: 0,
        items_flagged: 0,
        is_scanning: false,
        next_scan_secs: 0,
    })));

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

fn is_analyzable_item(item: &CharWindowItem) -> bool {
    // Only analyze identified rare items
    item.frame_type == 2 && item.identified && !item.explicit_mods.is_empty()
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
        explicit_mods: api.explicit_mods.clone(),
        implicit_mods: api.implicit_mods.clone(),
        crafted_mods: api.crafted_mods.clone(),
        fractured_mods: api.fractured_mods.clone(),
        w: api.w,
        h: api.h,
        mod_tiers: Vec::new(),
        tier_score: 0,
        tab_id: tab_id.to_string(),
        tab_name: tab_name.to_string(),
    }
}

// ============================================================
// Direct HTTP fetch using POESESSID cookie
// ============================================================

fn build_http_client(session_id: &str) -> Result<reqwest::Client, String> {
    use reqwest::header::{HeaderMap, HeaderValue, COOKIE, USER_AGENT};

    let mut headers = HeaderMap::new();
    let cookie_val = format!("POESESSID={}", session_id);
    let mut cookie_header = HeaderValue::from_str(&cookie_val)
        .map_err(|e| format!("Invalid session ID: {}", e))?;
    // Keep the session cookie out of Debug output / logs
    cookie_header.set_sensitive(true);
    headers.insert(COOKIE, cookie_header);
    headers.insert(USER_AGENT, HeaderValue::from_static("Agora/1.0 (stash-analyzer)"));

    reqwest::Client::builder()
        .default_headers(headers)
        .build()
        .map_err(|e| format!("Failed to build HTTP client: {}", e))
}

/// Send a GET to the character-window stash endpoint through the rate limiter.
/// acquire_slot(StashFetch) -> HTTP -> record_response (or clear_in_flight on
/// network error). On 429, triggers the emergency stop and returns an Err
/// starting with "Rate limited" so the frontend can stop scanning.
/// Every exit path releases the StashFetch in-flight flag.
async fn send_stash_request(client: &reqwest::Client, url: &str) -> Result<reqwest::Response, String> {
    use super::rate_limit_service::{self, EndpointType};

    rate_limit_service::acquire_slot(EndpointType::StashFetch).await?;

    let response = match client.get(url).send().await {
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

/// Fetch stash tab list using character-window API with POESESSID cookie.
/// Reads session credentials from config.
pub async fn fetch_tabs(league: &str) -> Result<Vec<StashTab>, String> {
    let session_id = config_service::get_poe_session_id()
        .ok_or("No POESESSID configured. Please set your session ID in the Stash settings.")?;
    let account = config_service::get_poe_account_name()
        .ok_or("No account name configured. Please set your account name in the Stash settings.")?;

    let client = build_http_client(&session_id)?;

    let url = format!(
        "https://www.pathofexile.com/character-window/get-stash-items?league={}&tabs=1&tabIndex=0&accountName={}",
        urlencoding::encode(league),
        urlencoding::encode(&account)
    );

    println!("[StashService] Fetching tab list: {}", url);

    let response = send_stash_request(&client, &url).await?;

    let status = response.status();
    if !status.is_success() {
        let body = response.text().await.unwrap_or_default();
        if status.as_u16() == 403 {
            return Err("Session expired or invalid. Please update your POESESSID.".to_string());
        }
        return Err(format!("HTTP {}: {}", status.as_u16(), body));
    }

    let data: CharWindowStashResponse = response.json().await
        .map_err(|e| format!("Failed to parse stash response: {}", e))?;

    let tabs = data.tabs.unwrap_or_default();
    let result: Vec<StashTab> = tabs.iter()
        .filter(|t| !t.hidden.unwrap_or(false))
        .map(StashTab::from)
        .collect();

    println!("[StashService] Loaded {} tabs", result.len());
    Ok(result)
}

/// Fetch items from a specific stash tab by index using character-window API.
pub async fn fetch_tab_items(
    league: &str,
    tab_index: u32,
    tab_id: &str,
    tab_name: &str,
    is_poe2: bool,
) -> Result<Vec<StashItem>, String> {
    let session_id = config_service::get_poe_session_id()
        .ok_or("No POESESSID configured.")?;
    let account = config_service::get_poe_account_name()
        .ok_or("No account name configured.")?;

    let client = build_http_client(&session_id)?;

    let url = format!(
        "https://www.pathofexile.com/character-window/get-stash-items?league={}&tabIndex={}&accountName={}",
        urlencoding::encode(league),
        tab_index,
        urlencoding::encode(&account)
    );

    println!("[StashService] Fetching tab {} (index {})", tab_name, tab_index);

    let response = send_stash_request(&client, &url).await?;

    let status = response.status();
    if !status.is_success() {
        let body = response.text().await.unwrap_or_default();
        if status.as_u16() == 403 {
            return Err("Session expired or invalid. Please update your POESESSID.".to_string());
        }
        return Err(format!("HTTP {}: {}", status.as_u16(), body));
    }

    let data: CharWindowStashResponse = response.json().await
        .map_err(|e| format!("Failed to parse stash tab response: {}", e))?;

    // Filter to analyzable items (identified rares)
    let analyzable: Vec<&CharWindowItem> = data.items.iter()
        .filter(|i| is_analyzable_item(i))
        .collect();

    // Check cache for existing items
    let cache = STASH_CACHE.clone();
    let cached_ids: std::collections::HashSet<String> = {
        let guard = cache.read().await;
        guard.get(tab_id)
            .map(|(_, items)| items.keys().cloned().collect())
            .unwrap_or_default()
    };

    let mut new_items: Vec<StashItem> = Vec::new();
    let mut all_item_ids: std::collections::HashSet<String> = std::collections::HashSet::new();

    for api_item in &analyzable {
        all_item_ids.insert(api_item.id.clone());
        if !cached_ids.contains(&api_item.id) {
            let mut item = convert_api_item(api_item, tab_id, tab_name);
            analyze_item_tiers(&mut item, is_poe2);
            new_items.push(item);
        }
    }

    // Update cache: add new items, remove items no longer in tab
    {
        let mut guard = cache.write().await;
        let entry = guard.entry(tab_id.to_string())
            .or_insert_with(|| (tab_name.to_string(), HashMap::new()));
        entry.0 = tab_name.to_string();

        for item in &new_items {
            entry.1.insert(item.id.clone(), item.clone());
        }

        entry.1.retain(|id, _| all_item_ids.contains(id));
    }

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
        match serde_json::to_string_pretty(&data) {
            Ok(json) => {
                match std::fs::write(&path, &json) {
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
        for item in items {
            all_items.push(item.clone());
            items_map.insert(item.id.clone(), item);
        }
        guard.insert(tab_id, (tab_name, items_map));
    }

    all_items.sort_by(|a, b| b.tier_score.cmp(&a.tier_score));
    println!("[StashService] Loaded {} items from disk cache (league: {})", all_items.len(), league);
    all_items
}

// ============================================================
// Scan status
// ============================================================

pub async fn get_scan_status() -> StashScanStatus {
    let status = SCAN_STATUS.clone();
    let guard = status.read().await;
    guard.clone()
}

#[allow(dead_code)]
pub async fn update_scan_status(f: impl FnOnce(&mut StashScanStatus)) {
    let status = SCAN_STATUS.clone();
    let mut guard = status.write().await;
    f(&mut guard);
}

// ============================================================
// Tier analysis
// ============================================================

/// Extract numeric values from a mod text string.
/// E.g., "+120 to maximum Life" -> [120.0]
/// E.g., "Adds 10 to 15 Cold Damage" -> [10.0, 15.0]
fn extract_mod_values(mod_text: &str) -> Vec<f64> {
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
fn analyze_item_tiers(item: &mut StashItem, is_poe2: bool) {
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

    for mod_text in &item.explicit_mods {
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
        let tier_match = if !candidates.is_empty() {
            let item_class_str = item_tag.as_deref()
                .map(|t| item_tag_to_item_class(t))
                .unwrap_or("");
            let best = trade_api::select_best_candidate(
                &candidates, "Explicit", &flag, item_class_str, &lookup_key
            );
            if let Some(entry) = best {
                stash_log(&format!("    selected: id='{}' text='{}'", entry.entry.id, entry.entry.text));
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

        let result = ModTierResult {
            mod_text: mod_text.clone(),
            stat_id: None,
            tier: tier_match.as_ref().map(|m| m.tier),
            values: values.clone(),
            mod_group: tier_match.as_ref().map(|m| m.mod_group.clone()),
            min: tier_match.as_ref().map(|m| m.min),
            max: tier_match.as_ref().map(|m| m.max),
        };

        if let Some(ref m) = tier_match {
            if m.tier <= 2 {
                t1_t2_count += 1;
            }
        }

        tier_results.push(result);
    }

    tier_results.sort_by_key(|r| r.tier.unwrap_or(99));

    item.mod_tiers = tier_results;
    item.tier_score = t1_t2_count;
}
