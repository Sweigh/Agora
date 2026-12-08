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

/// The saved league, if one is saved (an empty value counts as none)
fn saved_league(is_poe2: bool) -> Option<String> {
    config_service::get_selected_league(is_poe2).filter(|l| !l.is_empty())
}

/// The permanent league that takes over from a league GGG no longer lists: hardcore
/// stays hardcore, Ruthless stays Ruthless (`HC Forbidden Rites` → `Hardcore`,
/// `HCRuthlessCovens` → `HardcoreRuthless`), then Standard, then the first listed.
fn fallback_league(ended: &str, leagues: &[LeagueResult]) -> Option<String> {
    let hardcore = ended.starts_with("HC") || ended.to_ascii_lowercase().contains("hardcore");
    let ruthless = ended.to_ascii_lowercase().contains("ruthless");
    let wanted = match (hardcore, ruthless) {
        (true, true) => "HardcoreRuthless",
        (false, true) => "Ruthless",
        (true, false) => "Hardcore",
        (false, false) => "Standard",
    };
    [wanted, "Standard"]
        .into_iter()
        .find(|id| leagues.iter().any(|l| l.id == *id))
        .map(str::to_string)
        .or_else(|| leagues.first().map(|l| l.id.clone()))
}

/// The league to use for a game version, without changing the saved choice:
/// 1. the saved league, while GGG still lists it (or when no list could be loaded);
/// 2. once it has ended, the permanent league that takes over (`fallback_league`);
/// 3. with nothing saved, the first listed league (typically the current temp league);
/// 4. "Standard".
pub fn get_default_league(is_poe2: bool) -> String {
    let saved = saved_league(is_poe2);
    let leagues = match load_league_data(is_poe2) {
        Ok(data) => data,
        Err(_) => return saved.unwrap_or_else(|| "Standard".to_string()),
    };
    match saved {
        Some(saved) if leagues.result.iter().any(|l| l.id == saved) => Some(saved),
        Some(saved) => fallback_league(&saved, &leagues.result),
        None => leagues.result.first().map(|l| l.id.clone()),
    }
    .unwrap_or_else(|| "Standard".to_string())
}

/// A saved league that had ended, and the league saved in its place
#[derive(Debug, Clone, PartialEq)]
pub struct EndedLeague {
    pub ended: String,
    pub now: String,
}

/// After a successful league refresh: if the saved league is no longer listed (the
/// league ended), save the league that takes over and report the change. Call only
/// with a freshly downloaded list, so a stale or failed one never changes the choice.
pub fn retire_ended_league(is_poe2: bool) -> Option<EndedLeague> {
    let saved = saved_league(is_poe2)?;
    let leagues = load_league_data(is_poe2).ok()?;
    if leagues.result.iter().any(|l| l.id == saved) {
        return None;
    }
    let next = fallback_league(&saved, &leagues.result)?;
    match config_service::set_selected_league(&next, is_poe2) {
        Ok(()) => log_to_file(&format!("League '{}' ended: saved '{}' in its place", saved, next)),
        Err(e) => log_to_file(&format!("League '{}' ended, but saving '{}' failed: {}", saved, next, e)),
    }
    let now = leagues.result.iter().find(|l| l.id == next).map(|l| l.text.clone()).unwrap_or(next);
    Some(EndedLeague { ended: saved, now })
}

/// How many league ids `LeagueWatch::known` keeps (oldest dropped first)
const KNOWN_LEAGUES_KEPT: usize = 200;

/// The watch after a fresh download listing `listed`, and the ids that are new.
/// The first download only records what's there: nothing is new on a first run.
/// A pending league GGG no longer lists is dropped (it ended unanswered).
fn watch_after(prev: Option<&config_service::LeagueWatch>, listed: &[String]) -> (config_service::LeagueWatch, Vec<String>) {
    let Some(prev) = prev else {
        return (config_service::LeagueWatch { known: listed.to_vec(), pending: Vec::new() }, Vec::new());
    };
    let new: Vec<String> = listed.iter().filter(|id| !prev.known.contains(id)).cloned().collect();
    let mut known = prev.known.clone();
    known.extend(new.iter().cloned());
    if known.len() > KNOWN_LEAGUES_KEPT {
        known.drain(..known.len() - KNOWN_LEAGUES_KEPT);
    }
    let mut pending: Vec<String> = prev.pending.iter().filter(|id| listed.contains(id)).cloned().collect();
    pending.extend(new.iter().filter(|id| !pending.contains(id)).cloned().collect::<Vec<_>>());
    (config_service::LeagueWatch { known, pending }, new)
}

/// The listed leagues among `ids`, in GGG's order, with their display text
fn listed_leagues(ids: &[String], leagues: &[LeagueResult]) -> Vec<LeagueResult> {
    leagues.iter().filter(|l| ids.contains(&l.id)).cloned().collect()
}

/// After a successful league refresh: record the leagues GGG lists and return the
/// ones never seen before (they're also kept as pending, for the window to offer).
/// Call only with a freshly downloaded list.
pub fn note_new_leagues(is_poe2: bool) -> Vec<LeagueResult> {
    let Ok(leagues) = load_league_data(is_poe2) else { return Vec::new() };
    let listed: Vec<String> = leagues.result.iter().map(|l| l.id.clone()).collect();
    let new = config_service::update_league_watch(is_poe2, |watch| {
        let (next, new) = watch_after(watch.as_ref(), &listed);
        *watch = Some(next);
        new
    });
    match new {
        Ok(new) => {
            if !new.is_empty() {
                log_to_file(&format!("New leagues: {}", new.join(", ")));
            }
            listed_leagues(&new, &leagues.result)
        }
        Err(e) => {
            log_to_file(&format!("Couldn't record the league list: {}", e));
            Vec::new()
        }
    }
}

