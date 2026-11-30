// Currency service - loads and manages currency data for trade tag lookups and icon resolution
// Loads from %APPDATA%\Agora\Data\CurrencyTwo.json (PoE2) or Currency.json (PoE1)

use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::RwLock;

/// A currency entry from Currency.json / CurrencyTwo.json
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CurrencyEntry {
    pub id: String,      // trade tag: "chaos", "divine", "wisdom"
    pub text: String,    // display name: "Chaos Orb", "Divine Orb"
    #[serde(default)]
    pub image: String,   // image URL path (relative to CDN)
    #[serde(default)]
    pub category: String, // which category this belongs to: "Currency", "Fragments", etc.
}

/// Category from the JSON file
#[derive(Debug, Clone, Deserialize)]
struct CurrencyCategory {
    id: String,
    #[allow(dead_code)]
    label: Option<String>,
    #[serde(default)]
    entries: Vec<CurrencyEntryRaw>,
}

/// Raw entry from JSON (may have optional fields)
#[derive(Debug, Clone, Deserialize)]
struct CurrencyEntryRaw {
    id: String,
    text: String,
    #[serde(default)]
    image: Option<String>,
}

/// Root JSON structure
#[derive(Debug, Clone, Deserialize)]
struct CurrencyFileData {
    result: Vec<CurrencyCategory>,
}

/// CDN base URL for currency icons
const CDN_URL: &str = "https://web.poecdn.com";

/// Cached currency data for PoE1
static CURRENCY_DATA_POE1: Lazy<RwLock<Option<Vec<CurrencyEntry>>>> = Lazy::new(|| RwLock::new(None));

/// Cached currency data for PoE2
static CURRENCY_DATA_POE2: Lazy<RwLock<Option<Vec<CurrencyEntry>>>> = Lazy::new(|| RwLock::new(None));

/// Cached category IDs from the PoE Trade API static data (ordered, unique)
/// These are the raw category "id" fields (e.g., "Currency", "Fragments", "Runegrafts"),
/// distinct from the display labels stored on CurrencyEntry.category.
static CATEGORY_IDS_POE1: Lazy<RwLock<Vec<String>>> = Lazy::new(|| RwLock::new(Vec::new()));
static CATEGORY_IDS_POE2: Lazy<RwLock<Vec<String>>> = Lazy::new(|| RwLock::new(Vec::new()));

/// Get the AppData path for Agora data files
fn get_appdata_path() -> Option<PathBuf> {
    dirs::config_dir().map(|p| p.join("Agora").join("Data"))
}

/// Get the currency file name for a game version
fn get_currency_filename(is_poe2: bool) -> &'static str {
    if is_poe2 { "CurrencyTwo.json" } else { "Currency.json" }
}

/// Extract and cache unique category IDs from parsed currency file data
fn store_category_ids(file_data: &CurrencyFileData, is_poe2: bool) {
    let ids: Vec<String> = file_data.result.iter()
        .map(|cat| cat.id.clone())
        .collect();

    let cache = if is_poe2 { &CATEGORY_IDS_POE2 } else { &CATEGORY_IDS_POE1 };
    if let Ok(mut guard) = cache.write() {
        let game_label = if is_poe2 { "PoE2" } else { "PoE1" };
        println!("[CurrencyService] Cached {} category IDs for {}: {:?}", ids.len(), game_label, ids);
        *guard = ids;
    }
}

/// Load currency data from disk and flatten into a Vec<CurrencyEntry>
fn load_currency_data_from_disk(is_poe2: bool) -> Option<Vec<CurrencyEntry>> {
    let appdata = get_appdata_path()?;
    let filename = get_currency_filename(is_poe2);
    let path = appdata.join(filename);

    if !path.exists() {
        eprintln!("[CurrencyService] File not found: {:?}", path);
        return None;
    }

    let contents = match std::fs::read_to_string(&path) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("[CurrencyService] Failed to read {:?}: {}", path, e);
            return None;
        }
    };

    // Strip BOM if present
    let clean = contents.trim_start_matches('\u{feff}');

    let file_data: CurrencyFileData = match serde_json::from_str(clean) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("[CurrencyService] JSON parse error for {:?}: {}", path, e);
            return None;
        }
    };

    // Cache category IDs for dynamic type discovery
    store_category_ids(&file_data, is_poe2);

    // Flatten all categories into a single list, skipping separator entries
    let mut entries = Vec::new();
    for category in &file_data.result {
        for raw_entry in &category.entries {
            // Skip separator entries (id == "sep")
            if raw_entry.id == "sep" {
                continue;
            }
            entries.push(CurrencyEntry {
                id: raw_entry.id.clone(),
                text: raw_entry.text.clone(),
                image: raw_entry.image.clone().unwrap_or_default(),
                category: category.label.clone().unwrap_or_else(|| category.id.clone()),
            });
        }
    }

    println!("[CurrencyService] Loaded {} currency entries from {:?}", entries.len(), path);
    Some(entries)
}

