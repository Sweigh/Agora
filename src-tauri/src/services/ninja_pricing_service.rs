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
        // PoE2 "Vaal" (Temple of Atziri currency): poe.ninja prices it under
        // Currency and Soul Cores; one with neither in its name joins Currency
        // (Quipolatl's Thesis would otherwise be alone in a "Vaal" category)
        "Vaal" if existing_categories.contains("Currency") => "Currency".to_string(),
        // No match — keep original (genuinely new category like "Djinn Coins")
        _ => category.to_string(),
    }
}

/// Trade-site currency categories left out of the Currency view: never priced as
/// currency. PoE2 waystones are valued by tier and mods (the trade search), and
/// poe.ninja has no exchange prices for them, so the category was always empty.
fn skip_trade_category(category: &str, is_poe2: bool) -> bool {
    is_poe2 && category == "Waystones"
}

/// Where the priced items of each trade-site category ended up on poe.ninja:
/// trade category → poe.ninja categories with their counts, most first.
fn sibling_categories(
    items: &[PricingItem],
    entries: &[currency_service::CurrencyEntry],
) -> std::collections::HashMap<String, Vec<(String, usize)>> {
    use std::collections::HashMap;
    let trade_cat: HashMap<String, &str> = entries.iter()
        .map(|e| (e.text.to_lowercase(), e.category.as_str()))
        .collect();
    let mut counts: HashMap<&str, HashMap<&str, usize>> = HashMap::new();
    for item in items {
        if let Some(tc) = trade_cat.get(&item.name.to_lowercase()) {
            *counts.entry(tc).or_default().entry(item.category.as_str()).or_default() += 1;
        }
    }
    counts.into_iter()
        .map(|(tc, by_cat)| {
            let mut v: Vec<(String, usize)> = by_cat.into_iter().map(|(c, n)| (c.to_string(), n)).collect();
            v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
            (tc.to_string(), v)
        })
        .collect()
}

/// The category an unpriced item joins, from where its trade-site siblings were
/// priced (Dec 3 2026: before, each unpriced item kept the trade site's label,
/// which made categories holding only unpriced items: PoE2 "Abyssal Bones" with
/// just Preserved Vertebrae beside poe.ninja's "Abyss", "Vaal", "Lineage Support
/// Gems").
/// 1. At least 90% of the siblings share a category: that one ("Abyssal Bones" →
///    "Abyss", "Lineage Support Gems" → "Lineage Gems").
/// 2. Split (PoE2 "Vaal" = Soul Cores + Currency, "Ritual" = Omens + Idols, PoE1
///    "Fragments & Scarabs"): the sibling category named in the item's name,
///    singular ("Tacati's Soul Core of Affliction" → "Soul Cores", "Omen of
///    Corruption" → "Omens", "Ambush Scarab" → "Scarabs").
/// 3. None: `normalize_category_for_merge` decides (not the majority, which
///    would put a PoE1 fragment among the more numerous scarabs).
fn sibling_category(
    trade_category: &str,
    name: &str,
    siblings: &std::collections::HashMap<String, Vec<(String, usize)>>,
) -> Option<String> {
    let cands = siblings.get(trade_category)?;
    let total: usize = cands.iter().map(|c| c.1).sum();
    let (best, n) = cands.first()?;
    if n * 10 >= total * 9 {
        return Some(best.clone());
    }
    let name = name.to_lowercase();
    let by_name = cands.iter()
        .map(|(c, _)| c)
        .find(|c| {
            let singular = c.to_lowercase();
            let singular = singular.strip_suffix('s').unwrap_or(&singular).to_string();
            singular.len() >= 3 && name.contains(&singular)
        })
        .cloned();
    // Split and no name hint (3.30's "Fragments, Threads & Mapping": Reliquary
    // Keys, Blessings): the sibling named first in the trade label ("Fragments"),
    // so they don't sit alone in a category of their own (user, Dec 5 2026)
    by_name.or_else(|| {
        let first = trade_category.split([',', '&']).next().unwrap_or("").trim().to_lowercase();
        cands.iter().map(|(c, _)| c).find(|c| c.to_lowercase() == first).cloned()
    })
}

/// The category dropdown: "All", then every category with at least one priced
/// item, in item order. A category of only "No poe.ninja data" rows (Heist
/// contracts, Sanctum tomes: the trade site lists them per level, poe.ninja
/// doesn't) is left out; its items stay in "All" and the search (user, Dec 5 2026).
fn priced_categories(items: &[PricingItem]) -> Vec<String> {
    let priced: std::collections::HashSet<&str> =
        items.iter().filter(|i| i.chaos_value > 0.0).map(|i| i.category.as_str()).collect();
    let mut seen = std::collections::HashSet::new();
    let mut out = vec!["All".to_string()];
    for item in items {
        if priced.contains(item.category.as_str()) && seen.insert(item.category.clone()) {
            out.push(item.category.clone());
        }
    }
    out
}