/// New leagues the user hasn't answered yet (picked one or dismissed), still listed
pub fn get_new_leagues(is_poe2: bool) -> Vec<LeagueResult> {
    let pending = config_service::get_league_watch(is_poe2).map(|w| w.pending).unwrap_or_default();
    if pending.is_empty() {
        return Vec::new();
    }
    load_league_data(is_poe2).map(|l| listed_leagues(&pending, &l.result)).unwrap_or_default()
}

/// The user answered the new-league offer (picked a league or dismissed it)
pub fn dismiss_new_leagues(is_poe2: bool) -> Result<(), String> {
    config_service::update_league_watch(is_poe2, |watch| {
        if let Some(w) = watch {
            w.pending.clear();
        }
    })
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

    fn leagues(ids: &[&str]) -> Vec<LeagueResult> {
        ids.iter().map(|id| LeagueResult { id: id.to_string(), text: id.to_string() }).collect()
    }

    #[test]
    fn test_fallback_league_keeps_the_kind_of_league() {
        let poe2 = leagues(&["Standard", "Hardcore"]);
        assert_eq!(fallback_league("Forbidden Rites", &poe2).as_deref(), Some("Standard"));
        assert_eq!(fallback_league("HC Forbidden Rites", &poe2).as_deref(), Some("Hardcore"));

        let poe1 = leagues(&["Covens", "Standard", "Hardcore", "Ruthless", "HardcoreRuthless"]);
        assert_eq!(fallback_league("Mercenaries", &poe1).as_deref(), Some("Standard"));
        assert_eq!(fallback_league("HardcoreMercenaries", &poe1).as_deref(), Some("Hardcore"));
        assert_eq!(fallback_league("RuthlessMercenaries", &poe1).as_deref(), Some("Ruthless"));
        assert_eq!(fallback_league("HCRuthlessMercenaries", &poe1).as_deref(), Some("HardcoreRuthless"));
    }

    #[test]
    fn test_fallback_league_when_the_permanent_one_is_missing() {
        // No Ruthless leagues listed: Standard, not the first (temp) league
        assert_eq!(fallback_league("RuthlessX", &leagues(&["Covens", "Standard"])).as_deref(), Some("Standard"));
        // No Standard either: the first listed
        assert_eq!(fallback_league("X", &leagues(&["Covens"])).as_deref(), Some("Covens"));
        assert_eq!(fallback_league("X", &[]), None);
    }

    fn ids(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn test_first_download_announces_nothing() {
        let (watch, new) = watch_after(None, &ids(&["Forbidden Rites", "Standard", "Hardcore"]));
        assert!(new.is_empty());
        assert_eq!(watch.known, ids(&["Forbidden Rites", "Standard", "Hardcore"]));
        assert!(watch.pending.is_empty());
    }

    #[test]
    fn test_new_leagues_are_found_once_and_kept_until_answered() {
        let start = config_service::LeagueWatch { known: ids(&["Forbidden Rites", "HC Forbidden Rites", "Standard", "Hardcore"]), pending: vec![] };
        // Between leagues: nothing new
        let (between, new) = watch_after(Some(&start), &ids(&["Standard", "Hardcore"]));
        assert!(new.is_empty());
        // Launch day: two new leagues, in GGG's order
        let (launch, new) = watch_after(Some(&between), &ids(&["Vaal", "HC Vaal", "Standard", "Hardcore"]));
        assert_eq!(new, ids(&["Vaal", "HC Vaal"]));
        assert_eq!(launch.pending, ids(&["Vaal", "HC Vaal"]));
        // Next start, not answered yet: still pending, not new again
        let (later, new) = watch_after(Some(&launch), &ids(&["Vaal", "HC Vaal", "Standard", "Hardcore"]));
        assert!(new.is_empty());
        assert_eq!(later.pending, ids(&["Vaal", "HC Vaal"]));
        // A league missing from one download isn't announced when it comes back
        let (gap, _) = watch_after(Some(&later), &ids(&["Standard", "Hardcore"]));
        assert!(gap.pending.is_empty(), "pending leagues GGG no longer lists are dropped");
        let (_, new) = watch_after(Some(&gap), &ids(&["Vaal", "HC Vaal", "Standard", "Hardcore"]));
        assert!(new.is_empty());
    }

    #[test]
    fn test_known_leagues_are_capped() {
        let prev = config_service::LeagueWatch { known: (0..KNOWN_LEAGUES_KEPT).map(|i| format!("L{}", i)).collect(), pending: vec![] };
        let (watch, new) = watch_after(Some(&prev), &ids(&["Next"]));
        assert_eq!(new, ids(&["Next"]));
        assert_eq!(watch.known.len(), KNOWN_LEAGUES_KEPT);
        assert_eq!(watch.known.last().map(String::as_str), Some("Next"));
        assert_eq!(watch.known.first().map(String::as_str), Some("L1"));
    }

    #[test]
    fn test_format_league_for_api() {
        assert_eq!(format_league_for_api("Standard", true), "poe2/Standard");
        assert_eq!(format_league_for_api("Hardcore", true), "poe2/Hardcore");
        assert_eq!(format_league_for_api("Standard", false), "Standard");
        assert_eq!(format_league_for_api("Hardcore", false), "Hardcore");
    }
}
