// Ninja Pricing Service - fetches currency pricing from poe.ninja and Poe2Scout
// PoE1: poe.ninja Exchange API (unified endpoint for all currency/item types)
// PoE2: poe.ninja undocumented PoE2 API (primary), Poe2Scout (fallback)
//
// Uses Moka for lock-free TTL-based caching (60 minute default).
// Has its own HTTP client separate from the trade API rate limiter.

use moka::future::Cache;
use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::time::Duration;

use super::currency_service;

/// Callback for reporting progress during pricing fetch (e.g., "Fetching Currency prices...")
pub type ProgressFn = Arc<dyn Fn(&str) + Send + Sync>;

/// Normalize a Currency.json/CurrencyTwo.json category label to match poe.ninja display names.
/// The trade API uses labels like "Cards", "Fragments & Scarabs" but poe.ninja uses
/// "Divination Cards", "Fragments", "Scarabs" etc. This maps them to avoid duplicate categories.
fn normalize_category_for_merge(category: &str, item_name: &str, existing_categories: &std::collections::HashSet<String>) -> String {
    // If the category already exists in priced items, use it as-is (no mismatch)
    if existing_categories.contains(category) {
        return category.to_string();
    }

    // PoE1 mappings: Currency.json label → poe.ninja display name
    // Derived from KNOWN_POE_API_TO_NINJA
    match category {
        "Cards" => "Divination Cards".to_string(),
        "Fragments & Scarabs" => {
            if item_name.to_lowercase().contains("scarab") {
                "Scarabs".to_string()
            } else {
                "Fragments".to_string()
            }
        }
        "Fossils & Resonators" => {
            if item_name.to_lowercase().contains("resonator") {
                "Resonators".to_string()
            } else {
                "Fossils".to_string()
            }
        }
        "Tattoos & Omens" => {
            if item_name.to_lowercase().contains("omen") {
                "Omens".to_string()
            } else {
                "Tattoos".to_string()
            }
        }
        "Oils & Extractor" => "Oils".to_string(),
        "Expedition Currency" => "Expedition".to_string(),
        // PoE2 scout fallback mappings
        "Ritual" if existing_categories.contains("Omens") => "Omens".to_string(),
        "Ultimatum" if existing_categories.contains("Soul Cores") => "Soul Cores".to_string(),
        // No match — keep original (genuinely new category like "Djinn Coins")
        _ => category.to_string(),
    }
}

/// Merge all currencies from CurrencyTwo/Currency.json into the pricing items list.
/// Currencies already present (by name) are skipped; new ones get chaos_value=0.0.
/// Category names are normalized to match poe.ninja display names to avoid duplicates.
fn merge_unpriced_currencies(items: &mut Vec<PricingItem>, is_poe2: bool) {
    let all_entries = currency_service::get_all_currency_entries(is_poe2);
    if all_entries.is_empty() { return; }

    let existing_names: std::collections::HashSet<String> = items.iter()
        .map(|i| i.name.to_lowercase())
        .collect();

    let existing_categories: std::collections::HashSet<String> = items.iter()
        .map(|i| i.category.clone())
        .collect();

    let mut added = 0usize;
    for entry in &all_entries {
        if existing_names.contains(&entry.text.to_lowercase()) { continue; }

        let icon = if !entry.image.is_empty() {
            Some(format!("https://web.poecdn.com{}", entry.image))
        } else {
            currency_service::get_icon_url(&entry.text, is_poe2)
        };

        items.push(PricingItem {
            id: entry.id.clone(),
            name: entry.text.clone(),
            icon,
            category: normalize_category_for_merge(&entry.category, &entry.text, &existing_categories),
            chaos_value: 0.0,
            high_tier_value: 0.0,
            change_7d: None,
            ninja_api_type: None,
            details_id: None,
            volume: None,
            max_volume_currency: None,
            max_volume_rate: None,
            sparkline_data: None,
        });
        added += 1;
    }

    if added > 0 {
        println!("[NinjaPricing] Merged {} unpriced currencies from trade API static data", added);
    }
}

/// Sort pricing items: priced items first (by chaos_value desc), unpriced items last (alphabetical)
fn sort_pricing_items(items: &mut Vec<PricingItem>) {
    items.sort_by(|a, b| {
        let a_priced = a.chaos_value > 0.0;
        let b_priced = b.chaos_value > 0.0;
        match (a_priced, b_priced) {
            (true, false) => std::cmp::Ordering::Less,
            (false, true) => std::cmp::Ordering::Greater,
            (true, true) => b.chaos_value.partial_cmp(&a.chaos_value).unwrap_or(std::cmp::Ordering::Equal),
            (false, false) => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
        }
    });
}

// ============================================================================
// Public types
// ============================================================================

/// Snapshot of all currency pricing data
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PricingSnapshot {
    pub items: Vec<PricingItem>,
    pub high_tier_currency_name: String,
    pub categories: Vec<String>,
    pub error_message: Option<String>,
    pub data_timestamp: Option<String>,
    pub data_source: Option<String>,
    pub fetch_time: String,
    /// True when data hasn't changed since last fetch (upstream updates ~hourly)
    #[serde(default)]
    pub data_unchanged: bool,
    /// League and game this snapshot belongs to — lets the frontend ignore
    /// background refreshes for a league/game it isn't showing.
    #[serde(default)]
    pub league: String,
    #[serde(default)]
    pub is_poe2: bool,
}

/// Individual currency/item pricing data
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PricingItem {
    pub id: String,
    pub name: String,
    pub icon: Option<String>,
    pub category: String,
    pub chaos_value: f64,
    pub high_tier_value: f64,
    /// 7-day total change percentage from poe.ninja sparkline data
    pub change_7d: Option<f64>,
    /// poe.ninja API type name for history endpoint (e.g., "Currency", "Fragment", "Oil", "DivinationCard")
    pub ninja_api_type: Option<String>,
    /// poe.ninja detailsId slug for history endpoint (e.g., "divine-orb", "offering-to-the-goddess")
    pub details_id: Option<String>,
    /// Trade volume in chaos-equivalent from poe.ninja (volumePrimaryValue)
    pub volume: Option<f64>,
    /// Which denomination has the highest trading volume (e.g., "divine", "chaos")
    pub max_volume_currency: Option<String>,
    /// Exchange rate for the highest-volume denomination
    pub max_volume_rate: Option<f64>,
    /// 7-day sparkline data points from poe.ninja (PoE1 only)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sparkline_data: Option<Vec<Option<f64>>>,
}

// ============================================================================
// HTTP client: the shared services::http client (timeouts + User-Agent).
// poe.ninja is not a GGG endpoint, so these calls bypass the rate limiter.
// ============================================================================

fn pricing_client() -> &'static reqwest::Client {
    super::http::client()
}

// ============================================================================
// Moka cache (5-minute TTL, lock-free concurrent access)
// ============================================================================

/// The Currency category's ETag at the last check, per league+game (see
/// `currency_data_changed`)
static CURRENCY_ETAGS: Lazy<std::sync::Mutex<std::collections::HashMap<String, String>>> =
    Lazy::new(|| std::sync::Mutex::new(std::collections::HashMap::new()));

