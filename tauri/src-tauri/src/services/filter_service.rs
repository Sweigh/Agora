// Filter service - loads and caches the trade API filter database
// Ports DataManagerService.cs filter loading logic

use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::RwLock;

/// Filter database - contains all mod filter entries organized by category
/// Structure matches the PoE Trade API /api/trade2/data/stats response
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

/// Cached filter data - loaded once and reused
static FILTER_DATA: Lazy<RwLock<Option<FilterData>>> = Lazy::new(|| RwLock::new(None));

/// Flattened filter entries for fast lookup - avoids repeated iteration over categories
static FLAT_ENTRIES: Lazy<RwLock<Vec<FilterResultEntrie>>> = Lazy::new(|| RwLock::new(Vec::new()));

/// Get the AppData path for Agora data files
/// Returns: %APPDATA%\Agora\Data\
fn get_appdata_path() -> Option<PathBuf> {
    dirs::config_dir().map(|p| p.join("Agora").join("Data"))
}

/// Load filter database from file or API
/// Priority:
/// 1. %APPDATA%\Agora\Data\FiltersTwo.json (matches C# Agora)
/// 2. Download from API and cache
pub async fn load_filter_data() -> Result<FilterData, String> {
    // Check if already loaded
    {
        let guard = FILTER_DATA.read().map_err(|e| e.to_string())?;
        if let Some(ref data) = *guard {
            return Ok(data.clone());
        }
    }

    // Try loading from AppData first (matches C# Agora behavior)
    if let Some(appdata_path) = get_appdata_path() {
        let filter_path = appdata_path.join("FiltersTwo.json");
        if filter_path.exists() {
            if let Ok(contents) = std::fs::read_to_string(&filter_path) {
                if let Ok(data) = serde_json::from_str::<FilterData>(&contents) {
                    // Cache it
                    cache_filter_data(data.clone())?;
                    return Ok(data);
                }
            }
        }
    }

    // Download from API
    download_filter_data().await
}

/// Download filter database from PoE Trade API
async fn download_filter_data() -> Result<FilterData, String> {
    let url = "https://www.pathofexile.com/api/trade2/data/stats";

    let client = reqwest::Client::new();
    let response = client
        .get(url)
        .header("User-Agent", "AgoraTauri/0.1")
        .send()
        .await
        .map_err(|e| format!("Failed to fetch filter data: {}", e))?;

    if !response.status().is_success() {
        return Err(format!("API returned status: {}", response.status()));
    }

    let data: FilterData = response
        .json()
        .await
        .map_err(|e| format!("Failed to parse filter data: {}", e))?;

    // Save to AppData for future use
    if let Some(appdata_path) = get_appdata_path() {
        let _ = std::fs::create_dir_all(&appdata_path);
        let filter_path = appdata_path.join("FiltersTwo.json");
        if let Ok(json) = serde_json::to_string_pretty(&data) {
            let _ = std::fs::write(filter_path, json);
        }
    }

    // Cache it
    cache_filter_data(data.clone())?;

    Ok(data)
}

/// Cache filter data in memory and create flattened entries list
fn cache_filter_data(data: FilterData) -> Result<(), String> {
    // Create flattened entries for fast lookup
    let flat: Vec<FilterResultEntrie> = data
        .result
        .iter()
        .flat_map(|r| r.entries.clone())
        .collect();

    // Store both
    {
        let mut guard = FILTER_DATA.write().map_err(|e| e.to_string())?;
        *guard = Some(data);
    }
    {
        let mut guard = FLAT_ENTRIES.write().map_err(|e| e.to_string())?;
        *guard = flat;
    }

    Ok(())
}

/// Get cached filter data (returns None if not loaded yet)
pub fn get_cached_filter_data() -> Option<FilterData> {
    FILTER_DATA.read().ok().and_then(|g| g.clone())
}

/// Get flattened filter entries for matching
pub fn get_flat_entries() -> Vec<FilterResultEntrie> {
    FLAT_ENTRIES
        .read()
        .map(|g| g.clone())
        .unwrap_or_default()
}

/// Find filter entry by ID
pub fn find_entry_by_id(id: &str) -> Option<FilterResultEntrie> {
    FLAT_ENTRIES.read().ok().and_then(|entries| {
        entries.iter().find(|e| e.id == id).cloned()
    })
}

/// Find filter entries by category label (e.g., "Explicit", "Implicit")
pub fn find_entries_by_label(label: &str) -> Vec<FilterResultEntrie> {
    FILTER_DATA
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

/// Clear cached filter data (for testing or when reloading)
pub fn clear_cache() {
    if let Ok(mut guard) = FILTER_DATA.write() {
        *guard = None;
    }
    if let Ok(mut guard) = FLAT_ENTRIES.write() {
        guard.clear();
    }
}

/// Refresh filter data from the PoE Trade API
/// This always downloads fresh data, ignoring any cached version
/// Called during startup to ensure we have the latest filter database
pub async fn refresh_filter_data() -> Result<(), String> {
    // Clear existing cache first
    clear_cache();

    // Download fresh data from API
    download_filter_data().await?;

    let (categories, entries) = get_filter_stats();
    println!(
        "[FilterService] Refreshed filter data: {} categories, {} entries",
        categories, entries
    );

    Ok(())
}

/// Get filter statistics (for diagnostics)
pub fn get_filter_stats() -> (usize, usize) {
    let categories = FILTER_DATA
        .read()
        .map(|g| g.as_ref().map(|d| d.result.len()).unwrap_or(0))
        .unwrap_or(0);
    let entries = FLAT_ENTRIES.read().map(|g| g.len()).unwrap_or(0);
    (categories, entries)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_appdata_path() {
        let path = get_appdata_path();
        assert!(path.is_some());
        let p = path.unwrap();
        assert!(p.to_string_lossy().contains("Agora"));
    }

    #[test]
    fn test_cache_operations() {
        clear_cache();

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

        cache_filter_data(data).unwrap();

        let (categories, entries) = get_filter_stats();
        assert_eq!(categories, 1);
        assert_eq!(entries, 1);

        let flat = get_flat_entries();
        assert_eq!(flat.len(), 1);
        assert_eq!(flat[0].id, "explicit.stat_123");

        clear_cache();
    }
}