/// Merge all currencies from CurrencyTwo/Currency.json into the pricing items list.
/// Currencies already present (by name) are skipped; new ones get chaos_value=0.0.
/// An unpriced item joins the category its trade-site siblings were priced in
/// (`sibling_categories`), else its label is normalized to poe.ninja's names.
fn merge_unpriced_currencies(items: &mut Vec<PricingItem>, is_poe2: bool) {
    let all_entries = currency_service::get_all_currency_entries(is_poe2);
    if all_entries.is_empty() { return; }
    let siblings = sibling_categories(items, &all_entries);

    let existing_names: std::collections::HashSet<String> = items.iter()
        .map(|i| i.name.to_lowercase())
        .collect();

    let existing_categories: std::collections::HashSet<String> = items.iter()
        .map(|i| i.category.clone())
        .collect();

    let mut added = 0usize;
    for entry in &all_entries {
        if existing_names.contains(&entry.text.to_lowercase()) { continue; }
        if skip_trade_category(&entry.category, is_poe2) { continue; }

        let icon = if !entry.image.is_empty() {
            Some(format!("https://web.poecdn.com{}", entry.image))
        } else {
            currency_service::get_icon_url(&entry.text, is_poe2)
        };

        items.push(PricingItem {
            id: entry.id.clone(),
            name: entry.text.clone(),
            icon,
            category: sibling_category(&entry.category, &entry.text, &siblings)
                .unwrap_or_else(|| normalize_category_for_merge(&entry.category, &entry.text, &existing_categories)),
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

/// Re-run the unpriced merge on a snapshot loaded from disk. The cache file
/// stores the merged (unpriced) items with the categories they were given when
/// it was written, and the merge skips names it already has, so a change to the
/// rules or to the trade site's list didn't apply until the cache expired (Dec 3
/// 2026: Abyssal Bones / Vaal / Waystones were still shown after the fix, from a
/// 10-minute-old cache). Merged items are the unpriced ones not from poe.ninja.
fn remerge_unpriced(snapshot: &mut PricingSnapshot, is_poe2: bool) {
    snapshot.items.retain(|i| i.chaos_value > 0.0 || i.ninja_api_type.is_some());
    merge_unpriced_currencies(&mut snapshot.items, is_poe2);
    snapshot.categories = priced_categories(&snapshot.items);
    sort_pricing_items(&mut snapshot.items);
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
    // 3.30 Covens: "Fragments, Threads & Mapping" (Threads replaced Scarabs)
    ("Fragments",      &[("Fragment", "Fragments"), ("Scarab", "Scarabs"), ("Thread", "Threads"), ("Astrolabe", "Astrolabes")]),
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

/// poe.ninja exchange categories with no trade-site currency category of their
/// own (checked Dec 5 2026, PoE1 3.30 Covens: Thread 10, Astrolabe 10, Ducat 1,
/// EnshroudingCrystal 6). Candidates like the rest: discovery keeps those with prices.
const POE1_EXTRA_EXCHANGE: &[(&str, &str)] = &[
    ("Thread", "Threads"),
    ("Astrolabe", "Astrolabes"),
    ("Ducat", "Ducats"),
    ("EnshroudingCrystal", "Enshrouding Crystals"),
];

/// poe.ninja's item-list categories (`stash/current/item/overview`, not the
/// currency exchange) shown in the Currency view: the trade site lists Beasts,
/// Wombgifts, Maps … as currency, and they showed "No poe.ninja data" (user
/// report, Dec 5 2026). One row per name: the most-listed line (Wombgifts come in
/// four item levels, one Viscera item in 296 mod variants).
const POE1_ITEM_TYPES: &[(&str, &str)] = &[
    ("Beast", "Beasts"),
    ("Wombgift", "Wombgifts"),
    ("Invitation", "Invitations"),
    ("Corpse", "Corpses"),
    ("Viscera", "Viscera"),
    ("Incubator", "Incubators"),
    ("Map", "Maps"),
    ("UniqueMap", "Unique Maps"),
    ("BlightedMap", "Blighted Maps"),
];

/// poe.ninja type names guessed from the trade site's own category labels, so a
/// new league's currency kinds are tried without an Agora update: "Fragments,
/// Threads & Mapping" → Fragment / Thread / Mapping, "Foulborn Currency &
/// Wombgifts" → FoulbornCurrency / Wombgift, "Enshrouding Crystals" →
/// EnshroudingCrystal. Wrong guesses simply return nothing. PoE1's types are
/// singular; PoE2's plural ("Runes", "SoulCores"): `singular` false keeps the
/// label's own number.
fn label_guesses(labels: &[String]) -> Vec<(String, String)> {
    label_guesses_as(labels, true)
}

fn label_guesses_as(labels: &[String], singular: bool) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for label in labels {
        for part in label.split([',', '&']).flat_map(|p| p.split(" and ")) {
            let part = part.trim();
            let words: Vec<&str> = part.split_whitespace().collect();
            if words.is_empty() || !words.iter().all(|w| w.chars().all(|c| c.is_ascii_alphabetic() || c == '\'')) {
                continue;
            }
            let mut ty: String = words
                .iter()
                .map(|w| {
                    let w = w.replace('\'', "");
                    let mut c = w.chars();
                    match c.next() {
                        Some(f) => f.to_ascii_uppercase().to_string() + &c.as_str().to_ascii_lowercase(),
                        None => String::new(),
                    }
                })
                .collect();
            if singular {
                ty = singularize_to_ninja_type(&ty);
            }
            if !ty.is_empty() && !out.iter().any(|(t, _)| *t == ty) {
                out.push((ty, part.to_string()));
            }
        }
    }
    out
}

/// Which poe.ninja categories answered with prices for a league (re-checked
/// daily, hourly while a league is still filling: see `ninja_types_recheck_secs`)
#[derive(Serialize, Deserialize, Default)]
struct NinjaTypeCache {
    checked: u64,
    exchange: Vec<(String, String)>,
    item: Vec<(String, String)>,
    /// How long this list is trusted; absent in files saved before Dec 11 2026
    /// (judged by their content, `ninja_types_ttl`)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    recheck_secs: Option<u64>,
}

const NINJA_TYPES_RECHECK_SECS: u64 = 24 * 3600;
/// A league with no prices yet, or one whose list is still growing (launch day)
const NINJA_TYPES_EARLY_RECHECK_SECS: u64 = 3600;

/// Categories in a list besides the required one (Currency is kept even when
/// empty, so it says nothing about whether the league has prices)
fn priced_count(c: &NinjaTypeCache) -> usize {
    c.exchange.iter().filter(|(t, _)| !is_required_category(t)).count() + c.item.len()
}

/// How long a newly discovered list is trusted. Dec 11 2026 (PoE2 1.0 launch):
/// discovery ran while poe.ninja had nothing for the new league, kept only
/// Currency, and that list was trusted for a day: no Essences, Runes, Verisium …
/// prices in the new league until the next morning. A list is kept for the day
/// only once it stopped changing: no prices yet, a first look (the league may be
/// hours old) or a list longer than the last one is checked again in an hour.
fn ninja_types_recheck_secs(previous_priced: Option<usize>, priced: usize) -> u64 {
    match previous_priced {
        _ if priced == 0 => NINJA_TYPES_EARLY_RECHECK_SECS,
        Some(prev) if priced <= prev => NINJA_TYPES_RECHECK_SECS,
        _ => NINJA_TYPES_EARLY_RECHECK_SECS,
    }
}

/// How long a saved list is trusted (an older file without `recheck_secs`:
/// a day, unless it holds no priced category)
fn ninja_types_ttl(c: &NinjaTypeCache) -> u64 {
    c.recheck_secs.unwrap_or(if priced_count(c) == 0 { NINJA_TYPES_EARLY_RECHECK_SECS } else { NINJA_TYPES_RECHECK_SECS })
}

fn ninja_types_fresh(c: &NinjaTypeCache, now: u64) -> bool {
    now.saturating_sub(c.checked) < ninja_types_ttl(c) && !c.exchange.is_empty()
}

fn ninja_types_path(league: &str, is_poe2: bool) -> Option<std::path::PathBuf> {
    let safe: String = league.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    let game = if is_poe2 { "poe2" } else { "poe1" };
    dirs::config_dir().map(|p| p.join("Agora").join("Data").join(format!("NinjaTypes_{}_{}.json", safe, game)))
}

/// The saved list, however old
fn read_ninja_types(league: &str, is_poe2: bool) -> Option<NinjaTypeCache> {
    let text = std::fs::read_to_string(ninja_types_path(league, is_poe2)?).ok()?;
    serde_json::from_str(&text).ok()
}

/// The saved list while it's trusted, else None (discover again)
fn load_ninja_types(league: &str, is_poe2: bool) -> Option<NinjaTypeCache> {
    let c = read_ninja_types(league, is_poe2)?;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
    ninja_types_fresh(&c, now).then_some(c)
}

/// Saves a newly discovered list, trusted for as long as `ninja_types_recheck_secs`
/// says (compared with the list it replaces)
fn save_discovered_types(league: &str, is_poe2: bool, exchange: Vec<(String, String)>, item: Vec<(String, String)>) {
    let checked = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let previous = read_ninja_types(league, is_poe2).map(|c| priced_count(&c));
    let mut cache = NinjaTypeCache { checked, exchange, item, recheck_secs: None };
    let recheck = ninja_types_recheck_secs(previous, priced_count(&cache));
    cache.recheck_secs = Some(recheck);
    println!(
        "[NinjaPricing] {} categories with prices: {:?} / item lists {:?} (checked again in {} h)",
        if is_poe2 { "PoE2" } else { "PoE1" },
        cache.exchange.iter().map(|x| &x.0).collect::<Vec<_>>(),
        cache.item.iter().map(|x| &x.0).collect::<Vec<_>>(),
        recheck / 3600
    );
    save_ninja_types(league, is_poe2, &cache);
}

fn save_ninja_types(league: &str, is_poe2: bool, cache: &NinjaTypeCache) {
    if let (Some(path), Ok(bytes)) = (ninja_types_path(league, is_poe2), serde_json::to_vec(cache)) {
        if let Err(e) = super::fs_util::write_atomic(&path, &bytes) {
            eprintln!("[NinjaPricing] couldn't save {:?}: {}", path, e);
        }
    }
}

/// Every candidate exchange category for PoE2 (discovery): Agora's known list,
/// the trade site's PoE2 category ids (poe.ninja uses the same names for most:
/// Runes, Essences, UncutGems …) and plural guesses from their labels. PoE2's
/// poe.ninja item lists hold only uniques (checked Dec 5 2026: UniqueTablets,
/// UniqueCharms …; Waystones / Tablets / Talismans 404), which the unique price
/// card covers, so PoE2 discovery asks the exchange only.
fn poe2_candidates() -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = POE2_EXCHANGE_TYPES.iter().map(|(t, d)| (t.to_string(), d.to_string())).collect();
    let push = |out: &mut Vec<(String, String)>, t: String, d: String| {
        if !t.is_empty() && t != "Misc" && !out.iter().any(|(x, _)| *x == t) {
            out.push((t, d));
        }
    };
    for id in currency_service::get_category_ids(true) {
        push(&mut out, id.clone(), id);
    }
    let mut labels: Vec<String> = currency_service::get_all_currency_entries(true).into_iter().map(|e| e.category).collect();
    labels.sort();
    labels.dedup();
    for (t, d) in label_guesses_as(&labels, false) {
        push(&mut out, t, d);
    }
    out
}

/// Every candidate category for PoE1 (discovery): the trade categories' known
/// poe.ninja types, guesses from their labels, and the extras
fn poe1_candidates() -> (Vec<(String, String)>, Vec<(String, String)>) {
    let mut exchange = build_poe1_exchange_types();
    let labels: Vec<String> = {
        let mut l: Vec<String> = currency_service::get_all_currency_entries(false).into_iter().map(|e| e.category).collect();
        l.sort();
        l.dedup();
        l
    };
    let guesses = label_guesses(&labels);
    // The fallback list too: a kind the trade site folds into another category
    // (3.30: Allflame Embers under "Fragments, Threads & Mapping") is still a
    // poe.ninja category of its own
    let fixed = POE1_EXTRA_EXCHANGE.iter().chain(POE1_EXCHANGE_TYPES_FALLBACK.iter()).map(|(t, d)| (t.to_string(), d.to_string()));
    for (t, d) in fixed.chain(guesses.iter().cloned()) {
        match exchange.iter_mut().find(|(x, _)| *x == t) {
            // A trade id used as the name ("EnshroudingCrystals"): Agora's own wording wins
            Some(existing) if POE1_EXTRA_EXCHANGE.iter().any(|(x, _)| *x == t) => existing.1 = d,
            Some(_) => {}
            None => exchange.push((t, d)),
        }
    }
    let mut item: Vec<(String, String)> = POE1_ITEM_TYPES.iter().map(|(t, d)| (t.to_string(), d.to_string())).collect();
    for (t, d) in guesses {
        // Every label guess is tried on both endpoints (a new kind may be either)
        if t != "Currency" && !item.iter().any(|(x, _)| *x == t) {
            item.push((t, d));
        }
    }
    (exchange, item)
}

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
        remerge_unpriced(&mut disk_cached, is_poe2);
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

    // poe.ninja categories: the ones that had prices at today's check, else
    // every candidate (discovery: kept for a day, see NinjaTypeCache)
    let known = load_ninja_types(league, false);
    let discovering = known.is_none();
    let (exchange_types, item_types) = match known {
        Some(c) => (c.exchange, c.item),
        None => poe1_candidates(),
    };
    let mut found_exchange: Vec<(String, String)> = Vec::new();
    let mut found_item: Vec<(String, String)> = Vec::new();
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
                if !items.is_empty() || is_required_category(api_name) {
                    found_exchange.push((api_name.clone(), display_name.clone()));
                }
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
                // Not a "no prices" answer: keep it for the next refresh
                found_exchange.push((api_name.clone(), display_name.clone()));
            }
        }

        // Small delay between categories to respect rate limits (~12 req / 5 min)
        tokio::time::sleep(Duration::from_millis(500)).await;
    }

    // poe.ninja's item lists (Beasts, Wombgifts, Corpses, Maps …)
    for (api_name, display_name) in &item_types {
        if let Some(p) = progress {
            p(&format!("Fetching {} prices...", display_name));
        }
        match fetch_item_category(league, api_name, display_name).await {
            Ok(items) => {
                // An item-list name already priced by the exchange keeps the exchange
                // price; a list that adds nothing (poe.ninja also lists Essences,
                // Fossils … as items) isn't kept after discovery
                let before = all_items.len();
                for it in items {
                    if !all_items.iter().any(|x| x.name.eq_ignore_ascii_case(&it.name)) {
                        all_items.push(it);
                    }
                }
                let added = all_items.len() - before;
                println!("[NinjaPricing] PoE1 item list {}: {} new items", api_name, added);
                if added > 0 {
                    populated_categories.push(display_name.to_string());
                    found_item.push((api_name.clone(), display_name.clone()));
                }
            }
            Err(e) => {
                eprintln!("[NinjaPricing] PoE1 item list {} failed: {}", api_name, e);
                failed_categories.push(display_name.to_string());
                found_item.push((api_name.clone(), display_name.clone()));
            }
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    if discovering {
        save_discovered_types(league, false, found_exchange, found_item);
    }

    // (Scouting Reports used to come from poe.ninja's old CurrencyOverview API,
    // /api/data/currencyoverview. It returns 404 now, and that failure marked every
    // PoE1 snapshot as partial, so PoE1 prices were never cached and refetched on
    // every 10-minute check. Removed Dec 1 2026; the exchange API has no
    // scouting-report type.)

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
    categories = priced_categories(&all_items);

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
                // Daily price history (fetch_currency_history): the details
                // endpoint takes the overview type and the item's detailsId slug
                // (both games; PoE2's history is converted, see fetch_poe2_history)
                ninja_api_type: Some(api_name.to_string()),
                details_id: item_info.and_then(|i| i.details_id.clone()),
                volume: if line.volume_primary_value > 0.0 { Some(line.volume_primary_value * to_chaos) } else { None },
                max_volume_currency: line.max_volume_currency.clone(),
                max_volume_rate: line.max_volume_rate,
                sparkline_data: line.sparkline.as_ref().map(|s| s.data.clone()),
            })
        })
        .collect();

    Ok((items, data.core))
}