/// Has poe.ninja published new currency data since the last check?
///
/// A conditional GET of the Currency category (`If-None-Match` with the last
/// ETag): an unchanged answer is a body-less 304, so this can run every few
/// minutes (poe.ninja's CDN keeps responses up to 30 min, `max-age=1800`; it
/// updates roughly hourly). The first check of a league only records the ETag
/// and answers false (the startup refresh fetches anyway).
pub async fn currency_data_changed(league: &str, is_poe2: bool) -> Result<bool, String> {
    let key = format!("{}_{}", league, if is_poe2 { "poe2" } else { "poe1" });
    let url = format!(
        "https://poe.ninja/{}/api/economy/exchange/current/overview?league={}&type=Currency",
        if is_poe2 { "poe2" } else { "poe1" },
        urlencoding::encode(league)
    );
    let known = CURRENCY_ETAGS.lock().ok().and_then(|m| m.get(&key).cloned());
    let mut req = pricing_client().get(&url);
    if let Some(ref etag) = known {
        req = req.header(reqwest::header::IF_NONE_MATCH, etag.as_str());
    }
    let resp = req.send().await.map_err(|e| format!("HTTP error: {}", e))?;
    if resp.status() == reqwest::StatusCode::NOT_MODIFIED {
        return Ok(false);
    }
    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status()));
    }
    let etag = resp
        .headers()
        .get(reqwest::header::ETAG)
        .and_then(|v| v.to_str().ok())
        .map(String::from);
    let Some(etag) = etag else { return Ok(false) }; // no ETag: rely on the hourly refresh
    if let Ok(mut m) = CURRENCY_ETAGS.lock() {
        m.insert(key, etag.clone());
    }
    Ok(known.is_some_and(|k| k != etag))
}

static PRICING_CACHE: Lazy<Cache<String, PricingSnapshot>> = Lazy::new(|| {
    Cache::builder()
        .max_capacity(50)
        .time_to_live(Duration::from_secs(3600)) // 60 min (matches poe.ninja update cycle)
        .time_to_idle(Duration::from_secs(7200)) // 2 hr idle
        .build()
});

/// Short-lived, memory-only cache for degraded snapshots (some categories failed).
/// They must not live in PRICING_CACHE/disk for an hour, but without any cache
/// every convert_currency() call would re-fetch every category from poe.ninja.
static DEGRADED_CACHE: Lazy<Cache<String, PricingSnapshot>> = Lazy::new(|| {
    Cache::builder()
        .max_capacity(10)
        .time_to_live(Duration::from_secs(300)) // 5 min, then retry
        .build()
});

// ============================================================================
// Disk cache (persists PricingSnapshot across app restarts)
// ============================================================================

/// Get the disk cache file path for a league/game combination.
fn get_pricing_cache_path(league: &str, is_poe2: bool) -> Option<std::path::PathBuf> {
    let sanitized = league.replace(|c: char| !c.is_alphanumeric() && c != '-' && c != '_', "_");
    let game = if is_poe2 { "poe2" } else { "poe1" };
    dirs::config_dir().map(|p| p.join("Agora").join("Data").join(format!("PricingCache_{}_{}.json", sanitized, game)))
}

/// Save a pricing snapshot to disk for cross-restart caching.
fn save_snapshot_to_disk(league: &str, is_poe2: bool, snapshot: &PricingSnapshot) {
    if let Some(path) = get_pricing_cache_path(league, is_poe2) {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        match serde_json::to_string(snapshot) {
            Ok(json) => {
                if let Err(e) = super::fs_util::write_atomic(&path, json.as_bytes()) {
                    println!("[NinjaPricing] Failed to write disk cache: {}", e);
                }
            }
            Err(e) => println!("[NinjaPricing] Failed to serialize snapshot for disk: {}", e),
        }
    }
}

/// Load a pricing snapshot from disk if it exists and is still fresh (< 45 minutes old).
/// True if the snapshot priced anything besides Chaos Orb (always 1.0, and added
/// synthetically even when every source failed). Degraded snapshots must not be
/// cached, or a transient API failure sticks for the whole cache lifetime.
fn has_real_prices(snapshot: &PricingSnapshot) -> bool {
    snapshot.items.iter().any(|i| i.chaos_value > 0.0 && !i.name.eq_ignore_ascii_case("Chaos Orb"))
}

/// Only complete snapshots go into the 60-min memory cache and the disk cache.
/// Partial ones (error_message set, e.g. a category failed) are shown but retried.
fn is_cacheable_snapshot(snapshot: &PricingSnapshot) -> bool {
    snapshot.error_message.is_none() && has_real_prices(snapshot)
}

fn load_snapshot_from_disk(league: &str, is_poe2: bool) -> Option<PricingSnapshot> {
    let path = get_pricing_cache_path(league, is_poe2)?;
    let contents = std::fs::read_to_string(&path).ok()?;
    let snapshot: PricingSnapshot = serde_json::from_str(&contents).ok()?;

    // Ignore degraded snapshots (e.g. only the synthetic Chaos Orb row after a failed fetch)
    if !has_real_prices(&snapshot) {
        println!("[NinjaPricing] Disk cache for {}_{} has no real prices — ignoring", league, if is_poe2 { "poe2" } else { "poe1" });
        return None;
    }

    // Check freshness using fetch_time
    let fetch_time = chrono::NaiveDateTime::parse_from_str(&snapshot.fetch_time, "%Y-%m-%d %H:%M:%S").ok()?;
    let age_minutes = (chrono::Local::now().naive_local() - fetch_time).num_minutes();
    if age_minutes < 45 {
        println!("[NinjaPricing] Disk cache hit for {}_{} ({}min old)", league, if is_poe2 { "poe2" } else { "poe1" }, age_minutes);
        Some(snapshot)
    } else {
        println!("[NinjaPricing] Disk cache stale for {}_{} ({}min old, threshold 45min)", league, if is_poe2 { "poe2" } else { "poe1" }, age_minutes);
        None
    }
}

// ============================================================================
// API type query sets
// PoE1 types are derived dynamically from the PoE Trade API static data
// categories (Currency.json), mapped to poe.ninja Exchange API type names.
// POE1_EXCHANGE_TYPES_FALLBACK is used only if Currency.json hasn't loaded.
// ============================================================================

/// Fallback PoE1 types to query if currency data hasn't been loaded yet.
const POE1_EXCHANGE_TYPES_FALLBACK: &[(&str, &str)] = &[
    ("Currency", "Currency"),
    ("Fragment", "Fragments"),
    ("Oil", "Oils"),
    ("Incubator", "Incubators"),
    ("Scarab", "Scarabs"),
    ("Fossil", "Fossils"),
    ("Resonator", "Resonators"),
    ("Essence", "Essences"),
    ("DivinationCard", "Divination Cards"),
    ("Artifact", "Expedition"),
    ("Omen", "Omens"),
    ("DeliriumOrb", "Delirium Orbs"),
    ("Tattoo", "Tattoos"),
    ("AllflameEmber", "Allflame Embers"),
    ("Runegraft", "Runegrafts"),
];

/// Known mapping from PoE Trade API category IDs to poe.ninja Exchange API type(s).
/// Some PoE API categories map to multiple ninja types because poe.ninja splits them
/// (e.g., "Delve" contains both Fossils and Resonators on the PoE API, but poe.ninja
/// has separate "Fossil" and "Resonator" types).
const KNOWN_POE_API_TO_NINJA: &[(&str, &[(&str, &str)])] = &[
    // (poe_api_category_id, &[(ninja_type, display_name)])
    ("Currency",       &[("Currency", "Currency")]),
    ("Fragments",      &[("Fragment", "Fragments"), ("Scarab", "Scarabs")]),
    ("Delve",          &[("Fossil", "Fossils"), ("Resonator", "Resonators")]),
    ("Oils",           &[("Oil", "Oils")]),
    ("Incubators",     &[("Incubator", "Incubators")]),
    ("Essences",       &[("Essence", "Essences")]),
    ("Cards",          &[("DivinationCard", "Divination Cards")]),
    ("Ancestor",       &[("Tattoo", "Tattoos"), ("Omen", "Omens")]),
    ("DeliriumOrbs",   &[("DeliriumOrb", "Delirium Orbs")]),
    ("AllflameEmbers", &[("AllflameEmber", "Allflame Embers")]),
    ("Expedition",     &[("Artifact", "Expedition")]),
    ("Runegrafts",     &[("Runegraft", "Runegrafts")]),
];

