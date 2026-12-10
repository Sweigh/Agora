// Mod tier data service - loads tier ranges from ModTiersTwo.json / ModTiers.json
// Provides lookup by mod name (from Advanced Mod Descriptions) to get full tier range data

use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::RwLock;

/// Root structure of the ModTiers JSON file
#[derive(Debug, Clone, Deserialize)]
pub struct ModTierData {
    #[allow(dead_code)]
    pub game_version: Option<String>,
    #[allow(dead_code)]
    pub generated_at: Option<String>,
    pub mod_tiers: HashMap<String, ModTierGroup>,
}

/// A group of tiers for a mod family (e.g., all tiers of "+# to Strength")
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModTierGroup {
    /// Minimum stat values across all tiers (one per stat position)
    pub absolute_stat_min: Vec<i32>,
    /// Maximum stat values across all tiers (one per stat position)
    pub absolute_stat_max: Vec<i32>,
    /// All tiers sorted by tier number (T1 = best)
    pub tiers: Vec<ModTierEntry>,
}

/// A single tier entry within a mod group
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModTierEntry {
    /// Tier number (1 = highest/best)
    pub tier: u32,
    /// Affix display name (e.g., "Tyrannical")
    pub name: String,
    /// Required item level for this tier
    pub level: i32,
    /// Minimum stat values for this tier (one per stat position)
    pub stat_min: Vec<i32>,
    /// Maximum stat values for this tier (one per stat position)
    pub stat_max: Vec<i32>,
}

// Separate caches for PoE1 and PoE2 (pub for stat_tier_service access)
pub static TIER_DATA_POE1: Lazy<RwLock<HashMap<String, ModTierGroup>>> =
    Lazy::new(|| RwLock::new(HashMap::new()));
pub static TIER_DATA_POE2: Lazy<RwLock<HashMap<String, ModTierGroup>>> =
    Lazy::new(|| RwLock::new(HashMap::new()));

fn get_cache(is_poe2: bool) -> &'static RwLock<HashMap<String, ModTierGroup>> {
    if is_poe2 {
        &TIER_DATA_POE2
    } else {
        &TIER_DATA_POE1
    }
}

fn get_appdata_path() -> Option<PathBuf> {
    dirs::config_dir().map(|p| p.join("Agora").join("Data"))
}

fn get_filename(is_poe2: bool) -> &'static str {
    if is_poe2 {
        "ModTiersTwo.json"
    } else {
        "ModTiers.json"
    }
}

/// Load tier data from the JSON file in AppData.
/// Returns the number of entries loaded.
pub fn load_tier_data(is_poe2: bool) -> Result<usize, String> {
    // Check if already loaded
    {
        let guard = get_cache(is_poe2).read().map_err(|e| format!("Lock error: {}", e))?;
        if !guard.is_empty() {
            return Ok(guard.len());
        }
    }
    read_and_store(is_poe2)
}

/// Read the tier file again after the game data was regenerated: the new table
/// replaces the old one only once it has been read and parsed (lookups never see
/// an empty table; a bad file keeps the old one).
pub fn reload_tier_data(is_poe2: bool) -> Result<usize, String> {
    read_and_store(is_poe2)
}

fn read_and_store(is_poe2: bool) -> Result<usize, String> {
    let cache = get_cache(is_poe2);
    let game_label = if is_poe2 { "PoE2" } else { "PoE1" };

    let appdata_path = get_appdata_path()
        .ok_or_else(|| format!("[ModTierService] Cannot find AppData path for {}", game_label))?;

    let file_path = appdata_path.join(get_filename(is_poe2));
    if !file_path.exists() {
        return Err(format!(
            "[ModTierService] {} not found at {:?}",
            get_filename(is_poe2),
            file_path
        ));
    }

    let contents = std::fs::read_to_string(&file_path)
        .map_err(|e| format!("[ModTierService] Failed to read {:?}: {}", file_path, e))?;

    // Strip BOM if present
    let contents = contents.trim_start_matches('\u{feff}');

    let data: ModTierData = serde_json::from_str(contents)
        .map_err(|e| format!("[ModTierService] Failed to parse {}: {}", get_filename(is_poe2), e))?;

    let count = data.mod_tiers.len();

    // Store in cache (keys are already lowercase from the C# generator)
    let mut guard = cache.write().map_err(|e| format!("Lock error: {}", e))?;
    *guard = data.mod_tiers;

    println!(
        "[ModTierService] Loaded {} {} mod tier entries from {:?}",
        count, game_label, file_path
    );

    Ok(count)
}

/// Look up tier data for a mod by its affix name (e.g., "Tyrannical", "of the Brute").
/// The name comes from the clipboard's Advanced Mod Descriptions.
/// Returns None if no tier data is found for this mod name.
pub fn get_tier_group(mod_name: &str, is_poe2: bool) -> Option<ModTierGroup> {
    let cache = get_cache(is_poe2);
    let guard = cache.read().ok()?;
    guard.get(&mod_name.to_lowercase()).cloned()
}

/// Find all unique tier groups that contain a tier with the given name.
/// Used as fallback when the primary HashMap lookup returns the wrong group
/// due to name collisions (multiple mod families sharing the same affix name).
pub fn find_groups_with_tier_name(tier_name: &str, is_poe2: bool) -> Vec<ModTierGroup> {
    let cache = get_cache(is_poe2);
    if let Ok(guard) = cache.read() {
        let mut seen = HashSet::new();
        let mut results = Vec::new();
        for group in guard.values() {
            if group.tiers.iter().any(|t| t.name.eq_ignore_ascii_case(tier_name)) {
                // Dedup: same group appears under multiple keys in the HashMap
                let id = (
                    group.tiers.first().map(|t| t.name.clone()).unwrap_or_default(),
                    group.tiers.len(),
                );
                if seen.insert(id) {
                    results.push(group.clone());
                }
            }
        }
        results
    } else {
        vec![]
    }
}