/// One line of poe.ninja's item list (`stash/current/item/overview`)
#[derive(Debug, Deserialize)]
struct NinjaItemLine {
    #[serde(default)]
    name: String,
    #[serde(default)]
    icon: Option<String>,
    #[serde(rename = "chaosValue", default)]
    chaos_value: f64,
    #[serde(rename = "listingCount", default)]
    listing_count: u64,
    #[serde(rename = "detailsId", default)]
    details_id: Option<String>,
    #[serde(rename = "sparkLine", default)]
    spark_line: Option<NinjaSparkline>,
}

#[derive(Debug, Deserialize)]
struct NinjaItemOverview {
    #[serde(default)]
    lines: Vec<NinjaItemLine>,
}

/// A poe.ninja item list as Currency view rows: one per name, the most-listed
/// line (variants: item levels, mods, map tiers). No exchange history or volume.
async fn fetch_item_category(league: &str, api_name: &str, display_name: &str) -> Result<Vec<PricingItem>, String> {
    let url = format!(
        "https://poe.ninja/poe1/api/economy/stash/current/item/overview?league={}&type={}",
        urlencoding::encode(league),
        api_name
    );
    let resp = pricing_client().get(&url).send().await.map_err(|e| format!("HTTP error: {}", e))?;
    // No such category (a wrong guess): no prices, not a failure to retry
    if resp.status().is_client_error() {
        return Ok(Vec::new());
    }
    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status()));
    }
    let data: NinjaItemOverview = resp.json().await.map_err(|e| format!("JSON parse error: {}", e))?;
    Ok(item_rows(data.lines, display_name))
}

