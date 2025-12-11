// League service - loads and manages league data for trade searches
// Loads from %APPDATA%\Agora\Data\LeaguesTwo.json (PoE2) or Leagues.json (PoE1)

use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::RwLock;
use std::fs;
use std::io::Write;

/// Log to file for debugging (since we can't see console in production)
fn log_to_file(message: &str) {
    if let Some(appdata) = dirs::config_dir() {
        let log_path = appdata.join("Agora").join("league_debug.txt");
        if let Ok(mut file) = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log_path)
        {
            let _ = writeln!(file, "{}", message);
        }
    }
}

use super::config_service;

/// League result from the API/JSON file
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LeagueResult {
    pub id: String,
    pub text: String,
}

/// League data container matching the JSON structure
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LeagueData {
    pub result: Vec<LeagueResult>,
}

/// Cached league data for PoE1
static LEAGUE_DATA_POE1: Lazy<RwLock<Option<LeagueData>>> = Lazy::new(|| RwLock::new(None));

/// Cached league data for PoE2
static LEAGUE_DATA_POE2: Lazy<RwLock<Option<LeagueData>>> = Lazy::new(|| RwLock::new(None));

/// Get the AppData path for Agora data files
/// Returns: %APPDATA%\Agora\Data\
fn get_appdata_path() -> Option<PathBuf> {
    dirs::config_dir().map(|p| p.join("Agora").join("Data"))
}

/// Get the league file name for a game version
fn get_league_filename(is_poe2: bool) -> &'static str {
    if is_poe2 {
        "LeaguesTwo.json"
    } else {
        "Leagues.json"
    }
}

/// Load league data from disk
fn load_league_data_from_disk(is_poe2: bool) -> Option<LeagueData> {
    let appdata = get_appdata_path()?;
    let filename = get_league_filename(is_poe2);
    let path = appdata.join(filename);

    log_to_file(&format!("Loading league data from: {:?}", path));

    if !path.exists() {
        log_to_file(&format!("ERROR: League file not found: {:?}", path));
        eprintln!("League file not found: {:?}", path);
        return None;
    }

    let contents = match fs::read_to_string(&path) {
        Ok(c) => c,
        Err(e) => {
            log_to_file(&format!("ERROR: Failed to read file: {}", e));
            return None;
        }
    };

    // Log raw content (first 500 chars to avoid huge logs)
    let preview: String = contents.chars().take(500).collect();
    log_to_file(&format!("Raw JSON content (first 500 chars): {}", preview));
    log_to_file(&format!("Content length: {} bytes", contents.len()));

    // Check for BOM and strip it if present
    let clean_contents = contents.trim_start_matches('\u{feff}');
    if clean_contents.len() != contents.len() {
        log_to_file("NOTE: Stripped BOM character from JSON");
    }

    match serde_json::from_str::<LeagueData>(clean_contents) {
        Ok(data) => {
            log_to_file(&format!("SUCCESS: Parsed {} leagues", data.result.len()));
            for league in &data.result {
                log_to_file(&format!("  - League: id='{}', text='{}'", league.id, league.text));
            }
            Some(data)
        }
        Err(e) => {
            log_to_file(&format!("ERROR: JSON parse failed: {}", e));
            None
        }
    }
}

/// Load league data for a game version
/// Loads from AppData and caches for future use
pub fn load_league_data(is_poe2: bool) -> Result<LeagueData, String> {
    let cache = if is_poe2 { &LEAGUE_DATA_POE2 } else { &LEAGUE_DATA_POE1 };

    // Check if already cached
    {
        let guard = cache.read().map_err(|e| e.to_string())?;
        if let Some(ref data) = *guard {
            return Ok(data.clone());
        }
    }

    // Load from disk
    let data = load_league_data_from_disk(is_poe2)
        .ok_or_else(|| format!("Failed to load league data for {}", if is_poe2 { "PoE2" } else { "PoE1" }))?;

    // Cache it
    {
        let mut guard = cache.write().map_err(|e| e.to_string())?;
        *guard = Some(data.clone());
    }

    Ok(data)
}

/// Get cached league data (returns None if not loaded)
pub fn get_cached_leagues(is_poe2: bool) -> Option<LeagueData> {
    let cache = if is_poe2 { &LEAGUE_DATA_POE2 } else { &LEAGUE_DATA_POE1 };
    cache.read().ok().and_then(|guard| guard.clone())
}

/// Get the list of league results for a game version
pub fn get_leagues(is_poe2: bool) -> Result<Vec<LeagueResult>, String> {
    log_to_file(&format!("get_leagues called with is_poe2={}", is_poe2));
    let data = load_league_data(is_poe2)?;
    log_to_file(&format!("get_leagues returning {} leagues for {}", data.result.len(), if is_poe2 { "PoE2" } else { "PoE1" }));
    for league in &data.result {
        log_to_file(&format!("  Returning league: id='{}', text='{}'", league.id, league.text));
    }
    Ok(data.result)
}

/// Get the default league for a game version
/// Priority:
/// 1. Saved preference (if still valid)
/// 2. First league in list (typically the active temp league)
/// 3. "Standard" as ultimate fallback
pub fn get_default_league(is_poe2: bool) -> String {
    // Try to load leagues
    let leagues = match load_league_data(is_poe2) {
        Ok(data) => data,
        Err(_) => return "Standard".to_string(),
    };

    // Check saved preference
    if let Some(saved) = config_service::get_selected_league(is_poe2) {
        // Verify it still exists in the league list
        if leagues.result.iter().any(|l| l.id == saved) {
            return saved;
        }
    }

    // Otherwise use first league (typically the active temp league)
    leagues.result.first()
        .map(|l| l.id.clone())
        .unwrap_or_else(|| "Standard".to_string())
}

/// Format a league ID for the trade API URL
/// PoE2 requires "poe2/" prefix, PoE1 uses league ID directly
pub fn format_league_for_api(league_id: &str, is_poe2: bool) -> String {
    if is_poe2 {
        format!("poe2/{}", league_id)
    } else {
        league_id.to_string()
    }
}

/// Check if a league ID is valid for a game version
pub fn is_league_valid(league_id: &str, is_poe2: bool) -> bool {
    match load_league_data(is_poe2) {
        Ok(data) => data.result.iter().any(|l| l.id == league_id),
        Err(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_league_result_serialization() {
        let json = r#"{"id":"Standard","text":"Standard"}"#;
        let result: LeagueResult = serde_json::from_str(json).unwrap();
        assert_eq!(result.id, "Standard");
        assert_eq!(result.text, "Standard");
    }

    #[test]
    fn test_league_data_serialization() {
        let json = r#"{"result":[{"id":"Standard","text":"Standard"},{"id":"Hardcore","text":"Hardcore"}]}"#;
        let data: LeagueData = serde_json::from_str(json).unwrap();
        assert_eq!(data.result.len(), 2);
        assert_eq!(data.result[0].id, "Standard");
        assert_eq!(data.result[1].id, "Hardcore");
    }

    #[test]
    fn test_format_league_for_api() {
        assert_eq!(format_league_for_api("Standard", true), "poe2/Standard");
        assert_eq!(format_league_for_api("Hardcore", true), "poe2/Hardcore");
        assert_eq!(format_league_for_api("Standard", false), "Standard");
        assert_eq!(format_league_for_api("Hardcore", false), "Hardcore");
    }
}