/// Derive a poe.ninja Exchange API type name from a PoE API category ID.
/// Heuristic: remove trailing 's' (singular form). poe.ninja consistently uses
/// singular CamelCase for type names (e.g., "Fragments" → "Fragment").
fn singularize_to_ninja_type(category_id: &str) -> String {
    if category_id.ends_with('s') && !category_id.ends_with("ss") {
        category_id[..category_id.len() - 1].to_string()
    } else {
        category_id.to_string()
    }
}

/// Build the list of poe.ninja Exchange API types to query for PoE1.
/// Uses category IDs from the PoE Trade API static data (Currency.json) and maps
/// them to poe.ninja type names. Falls back to the hardcoded list if currency data
/// hasn't been loaded yet.
fn build_poe1_exchange_types() -> Vec<(String, String)> {
    let api_category_ids = currency_service::get_category_ids(false);

    if api_category_ids.is_empty() {
        println!("[NinjaPricing] Currency data not loaded, using fallback type list");
        return POE1_EXCHANGE_TYPES_FALLBACK
            .iter()
            .map(|&(ninja_type, display)| (ninja_type.to_string(), display.to_string()))
            .collect();
    }

    let mut result: Vec<(String, String)> = Vec::new();
    let mut seen_ninja_types = std::collections::HashSet::new();

    for cat_id in &api_category_ids {
        // Look up in known mappings
        if let Some(&(_, ninja_types)) = KNOWN_POE_API_TO_NINJA
            .iter()
            .find(|&&(id, _)| id == cat_id.as_str())
        {
            for &(ninja_type, display_name) in ninja_types {
                if seen_ninja_types.insert(ninja_type.to_string()) {
                    result.push((ninja_type.to_string(), display_name.to_string()));
                }
            }
        } else {
            // Unknown category: apply singularization heuristic
            let ninja_type = singularize_to_ninja_type(cat_id);
            if seen_ninja_types.insert(ninja_type.clone()) {
                println!(
                    "[NinjaPricing] New PoE API category '{}' - trying poe.ninja type '{}'",
                    cat_id, ninja_type
                );
                result.push((ninja_type, cat_id.clone()));
            }
        }
    }

    println!(
        "[NinjaPricing] Built {} exchange types from {} API categories",
        result.len(),
        api_category_ids.len()
    );
    result
}

/// PoE2 types to query from Poe2Scout fallback API.
const POE2_SCOUT_TYPES: &[(&str, &str)] = &[
    ("Currency", "Currency"),
    ("Fragments", "Fragments"),
    ("Runes", "Runes"),
    ("Essences", "Essences"),
    ("Talismans", "Talismans"),
    ("Ultimatum", "Soul Cores"),
    ("Ritual", "Omens"),
    ("Expedition", "Expedition"),
    ("Breach", "Breach"),
    ("Delirium", "Delirium"),
    ("UncutGems", "Uncut Gems"),
];

/// Hardcoded scouting report icon (same as C# Strings.Cdn.ScoutingReport).
/// All scouting reports share this generic icon since Currency.json has no individual images.
const SCOUTING_REPORT_ICON: &str = "https://web.poecdn.com/gen/image/WzI1LDE0LHsiZiI6IjJESXRlbXMvQ3VycmVuY3kvU2NvdXRpbmdSZXBvcnQiLCJ3IjoxLCJoIjoxLCJzY2FsZSI6MX1d/584635f3c8/ScoutingReport.png";

// ============================================================================
// poe.ninja Exchange API response types (PoE1)
// Unified format for ALL types (Currency, Fragment, Oil, Scarab, etc.)
// ============================================================================

#[allow(dead_code)] // Fields retained for future analytics use
#[derive(Debug, Deserialize)]
struct NinjaExchangeResponse {
    #[serde(default)]
    core: NinjaExchangeCore,
    #[serde(default)]
    lines: Vec<NinjaExchangeLine>,
    #[serde(default)]
    items: Vec<NinjaExchangeItem>,
}

#[allow(dead_code)]
#[derive(Debug, Deserialize, Default)]
struct NinjaExchangeCore {
    #[serde(default)]
    rates: std::collections::HashMap<String, f64>,
    #[serde(default)]
    primary: String,
    #[serde(default)]
    secondary: String,
}

#[allow(dead_code)]
#[derive(Debug, Deserialize)]
struct NinjaExchangeLine {
    id: String,
    #[serde(rename = "primaryValue", default)]
    primary_value: f64,
    #[serde(rename = "volumePrimaryValue", default)]
    volume_primary_value: f64,
    #[serde(rename = "maxVolumeCurrency", default)]
    max_volume_currency: Option<String>,
    #[serde(rename = "maxVolumeRate", default)]
    max_volume_rate: Option<f64>,
    #[serde(default)]
    sparkline: Option<NinjaSparkline>,
}

#[allow(dead_code)]
#[derive(Debug, Deserialize)]
struct NinjaSparkline {
    #[serde(rename = "totalChange", default)]
    total_change: f64,
    #[serde(default)]
    data: Vec<Option<f64>>,
}

#[allow(dead_code)]
#[derive(Debug, Deserialize)]
struct NinjaExchangeItem {
    id: String,
    name: String,
    #[serde(default)]
    image: Option<String>,
    #[serde(default)]
    category: Option<String>,
    #[serde(rename = "detailsId", default)]
    details_id: Option<String>,
}

// ============================================================================
// Poe2Scout API response types
// ============================================================================

#[derive(Debug, Deserialize)]
struct Poe2ScoutItemsResponse {
    #[serde(default)]
    items: Vec<Poe2ScoutItem>,
    #[serde(default)]
    pages: i32,
}

#[derive(Debug, Deserialize)]
struct Poe2ScoutItem {
    #[serde(default)]
    text: Option<String>,
    #[serde(rename = "apiId", default)]
    api_id: Option<String>,
    #[serde(rename = "iconUrl", default)]
    icon_url: Option<String>,
    #[serde(rename = "currentPrice", default)]
    current_price: Option<f64>,
}

// ============================================================================
// Public API
// ============================================================================

/// Fetch pricing data, using cache if available
pub async fn fetch_pricing(league: &str, is_poe2: bool) -> Result<PricingSnapshot, String> {
    fetch_pricing_with_progress(league, is_poe2, None).await
}

