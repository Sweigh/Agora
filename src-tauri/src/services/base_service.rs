// Base service - loads and caches base type data from BasesTwo.json
// Used for extracting base types from magic item names
// Ports logic from C# ItemData.cs (lines 409-424)

use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::RwLock;

/// Base data structure - matches BasesTwo.json format
#[derive(Debug, Clone, Deserialize, Default)]
pub struct BaseData {
    pub result: Vec<BaseResult>,
}

/// A result containing base entries
#[derive(Debug, Clone, Deserialize)]
pub struct BaseResult {
    pub data: Vec<BaseEntry>,
}

/// A single base type entry
#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)]
pub struct BaseEntry {
    pub id: String,
    pub name: String,
    pub name_en: String,
    pub inherits_from: String,
}

/// Search result for base type lookup (returned to frontend)
#[derive(Debug, Clone, Serialize)]
pub struct BaseSearchResult {
    pub name: String,      // e.g., "Hubris Circlet"
    pub category: String,  // e.g., "armour.helmet" (empty if unknown)
}

/// Cached base data - loaded once and reused
static BASE_DATA: Lazy<RwLock<Option<BaseData>>> = Lazy::new(|| RwLock::new(None));

/// Flattened base names for fast lookup - avoids repeated iteration (used for magic item extraction)
static BASE_NAMES: Lazy<RwLock<Vec<String>>> = Lazy::new(|| RwLock::new(Vec::new()));

/// Flattened (name, category) pairs for search - includes all entries with derived categories
static BASE_SEARCH_DATA: Lazy<RwLock<Vec<(String, String)>>> = Lazy::new(|| RwLock::new(Vec::new()));

/// Map: lowercase base name → StatTiers available_on tag (e.g., "royal skean" → "dagger")
static BASE_TAG_MAP: Lazy<RwLock<HashMap<String, String>>> = Lazy::new(|| RwLock::new(HashMap::new()));

/// Get the AppData path for Agora data files
fn get_appdata_path() -> Option<PathBuf> {
    dirs::config_dir().map(|p| p.join("Agora").join("Data"))
}

/// Load base data from BasesTwo.json
/// Priority:
/// 1. %APPDATA%\Agora\Data\BasesTwo.json
pub fn load_base_data() -> Result<(), String> {
    // Check if already loaded
    {
        let guard = BASE_DATA.read().map_err(|e| e.to_string())?;
        if guard.is_some() {
            return Ok(());
        }
    }

    // Try loading from AppData — PoE2 file first, fall back to PoE1 file
    if let Some(appdata_path) = get_appdata_path() {
        for filename in &["BasesTwo.json", "Bases.json"] {
            let base_path = appdata_path.join(filename);
            if !base_path.exists() { continue; }
            if let Ok(contents) = std::fs::read_to_string(&base_path) {
                let contents = contents.trim_start_matches('\u{feff}');
                if let Ok(data) = serde_json::from_str::<BaseData>(contents) {
                    cache_base_data(data)?;
                    return Ok(());
                }
            }
        }
    }

    Err("Could not load BasesTwo.json or Bases.json".to_string())
}