/// One row per name: the line with the most listings (pure, tested)
fn item_rows(lines: Vec<NinjaItemLine>, display_name: &str) -> Vec<PricingItem> {
    let mut best: std::collections::HashMap<String, NinjaItemLine> = std::collections::HashMap::new();
    let mut order: Vec<String> = Vec::new();
    for line in lines.into_iter().filter(|l| l.chaos_value > 0.0 && !l.name.trim().is_empty()) {
        let key = line.name.to_lowercase();
        match best.get(&key) {
            Some(b) if b.listing_count >= line.listing_count => {}
            Some(_) => {
                best.insert(key, line);
            }
            None => {
                order.push(key.clone());
                best.insert(key, line);
            }
        }
    }
    order
        .into_iter()
        .filter_map(|k| best.remove(&k))
        .map(|l| PricingItem {
            id: l.details_id.clone().unwrap_or_else(|| l.name.to_lowercase().replace(' ', "-")),
            icon: l.icon.clone().or_else(|| currency_service::get_icon_url(&l.name, false)),
            name: l.name,
            category: display_name.to_string(),
            chaos_value: l.chaos_value,
            high_tier_value: 0.0,
            change_7d: l.spark_line.as_ref().map(|s| s.total_change),
            // The daily history endpoint is the exchange's: not for item lists
            ninja_api_type: None,
            details_id: None,
            volume: None,
            max_volume_currency: None,
            max_volume_rate: None,
            sparkline_data: l.spark_line.map(|s| s.data),
        })
        .collect()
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
    // Verisium Anvil currency (alloys, starlit ores, crests). Missing until Dec 3
    // 2026: the trade site listed its 28 items, all unpriced, while poe.ninja
    // priced 21 of them. The display name matches the trade site's label, so the
    // unpriced rest stay in the same category. When a league adds a currency
    // category on the trade site (CurrencyTwo.json), check poe.ninja for its type.
    ("Verisium", "Verisium"),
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

    // poe.ninja categories: today's discovered list, else every candidate
    // (kept for a day, like PoE1)
    let known = load_ninja_types(league, true);
    let discovering = known.is_none();
    let types = match known {
        Some(c) => c.exchange,
        None => poe2_candidates(),
    };
    let mut found: Vec<(String, String)> = Vec::new();

    for (i, (api_name, display_name)) in types.iter().enumerate() {
        if i > 0 {
            // Small delay between categories to be polite to poe.ninja
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        match fetch_exchange_category(true, league, api_name, display_name).await {
            Ok((cat_items, core)) => {
                println!("[NinjaPricing] PoE2 {}: {} items", api_name, cat_items.len());
                if !cat_items.is_empty() || is_required_category(api_name) {
                    found.push((api_name.clone(), display_name.clone()));
                }
                if api_name == "Currency" {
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
            Err(e) => {
                eprintln!("[NinjaPricing] PoE2 {} failed: {}", api_name, e);
                found.push((api_name.clone(), display_name.clone())); // retry next time
            }
        }
    }
    if discovering {
        save_discovered_types(league, true, found, Vec::new());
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

    let categories = priced_categories(&items);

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
    let categories = priced_categories(&all_items);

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
    /// That day's trade volume in the primary currency (PoE2: Divine)
    #[serde(rename = "volumePrimaryValue", default)]
    volume_primary_value: f64,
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
    /// The latest day of each pair the item really traded in, as poe.ninja
    /// reports it (for the cross-rate check: PoE2's `pairs` are derived)
    #[serde(default)]
    pub latest_rates: Vec<PairRate>,
    /// Units traded per day point, all pairs together (volume bars under the chart)
    #[serde(default)]
    pub daily_volume: Vec<DailyVolume>,
}

/// One day's trading volume in units of the item. poe.ninja's volume is in
/// the primary currency (PoE1 chaos, PoE2 Divine), summed over every pair and
/// divided by that day's price in the primary currency. Same scale as the
/// table's Vol column (which Agora labels "per hour").
#[derive(Debug, Clone, Serialize)]
pub struct DailyVolume {
    #[serde(rename = "daysAgo")]
    pub days_ago: i32,
    pub units: f64,
}

/// Sum each day's volume over all pairs and divide by the day's price in the
/// primary currency (`price_on`; days without a price are left out)
fn daily_volume(
    details: &NinjaExchangeDetailsResponse,
    price_on: impl Fn(chrono::NaiveDate) -> Option<f64>,
) -> Vec<DailyVolume> {
    let mut totals: std::collections::BTreeMap<chrono::NaiveDate, f64> = std::collections::BTreeMap::new();
    for pair in &details.pairs {
        for e in &pair.history {
            if let Some(day) = parse_day(&e.timestamp) {
                if e.volume_primary_value.is_finite() && e.volume_primary_value > 0.0 {
                    *totals.entry(day).or_default() += e.volume_primary_value;
                }
            }
        }
    }
    let today = chrono::Utc::now().date_naive();
    totals
        .into_iter()
        .rev()
        .filter_map(|(day, vol)| {
            let price = price_on(day).filter(|p| p.is_finite() && *p > 0.0)?;
            Some(DailyVolume { days_ago: (today - day).num_days().max(0) as i32, units: vol / price })
        })
        .collect()
}

/// One pair's latest daily rate
#[derive(Debug, Clone, Serialize)]
pub struct PairRate {
    /// "chaos" / "divine" / "exalted"
    pub id: String,
    /// Units of that currency per item
    pub rate: f64,
    /// That day's volume in the primary currency (PoE1 chaos, PoE2 Divine)
    pub volume: f64,
    #[serde(rename = "daysAgo")]
    pub days_ago: i32,
}

/// The newest entry of each pair (the response lists newest first, but don't rely on it)
fn latest_rates(details: &NinjaExchangeDetailsResponse) -> Vec<PairRate> {
    details
        .pairs
        .iter()
        .filter_map(|pair| {
            let newest = pair
                .history
                .iter()
                .filter(|e| e.rate.is_finite() && e.rate > 0.0)
                .max_by(|a, b| a.timestamp.cmp(&b.timestamp))?;
            Some(PairRate {
                id: pair.id.clone(),
                rate: newest.rate,
                volume: if newest.volume_primary_value.is_finite() { newest.volume_primary_value } else { 0.0 },
                days_ago: days_ago_from_timestamp(&newest.timestamp),
            })
        })
        .collect()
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

async fn fetch_exchange_details(
    game: &str,
    league: &str,
    api_type: &str,
    details_id: &str,
) -> Result<NinjaExchangeDetailsResponse, String> {
    let url = format!(
        "https://poe.ninja/{}/api/economy/exchange/current/details?league={}&type={}&id={}",
        game,
        urlencoding::encode(league),
        urlencoding::encode(api_type),
        urlencoding::encode(details_id)
    );
    println!("[NinjaPricing] Fetching history: {} type={}, details_id={}", game, api_type, details_id);

    let resp = pricing_client().get(&url).send().await
        .map_err(|e| format!("HTTP error: {}", e))?;
    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status()));
    }
    resp.json().await.map_err(|e| format!("JSON parse error: {}", e))
}

/// Fetch historical pricing data for any item type from poe.ninja.
/// Uses the unified exchange/details endpoint with detailsId slug.
/// Returns all available pairs (e.g. "chaos", "divine") so the frontend
/// can select the appropriate denomination for display.
pub async fn fetch_currency_history(
    league: &str,
    api_type: &str,
    details_id: &str,
    is_poe2: bool,
) -> Result<CurrencyHistoryResponse, String> {
    if is_poe2 {
        return fetch_poe2_history(league, api_type, details_id).await;
    }
    let data = fetch_exchange_details("poe1", league, api_type, details_id).await?;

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
    let chaos_by_day: std::collections::BTreeMap<chrono::NaiveDate, f64> = data
        .pairs
        .iter()
        .filter(|p| p.id == "chaos")
        .flat_map(|p| p.history.iter())
        .filter_map(|e| parse_day(&e.timestamp).map(|d| (d, e.rate)))
        .collect();
    let volume = daily_volume(&data, |day| chaos_by_day.get(&day).copied());
    Ok(CurrencyHistoryResponse { pairs, latest_rates: latest_rates(&data), daily_volume: volume })
}

// ----------------------------------------------------------------------------
// PoE2 daily history
//
// PoE2's details have a daily rate per pair ("divine", "chaos", "exalted";
// rate = units of that currency per item), but the pairs are sparse and some
// days are junk: Mirror of Kalandra has 88 divine days, 4 chaos and no exalted;
// Omen of Whittling's exalted pair said 8,250 ex with zero volume when it
// traded at ~6,500. So per day the most-traded pair (volumePrimaryValue) is
// converted to Divine with the Divine Orb's own daily rates (its "exalted" /
// "chaos" pairs = ex / c per Divine), and all three series are derived from
// that, so every chart denomination has the whole league.
// ----------------------------------------------------------------------------

/// The Divine Orb's daily exchange rates, by UTC date
#[derive(Debug, Default, Clone)]
struct DivineRates {
    exalted: std::collections::BTreeMap<chrono::NaiveDate, f64>,
    chaos: std::collections::BTreeMap<chrono::NaiveDate, f64>,
}

/// Rate on a day, else the nearest day's (within a week)
fn rate_near(map: &std::collections::BTreeMap<chrono::NaiveDate, f64>, day: chrono::NaiveDate) -> Option<f64> {
    if let Some(v) = map.get(&day) {
        return Some(*v);
    }
    let before = map.range(..day).next_back();
    let after = map.range(day..).next();
    let pick = match (before, after) {
        (Some(b), Some(a)) => if (day - *b.0) <= (*a.0 - day) { b } else { a },
        (Some(b), None) => b,
        (None, Some(a)) => a,
        (None, None) => return None,
    };
    ((day - *pick.0).num_days().abs() <= 7).then_some(*pick.1)
}

fn parse_day(timestamp: &str) -> Option<chrono::NaiveDate> {
    chrono::NaiveDate::parse_from_str(&timestamp[..10.min(timestamp.len())], "%Y-%m-%d").ok()
}

fn divine_rates_from(details: &NinjaExchangeDetailsResponse) -> DivineRates {
    let mut rates = DivineRates::default();
    for pair in &details.pairs {
        let target = match pair.id.as_str() {
            "exalted" => &mut rates.exalted,
            "chaos" => &mut rates.chaos,
            _ => continue,
        };
        for e in &pair.history {
            if let Some(day) = parse_day(&e.timestamp) {
                if e.rate.is_finite() && e.rate > 0.0 {
                    target.insert(day, e.rate);
                }
            }
        }
    }
    rates
}

/// The Divine Orb's rates per league, refreshed hourly (one request shared by
/// every chart)
static POE2_DIVINE_RATES: once_cell::sync::Lazy<
    std::sync::Mutex<std::collections::HashMap<String, (std::time::Instant, DivineRates)>>,
> = once_cell::sync::Lazy::new(|| std::sync::Mutex::new(std::collections::HashMap::new()));

async fn poe2_divine_rates(league: &str) -> Result<DivineRates, String> {
    if let Some((at, rates)) = POE2_DIVINE_RATES.lock().ok().and_then(|m| m.get(league).cloned()) {
        if at.elapsed() < std::time::Duration::from_secs(3600) {
            return Ok(rates);
        }
    }
    let details = fetch_exchange_details("poe2", league, "Currency", "divine-orb").await?;
    let rates = divine_rates_from(&details);
    if rates.exalted.is_empty() && rates.chaos.is_empty() {
        return Err("poe.ninja returned no Divine Orb history".to_string());
    }
    if let Ok(mut m) = POE2_DIVINE_RATES.lock() {
        m.insert(league.to_string(), (std::time::Instant::now(), rates.clone()));
    }
    Ok(rates)
}

/// Build the three daily series (divine / exalted / chaos) from an item's
/// sparse pairs. Pure: see the module comment above.
fn build_poe2_history(item: &NinjaExchangeDetailsResponse, rates: &DivineRates) -> CurrencyHistoryResponse {
    // Per day: (value in Divine, volume, pair priority) of the best pair
    let mut best: std::collections::BTreeMap<chrono::NaiveDate, (f64, f64, u8)> = std::collections::BTreeMap::new();
    for pair in &item.pairs {
        let priority = match pair.id.as_str() {
            "divine" => 3,
            "chaos" => 2,
            "exalted" => 1,
            _ => continue,
        };
        for e in &pair.history {
            let Some(day) = parse_day(&e.timestamp) else { continue };
            if !e.rate.is_finite() || e.rate <= 0.0 {
                continue;
            }
            let in_divine = match pair.id.as_str() {
                "divine" => Some(e.rate),
                "chaos" => rate_near(&rates.chaos, day).map(|c| e.rate / c),
                _ => rate_near(&rates.exalted, day).map(|x| e.rate / x),
            };
            let Some(v) = in_divine.filter(|v| v.is_finite() && *v > 0.0) else { continue };
            let vol = if e.volume_primary_value.is_finite() { e.volume_primary_value.max(0.0) } else { 0.0 };
            let better = match best.get(&day) {
                None => true,
                // More volume wins; on equal volume (e.g. both 0) the Divine pair
                Some(&(_, bv, bp)) => vol > bv || (vol == bv && priority > bp),
            };
            if better {
                best.insert(day, (v, vol, priority));
            }
        }
    }

    let today = chrono::Utc::now().date_naive();
    let mut divine = Vec::new();
    let mut exalted = Vec::new();
    let mut chaos = Vec::new();
    let volume = daily_volume(item, |day| best.get(&day).map(|b| b.0));
    for (day, (v, _, _)) in best.iter().rev() {
        let days_ago = (today - *day).num_days().max(0) as i32;
        let point = |value: f64| NinjaHistoryPoint { count: 0, value, days_ago };
        divine.push(point(*v));
        if let Some(x) = rate_near(&rates.exalted, *day) {
            exalted.push(point(v * x));
        }
        if let Some(c) = rate_near(&rates.chaos, *day) {
            chaos.push(point(v * c));
        }
    }
    CurrencyHistoryResponse {
        pairs: vec![
            HistoryPairData { id: "divine".into(), points: divine },
            HistoryPairData { id: "exalted".into(), points: exalted },
            HistoryPairData { id: "chaos".into(), points: chaos },
        ],
        latest_rates: latest_rates(item),
        daily_volume: volume,
    }
}

async fn fetch_poe2_history(league: &str, api_type: &str, details_id: &str) -> Result<CurrencyHistoryResponse, String> {
    let (item, rates) = tokio::join!(
        fetch_exchange_details("poe2", league, api_type, details_id),
        poe2_divine_rates(league)
    );
    let history = build_poe2_history(&item?, &rates?);
    println!(
        "[NinjaPricing] PoE2 history for {}: {} days",
        details_id,
        history.pairs.first().map_or(0, |p| p.points.len())
    );
    Ok(history)
}

#[cfg(test)]
mod poe2_history_tests {
    use super::*;

    fn details(json: &str) -> NinjaExchangeDetailsResponse {
        serde_json::from_str(json).unwrap()
    }

    fn day_ago(n: i64) -> String {
        (chrono::Utc::now().date_naive() - chrono::Duration::days(n)).format("%Y-%m-%dT00:00:00Z").to_string()
    }

    #[test]
    fn most_traded_pair_wins_and_all_denominations_are_derived() {
        let (d0, d1) = (day_ago(0), day_ago(1));
        let divine = details(&format!(r#"{{"pairs":[
            {{"id":"exalted","history":[{{"timestamp":"{d0}","rate":400,"volumePrimaryValue":100}},{{"timestamp":"{d1}","rate":410,"volumePrimaryValue":100}}]}},
            {{"id":"chaos","history":[{{"timestamp":"{d0}","rate":12.5,"volumePrimaryValue":100}},{{"timestamp":"{d1}","rate":13,"volumePrimaryValue":100}}]}}]}}"#));
        let rates = divine_rates_from(&divine);
        // Omen: the exalted pair is junk (no volume) today; yesterday only chaos traded
        let omen = details(&format!(r#"{{"pairs":[
            {{"id":"divine","history":[{{"timestamp":"{d0}","rate":16,"volumePrimaryValue":4000}}]}},
            {{"id":"exalted","history":[{{"timestamp":"{d0}","rate":8250,"volumePrimaryValue":0}}]}},
            {{"id":"chaos","history":[{{"timestamp":"{d1}","rate":195,"volumePrimaryValue":500}}]}}]}}"#));
        let h = build_poe2_history(&omen, &rates);
        let pair = |id: &str| h.pairs.iter().find(|p| p.id == id).unwrap().points.clone();
        let div = pair("divine");
        assert_eq!(div.len(), 2);
        assert_eq!((div[0].days_ago, div[0].value), (0, 16.0), "today: the traded divine pair, not 8250 ex");
        assert_eq!(div[1].days_ago, 1);
        assert!((div[1].value - 15.0).abs() < 1e-9, "yesterday: 195 c / 13 c per div");
        let ex = pair("exalted");
        assert_eq!(ex[0].value, 6400.0);
        assert!((ex[1].value - 15.0 * 410.0).abs() < 1e-6);
        assert_eq!(pair("chaos")[0].value, 200.0);
    }

    #[test]
    fn daily_volume_is_units_over_all_pairs() {
        let d0 = day_ago(0);
        let rates = divine_rates_from(&details(&format!(
            r#"{{"pairs":[{{"id":"chaos","history":[{{"timestamp":"{d0}","rate":10,"volumePrimaryValue":1}}]}}]}}"#
        )));
        // 4 div/unit; 30 + 10 div of volume across two pairs → 10 units
        let item = details(&format!(r#"{{"pairs":[
            {{"id":"divine","history":[{{"timestamp":"{d0}","rate":4,"volumePrimaryValue":30}}]}},
            {{"id":"chaos","history":[{{"timestamp":"{d0}","rate":40,"volumePrimaryValue":10}}]}}]}}"#));
        let h = build_poe2_history(&item, &rates);
        assert_eq!(h.daily_volume.len(), 1);
        assert_eq!(h.daily_volume[0].days_ago, 0);
        assert!((h.daily_volume[0].units - 10.0).abs() < 1e-9);
    }

    #[test]
    fn missing_divine_rate_uses_the_nearest_day() {
        let rates = divine_rates_from(&details(&format!(
            r#"{{"pairs":[{{"id":"exalted","history":[{{"timestamp":"{}","rate":300,"volumePrimaryValue":1}}]}}]}}"#,
            day_ago(3)
        )));
        let item = details(&format!(
            r#"{{"pairs":[{{"id":"exalted","history":[{{"timestamp":"{}","rate":600,"volumePrimaryValue":5}}]}}]}}"#,
            day_ago(0)
        ));
        let h = build_poe2_history(&item, &rates);
        assert_eq!(h.pairs[0].points[0].value, 2.0);
        assert!(h.pairs[2].points.is_empty(), "no chaos rate known: no chaos series");
    }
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
    #[test]
    fn unpriced_items_join_their_siblings_category() {
        use crate::services::currency_service::CurrencyEntry;
        let entry = |text: &str, cat: &str| CurrencyEntry {
            id: text.to_lowercase(), text: text.into(), image: String::new(), category: cat.into(),
        };
        let priced = |name: &str, cat: &str| super::PricingItem {
            id: name.to_lowercase(), name: name.into(), icon: None, category: cat.into(),
            chaos_value: 1.0, high_tier_value: 0.0, change_7d: None, ninja_api_type: None,
            details_id: None, volume: None, max_volume_currency: None, max_volume_rate: None,
            sparkline_data: None,
        };
        let entries = vec![
            entry("Gnawed Jawbone", "Abyssal Bones"),
            entry("Preserved Vertebrae", "Abyssal Bones"),
            entry("Architect's Orb", "Vaal"),
            entry("Quipolatl's Thesis", "Vaal"),
            entry("Gold Key", "Fragments & Scarabs"),
            entry("Ambush Scarab", "Fragments & Scarabs"),
        ];
        let items = vec![
            priced("Gnawed Jawbone", "Abyss"),
            priced("Architect's Orb", "Currency"),
            priced("Gold Key", "Fragments"),
            priced("Ambush Scarab", "Scarabs"),
        ];
        let map = super::sibling_categories(&items, &entries);
        let cat = |tc: &str, name: &str| super::sibling_category(tc, name, &map);
        assert_eq!(cat("Abyssal Bones", "Preserved Vertebrae").as_deref(), Some("Abyss"));
        assert_eq!(cat("Vaal", "Quipolatl's Thesis").as_deref(), Some("Currency"));
        // Split: the category named in the item's name, else the one named first
        // in the trade label (a fragment joins Fragments, never the scarabs)
        assert_eq!(cat("Fragments & Scarabs", "Lordly Scarab").as_deref(), Some("Scarabs"));
        assert_eq!(cat("Fragments & Scarabs", "Sacrifice at Dusk").as_deref(), Some("Fragments"));
        // 3.30 Covens: Reliquary Keys / Blessings sat alone in "Fragments, Threads & Mapping"
        let entries = vec![
            entry("Legion Thread", "Fragments, Threads & Mapping"),
            entry("Sacrifice at Dawn", "Fragments, Threads & Mapping"),
            entry("Blessing of Esh", "Fragments, Threads & Mapping"),
        ];
        let items = vec![priced("Legion Thread", "Threads"), priced("Sacrifice at Dawn", "Fragments")];
        let map = super::sibling_categories(&items, &entries);
        assert_eq!(super::sibling_category("Fragments, Threads & Mapping", "Blessing of Esh", &map).as_deref(), Some("Fragments"));
        assert_eq!(super::sibling_category("Fragments, Threads & Mapping", "Ultimatum Thread", &map).as_deref(), Some("Threads"));
        // The dropdown lists only categories with a price
        let mut unpriced = priced("Forbidden Tome (Level 68)", "Sanctum Tomes & Relics");
        unpriced.chaos_value = 0.0;
        let cats = super::priced_categories(&[priced("Legion Thread", "Threads"), unpriced]);
        assert_eq!(cats, vec!["All", "Threads"]);
        assert!(super::skip_trade_category("Waystones", true));
        assert!(!super::skip_trade_category("Waystones", false));
    }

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