/// Fetch pricing data with optional progress callback for UI updates.
pub async fn fetch_pricing_with_progress(league: &str, is_poe2: bool, progress: Option<ProgressFn>) -> Result<PricingSnapshot, String> {
    let cache_key = format!("{}_{}", league, if is_poe2 { "poe2" } else { "poe1" });

    // Check in-memory cache first
    if let Some(cached) = PRICING_CACHE.get(&cache_key).await {
        return Ok(cached);
    }

    // Check disk cache (survives app restarts, fresh if < 45 minutes old)
    if let Some(mut disk_cached) = load_snapshot_from_disk(league, is_poe2) {
        // Older disk caches predate these fields
        disk_cached.league = league.to_string();
        disk_cached.is_poe2 = is_poe2;
        PRICING_CACHE.insert(cache_key.clone(), disk_cached.clone()).await;
        return Ok(disk_cached);
    }

    // A recent degraded snapshot: don't hammer poe.ninja, retry after its TTL
    if let Some(degraded) = DEGRADED_CACHE.get(&cache_key).await {
        return Ok(degraded);
    }

    // Fetch fresh data from API
    let mut snapshot = if is_poe2 {
        if let Some(ref p) = progress { p("Fetching PoE2 currency data..."); }
        fetch_poe2_pricing(league).await?
    } else {
        fetch_poe1_pricing(league, progress.as_ref()).await?
    };
    snapshot.league = league.to_string();
    snapshot.is_poe2 = is_poe2;

    // Cache successful results (memory + disk) — never cache degraded data
    if is_cacheable_snapshot(&snapshot) {
        PRICING_CACHE.insert(cache_key, snapshot.clone()).await;
        save_snapshot_to_disk(league, is_poe2, &snapshot);
    } else if has_real_prices(&snapshot) {
        DEGRADED_CACHE.insert(cache_key, snapshot.clone()).await;
    }

    Ok(snapshot)
}

/// Convert currency amount using cached pricing data
pub async fn convert_currency(
    from_currency: &str,
    to_currency: &str,
    amount: f64,
    league: &str,
    is_poe2: bool,
) -> Result<Option<f64>, String> {
    let snapshot = fetch_pricing(league, is_poe2).await?;

    if from_currency.eq_ignore_ascii_case(to_currency) {
        return Ok(Some(amount));
    }

    let from_chaos = snapshot.items.iter()
        .find(|i| i.name.eq_ignore_ascii_case(from_currency) || i.id.eq_ignore_ascii_case(from_currency))
        .map(|i| i.chaos_value);

    let to_chaos = snapshot.items.iter()
        .find(|i| i.name.eq_ignore_ascii_case(to_currency) || i.id.eq_ignore_ascii_case(to_currency))
        .map(|i| i.chaos_value);

    match (from_chaos, to_chaos) {
        (Some(from_val), Some(to_val)) if from_val > 0.0 && to_val > 0.0 => {
            Ok(Some(amount * from_val / to_val))
        }
        _ => Ok(None),
    }
}

/// Clear the pricing cache (for manual refresh)
#[allow(dead_code)]
pub async fn clear_cache() {
    PRICING_CACHE.invalidate_all();
    DEGRADED_CACHE.invalidate_all();
}

/// Smart refresh: returns cached data with `data_unchanged=true` if the
/// upstream sample is less than 45 minutes old. Otherwise fetches fresh.
/// poe.ninja updates ~hourly, so refreshing more often returns identical data.
#[allow(dead_code)]
pub async fn fetch_pricing_smart(league: &str, is_poe2: bool, progress: Option<ProgressFn>) -> Result<PricingSnapshot, String> {
    let cache_key = format!("{}_{}", league, if is_poe2 { "poe2" } else { "poe1" });

    if let Some(cached) = PRICING_CACHE.get(&cache_key).await {
        let is_recent = if let Some(ref ts) = cached.data_timestamp {
            // If upstream provides a sample timestamp, use it
            parse_sample_age_minutes(ts).map(|age| age < 45).unwrap_or(false)
        } else {
            // No upstream timestamp — use local fetch_time instead
            chrono::NaiveDateTime::parse_from_str(&cached.fetch_time, "%Y-%m-%d %H:%M:%S")
                .map(|ft| (chrono::Local::now().naive_local() - ft).num_minutes() < 45)
                .unwrap_or(false)
        };

        if is_recent {
            let mut snapshot = cached.clone();
            snapshot.data_unchanged = true;
            return Ok(snapshot);
        }
    }

    // Cache miss or data is old enough — clear cache and fetch fresh
    PRICING_CACHE.remove(&cache_key).await;
    fetch_pricing_with_progress(league, is_poe2, progress).await
}

/// Clear the in-memory pricing cache. The disk cache (fresh < 45 min) is kept, so
/// the hourly background refresh can still reuse a recent snapshot at startup.
pub async fn clear_pricing_cache(league: &str, is_poe2: bool) {
    let cache_key = format!("{}_{}", league, if is_poe2 { "poe2" } else { "poe1" });
    PRICING_CACHE.remove(&cache_key).await;
    DEGRADED_CACHE.remove(&cache_key).await;
}

/// Clear memory AND disk pricing caches — for the user's manual refresh.
/// Previously refresh only cleared memory, so it re-read the disk cache and
/// showed the same data for up to 45 minutes.
pub async fn force_clear_pricing_cache(league: &str, is_poe2: bool) {
    clear_pricing_cache(league, is_poe2).await;
    if let Some(path) = get_pricing_cache_path(league, is_poe2) {
        if path.exists() {
            if let Err(e) = std::fs::remove_file(&path) {
                eprintln!("[NinjaPricing] Failed to remove disk cache {:?}: {}", path, e);
            }
        }
    }
}

/// Parse age in minutes from an ISO 8601 UTC timestamp (handles fractional seconds)
#[allow(dead_code)]
fn parse_sample_age_minutes(ts: &str) -> Option<i64> {
    // Truncate fractional seconds for rfc3339 parsing:
    // "2026-02-22T21:51:01.8317891Z" → "2026-02-22T21:51:01Z"
    let normalized = if let Some(dot_pos) = ts.find('.') {
        format!("{}Z", &ts[..dot_pos])
    } else {
        ts.to_string()
    };
    chrono::DateTime::parse_from_rfc3339(&normalized)
        .ok()
        .map(|dt| (chrono::Utc::now() - dt.to_utc()).num_minutes())
}

/// Get the market ratio for a specific currency in chaos (from cached data)
#[allow(dead_code)]
pub async fn get_market_ratio(item_name: &str, league: &str, is_poe2: bool) -> Option<f64> {
    let cache_key = format!("{}_{}", league, if is_poe2 { "poe2" } else { "poe1" });
    let snapshot = PRICING_CACHE.get(&cache_key).await?;

    snapshot.items.iter()
        .find(|i| i.name.eq_ignore_ascii_case(item_name) || i.id.eq_ignore_ascii_case(item_name))
        .map(|i| i.chaos_value)
}

// ============================================================================
// PoE1 — poe.ninja Exchange API (unified endpoint for all types)
// ============================================================================

