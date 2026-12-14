// Filter service - loads and caches the trade API filter database
// Ports DataManagerService.cs filter loading logic
// Supports both PoE1 (Filters.json) and PoE2 (FiltersTwo.json)

use once_cell::sync::Lazy;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::RwLock;

/// Matches trailing parenthetical qualifiers containing only letters and spaces.
/// e.g., " (Staves)", " (Local)", " (Shields)", " (Legacy)", " (Charm)", " (Jewel)"
/// Does NOT match qualifiers with #, digits, or special chars: " (#)", " (Tier 14+)"
static TRAILING_QUALIFIER: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"\s+\([a-zA-Z][a-zA-Z ]*\)\s*$").unwrap()
});

/// Filter database - contains all mod filter entries organized by category
/// Structure matches the PoE Trade API /api/trade/data/stats and /api/trade2/data/stats response
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct FilterData {
    pub result: Vec<FilterResult>,
}

/// A category of filter entries (e.g., "Explicit", "Implicit", "Crafted", "Rune", "Desecrated")
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FilterResult {
    pub label: String,
    pub entries: Vec<FilterResultEntrie>,
}

/// A single filter entry from the trade API
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FilterResultEntrie {
    pub id: String,
    pub text: String,
    #[serde(rename = "type")]
    pub entry_type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub part: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub option: Option<FilterResultOption>,
}

/// Options for filter entries with selectable values (e.g., allocate passive, conflux)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FilterResultOption {
    pub options: Vec<FilterOption>,
}

/// A single option value
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FilterOption {
    pub id: i32,
    pub text: String,
}

/// A filter entry with its category label, used for HashMap lookup results
#[derive(Debug, Clone)]
pub struct FilterLookupEntry {
    pub category_label: String,
    pub entry: FilterResultEntrie,
    /// The trailing qualifier stripped from this entry's text (e.g., "Local", "Staves", "Global").
    /// None if the entry was indexed under its exact text (no stripping occurred).
    pub original_qualifier: Option<String>,
}

// Separate caches for PoE1 and PoE2 filter databases (different stat IDs)
static FILTER_DATA_POE1: Lazy<RwLock<Option<FilterData>>> = Lazy::new(|| RwLock::new(None));
static FLAT_ENTRIES_POE1: Lazy<RwLock<Vec<FilterResultEntrie>>> = Lazy::new(|| RwLock::new(Vec::new()));
static FILTER_DATA_POE2: Lazy<RwLock<Option<FilterData>>> = Lazy::new(|| RwLock::new(None));
static FLAT_ENTRIES_POE2: Lazy<RwLock<Vec<FilterResultEntrie>>> = Lazy::new(|| RwLock::new(Vec::new()));

// HashMap lookup caches - key is lowercased filter text (with # placeholders)
// Enables O(1) mod matching instead of O(n) regex compilation
static FILTER_LOOKUP_POE1: Lazy<RwLock<HashMap<String, Vec<FilterLookupEntry>>>> =
    Lazy::new(|| RwLock::new(HashMap::new()));
static FILTER_LOOKUP_POE2: Lazy<RwLock<HashMap<String, Vec<FilterLookupEntry>>>> =
    Lazy::new(|| RwLock::new(HashMap::new()));

// Set of every stat ID in the filter DB — used to validate hard-coded stat IDs
// (stat_ids.rs) before switching to them.
static FILTER_IDS_POE1: Lazy<RwLock<HashSet<String>>> = Lazy::new(|| RwLock::new(HashSet::new()));
static FILTER_IDS_POE2: Lazy<RwLock<HashSet<String>>> = Lazy::new(|| RwLock::new(HashSet::new()));

/// Get the AppData path for Agora data files
/// Returns: %APPDATA%\Agora\Data\
fn get_appdata_path() -> Option<PathBuf> {
    dirs::config_dir().map(|p| p.join("Agora").join("Data"))
}

/// Get the correct filter filename for the game version
fn get_filter_filename(is_poe2: bool) -> &'static str {
    if is_poe2 { "FiltersTwo.json" } else { "Filters.json" }
}

