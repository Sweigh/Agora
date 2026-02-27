// Hourly price history persistence service
// Stores intra-day price snapshots to %APPDATA%\Agora\HourlyPriceHistory.json
// so they survive app restarts. Data is keyed by "{league}_{poe1|poe2}" and
// trimmed to 14 days on every load/save.

use chrono::{Local, NaiveDateTime, TimeZone, Utc};
use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::RwLock;

use crate::services::ninja_pricing_service::PricingItem;

/// A single hourly price data point.
/// Field names use camelCase serde rename to match the TypeScript HourlyPricePoint interface.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HourlyPricePoint {
    pub timestamp: i64,
    #[serde(rename = "chaosValue")]
    pub chaos_value: f64,
    #[serde(rename = "highTierValue")]
    pub high_tier_value: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume: Option<f64>,
}

/// All hourly price data for one league/game combination.
/// Key = currency name (e.g., "Divine Orb"), Value = chronologically sorted price points.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LeaguePriceHistory {
    pub currencies: HashMap<String, Vec<HourlyPricePoint>>,
}

/// Top-level file structure, keyed by "{league}_{poe1|poe2}".
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PriceHistoryStore {
    pub leagues: HashMap<String, LeaguePriceHistory>,
}

// Maximum age for retained entries (14 days in seconds)
const MAX_AGE_SECS: i64 = 14 * 24 * 3600;

// Minimum interval between snapshots for the same currency (5 minutes in seconds)
const MIN_SNAPSHOT_INTERVAL_SECS: i64 = 300;

/// In-memory cache of all price history data, loaded once from disk on first access.
static PRICE_HISTORY: Lazy<RwLock<PriceHistoryStore>> = Lazy::new(|| {
    RwLock::new(load_from_disk().unwrap_or_default())
});

/// File path: %APPDATA%\Agora\HourlyPriceHistory.json
fn get_history_path() -> Option<PathBuf> {
    dirs::config_dir().map(|p| p.join("Agora").join("HourlyPriceHistory.json"))
}

/// Build the league key from league name and game version.
fn league_key(league: &str, is_poe2: bool) -> String {
    format!("{}_{}", league, if is_poe2 { "poe2" } else { "poe1" })
}

/// Load entire store from disk (called once at startup via Lazy).
fn load_from_disk() -> Option<PriceHistoryStore> {
    let path = get_history_path()?;
    if !path.exists() {
        return None;
    }
    let contents = fs::read_to_string(&path).ok()?;
    // Strip BOM if present (same pattern as league_service.rs)
    let contents = contents.trim_start_matches('\u{feff}');
    serde_json::from_str(contents).ok()
}

/// Save entire store to disk.
fn save_to_disk(store: &PriceHistoryStore) -> Result<(), String> {
    let path = get_history_path()
        .ok_or_else(|| "Could not determine price history path".to_string())?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create directory: {}", e))?;
    }
    let json = serde_json::to_string_pretty(store)
        .map_err(|e| format!("Failed to serialize price history: {}", e))?;
    fs::write(&path, json)
        .map_err(|e| format!("Failed to write price history: {}", e))?;
    Ok(())
}

/// Trim entries older than 14 days from a Vec of points.
fn trim_old_entries(points: &mut Vec<HourlyPricePoint>) {
    let cutoff = Utc::now().timestamp() - MAX_AGE_SECS;
    points.retain(|p| p.timestamp >= cutoff);
}

/// Load hourly price history for a specific league/game version.
/// Trims entries older than 14 days before returning.
pub fn load_price_history(
    league: &str,
    is_poe2: bool,
) -> HashMap<String, Vec<HourlyPricePoint>> {
    let key = league_key(league, is_poe2);
    let mut guard = PRICE_HISTORY.write().unwrap_or_else(|e| e.into_inner());

    if let Some(league_data) = guard.leagues.get_mut(&key) {
        // Trim old entries in-place
        for points in league_data.currencies.values_mut() {
            trim_old_entries(points);
        }
        // Remove currencies that have no remaining points
        league_data.currencies.retain(|_, v| !v.is_empty());
        league_data.currencies.clone()
    } else {
        HashMap::new()
    }
}

/// Save hourly price history for a specific league/game version.
/// Replaces ALL currency data for the given league key with the provided map,
/// trims entries older than 14 days, then persists the full store to disk.
pub fn save_price_history(
    league: &str,
    is_poe2: bool,
    data: HashMap<String, Vec<HourlyPricePoint>>,
) -> Result<(), String> {
    let key = league_key(league, is_poe2);
    let mut guard = PRICE_HISTORY
        .write()
        .map_err(|e| format!("Failed to acquire price history lock: {}", e))?;

    let mut league_data = LeaguePriceHistory { currencies: data };

    // Trim old entries before saving
    for points in league_data.currencies.values_mut() {
        trim_old_entries(points);
    }
    league_data.currencies.retain(|_, v| !v.is_empty());

    guard.leagues.insert(key, league_data);

    save_to_disk(&guard)
}

/// Parse fetch_time string (local time, "%Y-%m-%d %H:%M:%S") into a Unix timestamp.
fn parse_fetch_time(fetch_time: &str) -> Result<i64, String> {
    let naive = NaiveDateTime::parse_from_str(fetch_time, "%Y-%m-%d %H:%M:%S")
        .map_err(|e| format!("Failed to parse fetch_time '{}': {}", fetch_time, e))?;
    let local_dt = Local
        .from_local_datetime(&naive)
        .single()
        .ok_or_else(|| format!("Ambiguous local time: {}", fetch_time))?;
    Ok(local_dt.timestamp())
}

/// Capture an hourly price snapshot directly from pricing items.
/// Called from the backend (background loop and fetch_currency_pricing command)
/// so snapshot persistence doesn't depend on the frontend WebView processing events.
pub fn capture_snapshot(
    league: &str,
    is_poe2: bool,
    items: &[PricingItem],
    fetch_time: &str,
) -> Result<(), String> {
    let timestamp = parse_fetch_time(fetch_time)?;
    let key = league_key(league, is_poe2);

    let mut guard = PRICE_HISTORY
        .write()
        .map_err(|e| format!("Failed to acquire price history lock: {}", e))?;

    let league_data = guard.leagues.entry(key).or_default();

    for item in items {
        let points = league_data
            .currencies
            .entry(item.name.clone())
            .or_default();

        // Dedup: skip if last point is less than 5 minutes old
        if let Some(last) = points.last() {
            if timestamp - last.timestamp < MIN_SNAPSHOT_INTERVAL_SECS {
                continue;
            }
        }

        points.push(HourlyPricePoint {
            timestamp,
            chaos_value: item.chaos_value,
            high_tier_value: item.high_tier_value,
            volume: item.volume,
        });
    }

    // Trim old entries
    for points in league_data.currencies.values_mut() {
        trim_old_entries(points);
    }
    league_data.currencies.retain(|_, v| !v.is_empty());

    save_to_disk(&guard)
}
