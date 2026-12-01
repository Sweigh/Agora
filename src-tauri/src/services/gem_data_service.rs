// Gem data service - downloads and caches gem discriminator data for transfigured gem trade lookups
// The PoE trade API items endpoint provides a "disc" field for transfigured gem variants.
// Without this discriminator, the API rejects transfigured gem names as "Unknown item base type".

use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::RwLock;

/// Info needed to build a trade API query for a transfigured gem
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GemDiscInfo {
    pub base_type: String,     // e.g., "Summon Stone Golem"
    pub discriminator: String, // e.g., "alt_y"
}

/// Raw entry from the items data API
#[derive(Debug, Clone, Deserialize)]
struct ItemEntry {
    #[serde(rename = "type")]
    item_type: String,
    /// Present only for uniques (e.g. "Astramentis"); base entries have no name
    #[serde(default)]
    name: Option<String>,
    text: Option<String>,
    disc: Option<String>,
}

/// Category from the items data API
#[derive(Debug, Clone, Deserialize)]
struct ItemCategory {
    id: String,
    #[allow(dead_code)]
    label: Option<String>,
    #[serde(default)]
    entries: Vec<ItemEntry>,
}

/// Root JSON structure from items data API
#[derive(Debug, Clone, Deserialize)]
struct ItemsFileData {
    result: Vec<ItemCategory>,
}

/// Serializable cache format for disk storage
#[derive(Debug, Clone, Serialize, Deserialize)]
struct GemDataCache {
    entries: HashMap<String, GemDiscInfo>,
    /// Equipment/map base type names from the same items endpoint, used by
    /// base_service for magic-item base extraction (PoE2 fallback when
    /// BasesTwo.json is missing; PoE1 map bases, which Bases.json lacks).
    #[serde(default)]
    base_types: Vec<String>,
    /// Unique items (name, base type, items-data category) for the
    /// "Search Items" box. Missing in caches written before Nov 30 2026.
    #[serde(default)]
    uniques: Vec<UniqueEntry>,
}

/// A unique item from the trade items data
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct UniqueEntry {
    pub name: String,
    #[serde(rename = "type")]
    pub item_type: String,
    /// items-data category id ("accessory", "armour", "weapon", ...)
    pub category: String,
}

static UNIQUES_POE1: Lazy<RwLock<Vec<UniqueEntry>>> = Lazy::new(|| RwLock::new(Vec::new()));
static UNIQUES_POE2: Lazy<RwLock<Vec<UniqueEntry>>> = Lazy::new(|| RwLock::new(Vec::new()));

fn set_uniques(is_poe2: bool, uniques: Vec<UniqueEntry>) {
    let slot = if is_poe2 { &UNIQUES_POE2 } else { &UNIQUES_POE1 };
    if let Ok(mut g) = slot.write() {
        *g = uniques;
    }
}

/// Unique entries (name + base type) from the trade items data
fn extract_uniques(file_data: &ItemsFileData) -> Vec<UniqueEntry> {
    let mut out: Vec<UniqueEntry> = file_data
        .result
        .iter()
        .flat_map(|c| c.entries.iter().map(move |e| (c, e)))
        .filter_map(|(c, e)| {
            let name = e.name.as_ref()?.trim();
            (!name.is_empty() && !e.item_type.is_empty()).then(|| UniqueEntry {
                name: name.to_string(),
                item_type: e.item_type.clone(),
                category: c.id.clone(),
            })
        })
        .collect();
    out.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.item_type.cmp(&b.item_type)));
    out.dedup();
    out
}