/// Get the correct API URL for the game version
fn get_filter_api_url(is_poe2: bool) -> &'static str {
    if is_poe2 {
        "https://www.pathofexile.com/api/trade2/data/stats"
    } else {
        "https://www.pathofexile.com/api/trade/data/stats"
    }
}

/// Get references to the correct static caches for the game version
fn get_statics(is_poe2: bool) -> (&'static Lazy<RwLock<Option<FilterData>>>, &'static Lazy<RwLock<Vec<FilterResultEntrie>>>) {
    if is_poe2 {
        (&FILTER_DATA_POE2, &FLAT_ENTRIES_POE2)
    } else {
        (&FILTER_DATA_POE1, &FLAT_ENTRIES_POE1)
    }
}

/// Get reference to the correct lookup HashMap for the game version
fn get_lookup_static(is_poe2: bool) -> &'static Lazy<RwLock<HashMap<String, Vec<FilterLookupEntry>>>> {
    if is_poe2 { &FILTER_LOOKUP_POE2 } else { &FILTER_LOOKUP_POE1 }
}

fn get_ids_static(is_poe2: bool) -> &'static Lazy<RwLock<HashSet<String>>> {
    if is_poe2 { &FILTER_IDS_POE2 } else { &FILTER_IDS_POE1 }
}

/// Load filter database from file or API
/// Priority:
/// 1. %APPDATA%\Agora\Data\{Filters.json|FiltersTwo.json}
/// 2. Download from API and cache
pub async fn load_filter_data(is_poe2: bool) -> Result<FilterData, String> {
    let (filter_data, _) = get_statics(is_poe2);
    let game_label = if is_poe2 { "PoE2" } else { "PoE1" };

    // Check if already loaded
    {
        let guard = filter_data.read().map_err(|e| e.to_string())?;
        if let Some(ref data) = *guard {
            return Ok(data.clone());
        }
    }

    // Try loading from AppData first (matches C# Agora behavior)
    if let Some(appdata_path) = get_appdata_path() {
        let filter_path = appdata_path.join(get_filter_filename(is_poe2));
        if filter_path.exists() {
            if let Ok(contents) = std::fs::read_to_string(&filter_path) {
                // Strip BOM if present (same as league_service.rs)
                let clean = contents.trim_start_matches('\u{feff}');
                if let Ok(data) = serde_json::from_str::<FilterData>(clean) {
                    println!("[FilterService] Loaded {} filter data from {:?}", game_label, filter_path);
                    cache_filter_data(data.clone(), is_poe2)?;
                    return Ok(data);
                }
            }
        }
    }

    // Download from API
    download_filter_data(is_poe2).await
}

/// Download filter database from PoE Trade API
async fn download_filter_data(is_poe2: bool) -> Result<FilterData, String> {
    let url = get_filter_api_url(is_poe2);
    let game_label = if is_poe2 { "PoE2" } else { "PoE1" };

    println!("[FilterService] Downloading {} filter data from {}", game_label, url);

    let response = super::http::client()
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Failed to fetch {} filter data: {}", game_label, e))?;

    if !response.status().is_success() {
        return Err(format!("{} filter API returned status: {}", game_label, response.status()));
    }

    let body = response
        .text()
        .await
        .map_err(|e| format!("Failed to read {} filter data: {}", game_label, e))?;
    // Validate before anything touches the disk cache
    let data = parse_filter_response(&body)
        .map_err(|e| format!("{} filter data rejected: {}", game_label, e))?;

    // Save to AppData for future use (atomic: a crash mid-write keeps the old file)
    if let Some(appdata_path) = get_appdata_path() {
        let filter_path = appdata_path.join(get_filter_filename(is_poe2));
        if let Ok(json) = serde_json::to_string_pretty(&data) {
            match super::fs_util::write_atomic(&filter_path, json.as_bytes()) {
                Ok(_) => println!("[FilterService] Saved {} filter data to {:?}", game_label, filter_path),
                Err(e) => eprintln!("[FilterService] Failed to save {} filter data: {}", game_label, e),
            }
        }
    }

    // Cache it
    cache_filter_data(data.clone(), is_poe2)?;

    Ok(data)
}

