// Hourly price history persistence service
// Stores intra-day price snapshots to %APPDATA%\Agora\HourlyPriceHistory.json
// so they survive app restarts. Data is keyed by "{league}_{poe1|poe2}".
//
// Robustness rules:
// - An unreadable/corrupt file is backed up to `.bak` before running on an
//   empty store; if the backup fails, saves are refused (never silently
//   overwrite the user's history).
// - Saves are atomic (tmp + rename) and compact JSON.
// - Every save prunes ALL leagues: points older than 14 days, non-positive
//   prices, more than MAX_POINTS_PER_ITEM per item. A league that hasn't been
//   captured for 14 days (ended league) therefore disappears.
// - Nothing is written when a capture added no points.
// - The data RwLock is held only while mutating + serializing; the file write
//   happens outside it (SAVE_LOCK keeps writes ordered).

use chrono::{Local, NaiveDateTime, TimeZone, Utc};
use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, RwLock};

use crate::services::fs_util;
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

/// Hard cap per item: 14 days of hourly points (336) plus slack for manual
/// refreshes. Oldest points are dropped first.
const MAX_POINTS_PER_ITEM: usize = 720;

/// In-memory store plus whether it may be written back to disk.
struct HistoryState {
    store: PriceHistoryStore,
    /// Some(reason) when the on-disk file could not be read/parsed AND could
    /// not be backed up — saving would destroy it, so saves are refused.
    save_blocked: Option<String>,
}

/// In-memory cache of all price history data, loaded once from disk on first access.
static PRICE_HISTORY: Lazy<RwLock<HistoryState>> = Lazy::new(|| RwLock::new(load_initial_state()));

/// Serializes the whole mutate → serialize → write sequence so writes land in
/// order, while the data lock itself is released before the (slow) file write.
static SAVE_LOCK: Mutex<()> = Mutex::new(());

/// File path: %APPDATA%\Agora\HourlyPriceHistory.json
fn get_history_path() -> Option<PathBuf> {
    dirs::config_dir().map(|p| p.join("Agora").join("HourlyPriceHistory.json"))
}

/// Build the league key from league name and game version.
fn league_key(league: &str, is_poe2: bool) -> String {
    format!("{}_{}", league, if is_poe2 { "poe2" } else { "poe1" })
}

/// Parse the history file (BOM tolerant).
fn parse_store(bytes: &[u8]) -> Result<PriceHistoryStore, String> {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    serde_json::from_slice(bytes).map_err(|e| e.to_string())
}

/// Load the store from disk (called once via Lazy). A missing file is a fresh
/// start; an unreadable/corrupt one is backed up first.
fn load_initial_state() -> HistoryState {
    let fresh = |save_blocked| HistoryState { store: PriceHistoryStore::default(), save_blocked };
    let path = match get_history_path() {
        Some(p) => p,
        None => return fresh(None),
    };

    let bytes = match fs::read(&path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return fresh(None),
        Err(e) => {
            let reason = format!("Price history file {:?} could not be read ({}); not overwriting it", path, e);
            eprintln!("[PriceHistory] {}", reason);
            return fresh(Some(reason));
        }
    };

    match parse_store(&bytes) {
        Ok(mut store) => {
            // Clean up what older versions left behind (ended leagues, zero prices)
            prune_store(&mut store, Utc::now().timestamp());
            HistoryState { store, save_blocked: None }
        }
        Err(e) => match fs_util::backup_corrupt_file(&path) {
            Ok(bak) => {
                eprintln!("[PriceHistory] Corrupt history file ({}); backed up to {:?}, starting fresh", e, bak);
                fresh(None)
            }
            Err(be) => {
                let reason = format!(
                    "Price history file is corrupt ({}) and could not be backed up ({}); not overwriting it",
                    e, be
                );
                eprintln!("[PriceHistory] {}", reason);
                fresh(Some(reason))
            }
        },
    }
}

/// Drop points that are too old or have no real price, and cap the count
/// (keeping the newest). Points are kept in chronological order.
fn trim_points(points: &mut Vec<HourlyPricePoint>, now: i64) {
    let cutoff = now - MAX_AGE_SECS;
    points.retain(|p| p.timestamp >= cutoff && p.chaos_value.is_finite() && p.chaos_value > 0.0);
    if points.len() > MAX_POINTS_PER_ITEM {
        let excess = points.len() - MAX_POINTS_PER_ITEM;
        points.drain(..excess);
    }
}

