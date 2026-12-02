//! Unique item prices from poe.ninja, for an instant price on Ctrl+D.
//!
//! Uniques have predictable values, so a price check shows poe.ninja's price
//! right away instead of waiting for the user to build a trade search.
//!
//! **Endpoints** (verified Dec 1 2026; the website's own API):
//! - PoE1: `poe.ninja/poe1/api/economy/stash/current/item/overview?league=&type=`
//!   with `UniqueWeapon`, `UniqueArmour`, … (singular). Lines carry `chaosValue`
//!   and `divineValue`, plus `variant` (e.g. Atziri's Splendour "Armour/ES"),
//!   `links` (5 / 6 / none), `itemClass` 10 = relic, and Foulborn copies as
//!   separate lines named "Foulborn <name>".
//! - PoE2: `poe.ninja/poe2/api/economy/stash/current/item/overview?league=&type=`
//!   with `UniqueWeapons`, `UniqueArmours`, … (plural). Lines carry only
//!   `primaryValue` in `core.primary` (divine); `core.rates` converts it
//!   (units per primary). No variants or links; some jewels have a
//!   `corrupted: true` copy.
//!
//! **Caching:** the table is kept in memory and on disk
//! (`Data/UniquePrices_<league>_poe{1,2}.json`). A lookup never waits for the
//! network when any copy exists: a copy older than `FRESH_SECS` is returned at
//! once and refreshed in the background (poe.ninja updates about hourly). Only
//! the very first lookup of a league with no copy at all waits for the
//! download, and `prefetch` (called at startup and on a league change) makes
//! that rare. A failed category keeps its previous entries; a partial table is
//! retried after `PARTIAL_RETRY_SECS`.

use once_cell::sync::Lazy;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use crate::parser::ItemData;

/// A table younger than this is used as-is; older ones are refreshed in the background.
const FRESH_SECS: i64 = 3600;
/// A table with failed categories is retried this soon.
const PARTIAL_RETRY_SECS: i64 = 300;
/// Bump when the cached entry format changes (older files are ignored).
const CACHE_VERSION: u32 = 1;

const POE1_TYPES: &[&str] = &[
    "UniqueWeapon", "UniqueArmour", "UniqueAccessory", "UniqueFlask",
    "UniqueJewel", "UniqueMap", "UniqueRelic", "UniqueTincture",
];
const POE2_TYPES: &[&str] = &[
    "UniqueWeapons", "UniqueArmours", "UniqueAccessories", "UniqueFlasks",
    "UniqueCharms", "UniqueJewels", "UniqueTablets", "UniqueSanctumRelics",
];

// ============================================================================
// Data model
// ============================================================================

/// A roll pattern of one unique mod line: the text with every number replaced
/// by `#`, and each number's range (a fixed number is `(v, v)`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ModPattern {
    pub template: String,
    pub ranges: Vec<(f64, f64)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UniqueEntry {
    /// Unique name without the "Foulborn " prefix
    pub name: String,
    pub base_type: String,
    /// poe.ninja's variant label (PoE1 only), e.g. "Armour/ES", "2 Jewels"
    pub variant: Option<String>,
    /// 5 / 6 for linked copies (PoE1 only), None for any links
    pub links: Option<u8>,
    pub relic: bool,
    pub foulborn: bool,
    pub corrupted: bool,
    pub chaos: f64,
    pub divine: f64,
    /// PoE2 only (the base unit there)
    pub exalted: Option<f64>,
    pub listings: u32,
    pub change_7d: Option<f64>,
    pub icon: Option<String>,
    /// poe.ninja category (e.g. "UniqueArmour")
    pub category: String,
    /// Roll patterns, kept only where several entries share a name (variants)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mods: Vec<ModPattern>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CachedTable {
    version: u32,
    league: String,
    is_poe2: bool,
    /// Unix seconds of the last download (complete or partial)
    fetched_at: i64,
    /// Categories that failed in the last download (their old entries were kept)
    #[serde(default)]
    failed: Vec<String>,
    entries: Vec<UniqueEntry>,
}

struct Table {
    data: CachedTable,
    by_name: HashMap<String, Vec<usize>>,
    by_base: HashMap<String, Vec<usize>>,
}

impl Table {
    fn new(data: CachedTable) -> Self {
        let mut by_name: HashMap<String, Vec<usize>> = HashMap::new();
        let mut by_base: HashMap<String, Vec<usize>> = HashMap::new();
        for (i, e) in data.entries.iter().enumerate() {
            by_name.entry(e.name.to_lowercase()).or_default().push(i);
            by_base.entry(e.base_type.to_lowercase()).or_default().push(i);
        }
        Self { data, by_name, by_base }
    }

