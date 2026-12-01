// Area mod service - identifies map/waystone mods using RePoE datamined game data
//
// Strategy (RePoE-first with filter enrichment):
// 1. Download mods.min.json from RePoE (has domain + text fields)
// 2. Filter: domain=area, generation_type=prefix|suffix
// 3. For each mod: split into individual stat LINES (not one entry per mod)
// 4. Cache to MapModTexts.json (re-downloaded in the background when > 1 day old,
//    so waystone/map mod pools follow game patches; the cache once stayed on a
//    March 2026 pool for months and listed 17 waystone lines that no longer exist)
// 5. At query time: match against Filters.json for stat IDs using fuzzy variants
//
// Sources:
// - PoE1: https://repoe-fork.github.io/mods.min.json
// - PoE2: https://repoe-fork.github.io/poe2/mods.min.json

use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::RwLock;

use crate::services::{config_service, filter_service, mod_matching};

// ===== RePoE JSON Structure (partial) =====

/// Mod entry from mods.min.json — only fields we need
#[derive(Deserialize)]
struct RePoEMod {
    #[serde(default)]
    domain: String,
    #[serde(default)]
    generation_type: String,
    #[serde(default)]
    text: String,
}

// ===== Disk Cache =====

/// Cache version — increment when normalization/format changes to force re-download
/// 7: adds fetch timestamps + `instilled` (Delirium-instilled map/waystone) mods
const CACHE_VERSION: u32 = 7;

/// Re-download the RePoE pool when the cached copy is older than this.
const MAX_CACHE_AGE_SECS: u64 = 24 * 60 * 60;

/// RePoE generation types that roll on maps/waystones (domain = area).
/// `instilled` = the extra lines Delirium instilling adds.
const AREA_GENERATION_TYPES: &[&str] = &["prefix", "suffix", "instilled"];

/// A single stat line from an area mod
#[derive(Serialize, Deserialize, Clone)]
struct CachedAreaLine {
    /// Clean single-line display text (brackets expanded, values → #, capitalized)
    display: String,
    /// Normalized text for filter matching (lowercase, # placeholders)
    normalized: String,
}

#[derive(Serialize, Deserialize, Default)]
struct AreaModCache {
    #[serde(default)]
    version: u32,
    poe1: Vec<CachedAreaLine>,
    poe2: Vec<CachedAreaLine>,
    /// Unix seconds of each game's last successful download (0 = unknown)
    #[serde(default)]
    poe1_fetched: u64,
    #[serde(default)]
    poe2_fetched: u64,
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// True when a cache fetched at `fetched` (unix secs) should be re-downloaded.
/// A timestamp in the future (clock change) also counts as stale.
fn is_stale(fetched: u64, now: u64) -> bool {
    fetched == 0 || fetched > now || now - fetched > MAX_CACHE_AGE_SECS
}

// ===== Public API =====

/// Area mod entry with trade API stat ID and highlight tier
#[derive(Serialize, Clone)]
pub struct AreaModEntry {
    pub stat_id: String,
    pub text: String,
    pub tier: u8,
}

// ===== Static Caches =====

static AREA_MODS_POE1: Lazy<RwLock<Vec<CachedAreaLine>>> =
    Lazy::new(|| RwLock::new(Vec::new()));
static AREA_MODS_POE2: Lazy<RwLock<Vec<CachedAreaLine>>> =
    Lazy::new(|| RwLock::new(Vec::new()));

// ===== URLs =====

fn get_repoe_mods_url(is_poe2: bool) -> &'static str {
    if is_poe2 {
        "https://repoe-fork.github.io/poe2/mods.min.json"
    } else {
        "https://repoe-fork.github.io/mods.min.json"
    }
}

fn get_cache_path() -> Option<PathBuf> {
    dirs::config_dir().map(|p| p.join("Agora").join("Data").join("MapModTexts.json"))
}

fn get_mods_static(is_poe2: bool) -> &'static Lazy<RwLock<Vec<CachedAreaLine>>> {
    if is_poe2 {
        &AREA_MODS_POE2
    } else {
        &AREA_MODS_POE1
    }
}

// ===== Text Normalization =====