/// Derive an API category string from a base entry's inherits_from path.
/// Matches patterns in the PoE game data metadata paths.
/// Returns empty string if the path cannot be mapped to a known category.
fn derive_category_from_path(inherits_from: &str) -> String {
    // Prepend "/" so top-level paths like "Amulets/AbstractAmulet" match "/amulets/" patterns
    // (Bases.json uses short paths without "Metadata/Items/" prefix)
    let path = format!("/{}", inherits_from.to_lowercase());

    // Accessories
    if path.contains("/rings/")      { return "accessory.ring".to_string(); }
    if path.contains("/amulets/")    { return "accessory.amulet".to_string(); }
    if path.contains("/belts/")      { return "accessory.belt".to_string(); }
    if path.contains("/trinkets/")   { return "accessory.trinket".to_string(); }

    // Armour
    if path.contains("/bodyarmours/") || path.contains("/body/") {
        return "armour.chest".to_string();
    }
    if path.contains("/helmets/")    { return "armour.helmet".to_string(); }
    if path.contains("/gloves/")     { return "armour.gloves".to_string(); }
    if path.contains("/boots/")      { return "armour.boots".to_string(); }
    if path.contains("/shields/")    { return "armour.shield".to_string(); }
    if path.contains("/bucklers/")   { return "armour.buckler".to_string(); }
    if path.contains("/quivers/")    { return "armour.quiver".to_string(); }
    if path.contains("/focus/")      { return "armour.focus".to_string(); }

    // Weapons — check specific subtypes before broad ones
    if path.contains("/runedaggers/")  { return "weapon.runedagger".to_string(); }
    if path.contains("/daggers/")      { return "weapon.basedagger".to_string(); }
    if path.contains("/wands/")        { return "weapon.wand".to_string(); }
    if path.contains("/claws/")        { return "weapon.claw".to_string(); }
    if path.contains("/sceptres/")     { return "weapon.sceptre".to_string(); }
    // Thrusting swords before generic one-hand swords
    if path.contains("/thrustingonehandswords/") { return "weapon.rapier".to_string(); }
    if path.contains("/onehandswords/")  { return "weapon.onesword".to_string(); }
    if path.contains("/onehandaxes/")    { return "weapon.oneaxe".to_string(); }
    if path.contains("/onehandmaces/")   { return "weapon.onemace".to_string(); }
    if path.contains("/bows/")           { return "weapon.bow".to_string(); }
    // Warstaves / Quarterstaves before generic staves
    if path.contains("/warstaves/") || path.contains("/quarterstaves/") {
        return "weapon.warstaff".to_string();
    }
    if path.contains("/staves/")         { return "weapon.staff".to_string(); }
    if path.contains("/twohandswords/")  { return "weapon.twosword".to_string(); }
    if path.contains("/twohandaxes/")    { return "weapon.twoaxe".to_string(); }
    if path.contains("/twohandmaces/")   { return "weapon.twomace".to_string(); }
    if path.contains("/fishingrods/")    { return "weapon.rod".to_string(); }
    if path.contains("/crossbows/")      { return "weapon.crossbow".to_string(); }
    if path.contains("/flails/")         { return "weapon.flail".to_string(); }
    if path.contains("/spears/")         { return "weapon.spear".to_string(); }
    if path.contains("/traps/")          { return "weapon.trap".to_string(); }

    // Jewels — specific before generic
    if path.contains("/abyssjewels/")   { return "jewel.abyss".to_string(); }
    if path.contains("/clusterjewels/") { return "jewel.cluster".to_string(); }
    if path.contains("/jewels/")        { return "jewel".to_string(); }

    // Flasks — specific before generic
    if path.contains("/lifeflasks/")    { return "flask.life".to_string(); }
    if path.contains("/manaflasks/")    { return "flask.mana".to_string(); }
    if path.contains("/utilityflasks/") { return "flask.utility".to_string(); }
    if path.contains("/flasks/")        { return "flask".to_string(); }

    // Maps / Waystones
    if path.contains("/waystones/")     { return "map.waystone".to_string(); }
    if path.contains("/maps/")          { return "map".to_string(); }
    if path.contains("/tablets/")       { return "map.tablet".to_string(); }
    if path.contains("/barya/") || path.contains("/trialcoins/") {
        return "map.barya".to_string();
    }
    if path.contains("/mapfragments/") || path.contains("/fragments/") {
        return "map.fragment".to_string();
    }

    // Currency
    if path.contains("/currency/")      { return "currency".to_string(); }

    // Gems
    if path.contains("/gems/")          { return "gem".to_string(); }

    // Divination cards
    if path.contains("/divinationcards/") || path.contains("/cards/") {
        return "card".to_string();
    }

    // Tinctures
    if path.contains("/tinctures/")     { return "tincture".to_string(); }

    String::new()
}

/// Maps a derive_category_from_path() result to a StatTiers available_on tag.
/// Returns None for categories that don't have tier data (flasks, currency, gems, etc.).
fn category_to_item_tag(category: &str) -> Option<&'static str> {
    match category {
        // Weapons — both rune daggers and base daggers use "dagger" in StatTiers
        c if c.starts_with("weapon.basedagger") || c.starts_with("weapon.runedagger") => Some("dagger"),
        c if c.starts_with("weapon.claw") => Some("claw"),
        c if c.starts_with("weapon.wand") => Some("wand"),
        c if c.starts_with("weapon.sceptre") => Some("sceptre"),
        c if c.starts_with("weapon.bow") => Some("bow"),
        c if c.starts_with("weapon.staff") || c.starts_with("weapon.warstaff") => Some("staff"),
        c if c.starts_with("weapon.onesword") || c.starts_with("weapon.twosword") || c.starts_with("weapon.rapier") => Some("sword"),
        c if c.starts_with("weapon.oneaxe") || c.starts_with("weapon.twoaxe") => Some("axe"),
        c if c.starts_with("weapon.onemace") || c.starts_with("weapon.twomace") => Some("mace"),
        // Armour
        "armour.chest" => Some("body_armour"),
        "armour.helmet" => Some("helmet"),
        "armour.gloves" => Some("gloves"),
        "armour.boots" => Some("boots"),
        "armour.shield" | "armour.buckler" => Some("shield"),
        "armour.quiver" => Some("quiver"),
        "armour.focus" => Some("focus"),
        // Accessories
        "accessory.ring" => Some("ring"),
        "accessory.amulet" => Some("amulet"),
        "accessory.belt" => Some("belt"),
        // Jewels
        c if c.starts_with("jewel") => Some("jewel"),
        _ => None,
    }
}

