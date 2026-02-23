// Ninja Pricing Service - fetches currency pricing from poe.ninja and Poe2Scout
// PoE1: poe.ninja documented API (currencyoverview / itemoverview)
// PoE2: poe.ninja undocumented PoE2 API (primary), Poe2Scout (fallback)
//
// Uses Moka for lock-free TTL-based caching (5 minute default).
// Has its own HTTP client separate from the trade API rate limiter.

use moka::future::Cache;
use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::time::Duration;

use super::currency_service;

/// Callback for reporting progress during pricing fetch (e.g., "Fetching Currency prices...")
pub type ProgressFn = Arc<dyn Fn(&str) + Send + Sync>;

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
// Category mappings (from C# NinjaPricingService)
// ============================================================================

/// PoE1 categories for poe.ninja
const POE1_CATEGORIES: &[(&str, &str, bool)] = &[
    // (api_name, display_name, is_currency_type)
    ("Currency", "Currency", true),
    ("Fragment", "Fragments", true),
    ("Oil", "Oils", false),
    ("Incubator", "Incubators", false),
    ("Scarab", "Scarabs", false),
    ("Fossil", "Fossils", false),
    ("Resonator", "Resonators", false),
    ("Essence", "Essences", false),
    ("DivinationCard", "Divination Cards", false),
    ("Artifact", "Artifacts", false),
    ("Omen", "Omens", false),
];