/// Prune every league: trim points, drop empty currencies, drop empty leagues
/// (i.e. leagues with no capture in the last 14 days — ended leagues).
fn prune_store(store: &mut PriceHistoryStore, now: i64) {
    for league_data in store.leagues.values_mut() {
        for points in league_data.currencies.values_mut() {
            trim_points(points, now);
        }
        league_data.currencies.retain(|_, v| !v.is_empty());
    }
    store.leagues.retain(|_, l| !l.currencies.is_empty());
}

/// Append one point per priced item (deduped: at most one per item per
/// MIN_SNAPSHOT_INTERVAL_SECS, never older than the last point).
/// Items with a non-positive / non-finite chaos value get no point.
/// Returns how many points were added.
fn add_snapshot_points<'a>(
    league_data: &mut LeaguePriceHistory,
    items: impl IntoIterator<Item = (&'a str, f64, f64, Option<f64>)>,
    timestamp: i64,
) -> usize {
    let mut added = 0;
    for (name, chaos_value, high_tier_value, volume) in items {
        if !chaos_value.is_finite() || chaos_value <= 0.0 {
            continue;
        }
        let points = league_data.currencies.entry(name.to_string()).or_default();
        if let Some(last) = points.last() {
            if timestamp - last.timestamp < MIN_SNAPSHOT_INTERVAL_SECS {
                continue;
            }
        }
        points.push(HourlyPricePoint { timestamp, chaos_value, high_tier_value, volume });
        added += 1;
    }
    added
}

/// Atomically write already-serialized (compact) store bytes. Callers hold
/// SAVE_LOCK but have already released the PRICE_HISTORY data lock.
fn write_store_bytes(bytes: &[u8]) -> Result<(), String> {
    let path = get_history_path()
        .ok_or_else(|| "Could not determine price history path".to_string())?;
    fs_util::write_atomic(&path, bytes).map_err(|e| format!("Failed to write price history: {}", e))
}

/// Load hourly price history for a specific league/game version.
/// Trims entries older than 14 days before returning.
pub fn load_price_history(
    league: &str,
    is_poe2: bool,
) -> HashMap<String, Vec<HourlyPricePoint>> {
    let key = league_key(league, is_poe2);
    let now = Utc::now().timestamp();
    let mut guard = PRICE_HISTORY.write().unwrap_or_else(|e| e.into_inner());

    if let Some(league_data) = guard.store.leagues.get_mut(&key) {
        for points in league_data.currencies.values_mut() {
            trim_points(points, now);
        }
        league_data.currencies.retain(|_, v| !v.is_empty());
        league_data.currencies.clone()
    } else {
        HashMap::new()
    }
}