async fn fetch_poe1_pricing(league: &str, progress: Option<&ProgressFn>) -> Result<PricingSnapshot, String> {
    let mut all_items: Vec<PricingItem> = Vec::new();
    let mut populated_categories: Vec<String> = Vec::new();
    let mut divine_rate: Option<f64> = None;
    // Categories that failed to fetch — decides error vs. warning vs. cacheable
    let mut failed_categories: Vec<String> = Vec::new();
    let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();

    let exchange_types = build_poe1_exchange_types();
    for (api_name, display_name) in &exchange_types {
        if let Some(p) = progress {
            p(&format!("Fetching {} prices...", display_name));
        }

        match fetch_exchange_category(false, league, api_name, display_name).await {
            Ok((items, core)) => {
                // core.rates["divine"] = divines per chaos (only meaningful for Currency)
                let divine_chaos = if api_name == "Currency" {
                    core.rates.get("divine").copied().filter(|&r| r > 0.0)
                } else {
                    None
                };
                println!("[NinjaPricing] PoE1 {}: {} items", api_name, items.len());
                if !items.is_empty() {
                    populated_categories.push(display_name.to_string());
                }
                if let Some(rate) = divine_chaos {
                    divine_rate = Some(rate);
                }
                all_items.extend(items);
            }
            Err(e) => {
                eprintln!("[NinjaPricing] PoE1 {} failed: {}", api_name, e);
                // Without Currency there is no divine rate and no core currencies —
                // stop now instead of fetching the rest (same as the PoE2 path).
                if is_required_category(api_name) {
                    return Err(format!("Currency category failed: {}", e));
                }
                failed_categories.push(display_name.to_string());
            }
        }

        // Small delay between categories to respect rate limits (~12 req / 5 min)
        tokio::time::sleep(Duration::from_millis(500)).await;
    }

    // Supplementary: Scouting Reports from CurrencyOverview API
    // The Exchange API has no ScoutingReport type, but CurrencyOverview does
    if let Some(p) = progress {
        p("Fetching Scouting Report prices...");
    }
    tokio::time::sleep(Duration::from_millis(500)).await;
    match fetch_poe1_scouting_reports(league).await {
        Ok(items) if !items.is_empty() => {
            println!("[NinjaPricing] PoE1 Scouting Reports: {} items", items.len());
            populated_categories.push("Scouting Reports".to_string());
            all_items.extend(items);
        }
        Ok(_) => println!("[NinjaPricing] PoE1 Scouting Reports: 0 items"),
        Err(e) => {
            eprintln!("[NinjaPricing] PoE1 Scouting Reports failed: {}", e);
            failed_categories.push("Scouting Reports".to_string());
        }
    }

    // Build categories: "All" + only categories that returned items
    let mut categories: Vec<String> = vec!["All".to_string()];
    categories.extend(populated_categories);

    if all_items.is_empty() {
        return Ok(PricingSnapshot {
            items: Vec::new(),
            high_tier_currency_name: "Divine Orb".to_string(),
            categories,
            error_message: Some(format!("No currency data available for league \"{}\". The league may not be supported.", league)),
            data_timestamp: None,
            data_source: Some("poe.ninja".to_string()),
            fetch_time: now,
            data_unchanged: false,
            league: String::new(), // stamped in fetch_pricing_with_progress
            is_poe2: false,
        });
    }

    // Divine rate for high_tier_value calculation: core.rates["divine"] (divines
    // per chaos), else the Divine Orb item's chaos value. There is NO 1.0
    // fallback any more — it made every divine value equal its chaos value
    // (~200x wrong) and that snapshot was cached for up to an hour.
    let divine_chaos = resolve_divine_chaos(divine_rate, &all_items)
        .ok_or_else(|| "No Divine Orb rate in poe.ninja PoE1 data".to_string())?;

    println!("[NinjaPricing] Divine Orb rate: {} chaos (from {})",
        divine_chaos, if divine_rate.is_some() { "core.rates" } else { "item value" });

    // Calculate high-tier values (Divine Orb for PoE1)
    for item in &mut all_items {
        item.high_tier_value = item.chaos_value / divine_chaos;
    }

    // Log notable currencies for diagnostic comparison with poe.ninja website
    if let Some(mirror) = all_items.iter().find(|i| i.name == "Mirror of Kalandra") {
        println!("[NinjaPricing] Mirror of Kalandra: chaos={}, divine={:.1} (divine_chaos={})",
            mirror.chaos_value, mirror.high_tier_value, divine_chaos);
    }

    // Merge unpriced currencies from trade API static data
    merge_unpriced_currencies(&mut all_items, false);

    // Rebuild categories from all items (including newly merged unpriced ones)
    let mut seen_cats = std::collections::HashSet::new();
    categories = vec!["All".to_string()];
    for item in &all_items {
        if seen_cats.insert(item.category.clone()) {
            categories.push(item.category.clone());
        }
    }

    // Sort: priced items first (descending), unpriced last (alphabetical)
    sort_pricing_items(&mut all_items);

    Ok(PricingSnapshot {
        items: all_items,
        high_tier_currency_name: "Divine Orb".to_string(),
        categories,
        // A partial snapshot is returned for display but carries a warning;
        // error_message.is_some() also keeps it out of the long-lived caches.
        error_message: partial_failure_warning(&failed_categories),
        data_timestamp: None,
        data_source: Some("poe.ninja Exchange".to_string()),
        fetch_time: now,
        data_unchanged: false,
        league: String::new(), // stamped in fetch_pricing_with_progress
        is_poe2: false,
    })
}

/// Exchange category without which a snapshot is useless (no divine/exalted
/// rate, no core currencies): its failure fails the whole fetch (PoE1 and PoE2).
fn is_required_category(api_name: &str) -> bool {
    api_name == "Currency"
}

/// Chaos per Divine Orb from `core.rates["divine"]` (divines per chaos) or, failing
/// that, the Divine Orb row's chaos value. None if neither is a positive finite number.
fn resolve_divine_chaos(divine_rate: Option<f64>, items: &[PricingItem]) -> Option<f64> {
    divine_rate
        .filter(|r| r.is_finite() && *r > 0.0)
        .map(|r| 1.0 / r)
        .or_else(|| items.iter().find(|i| i.name == "Divine Orb").map(|i| i.chaos_value))
        .filter(|v| v.is_finite() && *v > 0.0)
}

/// Warning shown with a snapshot when some (non-Currency) categories failed.
fn partial_failure_warning(failed_categories: &[String]) -> Option<String> {
    if failed_categories.is_empty() {
        None
    } else {
        Some(format!(
            "Some categories failed to load ({}). Prices shown may be incomplete; they will be retried on the next refresh.",
            failed_categories.join(", ")
        ))
    }
}

/// Fetch a single category from poe.ninja's Exchange API (PoE1 or PoE2).
/// Returns (items, core). Item `chaos_value`/`volume` are always converted to chaos.
///
/// `core.primary` is the unit of `primaryValue`: "chaos" for PoE1, "divine" for
/// PoE2 (as of Nov 2026). `core.rates[x]` = units of x per 1 primary. For a
/// non-chaos primary we convert with `rates["chaos"]` (chaos per primary).
async fn fetch_exchange_category(
    is_poe2: bool,
    league: &str,
    api_name: &str,
    display_name: &str,
) -> Result<(Vec<PricingItem>, NinjaExchangeCore), String> {
    let url = format!(
        "https://poe.ninja/{}/api/economy/exchange/current/overview?league={}&type={}",
        if is_poe2 { "poe2" } else { "poe1" },
        urlencoding::encode(league),
        api_name
    );

    let resp = pricing_client().get(&url).send().await
        .map_err(|e| format!("HTTP error: {}", e))?;

    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status()));
    }

    let data: NinjaExchangeResponse = resp.json().await
        .map_err(|e| format!("JSON parse error: {}", e))?;

    // Factor converting primaryValue → chaos
    let to_chaos = if data.core.primary.is_empty() || data.core.primary == "chaos" {
        1.0
    } else {
        match data.core.rates.get("chaos").copied().filter(|&r| r > 0.0) {
            Some(rate) => rate,
            None if data.lines.is_empty() => 1.0, // empty category — nothing to convert
            None => {
                return Err(format!(
                    "No chaos rate for primary currency '{}' in {} response",
                    data.core.primary, api_name
                ));
            }
        }
    };

    // Build item metadata lookup (join on id)
    let mut item_map: std::collections::HashMap<&str, &NinjaExchangeItem> = std::collections::HashMap::new();
    for item in &data.items {
        item_map.insert(&item.id, item);
    }

    let items: Vec<PricingItem> = data.lines.iter()
        .filter(|line| line.primary_value > 0.0)
        .filter_map(|line| {
            let item_info = item_map.get(line.id.as_str());
            let name = item_info
                .map(|i| i.name.clone())
                .unwrap_or_else(|| line.id.clone());

            // Build icon URL: Exchange API returns relative paths, need prefix
            // DivinationCard items have no image in the Exchange API — use generic card icon
            let icon = item_info
                .and_then(|i| i.image.as_ref())
                .map(|img| {
                    if img.starts_with("http") {
                        img.clone()
                    } else {
                        format!("https://web.poecdn.com{}", img)
                    }
                })
                .or_else(|| currency_service::get_icon_url(&name, is_poe2))
                .or_else(|| if api_name == "DivinationCard" {
                    Some("https://web.poecdn.com/gen/image/WzI1LDE0LHsiZiI6IjJESXRlbXMvRGl2aW5hdGlvbi9JbnZlbnRvcnlJY29uIiwidyI6MSwiaCI6MSwic2NhbGUiOjF9XQ/f34bf8cbb5/InventoryIcon.png".to_string())
                } else {
                    None
                });

            Some(PricingItem {
                id: line.id.clone(),
                name,
                icon,
                category: display_name.to_string(),
                chaos_value: line.primary_value * to_chaos,
                high_tier_value: 0.0, // calculated later by the caller
                change_7d: line.sparkline.as_ref().map(|s| s.total_change),
                // Price history (fetch_currency_history) only supports the PoE1
                // details endpoint, so leave these unset for PoE2 (history hidden).
                ninja_api_type: if is_poe2 { None } else { Some(api_name.to_string()) },
                details_id: if is_poe2 { None } else { item_info.and_then(|i| i.details_id.clone()) },
                volume: if line.volume_primary_value > 0.0 { Some(line.volume_primary_value * to_chaos) } else { None },
                max_volume_currency: line.max_volume_currency.clone(),
                max_volume_rate: line.max_volume_rate,
                sparkline_data: line.sparkline.as_ref().map(|s| s.data.clone()),
            })
        })
        .collect();

    Ok((items, data.core))
}