/// Search unique names (all query words must appear in "name type").
/// Score: 0 exact name, 1 name starts with query, 2 all words present.
pub fn search_uniques(query: &str, category_filter: &str, is_poe2: bool, limit: usize) -> Vec<UniqueEntry> {
    let slot = if is_poe2 { &UNIQUES_POE2 } else { &UNIQUES_POE1 };
    let Ok(list) = slot.read() else { return Vec::new() };
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    let words: Vec<&str> = q.split_whitespace().collect();
    let mut scored: Vec<(u8, &UniqueEntry)> = list
        .iter()
        // trade categories are "armour.chest" etc.; items-data categories are the prefix
        .filter(|u| category_filter.is_empty() || category_filter.starts_with(&u.category))
        .filter_map(|u| {
            let hay = format!("{} {}", u.name, u.item_type).to_lowercase();
            if !words.iter().all(|w| hay.contains(w)) {
                return None;
            }
            let name = u.name.to_lowercase();
            Some((if name == q { 0 } else if name.starts_with(&q) { 1 } else { 2 }, u))
        })
        .collect();
    scored.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.name.cmp(&b.1.name)));
    scored.into_iter().take(limit).map(|(_, u)| u.clone()).collect()
}

/// Cached gem disc data for PoE1
static GEM_DATA_POE1: Lazy<RwLock<Option<HashMap<String, GemDiscInfo>>>> = Lazy::new(|| RwLock::new(None));

/// Cached gem disc data for PoE2
static GEM_DATA_POE2: Lazy<RwLock<Option<HashMap<String, GemDiscInfo>>>> = Lazy::new(|| RwLock::new(None));

/// Get the AppData path for Agora data files
fn get_appdata_path() -> Option<PathBuf> {
    dirs::config_dir().map(|p| p.join("Agora").join("Data"))
}

/// Get the gem data file name for a game version
fn get_gem_data_filename(is_poe2: bool) -> &'static str {
    if is_poe2 { "GemDataTwo.json" } else { "GemData.json" }
}

/// Get the API URL for downloading items data
fn get_items_api_url(is_poe2: bool) -> &'static str {
    if is_poe2 {
        "https://www.pathofexile.com/api/trade2/data/items"
    } else {
        "https://www.pathofexile.com/api/trade/data/items"
    }
}

/// Extract gem disc entries from parsed items data
fn extract_gem_disc_entries(file_data: &ItemsFileData) -> HashMap<String, GemDiscInfo> {
    let mut entries = HashMap::new();

    for category in &file_data.result {
        if category.id != "gem" {
            continue;
        }

        for entry in &category.entries {
            // Only store entries with both text and disc (transfigured variants)
            if let (Some(text), Some(disc)) = (&entry.text, &entry.disc) {
                entries.insert(text.clone(), GemDiscInfo {
                    base_type: entry.item_type.clone(),
                    discriminator: disc.clone(),
                });
            }
        }
    }

    entries
}

/// Item-data categories whose non-unique entries are base types usable for
/// magic-item base extraction. Gems, currency, cards etc. are excluded: their
/// names would produce false substring matches inside magic item names.
const BASE_TYPE_CATEGORIES: &[&str] = &[
    "accessory", "armour", "weapon", "jewel", "flask", "map", "tincture", "charm",
];

/// Extract base type names (non-unique entries) from parsed items data
fn extract_base_types(file_data: &ItemsFileData) -> Vec<String> {
    let mut names: Vec<String> = file_data
        .result
        .iter()
        .filter(|c| BASE_TYPE_CATEGORIES.contains(&c.id.as_str()))
        .flat_map(|c| c.entries.iter())
        .filter(|e| e.name.is_none() && !e.item_type.is_empty())
        .map(|e| e.item_type.clone())
        .collect();
    names.sort();
    names.dedup();
    names
}

/// Load gem disc data from disk cache
fn load_gem_data_from_disk(is_poe2: bool) -> Option<HashMap<String, GemDiscInfo>> {
    let appdata = get_appdata_path()?;
    let filename = get_gem_data_filename(is_poe2);
    let path = appdata.join(filename);

    if !path.exists() {
        return None;
    }

    let contents = match std::fs::read_to_string(&path) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("[GemDataService] Failed to read {:?}: {}", path, e);
            return None;
        }
    };

    let clean = contents.trim_start_matches('\u{feff}');

    let cache_data: GemDataCache = match serde_json::from_str(clean) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("[GemDataService] JSON parse error for {:?}: {}", path, e);
            return None;
        }
    };

    println!("[GemDataService] Loaded {} gem disc entries from {:?}", cache_data.entries.len(), path);
    if !cache_data.base_types.is_empty() {
        crate::services::base_service::set_api_base_names(is_poe2, cache_data.base_types);
    }
    if !cache_data.uniques.is_empty() {
        set_uniques(is_poe2, cache_data.uniques);
    }
    Some(cache_data.entries)
}

