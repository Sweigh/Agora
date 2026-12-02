// Local price history: a snapshot of every currency price each time pricing
// refreshes, so charts and signals have detail between poe.ninja's daily points.
//
// Storage: one compact file per league and game,
// %APPDATA%\Agora\PriceHistory\<league>_<poe1|poe2>.json:
//   {"version":2,"league":"...","is_poe2":true,"items":{"Divine Orb":[[ts,chaos,high,vol],...]}}
// Values are rounded to 6 significant digits. (v1 was a single
// HourlyPriceHistory.json with every league as verbose objects: 10.7 MB after
// two days, ~70 MB at its 14-day limit, all rewritten on every capture.)
//
// Retention, applied on every save (`compact_points`), so a whole league
// (~4 months) stays small:
// - the last 3 days: every snapshot (signals use 48 h, "Today" 24 h);
// - 3–14 days: the last snapshot of each hour;
// - 14–150 days: the last snapshot of each UTC day;
// - older: dropped. A league file that ends up empty, or untouched for 150
//   days (an ended league), is deleted.
//
// Loading: the frontend gets only the recent window for every item
// (`load_recent`: signals, 24h change) and an item's full series on demand
// (`load_items`: the chart).
//
// Robustness rules:
// - An unreadable/corrupt file is backed up to `.bak` before that league
//   starts empty; if the backup fails, saves for that league are refused.
// - Saves are atomic (tmp + rename). Nothing is written when a capture added
//   no points.
// - The v1 file is migrated once into per-league files and deleted only after
//   every league was written.

use chrono::{Local, NaiveDateTime, TimeZone, Utc};
use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, Once};

use crate::services::fs_util;
use crate::services::ninja_pricing_service::PricingItem;

/// A single price data point (the shape the frontend uses).
/// Field names use camelCase serde rename to match the TypeScript HourlyPricePoint interface.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct HourlyPricePoint {
    pub timestamp: i64,
    #[serde(rename = "chaosValue")]
    pub chaos_value: f64,
    #[serde(rename = "highTierValue")]
    pub high_tier_value: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume: Option<f64>,
}

/// On-disk point: [timestamp, chaos, high tier, volume|null]
#[derive(Debug, Clone, Serialize, Deserialize)]
struct CompactPoint(i64, f64, f64, Option<f64>);

#[derive(Debug, Serialize, Deserialize)]
struct LeagueFile {
    version: u32,
    league: String,
    is_poe2: bool,
    items: HashMap<String, Vec<CompactPoint>>,
}

const FILE_VERSION: u32 = 2;

/// Every snapshot is kept this long
const FULL_DETAIL_SECS: i64 = 3 * 86400;
/// Then the last snapshot of each hour, up to this age
const HOURLY_SECS: i64 = 14 * 86400;
/// Then the last snapshot of each day, up to this age (a league runs ~4 months)
const MAX_AGE_SECS: i64 = 150 * 86400;

/// What `load_recent` returns: signals use 48 h, the 24h change looks 18–30 h back
pub const RECENT_WINDOW_SECS: i64 = 50 * 3600;

// Minimum interval between snapshots for the same currency (5 minutes in seconds)
const MIN_SNAPSHOT_INTERVAL_SECS: i64 = 300;

/// One league's history in memory
#[derive(Default)]
struct LeagueState {
    items: HashMap<String, Vec<HourlyPricePoint>>,
    /// Some(reason) when its file could not be read AND could not be backed
    /// up: saving would destroy it, so saves are refused.
    save_blocked: Option<String>,
}

/// Leagues loaded so far, keyed by "{league}_{poe1|poe2}". The lock is held
/// through load / mutate / write, which keeps writes ordered (captures are a
/// few per hour, so the write inside the lock costs nothing noticeable).
static LEAGUES: Lazy<Mutex<HashMap<String, LeagueState>>> = Lazy::new(|| Mutex::new(HashMap::new()));
static MIGRATE_ONCE: Once = Once::new();

fn history_dir() -> Option<PathBuf> {
    dirs::config_dir().map(|p| p.join("Agora").join("PriceHistory"))
}

fn legacy_path() -> Option<PathBuf> {
    dirs::config_dir().map(|p| p.join("Agora").join("HourlyPriceHistory.json"))
}

/// Build the league key from league name and game version.
fn league_key(league: &str, is_poe2: bool) -> String {
    format!("{}_{}", league, if is_poe2 { "poe2" } else { "poe1" })
}

