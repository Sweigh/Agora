//! GGG's trade filter definitions (`/api/trade2/data/filters`, `/api/trade/data/filters`).
//!
//! The filter UI is rendered from these: section titles, filter labels, Min/Max
//! flags, tooltips and every dropdown's options (categories, rarities, listing
//! types, currencies, ...). Rendering from GGG's own data gives full parity with
//! the trade site and picks up filters new leagues add without code changes.
//!
//! Load order: disk cache (`Data/TradeFilterDefs[Two].json`) at startup, then a
//! refresh from the API; a response is only accepted when it validates. If
//! neither exists (first run offline), the definitions bundled at build time
//! (`services/data/trade_filter_defs_poe{1,2}.json`, Nov 2026) are used.

use once_cell::sync::Lazy;
use serde_json::Value;
use std::path::PathBuf;
use std::sync::RwLock;

static DEFS_POE1: Lazy<RwLock<Option<Value>>> = Lazy::new(|| RwLock::new(None));
static DEFS_POE2: Lazy<RwLock<Option<Value>>> = Lazy::new(|| RwLock::new(None));

const BUNDLED_POE1: &str = include_str!("data/trade_filter_defs_poe1.json");
const BUNDLED_POE2: &str = include_str!("data/trade_filter_defs_poe2.json");

fn slot(is_poe2: bool) -> &'static Lazy<RwLock<Option<Value>>> {
    if is_poe2 { &DEFS_POE2 } else { &DEFS_POE1 }
}

fn api_url(is_poe2: bool) -> &'static str {
    if is_poe2 {
        "https://www.pathofexile.com/api/trade2/data/filters"
    } else {
        "https://www.pathofexile.com/api/trade/data/filters"
    }
}

fn cache_path(is_poe2: bool) -> Option<PathBuf> {
    let name = if is_poe2 { "TradeFilterDefsTwo.json" } else { "TradeFilterDefs.json" };
    dirs::config_dir().map(|p| p.join("Agora").join("Data").join(name))
}

/// Parse and validate a definitions body: `{"result": [{"id", "filters": [...]}, ...]}`
/// with at least one group. A bad 200 response must never replace a good cache.
fn parse_defs(body: &str) -> Result<Value, String> {
    let v: Value = serde_json::from_str(body.trim_start_matches('\u{feff}'))
        .map_err(|e| format!("invalid JSON: {}", e))?;
    let groups = v["result"].as_array().ok_or("no result array")?;
    if groups.is_empty() {
        return Err("no filter groups".into());
    }
    for g in groups {
        if !g["id"].is_string() || !g["filters"].is_array() {
            return Err("group without id/filters".into());
        }
    }
    Ok(v)
}

fn set(is_poe2: bool, v: Value) {
    if let Ok(mut s) = slot(is_poe2).write() {
        *s = Some(v);
    }
}

/// Startup: load the disk cache (or the bundled copy) so the UI has definitions
/// before any network call.
pub fn load_from_disk(is_poe2: bool) {
    let from_disk = cache_path(is_poe2)
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|body| parse_defs(&body).ok());
    let v = from_disk.or_else(|| parse_defs(if is_poe2 { BUNDLED_POE2 } else { BUNDLED_POE1 }).ok());
    if let Some(v) = v {
        set(is_poe2, v);
    }
}

/// Download fresh definitions; keeps the current ones on any failure.
pub async fn refresh(is_poe2: bool) -> Result<(), String> {
    let label = if is_poe2 { "PoE2" } else { "PoE1" };
    let resp = super::http::client()
        .get(api_url(is_poe2))
        .send()
        .await
        .map_err(|e| format!("{} filter definitions: {}", label, e))?;
    if !resp.status().is_success() {
        return Err(format!("{} filter definitions: HTTP {}", label, resp.status()));
    }
    let body = resp.text().await.map_err(|e| format!("{} filter definitions: {}", label, e))?;
    let v = parse_defs(&body).map_err(|e| format!("{} filter definitions rejected: {}", label, e))?;
    if let Some(path) = cache_path(is_poe2) {
        if let Err(e) = super::fs_util::write_atomic(&path, body.as_bytes()) {
            eprintln!("[FilterDefs] failed to save {:?}: {}", path, e);
        }
    }
    set(is_poe2, v);
    println!("[FilterDefs] Refreshed {} trade filter definitions", label);
    Ok(())
}

/// The definitions' `result` array (groups), loading from disk/bundle if needed.
pub fn get(is_poe2: bool) -> Option<Value> {
    let cached = slot(is_poe2).read().ok().and_then(|s| s.clone());
    let v = match cached {
        Some(v) => v,
        None => {
            load_from_disk(is_poe2);
            slot(is_poe2).read().ok().and_then(|s| s.clone())?
        }
    };
    Some(v["result"].clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_definitions_parse_and_have_core_groups() {
        for (body, groups) in [
            (BUNDLED_POE2, &["type_filters", "equipment_filters", "trade_filters"][..]),
            (BUNDLED_POE1, &["type_filters", "weapon_filters", "heist_filters", "trade_filters"][..]),
        ] {
            let v = parse_defs(body).expect("bundled definitions must parse");
            let ids: Vec<&str> = v["result"].as_array().unwrap().iter().filter_map(|g| g["id"].as_str()).collect();
            for g in groups {
                assert!(ids.contains(g), "bundled definitions miss {g}");
            }
        }
    }

    #[test]
    fn rejects_bad_bodies() {
        assert!(parse_defs("<html>maintenance</html>").is_err());
        assert!(parse_defs(r#"{"result":[]}"#).is_err());
        assert!(parse_defs(r#"{"result":[{"title":"x"}]}"#).is_err());
        assert!(parse_defs(r#"{"result":[{"id":"type_filters","filters":[]}]}"#).is_ok());
    }

    /// Filter ids are unique within a game, so the UI can find a filter's
    /// group by its id (e.g. ilvl is type_filters in PoE2, misc_filters in PoE1).
    #[test]
    fn filter_ids_are_unique_per_game() {
        for body in [BUNDLED_POE1, BUNDLED_POE2] {
            let v = parse_defs(body).unwrap();
            let mut seen = std::collections::HashSet::new();
            for g in v["result"].as_array().unwrap() {
                for f in g["filters"].as_array().unwrap() {
                    let id = f["id"].as_str().unwrap();
                    assert!(seen.insert(id.to_string()), "duplicate filter id {id}");
                }
            }
        }
    }
}