/// Load currency data for a game version
/// Loads from AppData and caches for future use
pub fn load_currency_data(is_poe2: bool) -> Result<(), String> {
    let cache = if is_poe2 { &CURRENCY_DATA_POE2 } else { &CURRENCY_DATA_POE1 };

    // Check if already cached
    {
        let guard = cache.read().map_err(|e| e.to_string())?;
        if guard.is_some() {
            return Ok(());
        }
    }

    // Load from disk
    let entries = load_currency_data_from_disk(is_poe2)
        .ok_or_else(|| format!("Failed to load currency data for {}", if is_poe2 { "PoE2" } else { "PoE1" }))?;

    // Cache it
    {
        let mut guard = cache.write().map_err(|e| e.to_string())?;
        *guard = Some(entries);
    }

    Ok(())
}

/// Find the trade tag for a currency item by its display name
/// e.g., "Chaos Orb" → Some("chaos"), "Divine Orb" → Some("divine")
pub fn find_trade_tag(item_name: &str, is_poe2: bool) -> Option<String> {
    let cache = if is_poe2 { &CURRENCY_DATA_POE2 } else { &CURRENCY_DATA_POE1 };
    let guard = cache.read().ok()?;
    let entries = guard.as_ref()?;

    // Try exact match first (case-insensitive)
    for entry in entries {
        if entry.text.eq_ignore_ascii_case(item_name) {
            return Some(entry.id.clone());
        }
    }

    // Try matching by id (in case item_name is already a trade tag)
    for entry in entries {
        if entry.id.eq_ignore_ascii_case(item_name) {
            return Some(entry.id.clone());
        }
    }

    None
}

/// Get all currency entries for a game version (for dropdowns, converter, etc.)
pub fn get_all_currency_entries(is_poe2: bool) -> Vec<CurrencyEntry> {
    let cache = if is_poe2 { &CURRENCY_DATA_POE2 } else { &CURRENCY_DATA_POE1 };
    let guard = match cache.read() {
        Ok(g) => g,
        Err(_) => return Vec::new(),
    };

    match guard.as_ref() {
        Some(entries) => entries.clone(),
        None => {
            // Try loading if not cached yet
            drop(guard);
            let _ = load_currency_data(is_poe2);
            let guard = match cache.read() {
                Ok(g) => g,
                Err(_) => return Vec::new(),
            };
            guard.as_ref().cloned().unwrap_or_default()
        }
    }
}

/// Get the full CDN icon URL for a currency item by name
/// e.g., "Chaos Orb" → Some("https://web.poecdn.com/gen/image/...")
pub fn get_icon_url(item_name: &str, is_poe2: bool) -> Option<String> {
    let cache = if is_poe2 { &CURRENCY_DATA_POE2 } else { &CURRENCY_DATA_POE1 };
    let guard = cache.read().ok()?;
    let entries = guard.as_ref()?;

    for entry in entries {
        if entry.text.eq_ignore_ascii_case(item_name) || entry.id.eq_ignore_ascii_case(item_name) {
            if !entry.image.is_empty() {
                return Some(format!("{}{}", CDN_URL, entry.image));
            }
        }
    }

    None
}

/// Get the API URL for downloading currency data
fn get_currency_api_url(is_poe2: bool) -> &'static str {
    if is_poe2 {
        "https://www.pathofexile.com/api/trade2/data/static"
    } else {
        "https://www.pathofexile.com/api/trade/data/static"
    }
}

/// Parse and validate a currency (trade static data) JSON body. Rejects bodies
/// that don't parse or contain no entries, so a bad 200 response can never
/// replace a good disk cache.
fn parse_currency_json(json: &str) -> Result<(CurrencyFileData, Vec<CurrencyEntry>), String> {
    let clean = json.trim_start_matches('\u{feff}');
    let file_data: CurrencyFileData = serde_json::from_str(clean)
        .map_err(|e| format!("Failed to parse currency JSON: {}", e))?;

    let mut entries = Vec::new();
    for category in &file_data.result {
        for raw_entry in &category.entries {
            if raw_entry.id == "sep" {
                continue;
            }
            entries.push(CurrencyEntry {
                id: raw_entry.id.clone(),
                text: raw_entry.text.clone(),
                image: raw_entry.image.clone().unwrap_or_default(),
                category: category.label.clone().unwrap_or_else(|| category.id.clone()),
            });
        }
    }

    if entries.is_empty() {
        return Err("Currency data contains no entries".to_string());
    }

    Ok((file_data, entries))
}

/// Cache already-validated currency data in memory
fn cache_currency_data(file_data: &CurrencyFileData, entries: Vec<CurrencyEntry>, is_poe2: bool) -> Result<(), String> {
    // Cache category IDs for dynamic type discovery
    store_category_ids(file_data, is_poe2);

    let game_label = if is_poe2 { "PoE2" } else { "PoE1" };
    println!("[CurrencyService] Parsed {} currency entries for {}", entries.len(), game_label);

    let cache = if is_poe2 { &CURRENCY_DATA_POE2 } else { &CURRENCY_DATA_POE1 };
    let mut guard = cache.write().map_err(|e| e.to_string())?;
    *guard = Some(entries);

    Ok(())
}