/// Parse and validate a stats API body. Rejects unparseable bodies and a result
/// with no entries, so a bad 200 response never replaces a good disk cache.
fn parse_filter_response(body: &str) -> Result<FilterData, String> {
    let data: FilterData = serde_json::from_str(body.trim_start_matches('\u{feff}'))
        .map_err(|e| format!("failed to parse JSON: {}", e))?;
    if data.result.iter().all(|r| r.entries.is_empty()) {
        return Err("filter data has no entries".to_string());
    }
    Ok(data)
}

/// Each line of a multi-line filter text trimmed ("a \n# b" → "a\n# b")
fn trim_lines(text: &str) -> String {
    text.split('\n').map(str::trim).collect::<Vec<_>>().join("\n")
}

/// Cache filter data in memory, create flattened entries list, and build lookup HashMap
fn cache_filter_data(data: FilterData, is_poe2: bool) -> Result<(), String> {
    let (filter_data, flat_entries) = get_statics(is_poe2);
    let lookup_static = get_lookup_static(is_poe2);

    // Create flattened entries for fast lookup
    let flat: Vec<FilterResultEntrie> = data
        .result
        .iter()
        .flat_map(|r| r.entries.clone())
        .collect();

    // Build normalized text -> entries lookup HashMap for O(1) mod matching
    let mut lookup: HashMap<String, Vec<FilterLookupEntry>> = HashMap::new();
    for category in &data.result {
        for entry in &category.entries {
            let key = entry.text.to_lowercase();
            let lookup_entry = FilterLookupEntry {
                category_label: category.label.clone(),
                entry: entry.clone(),
                original_qualifier: None, // Exact key — no stripping occurred
            };

            // Add the entry under its exact (lowercased) text
            lookup
                .entry(key.clone())
                .or_insert_with(Vec::new)
                .push(lookup_entry.clone());

            // Multi-line entries can carry stray spaces around the line break
            // (PoE2 tablets: "Adds Irradiated to a Map \n# use remaining"), while
            // the joined clipboard lines have none: also index each line trimmed.
            if key.contains('\n') {
                let trimmed = trim_lines(&key);
                if trimmed != key {
                    lookup
                        .entry(trimmed)
                        .or_insert_with(Vec::new)
                        .push(lookup_entry.clone());
                }
            }

            // For entries with trailing parenthetical qualifiers like "(Local)",
            // "(Staves)", "(Shields)", "(Legacy)", etc., also add a key WITHOUT
            // the qualifier. PoE clipboard text never includes these qualifiers,
            // but the filter DB uses them to disambiguate variants of the same stat.
            // e.g., "+#% Chance to Block Attack Damage while wielding a Staff (Staves)"
            //   also indexes as "+#% chance to block attack damage while wielding a staff"
            let stripped = TRAILING_QUALIFIER.replace(&key, "");
            if stripped != key {
                // Extract the qualifier text (e.g., "Local", "Staves", "Global")
                let qualifier = TRAILING_QUALIFIER.find(&key).map(|m| {
                    let matched = m.as_str().trim();
                    matched.trim_start_matches('(').trim_end_matches(')').to_string()
                });

                lookup
                    .entry(stripped.to_string())
                    .or_insert_with(Vec::new)
                    .push(FilterLookupEntry {
                        category_label: category.label.clone(),
                        entry: entry.clone(),
                        original_qualifier: qualifier,
                    });
            }

            // Also index by #-normalized form for entries that contain literal numbers.
            // Some filter DB entries store literal values (e.g., "...for 60 seconds")
            // instead of # placeholders. The lookup normalizes clipboard text to use #,
            // so we need both forms indexed.
            let normalized_key = crate::services::trade_api::normalize_mod_to_lookup_key(&entry.text);
            if normalized_key != key {
                lookup
                    .entry(normalized_key.clone())
                    .or_insert_with(Vec::new)
                    .push(lookup_entry.clone());

                // Also strip trailing qualifiers from the normalized key.
                // e.g., "#% chance to block attack damage while wielding a staff (staves)"
                //   also indexes as "#% chance to block attack damage while wielding a staff"
                // This ensures qualifier-stripped entries are findable via normalized lookup.
                let norm_stripped = TRAILING_QUALIFIER.replace(&normalized_key, "");
                if norm_stripped != normalized_key {
                    let qualifier = TRAILING_QUALIFIER.find(&normalized_key).map(|m| {
                        let matched = m.as_str().trim();
                        matched.trim_start_matches('(').trim_end_matches(')').to_string()
                    });

                    lookup
                        .entry(norm_stripped.to_string())
                        .or_insert_with(Vec::new)
                        .push(FilterLookupEntry {
                            category_label: category.label.clone(),
                            entry: entry.clone(),
                            original_qualifier: qualifier,
                        });
                }
            }
        }
    }

    let ids: HashSet<String> = flat.iter().map(|e| e.id.clone()).collect();

    // Store all caches
    {
        let mut guard = get_ids_static(is_poe2).write().map_err(|e| e.to_string())?;
        *guard = ids;
    }
    {
        let mut guard = filter_data.write().map_err(|e| e.to_string())?;
        *guard = Some(data);
    }
    {
        let mut guard = flat_entries.write().map_err(|e| e.to_string())?;
        *guard = flat;
    }
    {
        let mut guard = lookup_static.write().map_err(|e| e.to_string())?;
        *guard = lookup;
    }

    // Warn about hard-coded stat IDs (stat_ids.rs) that no longer exist in this DB.
    // They are never switched to (see stat_id_known), but the warning tells us
    // which constants need updating after a game patch.
    {
        let missing = crate::services::stat_ids::missing_from_filter_db(is_poe2);
        if !missing.is_empty() {
            println!(
                "[FilterService] WARNING: {} hard-coded {} stat ID(s) not in filter DB (ID switching to them is disabled): {}",
                missing.len(),
                if is_poe2 { "PoE2" } else { "PoE1" },
                missing.iter().map(|(n, id)| format!("{}={}", n, id)).collect::<Vec<_>>().join(", ")
            );
        }
    }

    Ok(())
}