/// Save gem disc data to disk cache
fn save_gem_data_to_disk(entries: &HashMap<String, GemDiscInfo>, base_types: &[String], uniques: &[UniqueEntry], is_poe2: bool) {
    if let Some(appdata_path) = get_appdata_path() {
        let file_path = appdata_path.join(get_gem_data_filename(is_poe2));
        let cache_data = GemDataCache { entries: entries.clone(), base_types: base_types.to_vec(), uniques: uniques.to_vec() };
        match serde_json::to_string_pretty(&cache_data) {
            Ok(json) => {
                match super::fs_util::write_atomic(&file_path, json.as_bytes()) {
                    Ok(_) => println!("[GemDataService] Saved gem disc data to {:?}", file_path),
                    Err(e) => eprintln!("[GemDataService] Failed to save gem disc data: {}", e),
                }
            }
            Err(e) => eprintln!("[GemDataService] Failed to serialize gem disc data: {}", e),
        }
    }
}

/// Fetch and validate the trade items data. Errors on network failure, non-2xx,
/// unparseable body, or a body with no entries at all.
async fn download_items_data(url: &str) -> Result<ItemsFileData, String> {
    let response = super::http::client()
        .get(url)
        .send()
        .await
        .map_err(|e| format!("request failed: {}", e))?;
    if !response.status().is_success() {
        return Err(format!("status {}", response.status()));
    }
    let json = response
        .text()
        .await
        .map_err(|e| format!("failed to read body: {}", e))?;
    parse_items_json(&json)
}

/// Parse + validate an items data body (pure, unit-tested).
fn parse_items_json(json: &str) -> Result<ItemsFileData, String> {
    let file_data: ItemsFileData = serde_json::from_str(json.trim_start_matches('\u{feff}'))
        .map_err(|e| format!("failed to parse JSON: {}", e))?;
    if file_data.result.iter().all(|c| c.entries.is_empty()) {
        return Err("items data has no entries".to_string());
    }
    Ok(file_data)
}

/// Download gem data from the PoE Trade API, save to disk, and cache in memory.
/// Downloads the full items data but only extracts/stores gem disc entries.
pub async fn refresh_gem_data(is_poe2: bool) -> Result<(), String> {
    let url = get_items_api_url(is_poe2);
    let game_label = if is_poe2 { "PoE2" } else { "PoE1" };

    println!("[GemDataService] Downloading {} items data from {}", game_label, url);

    // Any failure — network, non-2xx, body read, parse, or an empty result —
    // falls back to the disk cache (which also restores base types). Previously
    // only network errors and non-2xx did, so a bad 200 left no gem data at all.
    let file_data = match download_items_data(url).await {
        Ok(d) => d,
        Err(e) => {
            if let Some(entries) = load_gem_data_from_disk(is_poe2) {
                let cache = if is_poe2 { &GEM_DATA_POE2 } else { &GEM_DATA_POE1 };
                let mut guard = cache.write().map_err(|e| e.to_string())?;
                *guard = Some(entries);
                println!("[GemDataService] {} items API failed ({}), using disk cache", game_label, e);
                return Ok(());
            }
            return Err(format!("{} items data unavailable: {}", game_label, e));
        }
    };

    // Extract only gem disc entries
    let entries = extract_gem_disc_entries(&file_data);
    println!("[GemDataService] Extracted {} gem disc entries for {}", entries.len(), game_label);

    // Base type names for magic-item base extraction (see base_service)
    let base_types = extract_base_types(&file_data);
    println!("[GemDataService] Extracted {} base type names for {}", base_types.len(), game_label);
    crate::services::base_service::set_api_base_names(is_poe2, base_types.clone());

    // Unique names for the "Search Items" box
    let uniques = extract_uniques(&file_data);
    println!("[GemDataService] Extracted {} unique items for {}", uniques.len(), game_label);
    set_uniques(is_poe2, uniques.clone());

    // Save extracted data to disk (much smaller than full items data)
    save_gem_data_to_disk(&entries, &base_types, &uniques, is_poe2);

    // Cache in memory
    let cache = if is_poe2 { &GEM_DATA_POE2 } else { &GEM_DATA_POE1 };
    let mut guard = cache.write().map_err(|e| e.to_string())?;
    *guard = Some(entries);

    Ok(())
}

