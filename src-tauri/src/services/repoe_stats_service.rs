//! Exact links from the trade site's stats to the game's own stats (Dec 5 2026).
//!
//! RePoE's stat translations list, for each set of game stat ids (e.g.
//! `attack_speed_+%`), its tooltip wording, how a value is shown (per minute
//! shown per second, ÷1000 …) and the trade stats that search it
//! (`explicit.stat_681332047`, `crafted.…`, `fractured.…`). Agora's tier tables
//! (StatTiers.json) are keyed by those game stat ids, so a trade stat reaches
//! its tier families exactly. Before this, `stat_tier_service::build_bridge`
//! matched them by shared words, which was wrong for 620 of 1,728 PoE1 stats
//! (Movement Speed → minion movement speed, weapon % Physical Damage → physical
//! damage reduction …). The word match stays as the fallback for stats RePoE
//! doesn't list yet (a new league, before RePoE updates).
//!
//! Sources (both checked Dec 5 2026): PoE1 `stat_translations.min.json` (~4.5 MB,
//! 7,026 of 10,960 entries with trade stats), PoE2
//! `poe2/stat_translations/stat_descriptions.min.json` (~3.3 MB, 1,851). Cached
//! reduced to the linked stats in `Data/RepoeTradeStats_poe{1,2}.json`, re-checked
//! at most daily with conditional requests (unchanged = a 304).

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};

const CACHE_VERSION: u32 = 1;
const RECHECK_SECS: u64 = 24 * 3600;

/// The game stats behind one trade stat
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ExactStat {
    /// Game stat ids, in the order of the wording's values ({0}, {1} …)
    pub ids: Vec<String>,
    /// How each value is shown (RePoE `index_handlers`), per value index
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub handlers: Vec<Vec<String>>,
}

#[derive(Serialize, Deserialize, Default)]
struct Cache {
    version: u32,
    /// Unix seconds of the last check (download or 304)
    checked: u64,
    etag: Option<String>,
    last_modified: Option<String>,
    /// Trade stat number (the part after "stat_") → its game stats
    stats: HashMap<u64, ExactStat>,
}

static MAPS: [RwLock<Option<Arc<HashMap<u64, ExactStat>>>>; 2] = [RwLock::new(None), RwLock::new(None)];

fn slot(is_poe2: bool) -> usize {
    is_poe2 as usize
}

fn url(is_poe2: bool) -> &'static str {
    if is_poe2 {
        "https://repoe-fork.github.io/poe2/stat_translations/stat_descriptions.min.json"
    } else {
        "https://repoe-fork.github.io/stat_translations.min.json"
    }
}

fn cache_path(is_poe2: bool) -> Option<PathBuf> {
    dirs::config_dir().map(|p| {
        p.join("Agora").join("Data").join(if is_poe2 { "RepoeTradeStatsTwo.json" } else { "RepoeTradeStats.json" })
    })
}

fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// "explicit.stat_681332047" / "stat_681332047" → 681332047
pub fn trade_stat_number(id: &str) -> Option<u64> {
    id.rsplit_once("stat_").and_then(|(_, n)| n.parse().ok())
}

/// The trade stat number → game stats map from RePoE's stat translations
fn build_map(entries: &[serde_json::Value]) -> HashMap<u64, ExactStat> {
    let mut map: HashMap<u64, ExactStat> = HashMap::new();
    for e in entries {
        let Some(trade) = e.get("trade_stats").and_then(|t| t.as_array()) else { continue };
        // Obsolete stats ("old_do_not_use_…") share trade ids with the live ones
        // (the leech stat): left out, or their handlers would win
        let ids: Vec<String> = e
            .get("ids")
            .and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).filter(|id| !id.contains("do_not_use")).collect())
            .unwrap_or_default();
        if ids.is_empty() {
            continue;
        }
        // index_handlers of the first wording: one list per value (a bare
        // string in some entries)
        let handlers: Vec<Vec<String>> = e
            .get("English")
            .and_then(|v| v.as_array())
            .and_then(|a| a.first())
            .and_then(|v| v.get("index_handlers"))
            .and_then(|v| v.as_array())
            .map(|per_index| {
                per_index
                    .iter()
                    .map(|h| match h {
                        serde_json::Value::Array(a) => a.iter().filter_map(|x| x.as_str().map(String::from)).collect(),
                        serde_json::Value::String(s) => vec![s.clone()],
                        _ => Vec::new(),
                    })
                    .collect()
            })
            .unwrap_or_default();
        let handlers = if handlers.iter().all(|h| h.is_empty()) { Vec::new() } else { handlers };
        for t in trade {
            let Some(n) = t.get("id").and_then(|x| x.as_str()).and_then(trade_stat_number) else { continue };
            match map.get_mut(&n) {
                // Another entry with the same trade stat: its game ids too
                Some(existing) => {
                    for id in &ids {
                        if !existing.ids.contains(id) {
                            existing.ids.push(id.clone());
                        }
                    }
                }
                None => {
                    map.insert(n, ExactStat { ids: ids.clone(), handlers: handlers.clone() });
                }
            }
        }
    }
    map
}