/// Download currency data from the PoE Trade API, validate it, save it to disk
/// (atomically) and cache it in memory.
/// On ANY error the disk cache is left untouched and an Err is returned; the
/// caller (startup in lib.rs) then falls back to `load_currency_data()`.
pub async fn refresh_currency_data(is_poe2: bool) -> Result<(), String> {
    let url = get_currency_api_url(is_poe2);
    let game_label = if is_poe2 { "PoE2" } else { "PoE1" };

    println!("[CurrencyService] Downloading {} currency data from {}", game_label, url);

    let response = super::http::client()
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Failed to fetch {} currency data: {}", game_label, e))?;

    if !response.status().is_success() {
        return Err(format!("{} currency API returned status: {}", game_label, response.status()));
    }

    let json = response
        .text()
        .await
        .map_err(|e| format!("Failed to read {} currency response: {}", game_label, e))?;

    // Validate BEFORE writing: a bad 200 body (HTML, maintenance page, truncated
    // JSON) used to overwrite the good disk cache.
    let (file_data, entries) = parse_currency_json(&json)
        .map_err(|e| format!("{} currency data rejected: {}", game_label, e))?;

    // Save to AppData for future use (atomic)
    if let Some(appdata_path) = get_appdata_path() {
        let file_path = appdata_path.join(get_currency_filename(is_poe2));
        match super::fs_util::write_atomic(&file_path, json.as_bytes()) {
            Ok(_) => println!("[CurrencyService] Saved {} currency data to {:?}", game_label, file_path),
            Err(e) => eprintln!("[CurrencyService] Failed to save {} currency data: {}", game_label, e),
        }
    }

    cache_currency_data(&file_data, entries, is_poe2)
}

/// Get the category for a currency item by its display name
/// e.g., "Chaos Orb" → Some("Currency"), "Rune of Rebirth" → Some("Runes")
#[allow(dead_code)]
pub fn get_category(item_name: &str, is_poe2: bool) -> Option<String> {
    let cache = if is_poe2 { &CURRENCY_DATA_POE2 } else { &CURRENCY_DATA_POE1 };
    let guard = cache.read().ok()?;
    let entries = guard.as_ref()?;

    // Try matching by display name first (case-insensitive)
    for entry in entries {
        if entry.text.eq_ignore_ascii_case(item_name) {
            return Some(entry.category.clone());
        }
    }

    // Try matching by trade tag
    for entry in entries {
        if entry.id.eq_ignore_ascii_case(item_name) {
            return Some(entry.category.clone());
        }
    }

    None
}

/// Get the display name for a trade tag
/// e.g., "chaos" → Some("Chaos Orb")
#[allow(dead_code)]
pub fn get_display_name(trade_tag: &str, is_poe2: bool) -> Option<String> {
    let cache = if is_poe2 { &CURRENCY_DATA_POE2 } else { &CURRENCY_DATA_POE1 };
    let guard = cache.read().ok()?;
    let entries = guard.as_ref()?;

    for entry in entries {
        if entry.id.eq_ignore_ascii_case(trade_tag) {
            return Some(entry.text.clone());
        }
    }

    None
}

/// Get the unique category IDs from the PoE Trade API static data.
/// These are the raw "id" fields from each category (e.g., "Currency", "Fragments", "Runegrafts"),
/// in the order they appear in the API response.
/// Used by ninja_pricing_service to dynamically discover which types to query from poe.ninja.
pub fn get_category_ids(is_poe2: bool) -> Vec<String> {
    let cache = if is_poe2 { &CATEGORY_IDS_POE2 } else { &CATEGORY_IDS_POE1 };
    match cache.read() {
        Ok(guard) => guard.clone(),
        Err(_) => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_currency_json_rejects_bad_bodies() {
        assert!(parse_currency_json("<!DOCTYPE html><html>maintenance</html>").is_err());
        assert!(parse_currency_json(r#"{"result":[]}"#).is_err());
        assert!(parse_currency_json(r#"{"result":[{"id":"Currency","entries":[{"id":"sep","text":""}]}]}"#).is_err());
    }

    #[test]
    fn parse_currency_json_accepts_valid_body() {
        let body = r#"{"result":[{"id":"Currency","label":"Currency","entries":[
            {"id":"chaos","text":"Chaos Orb","image":"/x.png"},
            {"id":"sep","text":""},
            {"id":"divine","text":"Divine Orb"}
        ]}]}"#;
        let (file_data, entries) = parse_currency_json(body).unwrap();
        assert_eq!(file_data.result.len(), 1);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].image, "/x.png");
        assert_eq!(entries[1].category, "Currency");
    }
}