/// Whether a stat ID exists in the loaded filter DB.
/// Returns true when no DB is loaded (nothing to validate against), so callers
/// keep their previous behaviour in that case.
pub fn stat_id_known(id: &str, is_poe2: bool) -> bool {
    match get_ids_static(is_poe2).read() {
        Ok(ids) => ids.is_empty() || ids.contains(id),
        Err(_) => true,
    }
}

/// Whether a stat ID exists in the loaded filter DB (false when no DB is loaded).
pub fn stat_id_in_db(id: &str, is_poe2: bool) -> bool {
    get_ids_static(is_poe2).read().map(|ids| ids.contains(id)).unwrap_or(false)
}

/// Lock serializing tests that install/clear the process-global filter caches.
#[cfg(test)]
pub(crate) static CACHE_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Test helper: clear the cached filter data for one game.
#[cfg(test)]
pub(crate) fn clear_cache(is_poe2: bool) {
    let (filter_data, flat_entries) = get_statics(is_poe2);
    if let Ok(mut guard) = filter_data.write() {
        *guard = None;
    }
    if let Ok(mut guard) = flat_entries.write() {
        guard.clear();
    }
    if let Ok(mut guard) = get_lookup_static(is_poe2).write() {
        guard.clear();
    }
    if let Ok(mut guard) = get_ids_static(is_poe2).write() {
        guard.clear();
    }
}

/// Test helper: install an in-memory filter DB (callers must hold CACHE_TEST_LOCK).
#[cfg(test)]
pub(crate) fn install_test_filter_data(data: FilterData, is_poe2: bool) {
    clear_cache(is_poe2);
    cache_filter_data(data, is_poe2).unwrap();
}