fn read_cache(is_poe2: bool) -> Option<Cache> {
    let text = std::fs::read_to_string(cache_path(is_poe2)?).ok()?;
    let cache: Cache = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    (cache.version == CACHE_VERSION && !cache.stats.is_empty()).then_some(cache)
}

fn set_map(is_poe2: bool, map: HashMap<u64, ExactStat>) {
    if let Ok(mut g) = MAPS[slot(is_poe2)].write() {
        *g = Some(Arc::new(map));
    }
}

/// Loads the cached map (startup, before the tier bridge is built). False when
/// there is none yet: the bridge then matches by words until `refresh` has run.
pub fn load_from_disk(is_poe2: bool) -> bool {
    match read_cache(is_poe2) {
        Some(cache) => {
            println!("[RePoEStats] {} trade stats linked exactly ({})", cache.stats.len(), if is_poe2 { "PoE2" } else { "PoE1" });
            set_map(is_poe2, cache.stats);
            true
        }
        None => false,
    }
}

/// Loads a downloaded RePoE file directly (checks against real data)
#[cfg(test)]
pub fn load_from_file(path: &std::path::Path, is_poe2: bool) -> usize {
    let entries: Vec<serde_json::Value> = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let map = build_map(&entries);
    let n = map.len();
    set_map(is_poe2, map);
    n
}

/// The game stats behind a trade stat ("explicit.stat_681332047")
pub fn exact(stat_id: &str, is_poe2: bool) -> Option<ExactStat> {
    let n = trade_stat_number(stat_id)?;
    MAPS[slot(is_poe2)].read().ok()?.as_ref()?.get(&n).cloned()
}

/// Identifies the loaded map, for the bridge cache's fingerprint
pub fn fingerprint(is_poe2: bool) -> String {
    let g = MAPS[slot(is_poe2)].read();
    match g.as_ref().ok().and_then(|g| g.as_ref()) {
        Some(m) => {
            // Order-independent: the sum of a hash of each link
            let mut sum: u64 = 0;
            for (n, e) in m.iter() {
                let mut h: u64 = 0xcbf29ce484222325 ^ n;
                for b in e.ids.join(",").bytes() {
                    h = (h ^ b as u64).wrapping_mul(0x100000001b3);
                }
                sum = sum.wrapping_add(h);
            }
            format!("repoe{}:{:x}", m.len(), sum)
        }
        None => "repoe0".to_string(),
    }
}

/// Re-checks RePoE (at most daily; conditional). Ok(true) when the map changed,
/// so the caller rebuilds the bridge.
pub async fn refresh(is_poe2: bool) -> Result<bool, String> {
    let previous = read_cache(is_poe2);
    if let Some(p) = &previous {
        if now_secs().saturating_sub(p.checked) < RECHECK_SECS {
            return Ok(false);
        }
    }
    let url = url(is_poe2);
    let mut request = super::http::client().get(url).timeout(std::time::Duration::from_secs(120));
    if let Some(p) = &previous {
        if let Some(etag) = &p.etag {
            request = request.header("If-None-Match", etag);
        }
        if let Some(lm) = &p.last_modified {
            request = request.header("If-Modified-Since", lm);
        }
    }
    let response = request.send().await.map_err(|e| format!("{}: {}", url, e))?;
    if response.status() == reqwest::StatusCode::NOT_MODIFIED {
        if let Some(mut p) = previous {
            p.checked = now_secs();
            save(is_poe2, &p);
        }
        return Ok(false);
    }
    if !response.status().is_success() {
        return Err(format!("{}: status {}", url, response.status()));
    }
    let header = |name: &str| response.headers().get(name).and_then(|v| v.to_str().ok()).map(str::to_string);
    let (etag, last_modified) = (header("etag"), header("last-modified"));
    let bytes = response.bytes().await.map_err(|e| format!("{}: {}", url, e))?;
    let entries: Vec<serde_json::Value> = serde_json::from_slice(&bytes).map_err(|e| format!("{}: {}", url, e))?;
    let stats = build_map(&entries);
    // A broken download must not replace a working map
    if stats.len() < 500 {
        return Err(format!("{}: only {} linked stats, keeping the previous map", url, stats.len()));
    }
    let changed = previous.as_ref().map_or(true, |p| p.stats != stats);
    let cache = Cache { version: CACHE_VERSION, checked: now_secs(), etag, last_modified, stats };
    save(is_poe2, &cache);
    println!("[RePoEStats] {} trade stats linked exactly ({}, downloaded)", cache.stats.len(), if is_poe2 { "PoE2" } else { "PoE1" });
    set_map(is_poe2, cache.stats);
    Ok(changed)
}