fn league_file_path(league: &str, is_poe2: bool) -> Option<PathBuf> {
    let safe: String = league
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .collect();
    history_dir().map(|d| d.join(format!("{}_{}.json", safe, if is_poe2 { "poe2" } else { "poe1" })))
}

/// Round to 6 significant digits (prices don't need more; it halves the file)
fn round_sig(v: f64) -> f64 {
    if v == 0.0 || !v.is_finite() {
        return v;
    }
    let digits = 6 - v.abs().log10().ceil() as i32;
    let factor = 10f64.powi(digits);
    let rounded = (v * factor).round() / factor;
    if rounded.is_finite() { rounded } else { v }
}

fn to_compact(p: &HourlyPricePoint) -> CompactPoint {
    CompactPoint(p.timestamp, round_sig(p.chaos_value), round_sig(p.high_tier_value), p.volume.map(round_sig))
}

fn from_compact(c: &CompactPoint) -> HourlyPricePoint {
    HourlyPricePoint { timestamp: c.0, chaos_value: c.1, high_tier_value: c.2, volume: c.3 }
}

// ===== Retention =====

#[derive(PartialEq, Clone, Copy)]
enum Bucket {
    /// Every snapshot is its own bucket
    Each(i64),
    Hour(i64),
    Day(i64),
}

fn bucket_of(timestamp: i64, now: i64) -> Bucket {
    let age = now - timestamp;
    if age <= FULL_DETAIL_SECS {
        Bucket::Each(timestamp)
    } else if age <= HOURLY_SECS {
        Bucket::Hour(timestamp.div_euclid(3600))
    } else {
        Bucket::Day(timestamp.div_euclid(86400))
    }
}

/// Apply the retention tiers to one item's points: drop unpriced and too-old
/// points, keep the last snapshot of each hour / day in the older tiers.
/// Idempotent; keeps chronological order.
fn compact_points(points: &mut Vec<HourlyPricePoint>, now: i64) {
    points.retain(|p| p.timestamp >= now - MAX_AGE_SECS && p.chaos_value.is_finite() && p.chaos_value > 0.0);
    points.sort_by_key(|p| p.timestamp);
    let buckets: Vec<Bucket> = points.iter().map(|p| bucket_of(p.timestamp, now)).collect();
    let mut i = 0;
    points.retain(|_| {
        // Keep a point when the next one falls in another bucket (= last of its bucket)
        let keep = buckets.get(i + 1).map_or(true, |next| *next != buckets[i]);
        i += 1;
        keep
    });
}

fn compact_league(state: &mut LeagueState, now: i64) {
    for points in state.items.values_mut() {
        compact_points(points, now);
    }
    state.items.retain(|_, v| !v.is_empty());
}

// ===== Files =====

fn parse_league_file(bytes: &[u8]) -> Result<LeagueFile, String> {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    let file: LeagueFile = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    if file.version != FILE_VERSION {
        return Err(format!("unknown version {}", file.version));
    }
    Ok(file)
}

fn read_league_file(league: &str, is_poe2: bool) -> LeagueState {
    let Some(path) = league_file_path(league, is_poe2) else { return LeagueState::default() };
    let bytes = match fs::read(&path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return LeagueState::default(),
        Err(e) => {
            let reason = format!("Price history file {:?} could not be read ({}); not overwriting it", path, e);
            eprintln!("[PriceHistory] {}", reason);
            return LeagueState { save_blocked: Some(reason), ..Default::default() };
        }
    };
    match parse_league_file(&bytes) {
        Ok(file) => LeagueState {
            items: file.items.iter().map(|(k, v)| (k.clone(), v.iter().map(from_compact).collect())).collect(),
            save_blocked: None,
        },
        Err(e) => match fs_util::backup_corrupt_file(&path) {
            Ok(bak) => {
                eprintln!("[PriceHistory] Corrupt history file ({}); backed up to {:?}, starting fresh", e, bak);
                LeagueState::default()
            }
            Err(be) => {
                let reason = format!(
                    "Price history file is corrupt ({}) and could not be backed up ({}); not overwriting it",
                    e, be
                );
                eprintln!("[PriceHistory] {}", reason);
                LeagueState { save_blocked: Some(reason), ..Default::default() }
            }
        },
    }
}