    /// When the table should be downloaded again
    fn refresh_due_at(&self) -> i64 {
        let wait = if self.data.failed.is_empty() { FRESH_SECS } else { PARTIAL_RETRY_SECS };
        self.data.fetched_at + wait
    }
}

/// One priced match, as sent to the UI
#[derive(Debug, Clone, Serialize)]
pub struct UniquePrice {
    pub name: String,
    pub base_type: String,
    pub variant: Option<String>,
    pub links: Option<u8>,
    pub relic: bool,
    pub foulborn: bool,
    pub corrupted: bool,
    pub chaos: f64,
    pub divine: f64,
    pub exalted: Option<f64>,
    pub listings: u32,
    pub change_7d: Option<f64>,
    pub icon: Option<String>,
}

impl From<&UniqueEntry> for UniquePrice {
    fn from(e: &UniqueEntry) -> Self {
        Self {
            name: e.name.clone(),
            base_type: e.base_type.clone(),
            variant: e.variant.clone(),
            links: e.links,
            relic: e.relic,
            foulborn: e.foulborn,
            corrupted: e.corrupted,
            chaos: e.chaos,
            divine: e.divine,
            exalted: e.exalted,
            listings: e.listings,
            change_7d: e.change_7d,
            icon: e.icon.clone(),
        }
    }
}

/// Result of a unique price lookup
#[derive(Debug, Clone, Serialize, Default)]
pub struct UniquePriceLookup {
    /// "matched": `best` is this item's price.
    /// "ambiguous": several variants fit equally; `best` is the closest guess.
    /// "candidates": unidentified, `alternatives` are the uniques on this base.
    /// "not_found": poe.ninja lists no such unique.
    pub status: String,
    pub best: Option<UniquePrice>,
    /// Other variants / link counts / bases of the same unique, or (unidentified)
    /// every unique on this base. Best value first.
    pub alternatives: Vec<UniquePrice>,
    /// Short explanations shown under the price (e.g. a Foulborn copy priced as normal)
    pub notes: Vec<String>,
    pub fetched_at: i64,
    pub league: String,
    pub is_poe2: bool,
}

// ============================================================================
// Mod patterns
// ============================================================================

static MARKUP_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\[(?:[^\]|]*\|)?([^\]]*)\]").unwrap());
static NUMBER_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"\((\d+(?:\.\d+)?)-(\d+(?:\.\d+)?)\)|(\d+(?:\.\d+)?)").unwrap());

/// "+(23-24)% to all [Resistances|Elemental Resistances]" →
/// template "+#% to all elemental resistances", ranges [(23, 24)].
/// The item's own line "+24% to all Elemental Resistances" gives the same
/// template with [(24, 24)].
pub fn mod_pattern(text: &str) -> ModPattern {
    let plain = MARKUP_RE.replace_all(text, "$1").to_lowercase();
    let mut ranges = Vec::new();
    let template = NUMBER_RE.replace_all(&plain, |c: &regex::Captures| {
        let range = match (c.get(1), c.get(2), c.get(3)) {
            (Some(a), Some(b), _) => (a.as_str().parse().unwrap_or(0.0), b.as_str().parse().unwrap_or(0.0)),
            (_, _, Some(v)) => {
                let v: f64 = v.as_str().parse().unwrap_or(0.0);
                (v, v)
            }
            _ => (0.0, 0.0),
        };
        ranges.push(if range.0 <= range.1 { range } else { (range.1, range.0) });
        "#"
    });
    let template = template.split_whitespace().collect::<Vec<_>>().join(" ");
    ModPattern { template, ranges }
}

/// How well an item's mod lines fit an entry's roll patterns. Each pattern the
/// item has scores 2, +1 if every number is inside its range; each pattern the
/// item lacks costs 1. Entries without patterns score 0.
fn variant_score(entry: &UniqueEntry, item_mods: &[ModPattern]) -> i32 {
    let mut score = 0;
    for p in &entry.mods {
        match item_mods.iter().find(|m| m.template == p.template) {
            Some(m) => {
                score += 2;
                let inside = m.ranges.len() == p.ranges.len()
                    && m.ranges.iter().zip(&p.ranges).all(|(v, r)| v.0 >= r.0 - 1e-6 && v.0 <= r.1 + 1e-6);
                if inside {
                    score += 1;
                }
            }
            None => score -= 1,
        }
    }
    score
}