/// Check against saved poe.ninja responses:
/// `AGORA_NINJA_DIR=<dir with d_divine-orb.json, d_mirror.json, d_omen.json>
///  cargo test poe2_history_real -- --ignored --nocapture`
#[cfg(test)]
mod poe2_history_real_tests {
    use super::*;

    #[test]
    #[ignore]
    fn poe2_history_real() {
        let dir = std::env::var("AGORA_NINJA_DIR").expect("AGORA_NINJA_DIR");
        let load = |f: &str| -> NinjaExchangeDetailsResponse {
            serde_json::from_slice(&std::fs::read(std::path::Path::new(&dir).join(f)).unwrap()).unwrap()
        };
        let rates = divine_rates_from(&load("d_divine-orb.json"));
        for f in ["d_mirror.json", "d_omen.json", "d_divine-orb.json"] {
            let h = build_poe2_history(&load(f), &rates);
            for p in &h.pairs {
                let first = p.points.first().map(|x| x.value);
                let last = p.points.last().map(|x| (x.days_ago, x.value));
                println!("{} {}: {} days, today {:?}, oldest {:?}", f, p.id, p.points.len(), first, last);
            }
            {
                println!("{} volume today {:?} units", f, h.daily_volume.first().map(|v| (v.days_ago, v.units)));
            }
        }
    }
}

