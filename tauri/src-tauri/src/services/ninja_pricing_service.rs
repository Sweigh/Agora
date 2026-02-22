// Ninja Pricing Service - fetches currency pricing from poe.ninja and Poe2Scout
// PoE1: poe.ninja documented API (currencyoverview / itemoverview)
// PoE2: poe.ninja undocumented PoE2 API (primary), Poe2Scout (fallback)
//
// Uses Moka for lock-free TTL-based caching (5 minute default).
// Has its own HTTP client separate from the trade API rate limiter.

use moka::future::Cache;
use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use std::time::Duration;

use super::currency_service;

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
    pub fetch_time: String,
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
        .time_to_live(Duration::from_secs(300)) // 5 min
        .time_to_idle(Duration::from_secs(600)) // 10 min idle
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
struct NinjaCurrencyLine {
    #[serde(rename = "currencyTypeName")]
    currency_type_name: String,
    #[serde(rename = "chaosEquivalent", default)]
    chaos_equivalent: f64,
}

#[derive(Debug, Deserialize)]
struct NinjaCurrencyDetail {
    name: String,
    #[serde(default)]
    icon: Option<String>,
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
    let cache_key = format!("{}_{}", league, if is_poe2 { "poe2" } else { "poe1" });

    // Check cache first
    if let Some(cached) = PRICING_CACHE.get(&cache_key).await {
        return Ok(cached);
    }

    // Fetch fresh data
    let snapshot = if is_poe2 {
        fetch_poe2_pricing(league).await
    } else {
        fetch_poe1_pricing(league).await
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

async fn fetch_poe1_pricing(league: &str) -> Result<PricingSnapshot, String> {
    let mut all_items: Vec<PricingItem> = Vec::new();
    let mut categories: Vec<String> = vec!["All".to_string()];
    let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();

    for &(api_name, display_name, is_currency_type) in POE1_CATEGORIES {
        categories.push(display_name.to_string());

        let result = if is_currency_type {
            fetch_poe1_currency_category(league, api_name, display_name).await
        } else {
            fetch_poe1_item_category(league, api_name, display_name).await
        };

        match result {
            Ok(items) => {
                println!("[NinjaPricing] PoE1 {}: {} items", api_name, items.len());
                all_items.extend(items);
            }
            Err(e) => {
                eprintln!("[NinjaPricing] PoE1 {} failed: {}", api_name, e);
            }
        }

        // Small delay between categories to respect rate limits (~12 req / 5 min)
        tokio::time::sleep(Duration::from_millis(500)).await;
    }

    // Calculate high-tier values (Divine Orb for PoE1)
    let divine_chaos = all_items.iter()
        .find(|i| i.name == "Divine Orb")
        .map(|i| i.chaos_value)
        .unwrap_or(1.0);

    if divine_chaos > 0.0 {
        for item in &mut all_items {
            item.high_tier_value = item.chaos_value / divine_chaos;
        }
    }

    if all_items.is_empty() {
        return Ok(PricingSnapshot {
            items: Vec::new(),
            high_tier_currency_name: "Divine Orb".to_string(),
            categories,
            error_message: Some(format!("No currency data available for league \"{}\". The league may not be supported.", league)),
            data_timestamp: None,
            fetch_time: now,
        });
    }

    // Sort by chaos value descending
    all_items.sort_by(|a, b| b.chaos_value.partial_cmp(&a.chaos_value).unwrap_or(std::cmp::Ordering::Equal));

    Ok(PricingSnapshot {
        items: all_items,
        high_tier_currency_name: "Divine Orb".to_string(),
        categories,
        error_message: None,
        data_timestamp: None,
        fetch_time: now,
    })
}

async fn fetch_poe1_currency_category(league: &str, api_name: &str, display_name: &str) -> Result<Vec<PricingItem>, String> {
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

    // Build icon lookup from details
    let mut icon_map = std::collections::HashMap::new();
    for detail in &data.currency_details {
        if let Some(ref icon) = detail.icon {
            icon_map.insert(detail.name.as_str(), icon.as_str());
        }
    }

    let items: Vec<PricingItem> = data.lines.iter()
        .filter(|line| line.chaos_equivalent > 0.0)
        .map(|line| {
            let icon = icon_map.get(line.currency_type_name.as_str())
                .map(|s| s.to_string())
                .or_else(|| currency_service::get_icon_url(&line.currency_type_name, false));

            PricingItem {
                id: line.currency_type_name.to_lowercase().replace(' ', "-"),
                name: line.currency_type_name.clone(),
                icon,
                category: display_name.to_string(),
                chaos_value: line.chaos_equivalent,
                high_tier_value: 0.0, // calculated later
            }
        })
        .collect();

    Ok(items)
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
        fetch_time: now,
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
            fetch_time: now,
        });
    }

    println!("[NinjaPricing] Poe2Scout total: {} items", all_items.len());

    Ok(PricingSnapshot {
        items: all_items,
        high_tier_currency_name: "Exalted Orb".to_string(),
        categories,
        error_message: None,
        data_timestamp: None,
        fetch_time: now,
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
