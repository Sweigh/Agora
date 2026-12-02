//! Market tools data (`%APPDATA%\Agora\Market.json`): price alerts, the alert
//! log, watchlists and the trade ledger (portfolio).
//!
//! The frontend owns the record shapes (`src/utils/market.ts`); the backend
//! stores them as JSON objects with size limits, so a new field never needs a
//! backend change.
//!
//! User data: written atomically; an unparseable file is copied aside
//! (`fs_util::backup_corrupt_file`) before Agora starts empty, and saving is
//! refused if that backup failed, so a save can never destroy it.

use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::PathBuf;
use std::sync::Mutex;

const MAX_ALERTS: usize = 500;
/// The log keeps the newest entries
const MAX_ALERT_LOG: usize = 200;
const MAX_WATCHLISTS: usize = 100;
const MAX_LEDGER: usize = 20_000;
const MAX_FILE_BYTES: usize = 8 * 1024 * 1024;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct MarketData {
    #[serde(default)]
    pub alerts: Vec<Value>,
    #[serde(default)]
    pub alert_log: Vec<Value>,
    #[serde(default)]
    pub watchlists: Vec<Value>,
    #[serde(default)]
    pub ledger: Vec<Value>,
}

struct Store {
    data: MarketData,
    /// false after an unreadable file could not be backed up: refuse saves
    writable: bool,
    loaded: bool,
}

static STORE: Lazy<Mutex<Store>> =
    Lazy::new(|| Mutex::new(Store { data: MarketData::default(), writable: true, loaded: false }));

fn file_path() -> Option<PathBuf> {
    dirs::config_dir().map(|p| p.join("Agora").join("Market.json"))
}

fn ensure_loaded(store: &mut Store) {
    if store.loaded {
        return;
    }
    store.loaded = true;
    let Some(path) = file_path() else { return };
    let bytes = match std::fs::read(&path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return,
        Err(e) => {
            eprintln!("[Market] {:?} could not be read ({}); not overwriting it", path, e);
            store.writable = false;
            return;
        }
    };
    let text = String::from_utf8_lossy(&bytes);
    match serde_json::from_str::<MarketData>(text.trim_start_matches('\u{feff}')) {
        Ok(data) => store.data = data,
        Err(e) => match super::fs_util::backup_corrupt_file(&path) {
            Ok(bak) => eprintln!("[Market] Unreadable {:?} ({}); backed up to {:?}", path, e, bak),
            Err(be) => {
                eprintln!("[Market] Unreadable {:?} ({}), backup failed ({}); not overwriting it", path, e, be);
                store.writable = false;
            }
        },
    }
}

/// Check shapes and limits; trims the alert log to its newest entries.
fn validate(mut data: MarketData) -> Result<MarketData, String> {
    for (name, list) in [
        ("alerts", &data.alerts),
        ("alert log", &data.alert_log),
        ("watchlists", &data.watchlists),
        ("ledger", &data.ledger),
    ] {
        if list.iter().any(|v| !v.is_object()) {
            return Err(format!("Invalid {} entry", name));
        }
    }
    if data.alerts.len() > MAX_ALERTS {
        return Err(format!("At most {} alerts", MAX_ALERTS));
    }
    if data.watchlists.len() > MAX_WATCHLISTS {
        return Err(format!("At most {} watchlists", MAX_WATCHLISTS));
    }
    if data.ledger.len() > MAX_LEDGER {
        return Err(format!("At most {} ledger entries", MAX_LEDGER));
    }
    if data.alert_log.len() > MAX_ALERT_LOG {
        let excess = data.alert_log.len() - MAX_ALERT_LOG;
        data.alert_log.drain(..excess);
    }
    Ok(data)
}

pub fn get() -> MarketData {
    let mut store = STORE.lock().unwrap_or_else(|e| e.into_inner());
    ensure_loaded(&mut store);
    store.data.clone()
}

pub fn save(data: MarketData) -> Result<(), String> {
    let data = validate(data)?;
    let bytes = serde_json::to_vec(&data).map_err(|e| e.to_string())?;
    if bytes.len() > MAX_FILE_BYTES {
        return Err("Market data is too large".to_string());
    }
    let mut store = STORE.lock().unwrap_or_else(|e| e.into_inner());
    ensure_loaded(&mut store);
    if !store.writable {
        return Err("Market.json could not be read or backed up; not overwriting it".to_string());
    }
    let path = file_path().ok_or("Could not determine the data folder")?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    super::fs_util::write_atomic(&path, &bytes).map_err(|e| format!("Failed to save market data: {}", e))?;
    store.data = data;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn validation_rejects_non_objects_and_trims_the_log() {
        let bad = MarketData { alerts: vec![json!(1)], ..Default::default() };
        assert!(validate(bad).is_err());

        let log: Vec<Value> = (0..250).map(|i| json!({ "n": i })).collect();
        let data = validate(MarketData { alert_log: log, ..Default::default() }).unwrap();
        assert_eq!(data.alert_log.len(), MAX_ALERT_LOG);
        assert_eq!(data.alert_log[0]["n"], 50, "the newest entries are kept");

        let too_many = MarketData { alerts: (0..=MAX_ALERTS).map(|_| json!({})).collect(), ..Default::default() };
        assert!(validate(too_many).is_err());
    }

    #[test]
    fn missing_fields_load_as_empty() {
        let data: MarketData = serde_json::from_str(r#"{"alerts":[{"id":"a"}]}"#).unwrap();
        assert_eq!(data.alerts.len(), 1);
        assert!(data.ledger.is_empty());
    }
}
