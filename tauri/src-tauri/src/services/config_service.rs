// Config service - persists user preferences for AgoraTauri
// Stores config in %APPDATA%\Agora\AgoraTauri.json (separate from C# Agora's Config.json)

use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::RwLock;
use std::fs;

/// Configuration for AgoraTauri
/// Stored separately from C# Agora to avoid conflicts
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AgoraTauriConfig {
    /// Selected league for PoE1 (e.g., "Standard", "Hardcore")
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selected_league_poe1: Option<String>,

    /// Selected league for PoE2 (e.g., "Standard", "Hardcore")
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selected_league_poe2: Option<String>,
}

/// Cached config - loaded once and updated as needed
static CONFIG: Lazy<RwLock<AgoraTauriConfig>> = Lazy::new(|| {
    RwLock::new(load_config_from_disk().unwrap_or_default())
});

/// Get the config file path
/// Returns: %APPDATA%\Agora\AgoraTauri.json
fn get_config_path() -> Option<PathBuf> {
    dirs::config_dir().map(|p| p.join("Agora").join("AgoraTauri.json"))
}

/// Load config from disk
fn load_config_from_disk() -> Option<AgoraTauriConfig> {
    let path = get_config_path()?;
    if !path.exists() {
        return None;
    }

    let contents = fs::read_to_string(&path).ok()?;
    serde_json::from_str(&contents).ok()
}

/// Save config to disk
fn save_config_to_disk(config: &AgoraTauriConfig) -> Result<(), String> {
    let path = get_config_path()
        .ok_or_else(|| "Could not determine config path".to_string())?;

    // Ensure directory exists
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create config directory: {}", e))?;
    }

    let json = serde_json::to_string_pretty(config)
        .map_err(|e| format!("Failed to serialize config: {}", e))?;

    fs::write(&path, json)
        .map_err(|e| format!("Failed to write config file: {}", e))?;

    Ok(())
}

/// Get the current config (cached)
pub fn get_config() -> AgoraTauriConfig {
    CONFIG.read()
        .map(|guard| guard.clone())
        .unwrap_or_default()
}

/// Save config changes
pub fn save_config(config: &AgoraTauriConfig) -> Result<(), String> {
    // Update cache
    {
        let mut guard = CONFIG.write()
            .map_err(|e| format!("Failed to acquire config lock: {}", e))?;
        *guard = config.clone();
    }

    // Persist to disk
    save_config_to_disk(config)
}

/// Get selected league for a game version
/// Returns None if no preference saved (use default)
pub fn get_selected_league(is_poe2: bool) -> Option<String> {
    let config = get_config();
    if is_poe2 {
        config.selected_league_poe2
    } else {
        config.selected_league_poe1
    }
}

/// Set selected league for a game version
pub fn set_selected_league(league: &str, is_poe2: bool) -> Result<(), String> {
    let mut config = get_config();

    if is_poe2 {
        config.selected_league_poe2 = Some(league.to_string());
    } else {
        config.selected_league_poe1 = Some(league.to_string());
    }

    save_config(&config)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_config() {
        let config = AgoraTauriConfig::default();
        assert!(config.selected_league_poe1.is_none());
        assert!(config.selected_league_poe2.is_none());
    }

    #[test]
    fn test_config_serialization() {
        let config = AgoraTauriConfig {
            selected_league_poe1: Some("Standard".to_string()),
            selected_league_poe2: Some("Hardcore".to_string()),
        };

        let json = serde_json::to_string(&config).unwrap();
        let parsed: AgoraTauriConfig = serde_json::from_str(&json).unwrap();

        assert_eq!(parsed.selected_league_poe1, Some("Standard".to_string()));
        assert_eq!(parsed.selected_league_poe2, Some("Hardcore".to_string()));
    }
}