// ============================================================================
// poe.ninja CurrencyOverview API (legacy/data API)
// Used as supplementary source for items not in the Exchange API (e.g., Scouting Reports)
// ============================================================================

#[derive(Debug, Deserialize)]
struct NinjaCurrencyOverviewResponse {
    #[serde(default)]
    lines: Vec<NinjaCurrencyOverviewLine>,
    #[serde(rename = "currencyDetails", default)]
    currency_details: Vec<NinjaCurrencyDetail>,
}

#[derive(Debug, Deserialize)]
struct NinjaCurrencyOverviewLine {
    #[serde(rename = "currencyTypeName", default)]
    currency_type_name: String,
    #[serde(rename = "chaosEquivalent", default)]
    chaos_equivalent: f64,
    #[serde(rename = "detailsId", default)]
    details_id: Option<String>,
}

#[derive(Debug, Deserialize)]
struct NinjaCurrencyDetail {
    name: String,
    #[serde(default)]
    icon: Option<String>,
    #[serde(rename = "tradeId", default)]
    #[allow(dead_code)]
    trade_id: Option<String>,
}

/// Fetch Scouting Reports from poe.ninja's CurrencyOverview API.
/// The Exchange API has no ScoutingReport type, but CurrencyOverview includes them
/// under type=Currency alongside all other currency items.
async fn fetch_poe1_scouting_reports(league: &str) -> Result<Vec<PricingItem>, String> {
    let url = format!(
        "https://poe.ninja/api/data/currencyoverview?league={}&type=Currency",
        urlencoding::encode(league)
    );

    let resp = pricing_client().get(&url).send().await
        .map_err(|e| format!("HTTP error: {}", e))?;

    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status()));
    }

    let data: NinjaCurrencyOverviewResponse = resp.json().await
        .map_err(|e| format!("JSON parse error: {}", e))?;

    // Build icon lookup from currencyDetails
    let mut icon_lookup: std::collections::HashMap<&str, &str> = std::collections::HashMap::new();
    for detail in &data.currency_details {
        if let Some(ref icon) = detail.icon {
            icon_lookup.insert(&detail.name, icon.as_str());
        }
    }

    // Filter to only Scouting Report items
    let items: Vec<PricingItem> = data.lines.iter()
        .filter(|line| line.currency_type_name.contains("Scouting Report"))
        .filter(|line| line.chaos_equivalent > 0.0)
        .map(|line| {
            // Icon: CurrencyOverview detail > currency_service > hardcoded fallback
            let icon = icon_lookup.get(line.currency_type_name.as_str())
                .map(|img| {
                    if img.starts_with("http") { img.to_string() }
                    else { format!("https://web.poecdn.com{}", img) }
                })
                .or_else(|| currency_service::get_icon_url(&line.currency_type_name, false))
                .unwrap_or_else(|| SCOUTING_REPORT_ICON.to_string());

            PricingItem {
                id: line.details_id.clone().unwrap_or_else(||
                    line.currency_type_name.to_lowercase().replace(' ', "-")),
                name: line.currency_type_name.clone(),
                icon: Some(icon),
                category: "Scouting Reports".to_string(),
                chaos_value: line.chaos_equivalent,
                high_tier_value: 0.0, // calculated later in fetch_poe1_pricing
                change_7d: None,      // CurrencyOverview doesn't have sparklines
                ninja_api_type: Some("Currency".to_string()),
                details_id: line.details_id.clone(),
                volume: None,
                max_volume_currency: None,
                max_volume_rate: None,
                sparkline_data: None,
            }
        })
        .collect();

    Ok(items)
}

// ============================================================================
// PoE2 — poe.ninja undocumented API (primary) + Poe2Scout (fallback)
// ============================================================================

async fn fetch_poe2_pricing(league: &str) -> Result<PricingSnapshot, String> {
    // Try poe.ninja PoE2 API first (faster, single request)
    match fetch_poe2_ninja(league).await {
        Ok(snapshot) if !snapshot.items.is_empty() => {
            println!("[NinjaPricing] PoE2 poe.ninja: {} items", snapshot.items.len());
            return Ok(snapshot);
        }
        Ok(_) => {
            println!("[NinjaPricing] PoE2 poe.ninja returned empty, falling back to Poe2Scout");
        }
        Err(e) => {
            println!("[NinjaPricing] PoE2 poe.ninja failed: {}, falling back to Poe2Scout", e);
        }
    }

    // Fallback to Poe2Scout
    fetch_poe2_scout(league).await
}

/// poe.ninja PoE2 Exchange API types (verified against the live API Nov 2026;
/// unknown types return an empty list). (api type, display category)
const POE2_EXCHANGE_TYPES: &[(&str, &str)] = &[
    ("Currency", "Currency"),
    ("Fragments", "Fragments"),
    ("Runes", "Runes"),
    ("Essences", "Essences"),
    ("SoulCores", "Soul Cores"),
    ("Idols", "Idols"),
    ("Ritual", "Omens"),
    ("Expedition", "Expedition"),
    ("Delirium", "Delirium"),
    ("Breach", "Breach"),
    ("Abyss", "Abyss"),
    ("UncutGems", "Uncut Gems"),
    ("LineageSupportGems", "Lineage Gems"),
];