// ============================================================================
// Matching
// ============================================================================

/// What of the item matters for the lookup (kept separate from ItemData so the
/// matcher is easy to test)
#[derive(Debug, Clone, Default)]
pub struct UniqueQuery {
    pub name: String,
    pub base_type: String,
    pub identified: bool,
    pub foulborn: bool,
    pub relic: bool,
    pub corrupted: bool,
    pub largest_link: Option<u32>,
    pub mods: Vec<ModPattern>,
}

impl UniqueQuery {
    pub fn from_item(item: &ItemData) -> Self {
        Self {
            name: item.name.trim().to_string(),
            base_type: item.type_line.trim().to_string(),
            identified: item.flag.identified,
            foulborn: item.flag.foulborn,
            relic: item.flag.foil_variant,
            corrupted: item.flag.corrupted,
            largest_link: item.largest_link,
            mods: item
                .all_mods
                .iter()
                .map(|m| if m.parsed_text.is_empty() { &m.raw_text } else { &m.parsed_text })
                .filter(|t| !t.trim().is_empty())
                .map(|t| mod_pattern(t))
                .collect(),
        }
    }
}

fn by_value_desc(a: &&UniqueEntry, b: &&UniqueEntry) -> std::cmp::Ordering {
    b.chaos.partial_cmp(&a.chaos).unwrap_or(std::cmp::Ordering::Equal)
}

fn match_entries(table: &Table, q: &UniqueQuery) -> UniquePriceLookup {
    let entries = &table.data.entries;
    let mut out = UniquePriceLookup {
        fetched_at: table.data.fetched_at,
        league: table.data.league.clone(),
        is_poe2: table.data.is_poe2,
        ..Default::default()
    };

    // Unidentified (or no name): every unique on this base
    if q.name.is_empty() || !q.identified {
        let mut seen = HashSet::new();
        let mut list: Vec<&UniqueEntry> = table
            .by_base
            .get(&q.base_type.to_lowercase())
            .map(|v| v.iter().map(|&i| &entries[i]).collect())
            .unwrap_or_default();
        list.retain(|e| !e.foulborn && e.relic == q.relic && !e.corrupted && e.links.is_none());
        // One row per unique: its most-listed variant
        list.sort_by(|a, b| b.listings.cmp(&a.listings));
        list.retain(|e| seen.insert(e.name.to_lowercase()));
        list.sort_by(by_value_desc);
        if list.is_empty() {
            out.status = "not_found".into();
            return out;
        }
        if list.len() == 1 {
            out.status = "matched".into();
            out.best = Some(list[0].into());
            out.notes.push("Unidentified: the only unique on this base".into());
        } else {
            out.status = "candidates".into();
            out.alternatives = list.into_iter().map(UniquePrice::from).collect();
        }
        return out;
    }

    let all: Vec<&UniqueEntry> = table
        .by_name
        .get(&q.name.to_lowercase())
        .map(|v| v.iter().map(|&i| &entries[i]).collect())
        .unwrap_or_default();
    if all.is_empty() {
        out.status = "not_found".into();
        return out;
    }

    // Narrow step by step; a step that would leave nothing is skipped (and noted).
    let mut c = all.clone();
    let narrow = |c: &mut Vec<&UniqueEntry>, keep: &dyn Fn(&UniqueEntry) -> bool| -> bool {
        let n: Vec<&UniqueEntry> = c.iter().copied().filter(|e| keep(e)).collect();
        if n.is_empty() {
            false
        } else {
            *c = n;
            true
        }
    };

    if !narrow(&mut c, &|e| e.foulborn == q.foulborn) && q.foulborn {
        out.notes.push("No Foulborn price: showing the normal unique".into());
    }
    if !narrow(&mut c, &|e| e.relic == q.relic) && q.relic {
        out.notes.push("No relic price: showing the normal unique".into());
    }
    narrow(&mut c, &|e| e.base_type.eq_ignore_ascii_case(&q.base_type));
    let want_links = match q.largest_link {
        Some(n) if n >= 6 => Some(6u8),
        Some(5) => Some(5u8),
        _ => None,
    };
    if !narrow(&mut c, &|e| e.links == want_links) && want_links.is_some() {
        out.notes.push(format!("No {}-link price: showing the unlinked unique", want_links.unwrap_or(0)));
        narrow(&mut c, &|e| e.links.is_none());
    }
    if !narrow(&mut c, &|e| e.corrupted == q.corrupted) && q.corrupted && table.data.is_poe2 {
        // PoE2 lists corrupted copies separately where they trade differently
        out.notes.push("Priced as uncorrupted".into());
    }

    // Variants: pick by how well the item's rolls fit each variant's patterns
    let mut ambiguous = false;
    if c.len() > 1 {
        let mut scored: Vec<(i32, &UniqueEntry)> = c.iter().map(|e| (variant_score(e, &q.mods), *e)).collect();
        scored.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.listings.cmp(&a.1.listings)));
        ambiguous = scored.len() > 1 && scored[0].0 == scored[1].0;
        c = scored.into_iter().map(|(_, e)| e).collect();
    }

    let best = c[0];
    out.status = if ambiguous { "ambiguous" } else { "matched" }.into();
    out.best = Some(best.into());
    let mut alts: Vec<&UniqueEntry> = all.into_iter().filter(|e| !std::ptr::eq(*e, best)).collect();
    alts.sort_by(by_value_desc);
    out.alternatives = alts.into_iter().map(UniquePrice::from).collect();
    out
}