/// Save hourly price history for a specific league/game version.
/// Replaces ALL currency data for the given league key with the provided map,
/// prunes the whole store, then persists it to disk.
pub fn save_price_history(
    league: &str,
    is_poe2: bool,
    data: HashMap<String, Vec<HourlyPricePoint>>,
) -> Result<(), String> {
    let key = league_key(league, is_poe2);
    let now = Utc::now().timestamp();
    let _save = SAVE_LOCK.lock().unwrap_or_else(|e| e.into_inner());

    let bytes = {
        let mut guard = PRICE_HISTORY.write().unwrap_or_else(|e| e.into_inner());
        let mut data = data;
        for points in data.values_mut() {
            points.sort_by_key(|p| p.timestamp);
        }
        guard.store.leagues.insert(key, LeaguePriceHistory { currencies: data });
        prune_store(&mut guard.store, now);
        if let Some(reason) = &guard.save_blocked {
            return Err(reason.clone());
        }
        serde_json::to_vec(&guard.store)
            .map_err(|e| format!("Failed to serialize price history: {}", e))?
    };

    write_store_bytes(&bytes)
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
/// Does nothing (no disk write) when every item was deduped or unpriced.
pub fn capture_snapshot(
    league: &str,
    is_poe2: bool,
    items: &[PricingItem],
    fetch_time: &str,
) -> Result<(), String> {
    let timestamp = parse_fetch_time(fetch_time)?;
    let key = league_key(league, is_poe2);
    let now = Utc::now().timestamp();
    let _save = SAVE_LOCK.lock().unwrap_or_else(|e| e.into_inner());

    let bytes = {
        let mut guard = PRICE_HISTORY.write().unwrap_or_else(|e| e.into_inner());
        let league_data = guard.store.leagues.entry(key.clone()).or_default();
        let added = add_snapshot_points(
            league_data,
            items.iter().map(|i| (i.name.as_str(), i.chaos_value, i.high_tier_value, i.volume)),
            timestamp,
        );
        if added == 0 {
            if league_data.currencies.is_empty() {
                guard.store.leagues.remove(&key);
            }
            return Ok(());
        }

        prune_store(&mut guard.store, now);
        if let Some(reason) = &guard.save_blocked {
            return Err(reason.clone());
        }
        serde_json::to_vec(&guard.store)
            .map_err(|e| format!("Failed to serialize price history: {}", e))?
    };

    write_store_bytes(&bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_800_000_000;

    fn pt(timestamp: i64, chaos: f64) -> HourlyPricePoint {
        HourlyPricePoint { timestamp, chaos_value: chaos, high_tier_value: chaos / 200.0, volume: None }
    }

    #[test]
    fn prune_drops_ended_leagues_old_and_zero_points() {
        let mut store = PriceHistoryStore::default();
        // Ended league: last capture 30 days ago
        store.leagues.insert("Old_poe1".into(), LeaguePriceHistory {
            currencies: HashMap::from([("Divine Orb".to_string(), vec![pt(NOW - 30 * 86400, 150.0)])]),
        });
        // Current league: one stale point, one zero point, one good point
        store.leagues.insert("New_poe1".into(), LeaguePriceHistory {
            currencies: HashMap::from([
                ("Divine Orb".to_string(), vec![pt(NOW - 15 * 86400, 150.0), pt(NOW - 3600, 200.0)]),
                ("Unpriced Thing".to_string(), vec![pt(NOW - 3600, 0.0)]),
            ]),
        });

        prune_store(&mut store, NOW);

        assert!(!store.leagues.contains_key("Old_poe1"));
        let new = &store.leagues["New_poe1"].currencies;
        assert_eq!(new.len(), 1);
        assert_eq!(new["Divine Orb"].len(), 1);
        assert_eq!(new["Divine Orb"][0].chaos_value, 200.0);
    }

    #[test]
    fn trim_caps_points_keeping_newest() {
        let mut points: Vec<HourlyPricePoint> =
            (0..1000).map(|i| pt(NOW - 1000 * 600 + i * 600, 1.0 + i as f64)).collect();
        trim_points(&mut points, NOW);
        assert_eq!(points.len(), MAX_POINTS_PER_ITEM);
        assert_eq!(points.last().unwrap().chaos_value, 1000.0);
        assert!(points.windows(2).all(|w| w[0].timestamp < w[1].timestamp));
    }

    #[test]
    fn add_snapshot_points_skips_unpriced_and_dedups() {
        let mut league = LeaguePriceHistory::default();
        let items = [
            ("Divine Orb", 200.0, 1.0, Some(5000.0)),
            ("Unpriced", 0.0, 0.0, None),
            ("Broken", f64::NAN, 0.0, None),
        ];
        assert_eq!(add_snapshot_points(&mut league, items, NOW), 1);
        assert!(!league.currencies.contains_key("Unpriced"));
        assert!(!league.currencies.contains_key("Broken"));

        // Within 5 minutes, or older than the last point: nothing added
        assert_eq!(add_snapshot_points(&mut league, items, NOW + 60), 0);
        assert_eq!(add_snapshot_points(&mut league, items, NOW - 3600), 0);
        // An hour later: added
        assert_eq!(add_snapshot_points(&mut league, items, NOW + 3600), 1);
        assert_eq!(league.currencies["Divine Orb"].len(), 2);
    }

    #[test]
    fn parse_store_handles_bom_and_rejects_partial_file() {
        let json = br#"{"leagues":{"X_poe1":{"currencies":{"Divine Orb":[{"timestamp":1,"chaosValue":2.0,"highTierValue":0.01}]}}}}"#;
        let mut with_bom = vec![0xEF, 0xBB, 0xBF];
        with_bom.extend_from_slice(json);
        assert_eq!(parse_store(&with_bom).unwrap().leagues.len(), 1);
        // Truncated mid-write (the old non-atomic save could leave this)
        assert!(parse_store(&json[..json.len() / 2]).is_err());
    }

    #[test]
    fn serialized_shape_is_unchanged() {
        let p = HourlyPricePoint { timestamp: 5, chaos_value: 1.5, high_tier_value: 0.5, volume: None };
        assert_eq!(
            serde_json::to_string(&p).unwrap(),
            r#"{"timestamp":5,"chaosValue":1.5,"highTierValue":0.5}"#
        );
    }
}