/// Normalize mod text for matching between RePoE and filter entries.
/// - Expand PoE2 bracket placeholders: [word] → word, [id|display] → display
/// - Replace (N-N) ranges with #
/// - Replace standalone numbers with #
/// - Strip +/- signs immediately before #
/// - Collapse whitespace (newlines, tabs, multiple spaces → single space)
/// - Lowercase and trim
fn normalize_for_matching(text: &str) -> String {
    lazy_static::lazy_static! {
        // PoE2 bracket placeholders: [rarity] → rarity, [critical|critical hit] → critical hit
        static ref BRACKET_RE: regex::Regex =
            regex::Regex::new(r"\[(?:[^\]\|]*\|)?([^\]]+)\]").unwrap();
        // Match (N-N) ranges: (20-50), (0.5-1.0), etc.
        static ref RANGE_RE: regex::Regex =
            regex::Regex::new(r"\(\d+(?:\.\d+)?-\d+(?:\.\d+)?\)").unwrap();
        // Match standalone numbers: 12, 0.5, 150, etc.
        static ref NUM_RE: regex::Regex =
            regex::Regex::new(r"\d+(?:\.\d+)?").unwrap();
        // Match +# or -# (sign immediately before hash)
        static ref SIGN_HASH_RE: regex::Regex =
            regex::Regex::new(r"[+-]#").unwrap();
        // Collapse any whitespace sequence (newlines, tabs, multiple spaces) into single space
        static ref WHITESPACE_RE: regex::Regex =
            regex::Regex::new(r"\s+").unwrap();
    }
    let text = BRACKET_RE.replace_all(text, "$1");
    let text = RANGE_RE.replace_all(&text, "#");
    let text = NUM_RE.replace_all(&text, "#");
    let text = SIGN_HASH_RE.replace_all(&text, "#");
    let text = WHITESPACE_RE.replace_all(&text, " ");
    text.to_lowercase().trim().to_string()
}

/// Clean a single line of mod text for display: expand brackets, replace values with #, capitalize.
fn clean_line_for_display(text: &str) -> String {
    lazy_static::lazy_static! {
        static ref BRACKET_RE: regex::Regex =
            regex::Regex::new(r"\[(?:[^\]\|]*\|)?([^\]]+)\]").unwrap();
        static ref RANGE_RE: regex::Regex =
            regex::Regex::new(r"\(\d+(?:\.\d+)?-\d+(?:\.\d+)?\)").unwrap();
        static ref NUM_RE: regex::Regex =
            regex::Regex::new(r"\d+(?:\.\d+)?").unwrap();
        static ref SIGN_HASH_RE: regex::Regex =
            regex::Regex::new(r"[+-]#").unwrap();
    }
    let text = text.trim();
    let text = BRACKET_RE.replace_all(text, "$1");
    let text = RANGE_RE.replace_all(&text, "#");
    let text = NUM_RE.replace_all(&text, "#");
    let text = SIGN_HASH_RE.replace_all(&text, "#");
    let text = text.trim().to_string();

    // Capitalize first letter
    let mut chars = text.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().to_string() + chars.as_str(),
        None => text,
    }
}

// ===== Public Functions =====

/// Load area mod data from cache or download from RePoE.
/// Should be called after filter data is loaded.
pub async fn load_map_mod_data(is_poe2: bool) {
    let label = if is_poe2 { "PoE2" } else { "PoE1" };

    // Try disk cache first
    if let Some((lines, _fetched)) = load_from_cache(is_poe2) {
        let count = lines.len();
        if let Ok(mut guard) = get_mods_static(is_poe2).write() {
            *guard = lines;
        }
        println!("[AreaMods] Loaded {} {} area mod lines from cache", count, label);
        return;
    }

    // Download from RePoE
    match download_and_process(is_poe2).await {
        Ok(lines) => {
            let count = lines.len();
            save_to_cache(is_poe2, &lines);
            if let Ok(mut guard) = get_mods_static(is_poe2).write() {
                *guard = lines;
            }
            println!(
                "[AreaMods] Downloaded and cached {} {} area mod lines from RePoE",
                count, label
            );
        }
        Err(e) => {
            println!("[AreaMods] Failed to load {} area mod data: {}", label, e);
        }
    }
}