/// Fetch PoE2 pricing from poe.ninja's Exchange API (same API family as PoE1).
///
/// History: the old `poe2/api/economy/currencyexchange/overview` endpoint started
/// returning 404, so every PoE2 fetch fell back to Poe2Scout (whose API also moved)
/// and the Currency tab showed only Chaos Orb. The Exchange API's PoE2 prices are
/// divine-denominated; `fetch_exchange_category` converts them to chaos.
async fn fetch_poe2_ninja(league: &str) -> Result<PricingSnapshot, String> {
    let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let mut items: Vec<PricingItem> = Vec::new();
    // chaos per Exalted Orb, from core.rates of the Currency response
    let mut exalted_chaos: Option<f64> = None;

    for (i, (api_name, display_name)) in POE2_EXCHANGE_TYPES.iter().enumerate() {
        if i > 0 {
            // Small delay between categories to be polite to poe.ninja
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        match fetch_exchange_category(true, league, api_name, display_name).await {
            Ok((cat_items, core)) => {
                println!("[NinjaPricing] PoE2 {}: {} items", api_name, cat_items.len());
                if *api_name == "Currency" {
                    // rates are "units per 1 primary": chaos/exalted per divine
                    let chaos = core.rates.get("chaos").copied();
                    let exalted = core.rates.get("exalted").copied();
                    if let (Some(c), Some(e)) = (chaos, exalted) {
                        if c > 0.0 && e > 0.0 {
                            exalted_chaos = Some(c / e);
                        }
                    }
                }
                items.extend(cat_items);
            }
            // Without the Currency category the snapshot is useless (no exalted rate,
            // no core currencies) — fail so the caller can fall back / not cache it.
            Err(e) if is_required_category(api_name) => {
                return Err(format!("Currency category failed: {}", e));
            }
            Err(e) => eprintln!("[NinjaPricing] PoE2 {} failed: {}", api_name, e),
        }
    }

    // Ensure Chaos Orb is present with value 1
    if !items.iter().any(|i| i.name.eq_ignore_ascii_case("Chaos Orb")) {
        items.push(PricingItem {
            id: "chaos".to_string(),
            name: "Chaos Orb".to_string(),
            icon: currency_service::get_icon_url("Chaos Orb", true),
            category: "Currency".to_string(),
            chaos_value: 1.0,
            high_tier_value: 0.0,
            change_7d: None,
            ninja_api_type: None,
            details_id: None,
            volume: None,
            max_volume_currency: None,
            max_volume_rate: None,
            sparkline_data: None,
        });
    }

    // Exalted Orb value in chaos (PoE2 high-tier display currency)
    let exalted_chaos = exalted_chaos
        .or_else(|| items.iter()
            .find(|i| i.name.eq_ignore_ascii_case("Exalted Orb"))
            .map(|i| i.chaos_value)
            .filter(|&v| v > 0.0))
        .ok_or_else(|| "No Exalted Orb rate in poe.ninja PoE2 data".to_string())?;

    println!("[NinjaPricing] PoE2 Exalted Orb rate: {} chaos", exalted_chaos);
    for item in &mut items {
        item.high_tier_value = item.chaos_value / exalted_chaos;
    }

    // Merge unpriced currencies from trade API static data
    merge_unpriced_currencies(&mut items, true);

    // Sort: priced items first (descending), unpriced last (alphabetical)
    sort_pricing_items(&mut items);

    // Build categories dynamically from items that have data
    let mut seen = std::collections::HashSet::new();
    let mut populated_categories: Vec<String> = Vec::new();
    for item in &items {
        if seen.insert(item.category.clone()) {
            populated_categories.push(item.category.clone());
        }
    }
    let categories: Vec<String> = std::iter::once("All".to_string())
        .chain(populated_categories)
        .collect();

    Ok(PricingSnapshot {
        items,
        high_tier_currency_name: "Exalted Orb".to_string(),
        categories,
        error_message: None,
        data_timestamp: None,
        data_source: Some("poe.ninja Exchange".to_string()),
        fetch_time: now,
        data_unchanged: false,
        league: String::new(), // stamped in fetch_pricing_with_progress
        is_poe2: false,
    })
}

async fn fetch_poe2_scout(league: &str) -> Result<PricingSnapshot, String> {
    let mut all_items: Vec<PricingItem> = Vec::new();
    let mut populated_categories: Vec<String> = Vec::new();
    let mut seen_names = std::collections::HashSet::new();
    let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();

    for &(api_name, display_name) in POE2_SCOUT_TYPES {
        match fetch_poe2_scout_category(league, api_name, display_name).await {
            Ok(items) => {
                let mut added_any = false;
                for item in items {
                    if seen_names.insert(item.name.clone()) {
                        all_items.push(item);
                        added_any = true;
                    }
                }
                if added_any {
                    populated_categories.push(display_name.to_string());
                }
            }
            Err(e) => {
                eprintln!("[NinjaPricing] Poe2Scout {} failed: {}", api_name, e);
            }
        }

        // Small delay between categories
        tokio::time::sleep(Duration::from_millis(600)).await;
    }

    // Ensure Chaos Orb is present
    if !all_items.iter().any(|i| i.name.eq_ignore_ascii_case("Chaos Orb")) {
        all_items.push(PricingItem {
            id: "chaos".to_string(),
            name: "Chaos Orb".to_string(),
            icon: currency_service::get_icon_url("Chaos Orb", true),
            category: "Currency".to_string(),
            chaos_value: 1.0,
            high_tier_value: 0.0,
            change_7d: None,
            ninja_api_type: None,
            details_id: None,
            volume: None,
            max_volume_currency: None,
            max_volume_rate: None,
            sparkline_data: None,
        });
    }

    // Calculate Exalted values
    let exalted_chaos = all_items.iter()
        .find(|i| i.name.eq_ignore_ascii_case("Exalted Orb"))
        .map(|i| i.chaos_value)
        .unwrap_or(0.03);

    if exalted_chaos > 0.0 {
        for item in &mut all_items {
            item.high_tier_value = item.chaos_value / exalted_chaos;
        }
    }

    // Merge unpriced currencies from trade API static data
    merge_unpriced_currencies(&mut all_items, true);

    // Sort: priced items first (descending), unpriced last (alphabetical)
    sort_pricing_items(&mut all_items);

    // Rebuild categories from all items (including newly merged unpriced ones)
    let mut seen_cats = std::collections::HashSet::new();
    let mut categories: Vec<String> = vec!["All".to_string()];
    for item in &all_items {
        if seen_cats.insert(item.category.clone()) {
            categories.push(item.category.clone());
        }
    }

    if all_items.is_empty() {
        return Ok(PricingSnapshot {
            items: Vec::new(),
            high_tier_currency_name: "Exalted Orb".to_string(),
            categories,
            error_message: Some(format!("No currency data available for league \"{}\". Poe2Scout may not have data yet.", league)),
            data_timestamp: None,
            data_source: Some("poe2scout".to_string()),
            fetch_time: now,
            data_unchanged: false,
            league: String::new(), // stamped in fetch_pricing_with_progress
            is_poe2: false,
        });
    }

    println!("[NinjaPricing] Poe2Scout total: {} items", all_items.len());

    Ok(PricingSnapshot {
        items: all_items,
        high_tier_currency_name: "Exalted Orb".to_string(),
        categories,
        error_message: None,
        data_timestamp: None,
        data_source: Some("poe2scout".to_string()),
        fetch_time: now,
        data_unchanged: false,
        league: String::new(), // stamped in fetch_pricing_with_progress
        is_poe2: false,
    })
}

// ============================================================================
// poe.ninja History API (for inline charts)
// All types use the same unified endpoint: /economy/exchange/current/details
// with type={api_type}&id={detailsId} (slug)
// ============================================================================

/// Exchange details response: { pairs: [{ id, history: [{ timestamp, rate }] }] }
#[derive(Debug, Deserialize)]
struct NinjaExchangeDetailsResponse {
    pairs: Vec<NinjaExchangePair>,
}

#[derive(Debug, Deserialize)]
struct NinjaExchangePair {
    id: String,
    history: Vec<NinjaExchangeHistoryEntry>,
}

#[derive(Debug, Deserialize)]
struct NinjaExchangeHistoryEntry {
    timestamp: String,
    rate: f64,
}

/// A single data point returned to the frontend for charting
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NinjaHistoryPoint {
    pub count: i32,
    pub value: f64,
    #[serde(rename = "daysAgo")]
    pub days_ago: i32,
}

/// History data for one currency pair (e.g. "chaos", "divine")
#[derive(Debug, Clone, Serialize)]
pub struct HistoryPairData {
    pub id: String,
    pub points: Vec<NinjaHistoryPoint>,
}

/// Full history response containing all available pairs
#[derive(Debug, Clone, Serialize)]
pub struct CurrencyHistoryResponse {
    pub pairs: Vec<HistoryPairData>,
}

/// Convert an ISO timestamp (e.g. "2026-02-23T00:00:00Z") to days ago from today.
fn days_ago_from_timestamp(timestamp: &str) -> i32 {
    use chrono::{NaiveDate, Utc};
    let date_str = &timestamp[..10.min(timestamp.len())];
    if let Ok(date) = NaiveDate::parse_from_str(date_str, "%Y-%m-%d") {
        let today = Utc::now().date_naive();
        (today - date).num_days().max(0) as i32
    } else {
        0
    }
}

/// Fetch historical pricing data for any item type from poe.ninja.
/// Uses the unified exchange/details endpoint with detailsId slug.
/// Returns all available pairs (e.g. "chaos", "divine") so the frontend
/// can select the appropriate denomination for display.
pub async fn fetch_currency_history(
    league: &str,
    api_type: &str,
    details_id: &str,
) -> Result<CurrencyHistoryResponse, String> {
    let url = format!(
        "https://poe.ninja/poe1/api/economy/exchange/current/details?league={}&type={}&id={}",
        urlencoding::encode(league),
        urlencoding::encode(api_type),
        urlencoding::encode(details_id)
    );

    println!("[NinjaPricing] Fetching history: type={}, details_id={}", api_type, details_id);

    let resp = pricing_client().get(&url).send().await
        .map_err(|e| format!("HTTP error: {}", e))?;

    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status()));
    }

    let data: NinjaExchangeDetailsResponse = resp.json().await
        .map_err(|e| format!("JSON parse error: {}", e))?;

    let pairs: Vec<HistoryPairData> = data.pairs.iter().map(|pair| {
        let points: Vec<NinjaHistoryPoint> = pair.history.iter().map(|entry| {
            NinjaHistoryPoint {
                count: 0,
                value: entry.rate,
                days_ago: days_ago_from_timestamp(&entry.timestamp),
            }
        }).collect();

        println!("[NinjaPricing] History pair '{}': {} data points", pair.id, points.len());

        HistoryPairData {
            id: pair.id.clone(),
            points,
        }
    }).collect();

    println!("[NinjaPricing] History: {} pairs for {} ({})", pairs.len(), details_id, api_type);
    Ok(CurrencyHistoryResponse { pairs })
}

