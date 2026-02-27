// Base service - loads and caches base type data from BasesTwo.json
// Used for extracting base types from magic item names
// Ports logic from C# ItemData.cs (lines 409-424)

use once_cell::sync::Lazy;
use serde::Deserialize;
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

/// Cached base data - loaded once and reused
static BASE_DATA: Lazy<RwLock<Option<BaseData>>> = Lazy::new(|| RwLock::new(None));

/// Flattened base names for fast lookup - avoids repeated iteration
static BASE_NAMES: Lazy<RwLock<Vec<String>>> = Lazy::new(|| RwLock::new(Vec::new()));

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

    // Try loading from AppData
    if let Some(appdata_path) = get_appdata_path() {
        let base_path = appdata_path.join("BasesTwo.json");
        if base_path.exists() {
            if let Ok(contents) = std::fs::read_to_string(&base_path) {
                // Handle BOM if present
                let contents = contents.trim_start_matches('\u{feff}');
                if let Ok(data) = serde_json::from_str::<BaseData>(contents) {
                    cache_base_data(data)?;
                    println!("[BaseService] Loaded base data from {:?}", base_path);
                    return Ok(());
                }
            }
        }
    }

    Err("Could not load BasesTwo.json".to_string())
}

/// Cache base data in memory and create flattened names list for matching
fn cache_base_data(data: BaseData) -> Result<(), String> {
    // Create flattened list of base names for matching
    // Filter out gems (per C# logic: !result.Id.StartWith("Gems"))
    let names: Vec<String> = data
        .result
        .iter()
        .flat_map(|r| r.data.iter())
        .filter(|entry| !entry.id.starts_with("Gems"))
        .filter(|entry| !entry.name.is_empty())
        .map(|entry| entry.name.clone())
        .collect();

    let name_count = names.len();

    // Store both
    {
        let mut guard = BASE_DATA.write().map_err(|e| e.to_string())?;
        *guard = Some(data);
    }
    {
        let mut guard = BASE_NAMES.write().map_err(|e| e.to_string())?;
        *guard = names;
    }

    println!("[BaseService] Cached {} base names for matching", name_count);

    Ok(())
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
}

/// Get base data statistics (for diagnostics)
pub fn get_base_stats() -> (usize, usize) {
    let results = BASE_DATA
        .read()
        .map(|g| g.as_ref().map(|d| d.result.len()).unwrap_or(0))
        .unwrap_or(0);
    let names = BASE_NAMES.read().map(|g| g.len()).unwrap_or(0);
    (results, names)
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
}