/// Re-download the pool if the disk cache is older than a day (or missing).
/// Keeps the current data on failure. Returns true when the pool was replaced.
/// Meant to run in the background after startup, never on the splash path.
pub async fn refresh_map_mod_data_if_stale(is_poe2: bool) -> bool {
    let label = if is_poe2 { "PoE2" } else { "PoE1" };
    let fetched = load_from_cache(is_poe2).map(|(_, f)| f).unwrap_or(0);
    if !is_stale(fetched, now_secs()) {
        return false;
    }
    match download_and_process(is_poe2).await {
        Ok(lines) if !lines.is_empty() => {
            let count = lines.len();
            save_to_cache(is_poe2, &lines);
            if let Ok(mut guard) = get_mods_static(is_poe2).write() {
                *guard = lines;
            }
            println!("[AreaMods] Refreshed {} {} area mod lines from RePoE", count, label);
            true
        }
        Ok(_) => {
            println!("[AreaMods] RePoE returned no {} area mods; keeping cached pool", label);
            false
        }
        Err(e) => {
            println!("[AreaMods] {} refresh failed ({}); keeping cached pool", label, e);
            false
        }
    }
}

/// Get all area mods with tier info.
/// Returns ALL area mods from RePoE as individual stat lines.
/// Lines that match the filter database get the filter's stat_id and display text.
/// Unmatched lines use a hash-based key with RePoE display text.
pub fn get_area_mods(is_poe2: bool) -> Vec<AreaModEntry> {
    let cached_lines = match get_mods_static(is_poe2).read() {
        Ok(guard) => guard.clone(),
        Err(_) => return Vec::new(),
    };

    if cached_lines.is_empty() {
        return Vec::new();
    }

    let is_poe1_map = !is_poe2;
    let categories = ["Explicit", "Enchant"];

    // Build map: normalized_text → (stat_id, filter_display_text) from filter DB
    let mut filter_map: HashMap<String, (String, String)> = HashMap::new();
    let mut total_filter_entries = 0usize;
    for category in &categories {
        let entries = filter_service::find_entries_by_label(category, is_poe2);
        total_filter_entries += entries.len();
        for entry in &entries {
            let norm = normalize_for_matching(&entry.text);
            filter_map
                .entry(norm)
                .or_insert_with(|| (entry.id.clone(), entry.text.clone()));
        }
    }

    let mut results: Vec<AreaModEntry> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut matched_count = 0usize;
    let mut unmatched_count = 0usize;

    for cached_line in &cached_lines {
        // Try direct match first, then fuzzy variants
        let variants = mod_matching::generate_match_variants(&cached_line.normalized);
        let mut matched = false;

        for variant in &variants {
            if let Some((stat_id, filter_text)) = filter_map.get(variant) {
                if seen.insert(stat_id.clone()) {
                    let tier = config_service::get_mod_tier(stat_id, filter_text, is_poe1_map) as u8;
                    results.push(AreaModEntry {
                        stat_id: stat_id.clone(),
                        text: filter_text.clone(),
                        tier,
                    });
                    matched_count += 1;
                }
                matched = true;
                break;
            }
        }

        // If no variant matched filter, include with RePoE display text
        if !matched && !cached_line.display.is_empty() {
            let key = format!("area.{:016x}", hash_text(&cached_line.display));
            if seen.insert(key.clone()) {
                let tier = config_service::get_mod_tier(&key, &cached_line.display, is_poe1_map) as u8;
                results.push(AreaModEntry {
                    stat_id: key,
                    text: cached_line.display.clone(),
                    tier,
                });
                unmatched_count += 1;
            }
        }
    }

    results.sort_by(|a, b| a.text.cmp(&b.text));

    println!(
        "[AreaMods] {} total area mods ({} filter-matched + {} unmatched) from {} cached lines, {} filter entries across {:?} ({})",
        results.len(),
        matched_count,
        unmatched_count,
        cached_lines.len(),
        total_filter_entries,
        categories,
        if is_poe2 { "PoE2" } else { "PoE1" }
    );

    results
}

// ===== Internal Functions =====