/// Cache base data in memory and create flattened names list for matching
fn cache_base_data(data: BaseData) -> Result<(), String> {
    // Create flattened list of base names for magic item extraction
    // Filter out gems (per C# logic: !result.Id.StartWith("Gems"))
    let names: Vec<String> = data
        .result
        .iter()
        .flat_map(|r| r.data.iter())
        .filter(|entry| !entry.id.starts_with("Gems"))
        .filter(|entry| !entry.name.is_empty())
        .map(|entry| entry.name.clone())
        .collect();

    // Create (name, category) pairs for search — include all entries, derive category from path
    let search_data: Vec<(String, String)> = data
        .result
        .iter()
        .flat_map(|r| r.data.iter())
        .filter(|entry| !entry.name.is_empty() && entry.name.chars().any(|c| c.is_alphanumeric()))
        .map(|entry| {
            let category = derive_category_from_path(&entry.inherits_from);
            (entry.name.clone(), category)
        })
        .collect();

    // Build base name → item tag map for tier detection
    let mut tag_map: HashMap<String, String> = HashMap::new();
    for result in &data.result {
        for entry in &result.data {
            if entry.name.is_empty() { continue; }
            let category = derive_category_from_path(&entry.inherits_from);
            if let Some(tag) = category_to_item_tag(&category) {
                tag_map.insert(entry.name.to_lowercase(), tag.to_string());
            }
        }
    }
    println!("[BaseService] Built item tag map: {} entries", tag_map.len());

    // Store all caches
    {
        let mut guard = BASE_DATA.write().map_err(|e| e.to_string())?;
        *guard = Some(data);
    }
    {
        let mut guard = BASE_NAMES.write().map_err(|e| e.to_string())?;
        *guard = names;
    }
    {
        let mut guard = BASE_SEARCH_DATA.write().map_err(|e| e.to_string())?;
        *guard = search_data;
    }
    {
        let mut guard = BASE_TAG_MAP.write().map_err(|e| e.to_string())?;
        *guard = tag_map;
    }

    Ok(())
}

/// Fuzzy search base type entries by name.
///
/// - `query`: words to match (all must appear in the base name, any order)
/// - `category_filter`: if non-empty, only return entries where category starts with this value
/// - `_is_poe2`: reserved for future PoE1/PoE2 data separation
/// - `limit`: max results to return
pub fn search_base_entries(
    query: &str,
    category_filter: &str,
    _is_poe2: bool,
    limit: usize,
) -> Vec<BaseSearchResult> {
    let guard = match BASE_SEARCH_DATA.read() {
        Ok(g) => g,
        Err(_) => return Vec::new(),
    };

    if guard.is_empty() {
        return Vec::new();
    }

    let query_lower = query.trim().to_lowercase();
    let words: Vec<&str> = if query_lower.is_empty() {
        vec![]
    } else {
        query_lower.split_whitespace().collect()
    };

    // Score: 0 = exact match, 1 = starts with query, 2 = all words present
    let mut scored: Vec<(i32, String, String)> = guard
        .iter()
        .filter(|(name, category)| {
            // Category filter: if set, category must start with filter value
            if !category_filter.is_empty() && !category.starts_with(category_filter) {
                return false;
            }
            // Text filter: all query words must appear in the name
            if words.is_empty() {
                return true;
            }
            let name_lower = name.to_lowercase();
            words.iter().all(|w| name_lower.contains(w))
        })
        .map(|(name, category)| {
            let name_lower = name.to_lowercase();
            let score = if name_lower == query_lower {
                0
            } else if name_lower.starts_with(&query_lower) {
                1
            } else {
                2
            };
            (score, name.clone(), category.clone())
        })
        .collect();

    // Sort: by score ascending, then alphabetically
    scored.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));

    scored
        .into_iter()
        .take(limit)
        .map(|(_, name, category)| BaseSearchResult { name, category })
        .collect()
}

