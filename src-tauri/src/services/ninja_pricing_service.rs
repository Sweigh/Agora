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
// HTTP client (separate from trade API — no rate limiting needed)
// ============================================================================

static PRICING_CLIENT: Lazy<reqwest::Client> = Lazy::new(|| {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .pool_max_idle_per_host(3)
        .user_agent("Agora/1.0")
        .build()
        .expect("Failed to create pricing HTTP client")
});

// ============================================================================
// Moka cache (5-minute TTL, lock-free concurrent access)
// ============================================================================

static PRICING_CACHE: Lazy<Cache<String, PricingSnapshot>> = Lazy::new(|| {
    Cache::builder()
        .max_capacity(50)
        .time_to_live(Duration::from_secs(3600)) // 60 min (matches poe.ninja update cycle)
        .time_to_idle(Duration::from_secs(7200)) // 2 hr idle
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
                if let Err(e) = std::fs::write(&path, json) {
                    println!("[NinjaPricing] Failed to write disk cache: {}", e);
                }
            }
            Err(e) => println!("[NinjaPricing] Failed to serialize snapshot for disk: {}", e),
        }
    }
}

/// Load a pricing snapshot from disk if it exists and is still fresh (< 45 minutes old).
fn load_snapshot_from_disk(league: &str, is_poe2: bool) -> Option<PricingSnapshot> {
    let path = get_pricing_cache_path(league, is_poe2)?;
    let contents = std::fs::read_to_string(&path).ok()?;
    let snapshot: PricingSnapshot = serde_json::from_str(&contents).ok()?;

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
// poe.ninja PoE2 API response types (undocumented)
// ============================================================================

#[derive(Debug, Deserialize)]
struct NinjaPoe2Response {
    #[serde(default)]
    lines: Vec<NinjaPoe2Line>,
    #[serde(default)]
    items: Vec<NinjaPoe2Item>,
}

#[derive(Debug, Deserialize)]
struct NinjaPoe2Line {
    id: String,
    #[serde(rename = "primaryValue", default)]
    primary_value: f64,
    #[serde(rename = "volumePrimaryValue", default)]
    volume_primary_value: f64,
    #[serde(rename = "maxVolumeCurrency", default)]
    max_volume_currency: Option<String>,
    #[serde(rename = "maxVolumeRate", default)]
    max_volume_rate: Option<f64>,
}

#[derive(Debug, Deserialize)]
struct NinjaPoe2Item {
    id: String,
    name: String,
    #[serde(default)]
    icon: Option<String>,
    #[serde(rename = "tradeId", default)]
    trade_id: Option<String>,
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
    if let Some(disk_cached) = load_snapshot_from_disk(league, is_poe2) {
        PRICING_CACHE.insert(cache_key.clone(), disk_cached.clone()).await;
        return Ok(disk_cached);
    }

    // Fetch fresh data from API
    let snapshot = if is_poe2 {
        if let Some(ref p) = progress { p("Fetching PoE2 currency data..."); }
        fetch_poe2_pricing(league).await?
    } else {
        fetch_poe1_pricing(league, progress.as_ref()).await?
    };

    // Cache successful results (memory + disk)
    if snapshot.error_message.is_none() && !snapshot.items.is_empty() {
        PRICING_CACHE.insert(cache_key, snapshot.clone()).await;
        save_snapshot_to_disk(league, is_poe2, &snapshot);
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

/// Clear cached pricing data so the next fetch hits the API.
pub async fn clear_pricing_cache(league: &str, is_poe2: bool) {
    let cache_key = format!("{}_{}", league, if is_poe2 { "poe2" } else { "poe1" });
    PRICING_CACHE.remove(&cache_key).await;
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
    let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();

    let exchange_types = build_poe1_exchange_types();
    for (api_name, display_name) in &exchange_types {
        if let Some(p) = progress {
            p(&format!("Fetching {} prices...", display_name));
        }

        match fetch_poe1_exchange_category(league, api_name, display_name).await {
            Ok((items, divine_chaos)) => {
                println!("[NinjaPricing] PoE1 {}: {} items", api_name, items.len());
                if !items.is_empty() {
                    populated_categories.push(display_name.to_string());
                }
                if let Some(rate) = divine_chaos {
                    divine_rate = Some(rate);
                }
                all_items.extend(items);
            }
            Err(e) => eprintln!("[NinjaPricing] PoE1 {} failed: {}", api_name, e),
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
        Err(e) => eprintln!("[NinjaPricing] PoE1 Scouting Reports failed: {}", e),
    }

    // Build categories: "All" + only categories that returned items
    let mut categories: Vec<String> = vec!["All".to_string()];
    categories.extend(populated_categories);

    // Divine rate for high_tier_value calculation
    // Use the API-provided rate from core.rates["divine"], falling back to the Divine Orb item's chaos value
    let divine_chaos = divine_rate
        .map(|rate| if rate > 0.0 { 1.0 / rate } else { 1.0 })
        .or_else(|| all_items.iter().find(|i| i.name == "Divine Orb").map(|i| i.chaos_value))
        .unwrap_or(1.0);

    println!("[NinjaPricing] Divine Orb rate: {} chaos (from {})",
        divine_chaos, if divine_rate.is_some() { "core.rates" } else { "item value" });

    // Calculate high-tier values (Divine Orb for PoE1)
    if divine_chaos > 0.0 {
        for item in &mut all_items {
            item.high_tier_value = item.chaos_value / divine_chaos;
        }
    }

    // Log notable currencies for diagnostic comparison with poe.ninja website
    if let Some(mirror) = all_items.iter().find(|i| i.name == "Mirror of Kalandra") {
        println!("[NinjaPricing] Mirror of Kalandra: chaos={}, divine={:.1} (divine_chaos={})",
            mirror.chaos_value, mirror.high_tier_value, divine_chaos);
    }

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
        });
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
        error_message: None,
        data_timestamp: None,
        data_source: Some("poe.ninja Exchange".to_string()),
        fetch_time: now,
        data_unchanged: false,
    })
}