// ============================================================================
// Download + parse
// ============================================================================

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct NinjaSpark {
    total_change: Option<f64>,
}

#[derive(Deserialize)]
struct NinjaModText {
    text: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Poe1Line {
    name: String,
    #[serde(default)]
    base_type: Option<String>,
    variant: Option<String>,
    links: Option<u8>,
    item_class: Option<i32>,
    chaos_value: Option<f64>,
    divine_value: Option<f64>,
    listing_count: Option<u32>,
    spark_line: Option<NinjaSpark>,
    icon: Option<String>,
    #[serde(default)]
    implicit_modifiers: Vec<NinjaModText>,
    #[serde(default)]
    explicit_modifiers: Vec<NinjaModText>,
    #[serde(default)]
    mutated_modifiers: Vec<NinjaModText>,
}

#[derive(Deserialize)]
struct Poe1Response {
    #[serde(default)]
    lines: Vec<Poe1Line>,
}

#[derive(Deserialize, Default)]
struct Poe2Core {
    #[serde(default)]
    rates: HashMap<String, f64>,
    #[serde(default)]
    primary: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Poe2Line {
    name: String,
    #[serde(default)]
    base_type: Option<String>,
    #[serde(default)]
    primary_value: f64,
    listing_count: Option<u32>,
    #[serde(default)]
    corrupted: bool,
    spark_line: Option<NinjaSpark>,
    icon: Option<String>,
}

#[derive(Deserialize)]
struct Poe2Response {
    #[serde(default)]
    core: Poe2Core,
    #[serde(default)]
    lines: Vec<Poe2Line>,
}

fn patterns(lists: &[&Vec<NinjaModText>]) -> Vec<ModPattern> {
    lists.iter().flat_map(|l| l.iter()).map(|m| mod_pattern(&m.text)).collect()
}

fn parse_poe1(body: &str, category: &str) -> Result<Vec<UniqueEntry>, String> {
    let resp: Poe1Response = serde_json::from_str(body).map_err(|e| format!("JSON: {}", e))?;
    Ok(resp
        .lines
        .into_iter()
        .filter(|l| l.chaos_value.unwrap_or(0.0) > 0.0)
        .map(|l| {
            let (name, foulborn) = match l.name.strip_prefix("Foulborn ") {
                Some(n) => (n.to_string(), true),
                None => (l.name.clone(), false),
            };
            let has_variants = l.variant.is_some() || foulborn;
            UniqueEntry {
                name,
                base_type: l.base_type.unwrap_or_default(),
                variant: l.variant,
                links: l.links,
                relic: l.item_class == Some(10),
                foulborn,
                corrupted: false,
                chaos: l.chaos_value.unwrap_or(0.0),
                divine: l.divine_value.unwrap_or(0.0),
                exalted: None,
                listings: l.listing_count.unwrap_or(0),
                change_7d: l.spark_line.and_then(|s| s.total_change),
                icon: l.icon,
                category: category.to_string(),
                mods: if has_variants {
                    patterns(&[&l.implicit_modifiers, &l.explicit_modifiers, &l.mutated_modifiers])
                } else {
                    Vec::new()
                },
            }
        })
        .collect())
}

fn parse_poe2(body: &str, category: &str) -> Result<Vec<UniqueEntry>, String> {
    let resp: Poe2Response = serde_json::from_str(body).map_err(|e| format!("JSON: {}", e))?;
    let primary = if resp.core.primary.is_empty() { "divine".to_string() } else { resp.core.primary.clone() };
    // core.rates = units of each currency per 1 primary
    let rate = |unit: &str| -> Option<f64> {
        if unit == primary {
            Some(1.0)
        } else {
            resp.core.rates.get(unit).copied().filter(|r| *r > 0.0)
        }
    };
    let (Some(to_div), Some(to_chaos), Some(to_ex)) = (rate("divine"), rate("chaos"), rate("exalted")) else {
        if resp.lines.is_empty() {
            return Ok(Vec::new());
        }
        return Err(format!("missing currency rates (primary {})", primary));
    };
    Ok(resp
        .lines
        .into_iter()
        .filter(|l| l.primary_value > 0.0)
        .map(|l| UniqueEntry {
            name: l.name,
            base_type: l.base_type.unwrap_or_default(),
            variant: None,
            links: None,
            relic: false,
            foulborn: false,
            corrupted: l.corrupted,
            chaos: l.primary_value * to_chaos,
            divine: l.primary_value * to_div,
            exalted: Some(l.primary_value * to_ex),
            listings: l.listing_count.unwrap_or(0),
            change_7d: l.spark_line.and_then(|s| s.total_change),
            icon: l.icon,
            category: category.to_string(),
            mods: Vec::new(),
        })
        .collect())
}

/// Keep roll patterns only where a name has several entries (they decide the variant)
fn trim_patterns(entries: &mut [UniqueEntry]) {
    let mut counts: HashMap<(String, bool), usize> = HashMap::new();
    for e in entries.iter() {
        *counts.entry((e.name.to_lowercase(), e.foulborn)).or_default() += 1;
    }
    for e in entries.iter_mut() {
        if counts.get(&(e.name.to_lowercase(), e.foulborn)).copied().unwrap_or(0) < 2 {
            e.mods.clear();
        }
    }
}

async fn fetch_category(league: &str, is_poe2: bool, category: &str) -> Result<Vec<UniqueEntry>, String> {
    let url = format!(
        "https://poe.ninja/{}/api/economy/stash/current/item/overview?league={}&type={}",
        if is_poe2 { "poe2" } else { "poe1" },
        urlencoding::encode(league),
        category
    );
    let resp = super::http::client().get(&url).send().await.map_err(|e| format!("HTTP error: {}", e))?;
    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status()));
    }
    let body = resp.text().await.map_err(|e| format!("read error: {}", e))?;
    if is_poe2 { parse_poe2(&body, category) } else { parse_poe1(&body, category) }
}