fn save(is_poe2: bool, cache: &Cache) {
    let Some(path) = cache_path(is_poe2) else { return };
    match serde_json::to_vec(cache) {
        Ok(bytes) => {
            if let Err(e) = super::fs_util::write_atomic(&path, &bytes) {
                eprintln!("[RePoEStats] couldn't save {:?}: {}", path, e);
            }
        }
        Err(e) => eprintln!("[RePoEStats] couldn't serialize: {}", e),
    }
}

/// A tooltip value back in the game's own unit (the inverse of RePoE's index
/// handler), so it can be compared with the tier ranges in StatTiers.json
/// ("Regenerate 36.7 Life per second" is stored per minute: 2202).
pub fn display_to_game(value: f64, handlers: &[String]) -> f64 {
    let mut v = value;
    for h in handlers {
        v = match h.as_str() {
            "per_minute_to_per_second" | "per_minute_to_per_second_0dp" | "per_minute_to_per_second_1dp"
            | "per_minute_to_per_second_2dp" | "per_minute_to_per_second_2dp_if_required" => v * 60.0,
            "divide_by_one_hundred" | "divide_by_one_hundred_2dp" | "divide_by_one_hundred_2dp_if_required"
            | "divide_by_one_hundred_and_negate" => v * 100.0,
            "divide_by_one_thousand" | "milliseconds_to_seconds" | "milliseconds_to_seconds_0dp"
            | "milliseconds_to_seconds_1dp" | "milliseconds_to_seconds_2dp" | "milliseconds_to_seconds_2dp_if_required" => v * 1000.0,
            "divide_by_ten_0dp" | "divide_by_ten_1dp" | "divide_by_ten_1dp_if_required" | "locations_to_metres" => v * 10.0,
            "divide_by_five" => v * 5.0,
            "divide_by_two_0dp" => v * 2.0,
            "divide_by_three" => v * 3.0,
            "divide_by_four" => v * 4.0,
            "divide_by_six" => v * 6.0,
            "30%_of_value" => v / 0.3,
            "60%_of_value" => v / 0.6,
            "plus_two_hundred" => v - 200.0,
            // permyriad per minute shown as % per second: ÷10000 ×100 ÷60
            "permyriad_per_minute_to_%_per_second" => v * 6000.0,
            "divide_by_twelve" => v * 12.0,
            "divide_by_fifteen_0dp" => v * 15.0,
            "divide_by_twenty_then_double_0dp" => v * 10.0,
            "times_one_point_five" => v / 1.5,
            "double" => v / 2.0,
            "times_twenty" => v / 20.0,
            "deciseconds_to_seconds" => v * 10.0,
            _ => v,
        };
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_the_trade_to_game_map() {
        let entries: Vec<serde_json::Value> = serde_json::from_str(r#"[
            {"ids":["attack_speed_+%"],"English":[{"string":"{0}% increased Attack Speed","index_handlers":[[]]}],
             "trade_stats":[{"id":"explicit.stat_681332047"},{"id":"crafted.stat_681332047"}]},
            {"ids":["base_life_regeneration_rate_per_minute"],"English":[{"string":"Regenerate {0} Life per second","index_handlers":[["per_minute_to_per_second"]]}],
             "trade_stats":[{"id":"explicit.stat_3325883026"}]},
            {"ids":["attack_minimum_added_physical_damage","attack_maximum_added_physical_damage"],"English":[{"string":"Adds {0} to {1}"}],
             "trade_stats":[{"id":"explicit.stat_3032590688"}]},
            {"ids":["no_trade"],"English":[{"string":"x"}]}
        ]"#).unwrap();
        let map = build_map(&entries);
        assert_eq!(map.len(), 3);
        assert_eq!(map[&681332047].ids, vec!["attack_speed_+%"]);
        assert!(map[&681332047].handlers.is_empty());
        assert_eq!(map[&3325883026].handlers, vec![vec!["per_minute_to_per_second".to_string()]]);
        assert_eq!(map[&3032590688].ids.len(), 2);
        assert_eq!(trade_stat_number("fractured.stat_681332047"), Some(681332047));
        assert!((display_to_game(36.7, &map[&3325883026].handlers[0]) - 2202.0).abs() < 0.01);
        assert_eq!(display_to_game(7.0, &[]), 7.0);
    }
}