#[cfg(test)]
mod category_discovery_tests {
    use super::*;

    #[test]
    fn label_guesses_name_the_new_kinds() {
        let labels = vec![
            "Fragments, Threads & Mapping".to_string(),
            "Foulborn Currency & Wombgifts".to_string(),
            "Enshrouding Crystals".to_string(),
            "Tattoos & Omens".to_string(),
        ];
        let types: Vec<String> = label_guesses(&labels).into_iter().map(|(t, _)| t).collect();
        for want in ["Fragment", "Thread", "Mapping", "FoulbornCurrency", "Wombgift", "EnshroudingCrystal", "Tattoo", "Omen"] {
            assert!(types.contains(&want.to_string()), "{} in {:?}", want, types);
        }
    }

    #[test]
    fn poe2_guesses_keep_the_plural() {
        let types: Vec<String> = label_guesses_as(&["Abyssal Bones".to_string(), "Uncut Gems".to_string()], false)
            .into_iter().map(|(t, _)| t).collect();
        assert_eq!(types, vec!["AbyssalBones", "UncutGems"]);
    }

    #[test]
    fn item_lists_keep_the_most_listed_line_per_name() {
        let line = |name: &str, chaos: f64, listings: u64| NinjaItemLine {
            name: name.into(), icon: None, chaos_value: chaos, listing_count: listings, details_id: None, spark_line: None,
        };
        let rows = item_rows(
            vec![line("Ancient Wombgift", 300.0, 2), line("Ancient Wombgift", 500.0, 9), line("Lavish Wombgift", 100.0, 1), line("Empty", 0.0, 50)],
            "Wombgifts",
        );
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].name, "Ancient Wombgift");
        assert_eq!(rows[0].chaos_value, 500.0, "the most-listed level");
        assert_eq!(rows[0].category, "Wombgifts");
        assert!(rows[0].ninja_api_type.is_none(), "no exchange history for item lists");
    }

    fn types(exchange: &[&str], recheck_secs: Option<u64>) -> NinjaTypeCache {
        NinjaTypeCache {
            checked: 1_000_000,
            exchange: exchange.iter().map(|t| (t.to_string(), t.to_string())).collect(),
            item: Vec::new(),
            recheck_secs,
        }
    }

    #[test]
    fn a_league_launch_is_checked_again_hourly_until_its_list_settles() {
        // 7:43 on launch day: poe.ninja has nothing yet, only Currency is kept
        assert_eq!(ninja_types_recheck_secs(None, 0), NINJA_TYPES_EARLY_RECHECK_SECS);
        // An hour later, the first categories
        assert_eq!(ninja_types_recheck_secs(Some(0), 6), NINJA_TYPES_EARLY_RECHECK_SECS);
        // Still growing
        assert_eq!(ninja_types_recheck_secs(Some(6), 13), NINJA_TYPES_EARLY_RECHECK_SECS);
        // Same list as last time: kept for the day
        assert_eq!(ninja_types_recheck_secs(Some(13), 13), NINJA_TYPES_RECHECK_SECS);
        // A category gone quiet doesn't bring back hourly checks
        assert_eq!(ninja_types_recheck_secs(Some(13), 12), NINJA_TYPES_RECHECK_SECS);
        // A first look may be a league a few hours old: once more in an hour
        assert_eq!(ninja_types_recheck_secs(None, 13), NINJA_TYPES_EARLY_RECHECK_SECS);
    }

    #[test]
    fn currency_alone_doesnt_count_as_a_league_with_prices() {
        assert_eq!(priced_count(&types(&["Currency"], None)), 0);
        assert_eq!(priced_count(&types(&["Currency", "Runes", "Essences"], None)), 2);
    }

    #[test]
    fn a_list_saved_before_the_fix_is_judged_by_its_content() {
        let now = 1_000_000 + 2 * 3600;
        // The Dec 11 launch-day file: Currency only, no recheck_secs -> stale after an hour
        assert!(!ninja_types_fresh(&types(&["Currency"], None), now));
        // An older full list: still a day
        assert!(ninja_types_fresh(&types(&["Currency", "Runes"], None), now));
        // A new file follows its own recheck_secs
        assert!(!ninja_types_fresh(&types(&["Currency", "Runes"], Some(NINJA_TYPES_EARLY_RECHECK_SECS)), now));
        assert!(ninja_types_fresh(&types(&["Currency", "Runes"], Some(NINJA_TYPES_RECHECK_SECS)), now));
        // An empty list is never trusted
        assert!(!ninja_types_fresh(&types(&[], Some(NINJA_TYPES_RECHECK_SECS)), now));
    }

    #[test]
    fn a_saved_list_reads_back_with_its_recheck_time_and_old_files_still_parse() {
        let old: NinjaTypeCache = serde_json::from_str(r#"{"checked":1796996631,"exchange":[["Currency","Currency"]],"item":[]}"#).unwrap();
        assert_eq!(old.recheck_secs, None);
        let json = serde_json::to_string(&types(&["Currency"], Some(3600))).unwrap();
        let back: NinjaTypeCache = serde_json::from_str(&json).unwrap();
        assert_eq!(back.recheck_secs, Some(3600));
    }
}