/// Download every category. Failed categories keep their entries from `previous`.
async fn download(league: &str, is_poe2: bool, previous: Option<&CachedTable>) -> Result<CachedTable, String> {
    let types = if is_poe2 { POE2_TYPES } else { POE1_TYPES };
    let results = futures_util::future::join_all(types.iter().map(|t| fetch_category(league, is_poe2, t))).await;

    let mut entries = Vec::new();
    let mut failed = Vec::new();
    for (t, r) in types.iter().zip(results) {
        match r {
            Ok(list) => entries.extend(list),
            Err(e) => {
                println!("[UniquePricing] {} {} failed: {}", league, t, e);
                failed.push(t.to_string());
                if let Some(prev) = previous {
                    entries.extend(prev.entries.iter().filter(|e| e.category == *t).cloned());
                }
            }
        }
    }
    if failed.len() == types.len() {
        return Err(format!("poe.ninja unique prices unavailable ({} categories failed)", failed.len()));
    }
    trim_patterns(&mut entries);
    println!("[UniquePricing] {} {}: {} uniques ({} categories failed)",
        if is_poe2 { "PoE2" } else { "PoE1" }, league, entries.len(), failed.len());
    Ok(CachedTable {
        version: CACHE_VERSION,
        league: league.to_string(),
        is_poe2,
        fetched_at: chrono::Utc::now().timestamp(),
        failed,
        entries,
    })
}

// ============================================================================
// Cache
// ============================================================================

static TABLES: Lazy<RwLock<HashMap<String, Arc<Table>>>> = Lazy::new(|| RwLock::new(HashMap::new()));
static REFRESHING: Lazy<std::sync::Mutex<HashSet<String>>> = Lazy::new(|| std::sync::Mutex::new(HashSet::new()));
/// Serialises downloads, so a lookup arriving during the startup prefetch waits
/// for it instead of downloading a second time
static DOWNLOAD_LOCK: Lazy<tokio::sync::Mutex<()>> = Lazy::new(|| tokio::sync::Mutex::new(()));