/// Fetch a single category from poe.ninja's Exchange API.
/// Returns (items, divine_rate) where divine_rate is Some only for Currency type.
/// The divine_rate is the raw rate from core.rates["divine"] (chaos-per-divine).
async fn fetch_poe1_exchange_category(
    league: &str,
    api_name: &str,
    display_name: &str,
) -> Result<(Vec<PricingItem>, Option<f64>), String> {
    let url = format!(
        "https://poe.ninja/poe1/api/economy/exchange/current/overview?league={}&type={}",
        urlencoding::encode(league),
        api_name
    );

    let resp = PRICING_CLIENT.get(&url).send().await
        .map_err(|e| format!("HTTP error: {}", e))?;

    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status()));
    }

    let data: NinjaExchangeResponse = resp.json().await
        .map_err(|e| format!("JSON parse error: {}", e))?;

    // Build item metadata lookup (join on id)
    let mut item_map: std::collections::HashMap<&str, &NinjaExchangeItem> = std::collections::HashMap::new();
    for item in &data.items {
        item_map.insert(&item.id, item);
    }

    // Extract divine rate from core.rates (only meaningful for Currency type)
    let divine_rate = if api_name == "Currency" {
        data.core.rates.get("divine").copied().filter(|&r| r > 0.0)
    } else {
        None
    };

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
                .or_else(|| currency_service::get_icon_url(&name, false))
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
                chaos_value: line.primary_value,
                high_tier_value: 0.0, // calculated later in fetch_poe1_pricing
                change_7d: line.sparkline.as_ref().map(|s| s.total_change),
                ninja_api_type: Some(api_name.to_string()),
                details_id: item_info.and_then(|i| i.details_id.clone()),
                volume: if line.volume_primary_value > 0.0 { Some(line.volume_primary_value) } else { None },
                max_volume_currency: line.max_volume_currency.clone(),
                max_volume_rate: line.max_volume_rate,
                sparkline_data: line.sparkline.as_ref().map(|s| s.data.clone()),
            })
        })
        .collect();

    Ok((items, divine_rate))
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

    let resp = PRICING_CLIENT.get(&url).send().await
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

async fn fetch_poe2_ninja(league: &str) -> Result<PricingSnapshot, String> {
    let url = format!(
        "https://poe.ninja/poe2/api/economy/currencyexchange/overview?leagueName={}&overviewName=Currency",
        urlencoding::encode(league)
    );

    let resp = PRICING_CLIENT.get(&url).send().await
        .map_err(|e| format!("HTTP error: {}", e))?;

    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status()));
    }

    let data: NinjaPoe2Response = resp.json().await
        .map_err(|e| format!("JSON parse error: {}", e))?;

    // Build item info lookup
    let mut item_map = std::collections::HashMap::new();
    for item in &data.items {
        item_map.insert(item.id.as_str(), item);
    }

    // Build category lookup from CurrencyTwo.json to assign proper categories
    let currency_entries = currency_service::get_all_currency_entries(true);
    let category_lookup: std::collections::HashMap<String, String> = currency_entries.iter()
        .map(|e| (e.text.to_lowercase(), e.category.clone()))
        .collect();

    let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let mut items: Vec<PricingItem> = Vec::new();

    for line in &data.lines {
        let info = item_map.get(line.id.as_str());
        let name = info.map(|i| i.name.clone()).unwrap_or_else(|| line.id.clone());
        let icon = info.and_then(|i| i.icon.clone())
            .or_else(|| currency_service::get_icon_url(&name, true));

        // Look up the item's actual category from CurrencyTwo.json
        let category = category_lookup.get(&name.to_lowercase())
            .cloned()
            .unwrap_or_else(|| "Currency".to_string());

        // primaryValue: chaos value if >= 1, otherwise items-per-chaos
        let chaos_value = if line.primary_value >= 1.0 {
            line.primary_value
        } else if line.primary_value > 0.0 {
            line.primary_value // Already in chaos terms from this endpoint
        } else {
            0.0
        };

        if chaos_value > 0.0 {
            items.push(PricingItem {
                id: info.and_then(|i| i.trade_id.clone()).unwrap_or_else(|| line.id.clone()),
                name,
                icon,
                category,
                chaos_value,
                high_tier_value: 0.0, // calculated below
                change_7d: None, // PoE2 poe.ninja doesn't provide sparklines
                ninja_api_type: None,
                details_id: None,
                volume: if line.volume_primary_value > 0.0 { Some(line.volume_primary_value) } else { None },
                max_volume_currency: line.max_volume_currency.clone(),
                max_volume_rate: line.max_volume_rate,
                sparkline_data: None,
            });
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

    // Calculate Exalted values (PoE2 high-tier currency)
    let exalted_chaos = items.iter()
        .find(|i| i.name.eq_ignore_ascii_case("Exalted Orb"))
        .map(|i| i.chaos_value)
        .unwrap_or(0.03); // Fallback: Exalted is cheap in PoE2

    if exalted_chaos > 0.0 {
        for item in &mut items {
            item.high_tier_value = item.chaos_value / exalted_chaos;
        }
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
        data_source: Some("poe.ninja".to_string()),
        fetch_time: now,
        data_unchanged: false,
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

    let resp = PRICING_CLIENT.get(&url).send().await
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

        let resp = PRICING_CLIENT.get(&url).send().await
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