fn serialize_league(league: &str, is_poe2: bool, state: &LeagueState) -> Result<Vec<u8>, String> {
    let file = LeagueFile {
        version: FILE_VERSION,
        league: league.to_string(),
        is_poe2,
        items: state.items.iter().map(|(k, v)| (k.clone(), v.iter().map(to_compact).collect())).collect(),
    };
    serde_json::to_vec(&file).map_err(|e| format!("Failed to serialize price history: {}", e))
}

fn write_league(league: &str, is_poe2: bool, state: &LeagueState) -> Result<(), String> {
    if let Some(reason) = &state.save_blocked {
        return Err(reason.clone());
    }
    let path = league_file_path(league, is_poe2).ok_or("Could not determine price history path")?;
    if state.items.is_empty() {
        let _ = fs::remove_file(&path);
        return Ok(());
    }
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("Failed to create {:?}: {}", dir, e))?;
    }
    let bytes = serialize_league(league, is_poe2, state)?;
    fs_util::write_atomic(&path, &bytes).map_err(|e| format!("Failed to write price history: {}", e))
}

/// Delete league files nobody has written for MAX_AGE (ended leagues: all
/// their points would have aged out anyway)
fn delete_expired_files() {
    let Some(dir) = history_dir() else { return };
    let Ok(entries) = fs::read_dir(&dir) else { return };
    let max_age = std::time::Duration::from_secs(MAX_AGE_SECS as u64);
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let expired = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .map_or(false, |age| age > max_age);
        if expired {
            println!("[PriceHistory] Deleting expired history {:?}", path);
            let _ = fs::remove_file(&path);
        }
    }
}

// ===== v1 migration =====

#[derive(Deserialize)]
struct LegacyStore {
    leagues: HashMap<String, LegacyLeague>,
}

#[derive(Deserialize)]
struct LegacyLeague {
    currencies: HashMap<String, Vec<HourlyPricePoint>>,
}

/// Split the v1 file's "{league}_{poe1|poe2}" keys back into league + game
fn split_legacy_key(key: &str) -> Option<(String, bool)> {
    let (league, game) = key.rsplit_once('_')?;
    match game {
        "poe1" => Some((league.to_string(), false)),
        "poe2" => Some((league.to_string(), true)),
        _ => None,
    }
}

/// Move HourlyPriceHistory.json (v1) into per-league files, once. Leagues that
/// already have a v2 file are merged (v2 points win on equal timestamps).
fn migrate_legacy() {
    let Some(path) = legacy_path() else { return };
    let bytes = match fs::read(&path) {
        Ok(b) => b,
        Err(_) => return, // nothing to migrate
    };
    let stripped = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes);
    let store: LegacyStore = match serde_json::from_slice(stripped) {
        Ok(s) => s,
        Err(e) => {
            match fs_util::backup_corrupt_file(&path) {
                Ok(bak) => {
                    eprintln!("[PriceHistory] Old history file unreadable ({}); moved to {:?}", e, bak);
                    let _ = fs::remove_file(&path);
                }
                Err(be) => eprintln!("[PriceHistory] Old history file unreadable ({}), backup failed ({}); left as is", e, be),
            }
            return;
        }
    };

    let now = Utc::now().timestamp();
    let mut all_written = true;
    for (key, legacy) in store.leagues {
        let Some((league, is_poe2)) = split_legacy_key(&key) else { continue };
        let mut state = read_league_file(&league, is_poe2);
        for (name, points) in legacy.currencies {
            let entry = state.items.entry(name).or_default();
            let known: std::collections::HashSet<i64> = entry.iter().map(|p| p.timestamp).collect();
            entry.extend(points.into_iter().filter(|p| !known.contains(&p.timestamp)));
        }
        compact_league(&mut state, now);
        if let Err(e) = write_league(&league, is_poe2, &state) {
            eprintln!("[PriceHistory] Migrating {} failed: {}", key, e);
            all_written = false;
        }
    }
    if all_written {
        match fs::remove_file(&path) {
            Ok(()) => println!("[PriceHistory] Migrated {:?} to per-league files", path),
            Err(e) => eprintln!("[PriceHistory] Migrated, but could not remove {:?}: {}", path, e),
        }
    }
}

fn ensure_migrated() {
    MIGRATE_ONCE.call_once(|| {
        migrate_legacy();
        delete_expired_files();
    });
}