fn key(league: &str, is_poe2: bool) -> String {
    format!("{}|{}", if is_poe2 { "poe2" } else { "poe1" }, league.to_lowercase())
}

fn cache_path(league: &str, is_poe2: bool) -> Option<PathBuf> {
    let sanitized = league.replace(|c: char| !c.is_alphanumeric() && c != '-' && c != '_', "_");
    let game = if is_poe2 { "poe2" } else { "poe1" };
    dirs::config_dir().map(|p| p.join("Agora").join("Data").join(format!("UniquePrices_{}_{}.json", sanitized, game)))
}

fn load_disk(league: &str, is_poe2: bool) -> Option<CachedTable> {
    let path = cache_path(league, is_poe2)?;
    let text = std::fs::read_to_string(path).ok()?;
    let t: CachedTable = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    (t.version == CACHE_VERSION && t.is_poe2 == is_poe2 && t.league.eq_ignore_ascii_case(league) && !t.entries.is_empty())
        .then_some(t)
}

fn save_disk(t: &CachedTable) {
    let Some(path) = cache_path(&t.league, t.is_poe2) else { return };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    match serde_json::to_vec(t) {
        Ok(bytes) => {
            if let Err(e) = super::fs_util::write_atomic(&path, &bytes) {
                println!("[UniquePricing] Failed to write cache: {}", e);
            }
        }
        Err(e) => println!("[UniquePricing] Failed to serialise cache: {}", e),
    }
}

fn memory(league: &str, is_poe2: bool) -> Option<Arc<Table>> {
    TABLES.read().ok()?.get(&key(league, is_poe2)).cloned()
}

fn store(t: CachedTable) -> Arc<Table> {
    let k = key(&t.league, t.is_poe2);
    let table = Arc::new(Table::new(t));
    if let Ok(mut m) = TABLES.write() {
        m.insert(k, table.clone());
    }
    table
}

/// Download (once at a time) and store; `previous` fills failed categories.
async fn download_and_store(league: &str, is_poe2: bool) -> Result<Arc<Table>, String> {
    let _guard = DOWNLOAD_LOCK.lock().await;
    let previous = memory(league, is_poe2);
    // Someone else refreshed it while we waited
    if let Some(p) = &previous {
        if chrono::Utc::now().timestamp() < p.refresh_due_at() {
            return Ok(p.clone());
        }
    }
    let t = download(league, is_poe2, previous.as_ref().map(|p| &p.data)).await?;
    save_disk(&t);
    Ok(store(t))
}

fn refresh_in_background(league: &str, is_poe2: bool) {
    let k = key(league, is_poe2);
    {
        let Ok(mut r) = REFRESHING.lock() else { return };
        if !r.insert(k.clone()) {
            return; // already running
        }
    }
    let league = league.to_string();
    tauri::async_runtime::spawn(async move {
        if let Err(e) = download_and_store(&league, is_poe2).await {
            println!("[UniquePricing] Background refresh failed: {}", e);
        }
        if let Ok(mut r) = REFRESHING.lock() {
            r.remove(&k);
        }
    });
}

/// The table for a league: memory, then disk (any age, refreshed in the
/// background when due), then a download as the last resort.
async fn table(league: &str, is_poe2: bool) -> Result<Arc<Table>, String> {
    let now = chrono::Utc::now().timestamp();
    if let Some(t) = memory(league, is_poe2) {
        if now >= t.refresh_due_at() {
            refresh_in_background(league, is_poe2);
        }
        return Ok(t);
    }
    if let Some(data) = load_disk(league, is_poe2) {
        let t = store(data);
        if now >= t.refresh_due_at() {
            refresh_in_background(league, is_poe2);
        }
        return Ok(t);
    }
    download_and_store(league, is_poe2).await
}

/// Price an item. Never waits for the network when any copy of the table exists.
pub async fn lookup(item: &ItemData, league: &str) -> Result<UniquePriceLookup, String> {
    let t = table(league, item.is_poe2).await?;
    Ok(match_entries(&t, &UniqueQuery::from_item(item)))
}

/// Make sure a league's table is loaded (startup / league change), so the first
/// unique price check doesn't wait for a download.
pub fn prefetch(league: &str, is_poe2: bool) {
    if league.trim().is_empty() {
        return;
    }
    let league = league.to_string();
    tauri::async_runtime::spawn(async move {
        if let Err(e) = table(&league, is_poe2).await {
            println!("[UniquePricing] Prefetch failed: {}", e);
        }
    });
}