// ============================================================================
// Poe2Scout (fallback for PoE2)
// ============================================================================

async fn fetch_poe2_scout_category(league: &str, api_name: &str, display_name: &str) -> Result<Vec<PricingItem>, String> {
    let mut all_items = Vec::new();
    let mut page = 1;
    let mut total_pages;

    loop {
        let url = format!(
            "https://poe2scout.com/api/items/currency/{}?league={}&referenceCurrency=chaos&perPage=100&page={}",
            api_name,
            urlencoding::encode(league),
            page
        );

        let resp = pricing_client().get(&url).send().await
            .map_err(|e| format!("HTTP error: {}", e))?;

        if !resp.status().is_success() {
            return Err(format!("HTTP {}", resp.status()));
        }

        let data: Poe2ScoutItemsResponse = resp.json().await
            .map_err(|e| format!("JSON parse error: {}", e))?;

        if data.items.is_empty() {
            break;
        }

        total_pages = data.pages;

        for item in &data.items {
            let name = match &item.text {
                Some(t) if !t.is_empty() => t.clone(),
                _ => continue,
            };

            let chaos_value = item.current_price.unwrap_or(0.0);
            if chaos_value <= 0.0 {
                continue;
            }

            let icon = item.icon_url.clone()
                .or_else(|| currency_service::get_icon_url(&name, true));

            all_items.push(PricingItem {
                id: item.api_id.clone().unwrap_or_else(|| name.to_lowercase().replace(' ', "-")),
                name,
                icon,
                category: display_name.to_string(),
                chaos_value,
                high_tier_value: 0.0, // calculated later
                change_7d: None, // Poe2Scout doesn't provide sparklines
                ninja_api_type: None,
                details_id: None,
                volume: None, // Poe2Scout doesn't provide volume data
                max_volume_currency: None,
                max_volume_rate: None,
                sparkline_data: None,
            });
        }

        page += 1;
        if page > total_pages {
            break;
        }

        // Respect Poe2Scout rate limits
        tokio::time::sleep(Duration::from_millis(500)).await;
    }

    Ok(all_items)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(name: &str, chaos: f64) -> PricingItem {
        PricingItem {
            id: name.to_lowercase(),
            name: name.to_string(),
            icon: None,
            category: "Currency".to_string(),
            chaos_value: chaos,
            high_tier_value: 0.0,
            change_7d: None,
            ninja_api_type: None,
            details_id: None,
            volume: None,
            max_volume_currency: None,
            max_volume_rate: None,
            sparkline_data: None,
        }
    }

    fn snapshot(items: Vec<PricingItem>, error: Option<String>) -> PricingSnapshot {
        PricingSnapshot {
            items,
            high_tier_currency_name: "Divine Orb".to_string(),
            categories: vec!["All".to_string()],
            error_message: error,
            data_timestamp: None,
            data_source: None,
            fetch_time: "2026-11-29 12:00:00".to_string(),
            data_unchanged: false,
            league: String::new(),
            is_poe2: false,
        }
    }

    #[test]
    fn currency_category_failure_is_fatal() {
        // PoE1 and PoE2 both abort the whole fetch when Currency fails
        assert!(is_required_category("Currency"));
        assert!(!is_required_category("Fragment"));
        assert!(!is_required_category("Scarab"));
    }

    #[test]
    fn missing_divine_rate_is_an_error_not_one_chaos() {
        // Previously fell back to 1.0 -> every divine value == chaos value
        assert_eq!(resolve_divine_chaos(None, &[item("Chaos Orb", 1.0)]), None);
        assert_eq!(resolve_divine_chaos(Some(0.0), &[]), None);
        assert_eq!(resolve_divine_chaos(Some(f64::NAN), &[]), None);
        assert_eq!(resolve_divine_chaos(None, &[item("Divine Orb", 0.0)]), None);
        // core.rates["divine"] = divines per chaos
        assert_eq!(resolve_divine_chaos(Some(0.005), &[]), Some(200.0));
        assert_eq!(resolve_divine_chaos(None, &[item("Divine Orb", 180.0)]), Some(180.0));
    }

    #[test]
    fn partial_snapshot_is_shown_with_warning_but_not_cached() {
        assert_eq!(partial_failure_warning(&[]), None);
        let warning = partial_failure_warning(&["Scarabs".to_string(), "Oils".to_string()]);
        assert!(warning.as_deref().unwrap().contains("Scarabs, Oils"));

        let items = vec![item("Chaos Orb", 1.0), item("Divine Orb", 200.0)];
        assert!(is_cacheable_snapshot(&snapshot(items.clone(), None)));
        assert!(!is_cacheable_snapshot(&snapshot(items, warning)));
        // Only the synthetic Chaos Orb row: never cached
        assert!(!is_cacheable_snapshot(&snapshot(vec![item("Chaos Orb", 1.0)], None)));
    }
}