/// Run `f` on a league's state, loading it from disk first if needed
fn with_league<R>(league: &str, is_poe2: bool, f: impl FnOnce(&mut LeagueState) -> R) -> R {
    ensure_migrated();
    let mut leagues = LEAGUES.lock().unwrap_or_else(|e| e.into_inner());
    let state = leagues
        .entry(league_key(league, is_poe2))
        .or_insert_with(|| read_league_file(league, is_poe2));
    f(state)
}

// ===== Public API =====

/// Every item's points of the last RECENT_WINDOW_SECS (signals, 24h change).
pub fn load_recent(league: &str, is_poe2: bool) -> HashMap<String, Vec<HourlyPricePoint>> {
    let cutoff = Utc::now().timestamp() - RECENT_WINDOW_SECS;
    with_league(league, is_poe2, |state| {
        state
            .items
            .iter()
            .filter_map(|(name, points)| {
                let recent: Vec<HourlyPricePoint> = points.iter().filter(|p| p.timestamp >= cutoff).cloned().collect();
                (!recent.is_empty()).then(|| (name.clone(), recent))
            })
            .collect()
    })
}

/// The full stored series of some items (the chart of the selected currency)
pub fn load_items(league: &str, is_poe2: bool, names: &[String]) -> HashMap<String, Vec<HourlyPricePoint>> {
    with_league(league, is_poe2, |state| {
        names
            .iter()
            .filter_map(|n| state.items.get(n).map(|p| (n.clone(), p.clone())))
            .collect()
    })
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

/// Append one point per priced item (deduped: at most one per item per
/// MIN_SNAPSHOT_INTERVAL_SECS, never older than the last point).
/// Items with a non-positive / non-finite chaos value get no point.
/// Returns how many points were added.
fn add_snapshot_points<'a>(
    items_by_name: &mut HashMap<String, Vec<HourlyPricePoint>>,
    items: impl IntoIterator<Item = (&'a str, f64, f64, Option<f64>)>,
    timestamp: i64,
) -> usize {
    let mut added = 0;
    for (name, chaos_value, high_tier_value, volume) in items {
        if !chaos_value.is_finite() || chaos_value <= 0.0 {
            continue;
        }
        let points = items_by_name.entry(name.to_string()).or_default();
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

/// Capture a price snapshot directly from pricing items.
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
    let now = Utc::now().timestamp();
    with_league(league, is_poe2, |state| {
        let added = add_snapshot_points(
            &mut state.items,
            items.iter().map(|i| (i.name.as_str(), i.chaos_value, i.high_tier_value, i.volume)),
            timestamp,
        );
        if added == 0 {
            return Ok(());
        }
        compact_league(state, now);
        write_league(league, is_poe2, state)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_800_000_000;

    fn pt(timestamp: i64, chaos: f64) -> HourlyPricePoint {
        HourlyPricePoint { timestamp, chaos_value: chaos, high_tier_value: chaos / 200.0, volume: None }
    }

    #[test]
    fn compaction_tiers() {
        // A snapshot every 30 minutes for 160 days
        let mut points: Vec<HourlyPricePoint> =
            (0..160 * 48).map(|i| pt(NOW - i * 1800, 100.0 + i as f64)).collect();
        points.reverse();
        compact_points(&mut points, NOW);

        let count = |from: i64, to: i64| points.iter().filter(|p| NOW - p.timestamp >= from && NOW - p.timestamp < to).count();
        // Last 3 days: every snapshot (6 per 3 h → 144, +1 for the boundary point)
        assert!((144..=145).contains(&count(0, FULL_DETAIL_SECS + 1)), "full detail {}", count(0, FULL_DETAIL_SECS + 1));
        // 3–14 days: about one per hour
        let hourly = count(FULL_DETAIL_SECS + 1, HOURLY_SECS + 1);
        assert!((262..=266).contains(&hourly), "hourly {}", hourly);
        // 14–150 days: about one per day; nothing older
        let daily = count(HOURLY_SECS + 1, MAX_AGE_SECS + 1);
        assert!((135..=137).contains(&daily), "daily {}", daily);
        assert!(points.iter().all(|p| NOW - p.timestamp <= MAX_AGE_SECS));
        assert!(points.windows(2).all(|w| w[0].timestamp < w[1].timestamp));
        // ~545 points for a whole league instead of ~7,700
        assert!(points.len() < 560);
    }

    #[test]
    fn compaction_is_idempotent_and_keeps_the_last_of_each_bucket() {
        let day_start = (NOW - 20 * 86400).div_euclid(86400) * 86400;
        let mut points = vec![pt(day_start + 3600, 1.0), pt(day_start + 7200, 2.0), pt(day_start + 80000, 3.0)];
        compact_points(&mut points, NOW);
        assert_eq!(points.len(), 1);
        assert_eq!(points[0].chaos_value, 3.0, "the day's last snapshot (its close)");
        let once = points.clone();
        compact_points(&mut points, NOW);
        assert_eq!(points, once);
    }

    #[test]
    fn compaction_drops_unpriced_and_expired() {
        let mut points = vec![pt(NOW - MAX_AGE_SECS - 10, 5.0), pt(NOW - 60, 0.0), pt(NOW - 60, f64::NAN), pt(NOW, 2.0)];
        compact_points(&mut points, NOW);
        assert_eq!(points, vec![pt(NOW, 2.0)]);
    }

    #[test]
    fn add_snapshot_points_skips_unpriced_and_dedups() {
        let mut items = HashMap::new();
        let snapshot = [
            ("Divine Orb", 200.0, 1.0, Some(5000.0)),
            ("Unpriced", 0.0, 0.0, None),
            ("Broken", f64::NAN, 0.0, None),
        ];
        assert_eq!(add_snapshot_points(&mut items, snapshot, NOW), 1);
        assert!(!items.contains_key("Unpriced"));
        assert!(!items.contains_key("Broken"));

        // Within 5 minutes, or older than the last point: nothing added
        assert_eq!(add_snapshot_points(&mut items, snapshot, NOW + 60), 0);
        assert_eq!(add_snapshot_points(&mut items, snapshot, NOW - 3600), 0);
        // An hour later: added
        assert_eq!(add_snapshot_points(&mut items, snapshot, NOW + 3600), 1);
        assert_eq!(items["Divine Orb"].len(), 2);
    }

    #[test]
    fn rounding_keeps_six_significant_digits() {
        assert_eq!(round_sig(0.5222493899999999), 0.522249);
        assert_eq!(round_sig(2690414.3000000003), 2690410.0);
        assert_eq!(round_sig(0.000149912345), 0.000149912);
        assert_eq!(round_sig(0.0), 0.0);
    }

    #[test]
    fn league_file_round_trip_is_compact() {
        let state = LeagueState {
            items: HashMap::from([("Divine Orb".to_string(), vec![HourlyPricePoint {
                timestamp: 5,
                chaos_value: 12.4912345,
                high_tier_value: 403.3,
                volume: Some(30530.0),
            }])]),
            save_blocked: None,
        };
        let bytes = serialize_league("Forbidden Rites", true, &state).unwrap();
        let text = String::from_utf8(bytes.clone()).unwrap();
        assert!(text.contains(r#""Divine Orb":[[5,12.4912,403.3,30530.0]]"#), "{}", text);
        let back = parse_league_file(&bytes).unwrap();
        assert_eq!(back.league, "Forbidden Rites");
        assert_eq!(from_compact(&back.items["Divine Orb"][0]).chaos_value, 12.4912);
        // BOM tolerated, truncated file rejected
        let mut with_bom = vec![0xEF, 0xBB, 0xBF];
        with_bom.extend_from_slice(&bytes);
        assert!(parse_league_file(&with_bom).is_ok());
        assert!(parse_league_file(&bytes[..bytes.len() / 2]).is_err());
    }

    #[test]
    fn legacy_keys_split_into_league_and_game() {
        assert_eq!(split_legacy_key("Forbidden Rites_poe2"), Some(("Forbidden Rites".to_string(), true)));
        assert_eq!(split_legacy_key("Some_League_poe1"), Some(("Some_League".to_string(), false)));
        assert_eq!(split_legacy_key("bogus"), None);
    }

    #[test]
    fn league_file_names_are_safe() {
        let p = league_file_path("Forbidden Rites", true).unwrap();
        assert!(p.ends_with("Forbidden_Rites_poe2.json"));
        let p = league_file_path("../evil", false).unwrap();
        assert!(p.file_name().unwrap().to_str().unwrap() == "___evil_poe1.json");
    }

    #[test]
    fn frontend_point_shape_is_unchanged() {
        let p = HourlyPricePoint { timestamp: 5, chaos_value: 1.5, high_tier_value: 0.5, volume: None };
        assert_eq!(
            serde_json::to_string(&p).unwrap(),
            r#"{"timestamp":5,"chaosValue":1.5,"highTierValue":0.5}"#
        );
    }
}