/// PoE2 categories for Poe2Scout fallback
const POE2_SCOUT_CATEGORIES: &[(&str, &str)] = &[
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

// ============================================================================
// poe.ninja API response types (PoE1)
// ============================================================================

#[derive(Debug, Deserialize)]
struct NinjaCurrencyResponse {
    #[serde(default)]
    lines: Vec<NinjaCurrencyLine>,
    #[serde(rename = "currencyDetails", default)]
    currency_details: Vec<NinjaCurrencyDetail>,
}

#[derive(Debug, Deserialize)]
struct NinjaCurrencyReceive {
    #[serde(default)]
    value: f64,
    #[serde(default)]
    sample_time_utc: Option<String>,
}

#[derive(Debug, Deserialize)]
struct NinjaCurrencyLine {
    #[serde(rename = "currencyTypeName")]
    currency_type_name: String,
    #[serde(rename = "chaosEquivalent", default)]
    chaos_equivalent: f64,
    #[serde(default)]
    receive: Option<NinjaCurrencyReceive>,
}

#[derive(Debug, Deserialize)]
struct NinjaCurrencyDetail {
    #[serde(default)]
    id: i32,
    name: String,
    #[serde(default)]
    icon: Option<String>,
}

// CurrencyHistory endpoint response (for filling gaps in currencyoverview)
#[derive(Debug, Deserialize)]
struct CurrencyHistoryResponse {
    #[serde(rename = "receiveCurrencyGraphData", default)]
    receive_data: Vec<CurrencyGraphPoint>,
}

#[derive(Debug, Deserialize)]
struct CurrencyGraphPoint {
    #[serde(default)]
    value: f64,
    #[serde(rename = "daysAgo", default)]
    days_ago: i32,
}

#[derive(Debug, Deserialize)]
struct NinjaItemResponse {
    #[serde(default)]
    lines: Vec<NinjaItemLine>,
}

#[derive(Debug, Deserialize)]
struct NinjaItemLine {
    name: String,
    #[serde(default)]
    icon: Option<String>,
    #[serde(rename = "chaosValue", default)]
    chaos_value: f64,
    #[serde(rename = "divineValue", default)]
    divine_value: f64,
    #[serde(rename = "exaltedValue", default)]
    exalted_value: f64,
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

/// Fetch pricing data with optional progress callback for UI updates
pub async fn fetch_pricing_with_progress(league: &str, is_poe2: bool, progress: Option<ProgressFn>) -> Result<PricingSnapshot, String> {
    let cache_key = format!("{}_{}", league, if is_poe2 { "poe2" } else { "poe1" });

    // Check cache first
    if let Some(cached) = PRICING_CACHE.get(&cache_key).await {
        return Ok(cached);
    }

    // Fetch fresh data
    let snapshot = if is_poe2 {
        if let Some(ref p) = progress { p("Fetching PoE2 currency data..."); }
        fetch_poe2_pricing(league).await
    } else {
        fetch_poe1_pricing(league, progress.as_ref()).await
    };

    // Cache successful results
    if let Ok(ref s) = snapshot {
        if s.error_message.is_none() && !s.items.is_empty() {
            PRICING_CACHE.insert(cache_key, s.clone()).await;
        }
    }

    snapshot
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
pub async fn clear_cache() {
    PRICING_CACHE.invalidate_all();
}

/// Smart refresh: returns cached data with `data_unchanged=true` if the
/// upstream sample is less than 45 minutes old. Otherwise fetches fresh.
/// poe.ninja updates ~hourly, so refreshing more often returns identical data.
pub async fn fetch_pricing_smart(league: &str, is_poe2: bool, progress: Option<ProgressFn>) -> Result<PricingSnapshot, String> {
    let cache_key = format!("{}_{}", league, if is_poe2 { "poe2" } else { "poe1" });

    if let Some(cached) = PRICING_CACHE.get(&cache_key).await {
        let is_recent = if let Some(ref ts) = cached.data_timestamp {
            // PoE1: data_timestamp is ISO 8601 UTC from poe.ninja
            parse_sample_age_minutes(ts).map(|age| age < 45).unwrap_or(false)
        } else {
            // PoE2: no data_timestamp, use fetch_time (local time)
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

/// Parse age in minutes from an ISO 8601 UTC timestamp (handles fractional seconds)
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
pub async fn get_market_ratio(item_name: &str, league: &str, is_poe2: bool) -> Option<f64> {
    let cache_key = format!("{}_{}", league, if is_poe2 { "poe2" } else { "poe1" });
    let snapshot = PRICING_CACHE.get(&cache_key).await?;

    snapshot.items.iter()
        .find(|i| i.name.eq_ignore_ascii_case(item_name) || i.id.eq_ignore_ascii_case(item_name))
        .map(|i| i.chaos_value)
}

// ============================================================================
// PoE1 — poe.ninja documented API
// ============================================================================

/// Fetch the most recent receive.value for a single currency from CurrencyHistory.
/// Returns None if no recent data (daysAgo 0 or 1) or request fails.
async fn fetch_currency_history_value(league: &str, currency_type: &str, currency_id: i32) -> Option<f64> {
    let url = format!(
        "https://poe.ninja/api/data/CurrencyHistory?league={}&type={}&currencyId={}",
        urlencoding::encode(league), currency_type, currency_id
    );
    let resp = PRICING_CLIENT.get(&url).send().await.ok()?;
    if !resp.status().is_success() { return None; }
    let data: CurrencyHistoryResponse = resp.json().await.ok()?;
    data.receive_data.iter()
        .find(|p| p.days_ago == 0)
        .or_else(|| data.receive_data.iter().find(|p| p.days_ago == 1))
        .map(|p| p.value)
        .filter(|&v| v > 0.0)
}

async fn fetch_poe1_pricing(league: &str, progress: Option<&ProgressFn>) -> Result<PricingSnapshot, String> {
    let mut all_items: Vec<PricingItem> = Vec::new();
    let mut categories: Vec<String> = vec!["All".to_string()];
    let mut divine_receive_value: Option<f64> = None;
    let mut ninja_sample_time: Option<String> = None;
    let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();

    for &(api_name, display_name, is_currency_type) in POE1_CATEGORIES {
        categories.push(display_name.to_string());

        if let Some(p) = progress {
            p(&format!("Fetching {} prices...", display_name));
        }

        if is_currency_type {
            match fetch_poe1_currency_category(league, api_name, display_name, progress).await {
                Ok((items, divine_recv, sample_time)) => {
                    println!("[NinjaPricing] PoE1 {}: {} items", api_name, items.len());
                    if let Some(recv) = divine_recv {
                        divine_receive_value = Some(recv);
                    }
                    if sample_time.is_some() {
                        ninja_sample_time = sample_time;
                    }
                    all_items.extend(items);
                }
                Err(e) => eprintln!("[NinjaPricing] PoE1 {} failed: {}", api_name, e),
            }
        } else {
            match fetch_poe1_item_category(league, api_name, display_name).await {
                Ok(items) => {
                    println!("[NinjaPricing] PoE1 {}: {} items", api_name, items.len());
                    all_items.extend(items);
                }
                Err(e) => eprintln!("[NinjaPricing] PoE1 {} failed: {}", api_name, e),
            }
        }

        // Small delay between categories to respect rate limits (~12 req / 5 min)
        tokio::time::sleep(Duration::from_millis(500)).await;
    }

    // Divine rate for high_tier_value calculation
    // chaos_value already uses receive.value (actual exchange rate), fall back to divine_receive_value
    let divine_item_value = all_items.iter()
        .find(|i| i.name == "Divine Orb")
        .map(|i| i.chaos_value)
        .unwrap_or(1.0);
    let divine_chaos = divine_receive_value.unwrap_or(divine_item_value);

    println!("[NinjaPricing] Divine Orb: displayed_value={}, receive.value={:?}, divine_rate={}",
        divine_item_value, divine_receive_value, divine_chaos);

    // Calculate high-tier values (Divine Orb for PoE1)
    // Only for items that don't already have an API-provided divine value
    // (itemoverview provides divineValue directly; currencyoverview does not)
    if divine_chaos > 0.0 {
        for item in &mut all_items {
            if item.high_tier_value == 0.0 {
                item.high_tier_value = item.chaos_value / divine_chaos;
            }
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
            data_timestamp: ninja_sample_time,
            data_source: Some("poe.ninja".to_string()),
            fetch_time: now,
            data_unchanged: false,
        });
    }

    // Sort by chaos value descending
    all_items.sort_by(|a, b| b.chaos_value.partial_cmp(&a.chaos_value).unwrap_or(std::cmp::Ordering::Equal));

    Ok(PricingSnapshot {
        items: all_items,
        high_tier_currency_name: "Divine Orb".to_string(),
        categories,
        error_message: None,
        data_timestamp: ninja_sample_time,
        data_source: Some("poe.ninja".to_string()),
        fetch_time: now,
        data_unchanged: false,
    })
}

/// Returns (items, divine_receive_value, sample_time_utc) where:
/// - divine_receive_value is the Divine Orb's receive.value if found (more accurate than chaosEquivalent)
/// - sample_time_utc is when poe.ninja last sampled the data
async fn fetch_poe1_currency_category(league: &str, api_name: &str, display_name: &str, progress: Option<&ProgressFn>) -> Result<(Vec<PricingItem>, Option<f64>, Option<String>), String> {
    let url = format!(
        "https://poe.ninja/api/data/currencyoverview?league={}&type={}",
        urlencoding::encode(league),
        api_name
    );

    let resp = PRICING_CLIENT.get(&url).send().await
        .map_err(|e| format!("HTTP error: {}", e))?;

    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status()));
    }

    let data: NinjaCurrencyResponse = resp.json().await
        .map_err(|e| format!("JSON parse error: {}", e))?;

    // Extract Divine Orb's receive.value (actual exchange rate, more accurate than chaosEquivalent)
    let divine_receive = data.lines.iter()
        .find(|l| l.currency_type_name == "Divine Orb")
        .and_then(|l| l.receive.as_ref())
        .map(|r| r.value)
        .filter(|&v| v > 0.0);

    // Extract sample_time_utc from any currency's receive data (all share the same sample time)
    let sample_time = data.lines.iter()
        .find_map(|l| l.receive.as_ref().and_then(|r| r.sample_time_utc.clone()));

    // Build icon lookup from details
    let mut icon_map = std::collections::HashMap::new();
    for detail in &data.currency_details {
        if let Some(ref icon) = detail.icon {
            icon_map.insert(detail.name.as_str(), icon.as_str());
        }
    }

    let mut items: Vec<PricingItem> = data.lines.iter()
        .filter(|line| {
            let recv = line.receive.as_ref().map(|r| r.value).unwrap_or(0.0);
            recv > 0.0 || line.chaos_equivalent > 0.0
        })
        .map(|line| {
            // Prefer receive.value (actual bulk exchange rate) over chaosEquivalent (smoothed/algorithmic)
            let recv_value = line.receive.as_ref().map(|r| r.value).unwrap_or(0.0);
            let chaos_value = if recv_value > 0.0 { recv_value } else { line.chaos_equivalent };

            let icon = icon_map.get(line.currency_type_name.as_str())
                .map(|s| s.to_string())
                .or_else(|| currency_service::get_icon_url(&line.currency_type_name, false));

            PricingItem {
                id: line.currency_type_name.to_lowercase().replace(' ', "-"),
                name: line.currency_type_name.clone(),
                icon,
                category: display_name.to_string(),
                chaos_value,
                high_tier_value: 0.0, // calculated later
            }
        })
        .collect();

    // Fill gaps: fetch CurrencyHistory for currencies in currencyDetails but not in lines
    let existing_names: std::collections::HashSet<String> = items.iter()
        .map(|i| i.name.clone())
        .collect();

    let missing: Vec<&NinjaCurrencyDetail> = data.currency_details.iter()
        .filter(|d| d.id > 0 && !existing_names.contains(&d.name))
        .collect();

    if !missing.is_empty() {
        let overview_count = items.len();
        let total_missing = missing.len();
        let mut filled = 0;
        let mut processed = 0;

        if let Some(p) = progress {
            p(&format!("Looking up {} additional {} currencies...", total_missing, display_name));
        }

        for chunk in missing.chunks(5) {
            let mut handles = Vec::new();
            for detail in chunk.iter() {
                let league = league.to_string();
                let api = api_name.to_string();
                let id = detail.id;
                handles.push(tokio::spawn(async move {
                    fetch_currency_history_value(&league, &api, id).await
                }));
            }

            for (i, handle) in handles.into_iter().enumerate() {
                if let Ok(Some(chaos_value)) = handle.await {
                    let detail = chunk[i];
                    items.push(PricingItem {
                        id: detail.name.to_lowercase().replace(' ', "-"),
                        name: detail.name.clone(),
                        icon: detail.icon.clone()
                            .or_else(|| currency_service::get_icon_url(&detail.name, false)),
                        category: display_name.to_string(),
                        chaos_value,
                        high_tier_value: 0.0,
                    });
                    filled += 1;
                }
            }

            processed += chunk.len();
            if let Some(p) = progress {
                if processed < total_missing {
                    p(&format!("Looking up additional {} currencies... ({}/{})", display_name, processed, total_missing));
                }
            }

            tokio::time::sleep(Duration::from_millis(200)).await;
        }

        println!("[NinjaPricing] PoE1 {}: {} from overview + {} from history ({} missing, {} no data)",
            api_name, overview_count, filled, total_missing, total_missing - filled);
    }

    Ok((items, divine_receive, sample_time))
}

async fn fetch_poe1_item_category(league: &str, api_name: &str, display_name: &str) -> Result<Vec<PricingItem>, String> {
    let url = format!(
        "https://poe.ninja/api/data/itemoverview?league={}&type={}",
        urlencoding::encode(league),
        api_name
    );

    let resp = PRICING_CLIENT.get(&url).send().await
        .map_err(|e| format!("HTTP error: {}", e))?;

    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status()));
    }

    let data: NinjaItemResponse = resp.json().await
        .map_err(|e| format!("JSON parse error: {}", e))?;

    let items: Vec<PricingItem> = data.lines.iter()
        .filter(|line| line.chaos_value > 0.0)
        .map(|line| {
            let icon = line.icon.clone()
                .or_else(|| currency_service::get_icon_url(&line.name, false));

            PricingItem {
                id: line.name.to_lowercase().replace(' ', "-"),
                name: line.name.clone(),
                icon,
                category: display_name.to_string(),
                chaos_value: line.chaos_value,
                high_tier_value: if line.divine_value > 0.0 { line.divine_value } else { line.exalted_value },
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

    let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let mut items: Vec<PricingItem> = Vec::new();

    for line in &data.lines {
        let info = item_map.get(line.id.as_str());
        let name = info.map(|i| i.name.clone()).unwrap_or_else(|| line.id.clone());
        let icon = info.and_then(|i| i.icon.clone())
            .or_else(|| currency_service::get_icon_url(&name, true));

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
                category: "Currency".to_string(),
                chaos_value,
                high_tier_value: 0.0, // calculated below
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

    // Sort by chaos value descending
    items.sort_by(|a, b| b.chaos_value.partial_cmp(&a.chaos_value).unwrap_or(std::cmp::Ordering::Equal));

    let categories: Vec<String> = std::iter::once("All".to_string())
        .chain(POE2_SCOUT_CATEGORIES.iter().map(|(_, display)| display.to_string()))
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
    let mut categories: Vec<String> = vec!["All".to_string()];
    let mut seen_names = std::collections::HashSet::new();
    let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();

    for &(api_name, display_name) in POE2_SCOUT_CATEGORIES {
        categories.push(display_name.to_string());

        match fetch_poe2_scout_category(league, api_name, display_name).await {
            Ok(items) => {
                for item in items {
                    if seen_names.insert(item.name.clone()) {
                        all_items.push(item);
                    }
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

    // Sort by chaos value descending
    all_items.sort_by(|a, b| b.chaos_value.partial_cmp(&a.chaos_value).unwrap_or(std::cmp::Ordering::Equal));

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

async fn fetch_poe2_scout_category(league: &str, api_name: &str, display_name: &str) -> Result<Vec<PricingItem>, String> {
    let mut all_items = Vec::new();
    let mut page = 1;
    let mut total_pages = 1;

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