// ============================================================================
// Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, base: &str, chaos: f64) -> UniqueEntry {
        UniqueEntry {
            name: name.into(),
            base_type: base.into(),
            variant: None,
            links: None,
            relic: false,
            foulborn: false,
            corrupted: false,
            chaos,
            divine: chaos / 200.0,
            exalted: None,
            listings: 10,
            change_7d: None,
            icon: None,
            category: "UniqueArmour".into(),
            mods: Vec::new(),
        }
    }

    fn table_of(entries: Vec<UniqueEntry>, is_poe2: bool) -> Table {
        let mut entries = entries;
        trim_patterns(&mut entries);
        Table::new(CachedTable {
            version: CACHE_VERSION,
            league: "Test".into(),
            is_poe2,
            fetched_at: 0,
            failed: Vec::new(),
            entries,
        })
    }

    fn query(name: &str, base: &str, mods: &[&str]) -> UniqueQuery {
        UniqueQuery {
            name: name.into(),
            base_type: base.into(),
            identified: true,
            mods: mods.iter().map(|m| mod_pattern(m)).collect(),
            ..Default::default()
        }
    }

    fn with_mods(mut e: UniqueEntry, variant: &str, mods: &[&str]) -> UniqueEntry {
        e.variant = Some(variant.into());
        e.mods = mods.iter().map(|m| mod_pattern(m)).collect();
        e
    }

    #[test]
    fn mod_pattern_matches_item_line_and_ranges() {
        let ninja = mod_pattern("+(23-24)% to all [Resistances|Elemental Resistances]");
        let item = mod_pattern("+24% to all Elemental Resistances");
        assert_eq!(ninja.template, "+#% to all elemental resistances");
        assert_eq!(item.template, ninja.template);
        assert_eq!(ninja.ranges, vec![(23.0, 24.0)]);
        assert_eq!(item.ranges, vec![(24.0, 24.0)]);
        assert_eq!(mod_pattern("Adds (5-8) to (12-15) Fire Damage").ranges.len(), 2);
    }

    #[test]
    fn variant_chosen_by_rolls() {
        // Atziri's Splendour: the item's own rolls pick the variant
        let t = table_of(vec![
            with_mods(entry("Atziri's Splendour", "Sacrificial Garb", 30.0), "Evasion",
                &["(380-420)% increased Evasion Rating", "+(90-100) to maximum Life"]),
            with_mods(entry("Atziri's Splendour", "Sacrificial Garb", 9.0), "ES",
                &["+(70-80) to maximum Energy Shield", "(270-300)% increased Energy Shield"]),
            with_mods(entry("Atziri's Splendour", "Sacrificial Garb", 9.4), "Armour/ES",
                &["(200-220)% increased Armour and Energy Shield", "+(70-80) to maximum Energy Shield"]),
        ], false);
        let r = match_entries(&t, &query("Atziri's Splendour", "Sacrificial Garb",
            &["290% increased Energy Shield", "+75 to maximum Energy Shield", "Gain 100 Life per Enemy Killed"]));
        assert_eq!(r.status, "matched");
        assert_eq!(r.best.unwrap().variant.as_deref(), Some("ES"));
        assert_eq!(r.alternatives.len(), 2);
    }

    #[test]
    fn same_mods_different_ranges_decided_by_roll() {
        let t = table_of(vec![
            with_mods(entry("X", "B", 860.0), "A", &["(305-330)% increased Armour, Evasion and Energy Shield"]),
            with_mods(entry("X", "B", 10.0), "A", &["(270-340)% increased Armour, Evasion and Energy Shield"]),
        ], false);
        let r = match_entries(&t, &query("X", "B", &["280% increased Armour, Evasion and Energy Shield"]));
        assert_eq!(r.best.unwrap().chaos, 10.0);
    }

    #[test]
    fn links_foulborn_and_relic() {
        let mut six = entry("Kaom's Heart", "Glorious Plate", 500.0);
        six.links = Some(6);
        let mut foul = entry("Kaom's Heart", "Glorious Plate", 80.0);
        foul.foulborn = true;
        let mut relic = entry("Kaom's Heart", "Glorious Plate", 300.0);
        relic.relic = true;
        let t = table_of(vec![entry("Kaom's Heart", "Glorious Plate", 40.0), six, foul, relic], false);

        let mut q = query("Kaom's Heart", "Glorious Plate", &[]);
        assert_eq!(match_entries(&t, &q).best.unwrap().chaos, 40.0);
        q.largest_link = Some(6);
        assert_eq!(match_entries(&t, &q).best.unwrap().chaos, 500.0);
        q.largest_link = Some(5); // no 5-link entry: unlinked price, with a note
        let r = match_entries(&t, &q);
        assert_eq!(r.best.unwrap().chaos, 40.0);
        assert!(r.notes.iter().any(|n| n.contains("5-link")));
        q.largest_link = None;
        q.foulborn = true;
        assert_eq!(match_entries(&t, &q).best.unwrap().chaos, 80.0);
        q.foulborn = false;
        q.relic = true;
        assert_eq!(match_entries(&t, &q).best.unwrap().chaos, 300.0);
    }

    #[test]
    fn poe2_base_and_corruption() {
        let mut corrupt = entry("Grand Spectrum", "Ruby", 50.0);
        corrupt.corrupted = true;
        let t = table_of(vec![
            entry("Temporalis", "Silk Robe", 6500.0),
            entry("Temporalis", "Runemastered Silk Robe", 5989.0),
            entry("Grand Spectrum", "Ruby", 5.0),
            corrupt,
        ], true);
        let r = match_entries(&t, &query("Temporalis", "Runemastered Silk Robe", &[]));
        assert_eq!(r.best.unwrap().chaos, 5989.0);
        let mut q = query("Grand Spectrum", "Ruby", &[]);
        assert_eq!(match_entries(&t, &q).best.unwrap().chaos, 5.0);
        q.corrupted = true;
        assert_eq!(match_entries(&t, &q).best.unwrap().chaos, 50.0);
    }

    #[test]
    fn unidentified_lists_uniques_on_the_base() {
        let mut six = entry("Belly of the Beast", "Full Wyrmscale", 90.0);
        six.links = Some(6);
        let t = table_of(vec![
            entry("Belly of the Beast", "Full Wyrmscale", 3.0),
            six,
            entry("Other", "Full Wyrmscale", 7.0),
            entry("Elsewhere", "Astral Plate", 1.0),
        ], false);
        let mut q = query("", "Full Wyrmscale", &[]);
        q.identified = false;
        let r = match_entries(&t, &q);
        assert_eq!(r.status, "candidates");
        let names: Vec<_> = r.alternatives.iter().map(|a| (a.name.as_str(), a.chaos)).collect();
        assert_eq!(names, vec![("Other", 7.0), ("Belly of the Beast", 3.0)]);
    }

    #[test]
    fn unknown_unique_is_not_found() {
        let t = table_of(vec![entry("A", "B", 1.0)], false);
        assert_eq!(match_entries(&t, &query("Nope", "B", &[])).status, "not_found");
    }

    #[test]
    fn parses_poe2_divine_values() {
        let body = r#"{"core":{"rates":{"exalted":400.0,"chaos":13.5},"primary":"divine"},
            "lines":[{"name":"Mageblood","baseType":"Utility Belt","primaryValue":2.5,"listingCount":5304,
            "corrupted":false,"sparkLine":{"totalChange":4.0,"data":[]}},
            {"name":"Unpriced","baseType":"Ring","primaryValue":0}]}"#;
        let e = parse_poe2(body, "UniqueAccessories").unwrap();
        assert_eq!(e.len(), 1);
        assert_eq!(e[0].divine, 2.5);
        assert_eq!(e[0].exalted, Some(1000.0));
        assert!((e[0].chaos - 33.75).abs() < 1e-9);
        assert_eq!(e[0].change_7d, Some(4.0));
    }

    #[test]
    fn parses_poe1_foulborn_relic_and_links() {
        let body = r#"{"lines":[
            {"name":"Foulborn The Squire","baseType":"Elegant Round Shield","variant":"Gem Level",
             "itemClass":3,"chaosValue":51630,"divineValue":300,"listingCount":1,
             "explicitModifiers":[{"text":"Has 3 Sockets","optional":false}],
             "mutatedModifiers":[{"text":"+1 to Level of Socketed Gems","optional":false}]},
            {"name":"Kaom's Heart","baseType":"Glorious Plate","links":6,"itemClass":10,"chaosValue":900,"divineValue":5}
        ]}"#;
        let e = parse_poe1(body, "UniqueArmour").unwrap();
        assert!(e[0].foulborn && e[0].name == "The Squire" && e[0].mods.len() == 2);
        assert!(e[1].relic && e[1].links == Some(6) && e[1].mods.is_empty());
    }
}