#[cfg(test)]
mod live_discovery_check {
    /// Real poe.ninja, real trade categories: `LEAGUE=Covens cargo test live_poe1_discovery -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn live_poe1_discovery() {
        let league = std::env::var("LEAGUE").unwrap_or_else(|_| "Standard".into());
        super::currency_service::load_currency_data(false).expect("currency data");
        if let Some(p) = super::ninja_types_path(&league, false) {
            let _ = std::fs::remove_file(p); // discover afresh
        }
        let rt = tokio::runtime::Runtime::new().unwrap();
        let snap = rt.block_on(super::fetch_poe1_pricing(&league, None)).expect("pricing");
        let mut per: std::collections::BTreeMap<String, (usize, usize)> = std::collections::BTreeMap::new();
        for i in &snap.items {
            let e = per.entry(i.category.clone()).or_default();
            if i.chaos_value > 0.0 { e.0 += 1 } else { e.1 += 1 }
        }
        for (c, (priced, unpriced)) in per {
            println!("{:<34} {:>4} priced {:>4} without data", c, priced, unpriced);
        }
        let mut unpriced: std::collections::BTreeMap<String, Vec<String>> = std::collections::BTreeMap::new();
        for i in snap.items.iter().filter(|i| i.chaos_value <= 0.0) {
            unpriced.entry(i.category.clone()).or_default().push(i.name.clone());
        }
        for (c, names) in unpriced {
            println!("  without data in {}: {:?}", c, names.iter().take(8).collect::<Vec<_>>());
        }
        for n in ["Legion Thread", "Craicic Croaker", "Ancient Wombgift", "Incandescent Invitation"] {
            println!("{}: {:?}", n, snap.items.iter().find(|i| i.name == n).map(|i| (i.category.clone(), i.chaos_value)));
        }
    }
}

#[cfg(test)]
mod live_poe2_discovery_check {
    /// `LEAGUE="Runes of Aldur" cargo test live_poe2_discovery -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn live_poe2_discovery() {
        let league = std::env::var("LEAGUE").unwrap_or_else(|_| "Standard".into());
        super::currency_service::load_currency_data(true).expect("currency data");
        if let Some(p) = super::ninja_types_path(&league, true) {
            let _ = std::fs::remove_file(p);
        }
        let rt = tokio::runtime::Runtime::new().unwrap();
        let snap = rt.block_on(super::fetch_poe2_ninja(&league)).expect("pricing");
        let mut per: std::collections::BTreeMap<String, (usize, usize)> = std::collections::BTreeMap::new();
        for i in &snap.items {
            let e = per.entry(i.category.clone()).or_default();
            if i.chaos_value > 0.0 { e.0 += 1 } else { e.1 += 1 }
        }
        for (c, (priced, unpriced)) in per {
            println!("{:<26} {:>4} priced {:>4} without data", c, priced, unpriced);
        }
    }
}