/// Get cached filter data (returns None if not loaded yet)
pub fn get_cached_filter_data(is_poe2: bool) -> Option<FilterData> {
    let (filter_data, _) = get_statics(is_poe2);
    filter_data.read().ok().and_then(|g| g.clone())
}

/// Get flattened filter entries for matching
#[allow(dead_code)]
pub fn get_flat_entries(is_poe2: bool) -> Vec<FilterResultEntrie> {
    let (_, flat_entries) = get_statics(is_poe2);
    flat_entries
        .read()
        .map(|g| g.clone())
        .unwrap_or_default()
}

/// Find filter entry by ID
#[allow(dead_code)]
pub fn find_entry_by_id(id: &str, is_poe2: bool) -> Option<FilterResultEntrie> {
    let (_, flat_entries) = get_statics(is_poe2);
    flat_entries.read().ok().and_then(|entries| {
        entries.iter().find(|e| e.id == id).cloned()
    })
}

/// Find filter entries by category label (e.g., "Explicit", "Implicit")
#[allow(dead_code)]
pub fn find_entries_by_label(label: &str, is_poe2: bool) -> Vec<FilterResultEntrie> {
    let (filter_data, _) = get_statics(is_poe2);
    filter_data
        .read()
        .ok()
        .and_then(|guard| {
            guard.as_ref().and_then(|data| {
                data.result
                    .iter()
                    .find(|r| r.label.eq_ignore_ascii_case(label))
                    .map(|r| r.entries.clone())
            })
        })
        .unwrap_or_default()
}

/// Result type for filter database searches — safe to serialize and send to frontend
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FilterSearchResult {
    pub id: String,
    pub text: String,
    pub category: String, // "Explicit", "Implicit", "Pseudo", etc.
}

/// The words of a stat text or a query: lower-case runs of letters / digits
/// (an apostrophe inside a word stays: "you've"); "#", "+", "%" and brackets go.
fn search_words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !(c.is_alphanumeric() || c == '\''))
        .map(|w| w.trim_matches('\''))
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

/// Search the stat list as the trade site does: a stat matches when every word
/// typed starts one of its words ("fire dam" → "Adds # to # Fire Damage",
/// "Damage Penetrates #% Fire Resistance"), in any order, or its category's
/// name or id ("fire dam frac" → the Fractured ones; "rune" finds Augment's,
/// whose ids are `rune.…`; user's request Dec 10 2026); the results keep
/// GGG's order: its categories in turn (Pseudo, Explicit, Implicit, …), each
/// category's stats in the order of its list (roughly the most used first).
/// Checked Dec 10 2026 against the trade site: the same first stats, in the
/// same order. (Before, results were ranked by phrase match and then sorted
/// alphabetically, which put every "#% …" stat before "Adds …".)
/// Returns up to `limit` results.
pub fn search_filter_entries(query: &str, is_poe2: bool, limit: usize) -> Vec<FilterSearchResult> {
    let words = search_words(query);
    if words.is_empty() {
        return Vec::new();
    }
    let data = match get_cached_filter_data(is_poe2) {
        Some(d) => d,
        None => return Vec::new(),
    };
    let mut out = Vec::new();
    for category in &data.result {
        let label_words = search_words(&category.label);
        for entry in &category.entries {
            // Identically worded stats carry their weapon type ("… (Staves)"),
            // which can also be typed ("spell damage staves")
            let text = if is_poe2 {
                crate::services::trade_api::poe2_stat_display_text(&entry.id, &entry.text)
            } else {
                entry.text.clone()
            };
            let text_words = search_words(&text);
            let id_kind = entry.id.split('.').next().unwrap_or("").to_lowercase();
            let starts = |w: &str| {
                text_words.iter().any(|t| t.starts_with(w))
                    || label_words.iter().any(|t| t.starts_with(w))
                    || id_kind.starts_with(w)
            };
            if words.iter().all(|w| starts(w)) {
                out.push(FilterSearchResult {
                    id: entry.id.clone(),
                    text,
                    category: category.label.clone(),
                });
                if out.len() == limit {
                    return out;
                }
            }
        }
    }
    out
}