/// Look up the StatTiers item tag for a base type name.
/// Uses Bases.json data for accurate item class detection.
/// Example: "Royal Skean" → Some("dagger")
pub fn get_item_tag(base_name: &str) -> Option<String> {
    let guard = BASE_TAG_MAP.read().ok()?;
    guard.get(&base_name.to_lowercase()).cloned()
}

/// Get all base names for matching magic items
pub fn get_all_base_names() -> Option<Vec<String>> {
    BASE_NAMES.read().ok().map(|g| g.clone())
}

/// Find base entry by name
#[allow(dead_code)]
pub fn find_base_by_name(name: &str) -> Option<BaseEntry> {
    BASE_DATA.read().ok().and_then(|guard| {
        guard.as_ref().and_then(|data| {
            data.result
                .iter()
                .flat_map(|r| r.data.iter())
                .find(|e| e.name == name)
                .cloned()
        })
    })
}

/// Extract base type from a magic item name by finding the longest matching base name
/// Example: "Breach Ring of Archaeology" -> "Breach Ring"
///
/// This ports the C# logic from ItemData.cs:
/// ```csharp
/// var matchingNames = _dm.Bases.Where(result => result.Name.Length > 0
///      && Type.Contain(result.Name) && !result.Id.StartWith("Gems"))
///     .Select(result => result.Name);
/// if (matchingNames.Any())
/// {
///     string longestName = matchingNames.OrderByDescending(name => name.Length).First();
///     Type = longestName;
/// }
/// ```
pub fn extract_base_type_from_magic_name(magic_name: &str) -> Option<String> {
    let base_names = get_all_base_names()?;

    base_names
        .iter()
        .filter(|base| magic_name.contains(base.as_str()))
        .max_by_key(|base| base.len())
        .cloned()
}

/// Clear cached base data (for testing)
#[allow(dead_code)]
pub fn clear_cache() {
    if let Ok(mut guard) = BASE_DATA.write() {
        *guard = None;
    }
    if let Ok(mut guard) = BASE_NAMES.write() {
        guard.clear();
    }
    if let Ok(mut guard) = BASE_SEARCH_DATA.write() {
        guard.clear();
    }
    if let Ok(mut guard) = BASE_TAG_MAP.write() {
        guard.clear();
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_extract_base_type() {
        // Mock some base names
        let base_names = vec![
            "Ring".to_string(),
            "Breach Ring".to_string(),
            "Sapphire Ring".to_string(),
            "Leather Boots".to_string(),
            "Boots".to_string(),
        ];

        // Test extraction (manual version since we can't load real data in tests)
        let magic_name = "Breach Ring of Archaeology";
        let result = base_names
            .iter()
            .filter(|base| magic_name.contains(base.as_str()))
            .max_by_key(|base| base.len())
            .cloned();

        assert_eq!(result, Some("Breach Ring".to_string()));

        // Test "Sapphire Ring of the Wise"
        let magic_name2 = "Sapphire Ring of the Wise";
        let result2 = base_names
            .iter()
            .filter(|base| magic_name2.contains(base.as_str()))
            .max_by_key(|base| base.len())
            .cloned();

        assert_eq!(result2, Some("Sapphire Ring".to_string()));

        // Test boots
        let magic_name3 = "Superior Leather Boots of the Sands";
        let result3 = base_names
            .iter()
            .filter(|base| magic_name3.contains(base.as_str()))
            .max_by_key(|base| base.len())
            .cloned();

        assert_eq!(result3, Some("Leather Boots".to_string()));
    }

    #[test]
    fn test_derive_category_from_path() {
        assert_eq!(
            derive_category_from_path("Metadata/Items/Rings/Ring"),
            "accessory.ring"
        );
        assert_eq!(
            derive_category_from_path("Metadata/Items/Armours/Helmets/Helmet"),
            "armour.helmet"
        );
        assert_eq!(
            derive_category_from_path("Metadata/Items/Armours/Boots/Boot"),
            "armour.boots"
        );
        assert_eq!(
            derive_category_from_path("Metadata/Items/Weapons/OneHandWeapons/Wands/Wand"),
            "weapon.wand"
        );
        assert_eq!(
            derive_category_from_path("Metadata/Items/Unknown/Thing"),
            ""
        );
    }
}
