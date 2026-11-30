// League service - loads and manages league data for trade searches
// Loads from %APPDATA%\Agora\Data\LeaguesTwo.json (PoE2) or Leagues.json (PoE1)

use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::RwLock;
use std::fs;

/// Log to file for debugging (since we can't see console in production).
/// Size-capped: `get_leagues` logs on every call, so an uncapped file grew forever.
fn log_to_file(message: &str) {
    if cfg!(test) {
        return;
    }
    if let Some(appdata) = dirs::config_dir() {
        let log_path = appdata.join("Agora").join("league_debug.txt");
        super::fs_util::append_capped_log(&log_path, message);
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
#[allow(dead_code)]
pub fn get_cached_leagues(is_poe2: bool) -> Option<LeagueData> {
    let cache = if is_poe2 { &LEAGUE_DATA_POE2 } else { &LEAGUE_DATA_POE1 };
    cache.read().ok().and_then(|guard| guard.clone())
}

/// Get the list of league results for a game version
pub fn get_leagues(is_poe2: bool) -> Result<Vec<LeagueResult>, String> {
    log_to_file(&format!("get_leagues called with is_poe2={}", is_poe2));
    let data = load_league_data(is_poe2)?;

    // Deduplicate by ID - the PoE1 API returns leagues for multiple
    // platform realms (pc, xbox, sony) with identical id/text
    let mut seen = HashSet::new();
    let deduped: Vec<LeagueResult> = data.result
        .into_iter()
        .filter(|league| seen.insert(league.id.clone()))
        .collect();

    log_to_file(&format!("get_leagues returning {} leagues for {}", deduped.len(), if is_poe2 { "PoE2" } else { "PoE1" }));
    for league in &deduped {
        log_to_file(&format!("  Returning league: id='{}', text='{}'", league.id, league.text));
    }
    Ok(deduped)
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
#[allow(dead_code)]
pub fn format_league_for_api(league_id: &str, is_poe2: bool) -> String {
    if is_poe2 {
        format!("poe2/{}", league_id)
    } else {
        league_id.to_string()
    }
}

/// Check if a league ID is valid for a game version
#[allow(dead_code)]
pub fn is_league_valid(league_id: &str, is_poe2: bool) -> bool {
    match load_league_data(is_poe2) {
        Ok(data) => data.result.iter().any(|l| l.id == league_id),
        Err(_) => false,
    }
}

/// Clear cached league data for a game version
fn clear_league_cache(is_poe2: bool) {
    let cache = if is_poe2 { &LEAGUE_DATA_POE2 } else { &LEAGUE_DATA_POE1 };
    if let Ok(mut guard) = cache.write() {
        *guard = None;
    }
}

/// Download league data from the PoE Trade API
async fn download_league_data(is_poe2: bool) -> Result<LeagueData, String> {
    // API URLs:
    // PoE2: https://www.pathofexile.com/api/trade2/data/leagues
    // PoE1: https://www.pathofexile.com/api/trade/data/leagues
    let url = if is_poe2 {
        "https://www.pathofexile.com/api/trade2/data/leagues"
    } else {
        "https://www.pathofexile.com/api/trade/data/leagues"
    };

    log_to_file(&format!("Downloading league data from: {}", url));

    let response = super::http::client()
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Failed to fetch league data: {}", e))?;

    if !response.status().is_success() {
        let status = response.status();
        return Err(format!("API returned status: {}", status));
    }

    let body = response
        .text()
        .await
        .map_err(|e| format!("Failed to read league data: {}", e))?;
    // Validate before anything touches the disk cache
    let raw_data = parse_league_response(&body)?;

    log_to_file(&format!("Downloaded {} leagues from API (before dedup)", raw_data.result.len()));

    // Deduplicate by ID - the PoE1 API returns leagues for multiple
    // platform realms (pc, xbox, sony) with identical id/text
    let mut seen = HashSet::new();
    let deduped: Vec<LeagueResult> = raw_data.result
        .into_iter()
        .filter(|league| seen.insert(league.id.clone()))
        .collect();
    let data = LeagueData { result: deduped };

    log_to_file(&format!("After dedup: {} unique leagues", data.result.len()));

    // Save to AppData for future use (atomic: a crash mid-write keeps the old file)
    if let Some(appdata) = get_appdata_path() {
        let filename = get_league_filename(is_poe2);
        let path = appdata.join(filename);
        if let Ok(json) = serde_json::to_string_pretty(&data) {
            match super::fs_util::write_atomic(&path, json.as_bytes()) {
                Ok(_) => log_to_file(&format!("Saved league data to: {:?}", path)),
                Err(e) => log_to_file(&format!("Failed to save league data: {}", e)),
            }
        }
    }

    // Cache it
    let cache = if is_poe2 { &LEAGUE_DATA_POE2 } else { &LEAGUE_DATA_POE1 };
    if let Ok(mut guard) = cache.write() {
        *guard = Some(data.clone());
    }

    Ok(data)
}

/// Parse and validate a leagues API response. An empty list, or a 200 whose body
/// is HTML/maintenance text, is rejected so it never replaces a good disk cache.
fn parse_league_response(body: &str) -> Result<LeagueData, String> {
    let data: LeagueData = serde_json::from_str(body.trim_start_matches('\u{feff}'))
        .map_err(|e| format!("Failed to parse league data: {}", e))?;
    if data.result.is_empty() {
        return Err("League API returned an empty league list".to_string());
    }
    Ok(data)
}

/// Refresh league data from the PoE Trade API
/// This always downloads fresh data, ignoring any cached version
/// Called during startup to ensure we have the latest league list
pub async fn refresh_leagues(is_poe2: bool) -> Result<(), String> {
    // Clear existing cache first. On failure the next get_leagues() call lazily
    // reloads the untouched disk cache.
    clear_league_cache(is_poe2);

    // Download fresh data from API
    let data = download_league_data(is_poe2).await?;

    println!(
        "[LeagueService] Refreshed {} league data: {} leagues",
        if is_poe2 { "PoE2" } else { "PoE1" },
        data.result.len()
    );

    Ok(())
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
    fn test_parse_league_response_rejects_bad_bodies() {
        assert!(parse_league_response("<html>maintenance</html>").is_err());
        assert!(parse_league_response(r#"{"result":[]}"#).is_err());
        let body = format!("\u{feff}{}", r#"{"result":[{"id":"Standard","text":"Standard"}]}"#);
        assert_eq!(parse_league_response(&body).unwrap().result.len(), 1);
    }

    #[test]
    fn test_format_league_for_api() {
        assert_eq!(format_league_for_api("Standard", true), "poe2/Standard");
        assert_eq!(format_league_for_api("Hardcore", true), "poe2/Hardcore");
        assert_eq!(format_league_for_api("Standard", false), "Standard");
        assert_eq!(format_league_for_api("Hardcore", false), "Hardcore");
    }
}