/// The stat whose text is exactly `text` (case-insensitive), if any.
pub fn find_entry_by_text(text: &str, is_poe2: bool) -> Option<FilterSearchResult> {
    let data = get_cached_filter_data(is_poe2)?;
    data.result.iter().find_map(|category| {
        category.entries.iter().find(|e| e.text.eq_ignore_ascii_case(text)).map(|e| FilterSearchResult {
            id: e.id.clone(),
            text: e.text.clone(),
            category: category.label.clone(),
        })
    })
}

/// Look up filter entries by normalized mod text (lowercased, with # placeholders)
/// Returns all entries whose filter text matches the given normalized key
pub fn lookup_by_normalized_text(normalized_key: &str, is_poe2: bool) -> Vec<FilterLookupEntry> {
    let lookup_static = get_lookup_static(is_poe2);
    lookup_static
        .read()
        .ok()
        .and_then(|guard| guard.get(normalized_key).cloned())
        .unwrap_or_default()
}

/// Refresh filter data from the PoE Trade API
/// This always downloads fresh data, ignoring any cached version
/// Called during startup to ensure we have the latest filter database
pub async fn refresh_filter_data(is_poe2: bool) -> Result<(), String> {
    let game_label = if is_poe2 { "PoE2" } else { "PoE1" };

    // Download fresh data; cache_filter_data replaces the in-memory tables only on
    // success. (Previously the cache was cleared FIRST, so Ctrl+D during a slow
    // startup refresh ran with no filters even though they'd loaded from disk.)
    download_filter_data(is_poe2).await?;

    let (categories, entries) = get_filter_stats(is_poe2);
    println!(
        "[FilterService] Refreshed {} filter data: {} categories, {} entries",
        game_label, categories, entries
    );

    Ok(())
}

/// Get filter statistics (for diagnostics)
pub fn get_filter_stats(is_poe2: bool) -> (usize, usize) {
    let (filter_data, flat_entries) = get_statics(is_poe2);
    let categories = filter_data
        .read()
        .map(|g| g.as_ref().map(|d| d.result.len()).unwrap_or(0))
        .unwrap_or(0);
    let entries = flat_entries.read().map(|g| g.len()).unwrap_or(0);
    (categories, entries)
}

#[cfg(test)]
mod tests {
    use super::*;

    // The filter caches are process-global; tests that clear/populate them must
    // hold the module-level CACHE_TEST_LOCK (shared with trade_api tests).