/// Simple hash for generating stable text-based keys
fn hash_text(text: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

/// Download mods.min.json from RePoE and extract individual stat lines from area mods
async fn download_and_process(is_poe2: bool) -> Result<Vec<CachedAreaLine>, String> {
    let url = get_repoe_mods_url(is_poe2);
    let label = if is_poe2 { "PoE2" } else { "PoE1" };

    println!("[AreaMods] Downloading {} mods from {}", label, url);

    // Shared client; mods.min.json is large, so allow longer than the 30s default
    let response = super::http::client()
        .get(url)
        .timeout(std::time::Duration::from_secs(120))
        .send()
        .await
        .map_err(|e| format!("Failed to download mods: {}", e))?;

    if !response.status().is_success() {
        return Err(format!(
            "RePoE returned status {} for {}",
            response.status(),
            url
        ));
    }

    let bytes = response
        .bytes()
        .await
        .map_err(|e| format!("Failed to read response: {}", e))?;

    println!(
        "[AreaMods] Downloaded {} bytes of {} mods data",
        bytes.len(),
        label
    );

    // Parse as HashMap<String, RePoEMod> — each key is a mod name
    let mods: std::collections::HashMap<String, RePoEMod> = serde_json::from_slice(&bytes)
        .map_err(|e| format!("Failed to parse mods JSON: {}", e))?;

    // Filter domain=area, generation_type=prefix|suffix
    // Split each mod into individual stat lines, dedup by normalized text
    let mut area_lines: Vec<CachedAreaLine> = Vec::new();
    let mut seen_normalized: HashSet<String> = HashSet::new();
    let mut raw_mod_count = 0u32;
    let mut raw_line_count = 0u32;

    for (_name, m) in &mods {
        if m.domain == "area" && AREA_GENERATION_TYPES.contains(&m.generation_type.as_str()) {
            raw_mod_count += 1;

            // Split into individual stat lines.
            // Join continuation lines: a line is a continuation of the previous if:
            //   - The previous line ended with comma (e.g., "inflicted on a Player,")
            //   - This line starts with a lowercase letter (e.g., "multiplied by...", "and their...")
            // New stats start with uppercase or numbers (e.g., "Monsters Maim on Hit").
            let raw_lines: Vec<&str> = m.text.split('\n').collect();
            let mut joined_lines: Vec<String> = Vec::new();
            let mut current = String::new();

            for raw_line in &raw_lines {
                let trimmed = raw_line.trim();
                if trimmed.is_empty() {
                    continue;
                }

                let should_join = !current.is_empty() && (
                    current.ends_with(',')
                    || trimmed.chars().next().map_or(false, |c| c.is_lowercase())
                );

                if should_join {
                    current.push(' ');
                    current.push_str(trimmed);
                } else {
                    if !current.is_empty() {
                        joined_lines.push(current.clone());
                    }
                    current = trimmed.to_string();
                }
            }
            if !current.is_empty() {
                joined_lines.push(current);
            }

            for line in &joined_lines {
                raw_line_count += 1;
                let display = clean_line_for_display(line);
                let normalized = normalize_for_matching(line);

                if display.is_empty() || normalized.is_empty() {
                    continue;
                }

                // Dedup by normalized text
                if seen_normalized.insert(normalized.clone()) {
                    area_lines.push(CachedAreaLine { display, normalized });
                }
            }
        }
    }

    println!(
        "[AreaMods] Found {} raw area mods → {} raw lines → {} unique lines for {}",
        raw_mod_count,
        raw_line_count,
        area_lines.len(),
        label
    );

    Ok(area_lines)
}

/// Load cached area mod lines (and their download time) from disk
fn load_from_cache(is_poe2: bool) -> Option<(Vec<CachedAreaLine>, u64)> {
    let path = get_cache_path()?;
    if !path.exists() {
        return None;
    }

    let contents = std::fs::read_to_string(&path).ok()?;
    let cache: AreaModCache = serde_json::from_str(&contents).ok()?;

    // Invalidate cache if format/normalization changed
    if cache.version != CACHE_VERSION {
        println!(
            "[AreaMods] Cache version mismatch (have {}, want {}), will re-download",
            cache.version, CACHE_VERSION
        );
        return None;
    }

    let (lines, fetched) = if is_poe2 {
        (cache.poe2, cache.poe2_fetched)
    } else {
        (cache.poe1, cache.poe1_fetched)
    };
    if lines.is_empty() {
        return None;
    }

    Some((lines, fetched))
}

/// Save area mod lines to disk cache (preserves other game version's data)
fn save_to_cache(is_poe2: bool, lines: &[CachedAreaLine]) {
    let Some(path) = get_cache_path() else {
        return;
    };

    // Load existing cache to preserve the other game version's data.
    // IMPORTANT: Only preserve if the existing version matches — otherwise stale data
    // from the other game would get "promoted" to the new version without re-downloading.
    let mut cache = if path.exists() {
        let existing = std::fs::read_to_string(&path)
            .ok()
            .and_then(|c| serde_json::from_str::<AreaModCache>(&c).ok())
            .unwrap_or_default();
        if existing.version == CACHE_VERSION {
            existing
        } else {
            AreaModCache::default()
        }
    } else {
        AreaModCache::default()
    };

    cache.version = CACHE_VERSION;
    if is_poe2 {
        cache.poe2 = lines.to_vec();
        cache.poe2_fetched = now_secs();
    } else {
        cache.poe1 = lines.to_vec();
        cache.poe1_fetched = now_secs();
    }

    if let Ok(json) = serde_json::to_string_pretty(&cache) {
        match super::fs_util::write_atomic(&path, json.as_bytes()) {
            Ok(()) => println!("[AreaMods] Saved cache to {:?}", path),
            Err(e) => println!("[AreaMods] Failed to save cache {:?}: {}", path, e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cache_staleness() {
        let now = 1_800_000_000;
        assert!(is_stale(0, now)); // never fetched / pre-v7 cache
        assert!(!is_stale(now - 60, now));
        assert!(is_stale(now - MAX_CACHE_AGE_SECS - 1, now));
        assert!(is_stale(now + 3600, now)); // clock went backwards
    }

    #[test]
    fn test_normalize_ranges() {
        assert_eq!(
            normalize_for_matching("(20-50)% increased Pack size"),
            "#% increased pack size"
        );
        assert_eq!(
            normalize_for_matching("(0.5-1.0)% of Damage Leeched as Life"),
            "#% of damage leeched as life"
        );
    }

    #[test]
    fn test_normalize_numbers() {
        assert_eq!(
            normalize_for_matching("12% increased Monster Damage"),
            "#% increased monster damage"
        );
        assert_eq!(
            normalize_for_matching("Area contains 2 additional packs"),
            "area contains # additional packs"
        );
    }

    #[test]
    fn test_normalize_signs() {
        assert_eq!(
            normalize_for_matching("+75% Monster Fire Resistance"),
            "#% monster fire resistance"
        );
        assert_eq!(
            normalize_for_matching("-20% maximum Player Resistances"),
            "#% maximum player resistances"
        );
    }

    #[test]
    fn test_normalize_filter_text() {
        assert_eq!(
            normalize_for_matching("#% increased Monster Damage"),
            "#% increased monster damage"
        );
        assert_eq!(
            normalize_for_matching("+#% Monster Fire Resistance"),
            "#% monster fire resistance"
        );
    }

    #[test]
    fn test_normalize_brackets() {
        assert_eq!(
            normalize_for_matching("[rarity] items"),
            "rarity items"
        );
        assert_eq!(
            normalize_for_matching("[critical|critical hit] chance"),
            "critical hit chance"
        );
        assert_eq!(
            normalize_for_matching("[curse|cursed] with [temporalchains|Temporal Chains]"),
            "cursed with temporal chains"
        );
    }

    #[test]
    fn test_clean_line_for_display() {
        assert_eq!(
            clean_line_for_display("(20-50)% increased Monster Damage"),
            "#% increased Monster Damage"
        );
        assert_eq!(
            clean_line_for_display("[curse|Cursed] with [temporalchains|Temporal Chains]"),
            "Cursed with Temporal Chains"
        );
    }

    #[test]
    fn test_per_line_splitting() {
        // Simulate what download_and_process does: split multi-stat mod into lines
        let text =
            "12% increased Quantity of Items found in this Area\nArea contains many Totems";
        let lines: Vec<String> = text
            .split('\n')
            .map(|l| l.trim())
            .filter(|l| !l.is_empty())
            .map(|l| normalize_for_matching(l))
            .filter(|l| !l.is_empty())
            .collect();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0], "#% increased quantity of items found in this area");
        assert_eq!(lines[1], "area contains many totems");
    }

    /// Helper that replicates the joining logic from download_and_process
    fn join_lines(text: &str) -> Vec<String> {
        let raw_lines: Vec<&str> = text.split('\n').collect();
        let mut joined_lines: Vec<String> = Vec::new();
        let mut current = String::new();

        for raw_line in &raw_lines {
            let trimmed = raw_line.trim();
            if trimmed.is_empty() {
                continue;
            }

            let should_join = !current.is_empty() && (
                current.ends_with(',')
                || trimmed.chars().next().map_or(false, |c| c.is_lowercase())
            );

            if should_join {
                current.push(' ');
                current.push_str(trimmed);
            } else {
                if !current.is_empty() {
                    joined_lines.push(current.clone());
                }
                current = trimmed.to_string();
            }
        }
        if !current.is_empty() {
            joined_lines.push(current);
        }
        joined_lines
    }

    #[test]
    fn test_continuation_comma() {
        // Lines ending with comma join with the next line
        let result = join_lines(
            "When a fifth Impale is inflicted on a Player,\nImpales are removed to Reflect their Physical Damage"
        );
        assert_eq!(result.len(), 1);
        assert_eq!(
            result[0],
            "When a fifth Impale is inflicted on a Player, Impales are removed to Reflect their Physical Damage"
        );
    }

    #[test]
    fn test_continuation_lowercase() {
        // Lines starting with lowercase are continuations
        let result = join_lines(
            "When a fifth Impale is inflicted on a Player,\nImpales are removed to Reflect their Physical Damage\nmultiplied by their remaining Hits to that Player\nand their Allies within (1.5-1.8) metres"
        );
        assert_eq!(result.len(), 1);
        assert_eq!(
            result[0],
            "When a fifth Impale is inflicted on a Player, Impales are removed to Reflect their Physical Damage multiplied by their remaining Hits to that Player and their Allies within (1.5-1.8) metres"
        );
    }

    #[test]
    fn test_impale_exact_repoe_text() {
        // Exact text from RePoE mods.min.json for MapUberModImpaleDetonation
        // This is the real-world case that was failing due to cache version promotion bug
        let result = join_lines(
            "When a fifth Impale is inflicted on a Player,\n\
             Impales are removed to Reflect their Physical Damage multiplied\n\
             by their remaining Hits to that Player and their Allies within 1.8 metres\n\
             Monsters' Attacks Impale on Hit\n\
             5% increased Pack size\n\
             13% increased Quantity of Items found in this Area\n\
             11% increased Rarity of Items found in this Area\n\
             84% more Currency found in Area"
        );
        // First 3 lines join: comma + lowercase continuation
        assert!(result[0].contains("by their remaining Hits"),
            "First entry should contain full impale text, got: {}", result[0]);
        assert!(result[0].contains("1.8 metres"),
            "First entry should contain '1.8 metres', got: {}", result[0]);
        // Remaining lines are separate stats
        assert_eq!(result.len(), 6, "Expected 6 entries: impale + 5 separate stats, got {:?}", result);
        assert_eq!(result[1], "Monsters' Attacks Impale on Hit");
        assert_eq!(result[2], "5% increased Pack size");
    }

    #[test]
    fn test_multistat_split() {
        // Multi-stat mods with each line starting uppercase should be separate entries
        let result = join_lines(
            "20% increased Quantity of Items found in this Area\nArea contains many Totems\nMonsters Maim on Hit with Attacks"
        );
        assert_eq!(result.len(), 3);
        assert_eq!(result[0], "20% increased Quantity of Items found in this Area");
        assert_eq!(result[1], "Area contains many Totems");
        assert_eq!(result[2], "Monsters Maim on Hit with Attacks");
    }
}