/// Look up gem discriminator info for a transfigured gem by its display name.
/// Returns None for regular (non-transfigured) gems.
pub fn get_gem_disc_info(gem_name: &str, is_poe2: bool) -> Option<GemDiscInfo> {
    let cache = if is_poe2 { &GEM_DATA_POE2 } else { &GEM_DATA_POE1 };
    let guard = cache.read().ok()?;
    let entries = guard.as_ref()?;

    entries.get(gem_name).cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_extract_base_types_from_items_data() {
        let json = r#"{"result":[
            {"id":"accessory","label":"Accessories","entries":[
                {"type":"Prismatic Ring"},
                {"name":"Andvarius","type":"Gold Ring","text":"Andvarius Gold Ring","flags":{"unique":true}}
            ]},
            {"id":"map","label":"Maps","entries":[
                {"type":"Waystone (Tier 15)"},
                {"type":"Waystone (Tier 15)","disc":"x","text":"Waystone (Tier 15) (x)"}
            ]},
            {"id":"gem","label":"Gems","entries":[{"type":"Ice Nova"}]},
            {"id":"currency","label":"Currency","entries":[{"type":"Chaos Orb"}]}
        ]}"#;
        let data: ItemsFileData = serde_json::from_str(json).unwrap();
        let bases = extract_base_types(&data);
        // Uniques (have a name), gems and currency are excluded; duplicates removed
        assert_eq!(bases, vec!["Prismatic Ring".to_string(), "Waystone (Tier 15)".to_string()]);
    }

    #[test]
    fn test_parse_items_json_validation() {
        assert!(parse_items_json("<html>Maintenance</html>").is_err());
        assert!(parse_items_json(r#"{"result":[]}"#).is_err());
        assert!(parse_items_json(r#"{"result":[{"id":"gem","entries":[]}]}"#).is_err());
        let ok = parse_items_json(r#"{"result":[{"id":"gem","entries":[
            {"type":"Summon Stone Golem","text":"Summon Stone Golem of Safeguarding","disc":"alt_y"}
        ]}]}"#).unwrap();
        let gems = extract_gem_disc_entries(&ok);
        assert_eq!(gems["Summon Stone Golem of Safeguarding"].discriminator, "alt_y");
    }

    #[test]
    fn test_gem_cache_without_base_types_still_parses() {
        // GemData*.json written before base_types existed
        let cache: GemDataCache = serde_json::from_str(r#"{"entries":{}}"#).unwrap();
        assert!(cache.base_types.is_empty());
    }

    #[test]
    fn uniques_are_extracted_and_searchable() {
        let data: ItemsFileData = serde_json::from_str(r#"{"result":[
            {"id":"accessory","label":"Accessories","entries":[
                {"type":"Gold Ring","text":"Gold Ring"},
                {"name":"Andvarius","type":"Gold Ring","text":"Andvarius Gold Ring","flags":{"unique":true}}
            ]},
            {"id":"armour","label":"Armour","entries":[
                {"name":"Tabula Rasa","type":"Simple Robe","text":"Tabula Rasa Simple Robe","flags":{"unique":true}}
            ]}
        ]}"#).unwrap();
        let uniques = extract_uniques(&data);
        assert_eq!(uniques.len(), 2);
        set_uniques(false, uniques);
        assert_eq!(search_uniques("andv", "", false, 10)[0].name, "Andvarius");
        assert_eq!(search_uniques("robe", "", false, 10)[0].name, "Tabula Rasa"); // matches the base type too
        assert!(search_uniques("andv", "armour.chest", false, 10).is_empty()); // category filter
        assert_eq!(search_uniques("tabula", "armour.chest", false, 10).len(), 1);
        assert!(search_uniques("   ", "", false, 10).is_empty());
    }

}