    #[test]
    fn test_parse_filter_response_validation() {
        assert!(parse_filter_response("<html>Down for maintenance</html>").is_err());
        assert!(parse_filter_response(r#"{"result":[]}"#).is_err());
        assert!(parse_filter_response(r#"{"result":[{"label":"Explicit","entries":[]}]}"#).is_err());
        let ok = parse_filter_response(
            r#"{"result":[{"label":"Explicit","entries":[{"id":"explicit.stat_1","text":"+# to maximum Life","type":"explicit"}]}]}"#,
        )
        .unwrap();
        assert_eq!(ok.result[0].entries.len(), 1);
    }

    #[test]
    fn stat_search_keeps_ggg_order_and_matches_word_starts() {
        let _guard = CACHE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let entry = |id: &str, text: &str| FilterResultEntrie { id: id.into(), text: text.into(), entry_type: String::new(), part: None, option: None };
        let cat = |label: &str, entries: Vec<FilterResultEntrie>| FilterResult { label: label.into(), entries };
        install_test_filter_data(FilterData { result: vec![
            cat("Explicit", vec![
                entry("explicit.stat_2", "Adds # to # Fire damage to Attacks"),
                entry("explicit.stat_1", "Adds # to # Fire Damage"),
                entry("explicit.stat_3", "#% increased Fire Damage"),
                entry("explicit.stat_4", "Damage Penetrates #% Fire Resistance"),
                entry("explicit.stat_5", "#% increased Spire Damage"),
            ]),
            cat("Fractured", vec![entry("fractured.stat_1", "Adds # to # Fire Damage")]),
            cat("Augment", vec![entry("rune.stat_1", "Adds # to # Fire Damage")]),
        ] }, true);
        let ids = |q: &str| search_filter_entries(q, true, 300).into_iter().map(|r| r.id).collect::<Vec<_>>();
        // GGG's order: categories in turn, each in its list's order; "Spire" doesn't start with "fire"
        assert_eq!(ids("fire dam"), ["explicit.stat_2", "explicit.stat_1", "explicit.stat_3", "explicit.stat_4", "fractured.stat_1", "rune.stat_1"]);
        // Any word order; symbols typed are ignored; a mid-word fragment doesn't match
        assert_eq!(ids("dam +#% fire").len(), 6);
        assert!(ids("ire").is_empty());
        assert!(ids("#%").is_empty());
        // The limit
        assert_eq!(ids("fire").len(), 6);
        assert_eq!(search_filter_entries("fire", true, 2).len(), 2);
        // A category's name or id kind narrows to it
        assert_eq!(ids("fire dam frac"), ["fractured.stat_1"]);
        assert_eq!(ids("fire aug"), ["rune.stat_1"]);
        assert_eq!(ids("rune fire"), ["rune.stat_1"]);
        assert_eq!(ids("explicit penetrates"), ["explicit.stat_4"]);
        // Exact text lookup (temple rooms)
        assert_eq!(find_entry_by_text("adds # to # fire damage", true).map(|r| r.id).as_deref(), Some("explicit.stat_1"));
        assert!(find_entry_by_text("Adds # to #", true).is_none());
        clear_cache(true);
    }

    #[test]
    fn test_appdata_path() {
        let path = get_appdata_path();
        assert!(path.is_some());
        let p = path.unwrap();
        assert!(p.to_string_lossy().contains("Agora"));
    }

    #[test]
    fn test_cache_operations_poe2() {
        let _guard = CACHE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        clear_cache(true);

        let data = FilterData {
            result: vec![FilterResult {
                label: "Explicit".to_string(),
                entries: vec![FilterResultEntrie {
                    id: "explicit.stat_123".to_string(),
                    text: "+# to maximum Life".to_string(),
                    entry_type: "explicit".to_string(),
                    part: None,
                    option: None,
                }],
            }],
        };

        cache_filter_data(data, true).unwrap();

        let (categories, entries) = get_filter_stats(true);
        assert_eq!(categories, 1);
        assert_eq!(entries, 1);

        let flat = get_flat_entries(true);
        assert_eq!(flat.len(), 1);
        assert_eq!(flat[0].id, "explicit.stat_123");

        // PoE1 cache should still be empty
        let (cat1, ent1) = get_filter_stats(false);
        assert_eq!(cat1, 0);
        assert_eq!(ent1, 0);

        clear_cache(true);
    }

    #[test]
    fn test_cache_operations_poe1() {
        let _guard = CACHE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        clear_cache(false);

        let data = FilterData {
            result: vec![FilterResult {
                label: "Crafted".to_string(),
                entries: vec![FilterResultEntrie {
                    id: "crafted.stat_456".to_string(),
                    text: "#% increased Attack Speed".to_string(),
                    entry_type: "crafted".to_string(),
                    part: None,
                    option: None,
                }],
            }],
        };

        cache_filter_data(data, false).unwrap();

        let (categories, entries) = get_filter_stats(false);
        assert_eq!(categories, 1);
        assert_eq!(entries, 1);

        let flat = get_flat_entries(false);
        assert_eq!(flat.len(), 1);
        assert_eq!(flat[0].id, "crafted.stat_456");

        clear_cache(false);
    }

    #[test]
    fn test_filter_filenames() {
        assert_eq!(get_filter_filename(true), "FiltersTwo.json");
        assert_eq!(get_filter_filename(false), "Filters.json");
    }

    #[test]
    fn test_filter_api_urls() {
        assert_eq!(get_filter_api_url(true), "https://www.pathofexile.com/api/trade2/data/stats");
        assert_eq!(get_filter_api_url(false), "https://www.pathofexile.com/api/trade/data/stats");
    }
}
