// Config service - persists user preferences for AgoraTauri
// Stores config in %APPDATA%\Agora\AgoraTauri.json (separate from C# Agora's Config.json)

use once_cell::sync::Lazy;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::sync::RwLock;
use std::fs;

use super::mod_matching;

/// Tier for mod highlighting (matches C# ModHighlightTier)
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum ModHighlightTier {
    #[default]
    None = 0,
    Good = 1,
    Warning = 2,
    Dangerous = 3,
}

/// A mod with its highlight tier (matches C# TieredModConfig)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TieredModConfig {
    pub id: String,
    pub text: String,
    pub tier: ModHighlightTier,
}

/// Hotkey shortcut configuration (matches C# ConfigShortcut)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HotkeyConfig {
    pub enabled: bool,
    pub modifier: u8,      // Ctrl=0x2, Alt=0x1, Shift=0x4
    pub keycode: u32,      // Virtual key code
    pub fonction: String,  // Identifier: "run", "mapcheck", "config", "close"
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,  // Optional custom URL for link hotkeys
}

impl Default for HotkeyConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            modifier: 0,
            keycode: 0,
            fonction: String::new(),
            value: None,
        }
    }
}

/// Default hotkeys for new installations
fn default_hotkeys() -> Vec<HotkeyConfig> {
    vec![
        HotkeyConfig { enabled: true, modifier: 0x2, keycode: 68, fonction: "run".into(), value: None },      // Ctrl+D
        HotkeyConfig { enabled: true, modifier: 0x2, keycode: 88, fonction: "mapcheck".into(), value: None }, // Ctrl+X
        HotkeyConfig { enabled: true, modifier: 0x2, keycode: 79, fonction: "config".into(), value: None },   // Ctrl+O
        HotkeyConfig { enabled: true, modifier: 0, keycode: 27, fonction: "close".into(), value: None },       // Escape
        HotkeyConfig { enabled: false, modifier: 0x3, keycode: 68, fonction: "wiki".into(), value: None },    // Ctrl+Alt+D (disabled)
        HotkeyConfig { enabled: false, modifier: 0x6, keycode: 68, fonction: "ninja".into(), value: None },   // Ctrl+Shift+D (disabled)
        HotkeyConfig { enabled: false, modifier: 0x4, keycode: 84, fonction: "coe".into(), value: None },     // Shift+T (disabled)
        HotkeyConfig { enabled: false, modifier: 0, keycode: 116, fonction: "hideout".into(), value: None },  // F5 (disabled)
        HotkeyConfig { enabled: false, modifier: 0x6, keycode: 67, fonction: "signal_summary".into(), value: None }, // Ctrl+Shift+C (disabled)
    ]
}

/// Default opacity (100%)
fn default_opacity() -> f64 {
    100.0
}

/// Default background opacity (100%)
fn default_background_opacity() -> f64 {
    100.0
}

/// Default text opacity (100%)
fn default_text_opacity() -> f64 {
    100.0
}

/// Default true for search defaults
fn default_true() -> bool {
    true
}

/// Default history timeframe for currency view
fn default_history_timeframe() -> String {
    "7d".to_string()
}

/// Search defaults - which parameters to include in trade searches by default
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchDefaults {
    /// Include item category filter in search (e.g., "Rings", "Body Armours")
    #[serde(default = "default_true")]
    pub include_category: bool,

    /// Include base type filter in search (e.g., "Breach Ring", "Astral Plate")
    #[serde(default = "default_true")]
    pub include_base_type: bool,

    /// Include rarity filter in search (e.g., "Rare", "Magic")
    #[serde(default = "default_true")]
    pub include_rarity: bool,

    /// When true, fractured mods default to "Fractured" category in trade search.
    /// When false, they default to "Explicit" (wider search results).
    #[serde(default = "default_true")]
    pub search_fractured_as_fractured: bool,
}

impl Default for SearchDefaults {
    fn default() -> Self {
        Self {
            include_category: true,
            include_base_type: true,
            include_rarity: true,
            search_fractured_as_fractured: true,
        }
    }
}

/// Configuration for AgoraTauri
/// Stored separately from C# Agora to avoid conflicts
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgoraTauriConfig {
    /// Selected league for PoE1 (e.g., "Standard", "Hardcore")
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selected_league_poe1: Option<String>,

    /// Selected league for PoE2 (e.g., "Standard", "Hardcore")
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selected_league_poe2: Option<String>,

    /// PoE2 waystone mod highlighting tiers
    #[serde(default)]
    pub poe2_waystone_mods: Vec<TieredModConfig>,

    /// PoE1 map mod highlighting tiers (dangerous mods)
    #[serde(default)]
    pub dangerous_map_mods: Vec<TieredModConfig>,

    /// Hotkey shortcuts
    #[serde(default = "default_hotkeys")]
    pub hotkeys: Vec<HotkeyConfig>,

    /// Window opacity (0-100 percent) - LEGACY: kept for backward compat, migrated to background_opacity
    #[serde(default = "default_opacity", skip_serializing)]
    pub opacity: f64,

    /// Background opacity (0-100 percent) - affects containers, panels, backgrounds
    #[serde(default = "default_background_opacity")]
    pub background_opacity: f64,

    /// Text opacity (0-100 percent) - affects all text elements
    #[serde(default = "default_text_opacity")]
    pub text_opacity: f64,

    /// Window X position (None = use default/center)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window_x: Option<i32>,

    /// Window Y position (None = use default/center)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window_y: Option<i32>,

    /// Window width in physical pixels (None = use default from tauri.conf.json)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window_width: Option<u32>,

    /// Window height in physical pixels (None = use default from tauri.conf.json)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window_height: Option<u32>,

    /// PoE1 installation path (folder containing PathOfExile.exe)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub poe1_install_path: Option<String>,

    /// PoE2 installation path (folder containing PathOfExile2.exe)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub poe2_install_path: Option<String>,

    /// Search defaults - which parameters to include in trade searches by default
    #[serde(default)]
    pub search_defaults: SearchDefaults,

    /// Auto-close window when it loses focus (user clicks back to game)
    #[serde(default = "default_true")]
    pub auto_close_on_blur: bool,

    /// Use descriptive (full word) affix labels instead of abbreviated
    /// When false (default): "P5", "S2", "Imp", "Craft"
    /// When true: "T5 Prefix", "T2 Suffix", "Implicit", "Crafted"
    #[serde(default)]
    pub descriptive_affix_labels: bool,

    /// Last detected/selected game version (true = PoE2, false = PoE1)
    /// Used on startup when no game is currently running
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_game_is_poe2: Option<bool>,

    /// Favorite currencies for PoE1 (pinned to top of pricing table)
    #[serde(default)]
    pub currency_favorites_poe1: Vec<String>,

    /// Favorite currencies for PoE2 (pinned to top of pricing table)
    #[serde(default)]
    pub currency_favorites_poe2: Vec<String>,

    /// Default history timeframe for currency chart ("today", "7d", "14d", "30d", "all")
    #[serde(default = "default_history_timeframe")]
    pub currency_history_timeframe: String,

    /// POESESSID cookie value for stash tab API access
    #[serde(skip_serializing_if = "Option::is_none")]
    pub poe_session_id: Option<String>,

    /// PoE account name (needed for character-window API)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub poe_account_name: Option<String>,

    /// Stash tab IDs selected for monitoring
    #[serde(default)]
    pub stash_monitored_tabs: Vec<String>,

    /// Stash minimum tier score filter
    #[serde(default)]
    pub stash_min_score: Option<u32>,

    /// Stash view mode ("all" or "by-tab")
    #[serde(default)]
    pub stash_view_mode: Option<String>,

    /// Stash auto-poll toggle
    #[serde(default)]
    pub stash_auto_poll: Option<bool>,

    /// Stash item filter ("equipment" or "jewels")
    #[serde(default)]
    pub stash_item_filter: Option<String>,
}

impl Default for AgoraTauriConfig {
    fn default() -> Self {
        Self {
            selected_league_poe1: None,
            selected_league_poe2: None,
            poe2_waystone_mods: Vec::new(),
            dangerous_map_mods: Vec::new(),
            hotkeys: default_hotkeys(),
            opacity: default_opacity(),
            background_opacity: default_background_opacity(),
            text_opacity: default_text_opacity(),
            window_x: None,
            window_y: None,
            window_width: None,
            window_height: None,
            poe1_install_path: None,
            poe2_install_path: None,
            search_defaults: SearchDefaults::default(),
            auto_close_on_blur: true,
            descriptive_affix_labels: false,
            last_game_is_poe2: None,
            currency_favorites_poe1: Vec::new(),
            currency_favorites_poe2: Vec::new(),
            currency_history_timeframe: default_history_timeframe(),
            poe_session_id: None,
            poe_account_name: None,
            stash_monitored_tabs: Vec::new(),
            stash_min_score: None,
            stash_view_mode: None,
            stash_auto_poll: None,
            stash_item_filter: None,
        }
    }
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

/// Get currency favorites for a game version
pub fn get_currency_favorites(is_poe2: bool) -> Vec<String> {
    let config = get_config();
    if is_poe2 {
        config.currency_favorites_poe2
    } else {
        config.currency_favorites_poe1
    }
}

/// Toggle a currency favorite (add if not present, remove if present)
pub fn toggle_currency_favorite(name: &str, is_poe2: bool) -> Result<Vec<String>, String> {
    let mut config = get_config();
    let favorites = if is_poe2 {
        &mut config.currency_favorites_poe2
    } else {
        &mut config.currency_favorites_poe1
    };

    if let Some(pos) = favorites.iter().position(|f| f == name) {
        favorites.remove(pos);
    } else {
        favorites.push(name.to_string());
    }

    let result = favorites.clone();
    save_config(&config)?;
    Ok(result)
}

/// Normalize mod text for comparison (replace numbers with #)
pub(crate) fn normalize_mod_text(text: &str) -> String {
    lazy_static::lazy_static! {
        static ref NUM_RE: Regex = Regex::new(r"\d+(\.\d+)?").unwrap();
    }
    NUM_RE.replace_all(text, "#").to_lowercase()
}

/// Generate a text-based ID for mods without stat IDs
fn generate_text_id(mod_text: &str) -> String {
    let normalized = normalize_mod_text(mod_text);
    let mut hasher = DefaultHasher::new();
    normalized.hash(&mut hasher);
    format!("text_{:x}", hasher.finish())
}

/// Get the tier for a mod by stat ID or text.
/// Supports fuzzy matching: if direct text match fails, tries variants
/// (boolean↔percentage, reduced↔increased, plural↔singular) to bridge
/// the gap between clipboard text and filter database text.
pub fn get_mod_tier(stat_id: &str, mod_text: &str, is_poe1_map: bool) -> ModHighlightTier {
    let config = get_config();
    let mods = if is_poe1_map {
        &config.dangerous_map_mods
    } else {
        &config.poe2_waystone_mods
    };

    // Try stat ID first
    if !stat_id.is_empty() {
        if let Some(found) = mods.iter().find(|m| m.id.contains(stat_id)) {
            return found.tier;
        }
    }

    // Direct text match (normalized)
    let normalized = normalize_mod_text(mod_text);
    if let Some(found) = mods.iter().find(|m| normalize_mod_text(&m.text) == normalized) {
        return found.tier;
    }

    // Fuzzy variant matching: e.g., clipboard "monsters maim on hit with attacks"
    // → variant "monsters have #% chance to maim on hit with attacks"
    // which matches stored filter text from the area mod pool
    let variants = mod_matching::generate_match_variants(&normalized);
    for variant in &variants[1..] { // Skip index 0 (original, already tried above)
        if let Some(found) = mods.iter().find(|m| normalize_mod_text(&m.text) == *variant) {
            return found.tier;
        }
    }

    ModHighlightTier::None
}

/// Set the tier for a mod
pub fn set_mod_tier(
    stat_id: &str,
    mod_text: &str,
    tier: ModHighlightTier,
    is_poe1_map: bool,
) -> Result<(), String> {
    let mut config = get_config();
    let mods = if is_poe1_map {
        &mut config.dangerous_map_mods
    } else {
        &mut config.poe2_waystone_mods
    };

    let id = if stat_id.is_empty() {
        generate_text_id(mod_text)
    } else {
        stat_id.to_string()
    };

    let normalized = normalize_mod_text(mod_text);

    // Remove existing entry if any (by ID or normalized text)
    mods.retain(|m| m.id != id && normalize_mod_text(&m.text) != normalized);

    // Add new entry if tier is not None
    if tier != ModHighlightTier::None {
        mods.push(TieredModConfig {
            id,
            text: mod_text.to_string(),
            tier,
        });
    }

    save_config(&config)
}

/// Get all mod tiers for a game version
pub fn get_all_mod_tiers(is_poe1_map: bool) -> Vec<TieredModConfig> {
    let config = get_config();
    if is_poe1_map {
        config.dangerous_map_mods
    } else {
        config.poe2_waystone_mods
    }
}

// ============================================
// Hotkey Configuration Functions
// ============================================

/// Get all configured hotkeys, merging in any new defaults that were added since the config was saved.
/// This ensures new hotkeys appear in the settings panel for existing users.
pub fn get_hotkeys() -> Vec<HotkeyConfig> {
    let mut hotkeys = get_config().hotkeys;
    let defaults = default_hotkeys();

    // Add any default hotkeys that don't exist in the saved config
    for default_hk in &defaults {
        if !hotkeys.iter().any(|h| h.fonction == default_hk.fonction) {
            hotkeys.push(default_hk.clone());
        }
    }

    hotkeys
}

/// Set a hotkey configuration by fonction identifier
pub fn set_hotkey(fonction: &str, enabled: bool, modifier: u8, keycode: u32) -> Result<(), String> {
    let mut config = get_config();

    if let Some(hk) = config.hotkeys.iter_mut().find(|h| h.fonction == fonction) {
        hk.enabled = enabled;
        hk.modifier = modifier;
        hk.keycode = keycode;
    } else {
        // Add new hotkey if not found
        config.hotkeys.push(HotkeyConfig {
            enabled,
            modifier,
            keycode,
            fonction: fonction.to_string(),
            value: None,
        });
    }

    save_config(&config)
}

/// Get a specific hotkey by fonction identifier
#[allow(dead_code)]
pub fn get_hotkey(fonction: &str) -> Option<HotkeyConfig> {
    get_config().hotkeys.into_iter().find(|h| h.fonction == fonction)
}

// ============================================
// Opacity Configuration Functions
// ============================================

/// Get the background opacity setting (0-100)
pub fn get_background_opacity() -> f64 {
    let config = get_config();
    // Migrate from legacy opacity if background_opacity is default and opacity was set
    if config.background_opacity == 100.0 && config.opacity != 100.0 {
        config.opacity
    } else {
        config.background_opacity
    }
}

/// Set the background opacity (0-100)
/// Clamps to valid range (10-100) to ensure window remains visible
pub fn set_background_opacity(opacity: f64) -> Result<(), String> {
    let mut config = get_config();
    config.background_opacity = opacity.clamp(10.0, 100.0);
    save_config(&config)
}

/// Get the text opacity setting (0-100)
pub fn get_text_opacity() -> f64 {
    get_config().text_opacity
}

/// Set the text opacity (0-100)
/// Clamps to valid range (10-100) to ensure text remains readable
pub fn set_text_opacity(opacity: f64) -> Result<(), String> {
    let mut config = get_config();
    config.text_opacity = opacity.clamp(10.0, 100.0);
    save_config(&config)
}

// ============================================
// Window Position Configuration Functions
// ============================================

/// Get the saved window position (x, y)
/// Returns None for either coordinate if not previously saved
pub fn get_window_position() -> (Option<i32>, Option<i32>) {
    let config = get_config();
    (config.window_x, config.window_y)
}

/// Save the window position
pub fn set_window_position(x: i32, y: i32) -> Result<(), String> {
    let mut config = get_config();
    config.window_x = Some(x);
    config.window_y = Some(y);
    save_config(&config)
}

/// Get the saved window size (width, height)
/// Returns None for either dimension if not previously saved
pub fn get_window_size() -> (Option<u32>, Option<u32>) {
    let config = get_config();
    (config.window_width, config.window_height)
}

/// Save the window size
pub fn set_window_size(width: u32, height: u32) -> Result<(), String> {
    let mut config = get_config();
    config.window_width = Some(width);
    config.window_height = Some(height);
    save_config(&config)
}

// ============================================
// Game Install Path Configuration Functions
// ============================================

/// Get the PoE1 installation path
pub fn get_poe1_install_path() -> Option<String> {
    get_config().poe1_install_path
}

/// Set the PoE1 installation path
pub fn set_poe1_install_path(path: Option<String>) -> Result<(), String> {
    let mut config = get_config();
    config.poe1_install_path = path;
    save_config(&config)
}

/// Get the PoE2 installation path
pub fn get_poe2_install_path() -> Option<String> {
    get_config().poe2_install_path
}

/// Set the PoE2 installation path
pub fn set_poe2_install_path(path: Option<String>) -> Result<(), String> {
    let mut config = get_config();
    config.poe2_install_path = path;
    save_config(&config)
}

/// Get install path for a game version
#[allow(dead_code)]
pub fn get_install_path(is_poe2: bool) -> Option<String> {
    if is_poe2 {
        get_poe2_install_path()
    } else {
        get_poe1_install_path()
    }
}

// ============================================
// Search Defaults Configuration Functions
// ============================================

/// Get the search defaults settings
pub fn get_search_defaults() -> SearchDefaults {
    get_config().search_defaults
}

/// Set the search defaults settings
pub fn set_search_defaults(defaults: SearchDefaults) -> Result<(), String> {
    let mut config = get_config();
    config.search_defaults = defaults;
    save_config(&config)
}

// ============================================
// Auto-Close on Blur Configuration Functions
// ============================================

/// Get the auto-close on blur setting
pub fn get_auto_close_on_blur() -> bool {
    get_config().auto_close_on_blur
}

/// Set the auto-close on blur setting
pub fn set_auto_close_on_blur(enabled: bool) -> Result<(), String> {
    let mut config = get_config();
    config.auto_close_on_blur = enabled;
    save_config(&config)
}

// ============================================
// Display: Affix Label Mode
// ============================================

/// Get whether descriptive affix labels are enabled
pub fn get_descriptive_affix_labels() -> bool {
    get_config().descriptive_affix_labels
}

/// Set whether descriptive affix labels are enabled
pub fn set_descriptive_affix_labels(enabled: bool) -> Result<(), String> {
    let mut config = get_config();
    config.descriptive_affix_labels = enabled;
    save_config(&config)
}

// ============================================
// Game Version Persistence Functions
// ============================================

/// Get the last saved game version (default: false = PoE1)
pub fn get_last_game_is_poe2() -> bool {
    get_config().last_game_is_poe2.unwrap_or(false)
}

/// Set the last active game version
pub fn set_last_game_is_poe2(is_poe2: bool) -> Result<(), String> {
    let mut config = get_config();
    config.last_game_is_poe2 = Some(is_poe2);
    save_config(&config)
}

// ============================================
// Currency History Timeframe Functions
// ============================================

/// Get the default history timeframe for currency chart
pub fn get_currency_history_timeframe() -> String {
    let config = get_config();
    let tf = &config.currency_history_timeframe;
    match tf.as_str() {
        "today" | "7d" | "14d" | "30d" | "all" => tf.clone(),
        _ => "all".to_string(),
    }
}

/// Set the default history timeframe for currency chart
pub fn set_currency_history_timeframe(timeframe: &str) -> Result<(), String> {
    match timeframe {
        "today" | "7d" | "14d" | "30d" | "all" => {},
        _ => return Err(format!("Invalid timeframe: '{}'. Must be one of: today, 7d, 14d, 30d, all", timeframe)),
    }
    let mut config = get_config();
    config.currency_history_timeframe = timeframe.to_string();
    save_config(&config)
}

// ============================================
// PoE Session (POESESSID) Configuration Functions
// ============================================

/// Get the saved PoE session ID
pub fn get_poe_session_id() -> Option<String> {
    get_config().poe_session_id
}

/// Get the saved PoE account name
pub fn get_poe_account_name() -> Option<String> {
    get_config().poe_account_name
}

/// Set the PoE session ID and account name
pub fn set_poe_session(session_id: &str, account_name: &str) -> Result<(), String> {
    let mut config = get_config();
    config.poe_session_id = Some(session_id.to_string());
    config.poe_account_name = Some(account_name.to_string());
    save_config(&config)
}

/// Clear the PoE session (logout)
pub fn clear_poe_session() -> Result<(), String> {
    let mut config = get_config();
    config.poe_session_id = None;
    config.poe_account_name = None;
    save_config(&config)
}

// ============================================
// Stash Preferences
// ============================================

#[derive(Serialize, Deserialize, Clone)]
pub struct StashPreferences {
    pub monitored_tabs: Vec<String>,
    pub min_score: Option<u32>,
    pub view_mode: Option<String>,
    pub auto_poll: Option<bool>,
    #[serde(default)]
    pub item_filter: Option<String>,
}

pub fn get_stash_preferences() -> StashPreferences {
    let config = get_config();
    StashPreferences {
        monitored_tabs: config.stash_monitored_tabs,
        min_score: config.stash_min_score,
        view_mode: config.stash_view_mode,
        auto_poll: config.stash_auto_poll,
        item_filter: config.stash_item_filter,
    }
}

pub fn save_stash_preferences(prefs: &StashPreferences) -> Result<(), String> {
    let mut config = get_config();
    config.stash_monitored_tabs = prefs.monitored_tabs.clone();
    config.stash_min_score = prefs.min_score;
    config.stash_view_mode = prefs.view_mode.clone();
    config.stash_auto_poll = prefs.auto_poll;
    config.stash_item_filter = prefs.item_filter.clone();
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
            poe2_waystone_mods: vec![],
            dangerous_map_mods: vec![],
            hotkeys: default_hotkeys(),
            opacity: 100.0,
            background_opacity: 80.0,
            text_opacity: 100.0,
            window_x: Some(100),
            window_y: Some(200),
            window_width: Some(500),
            window_height: Some(700),
            poe1_install_path: Some("C:\\Games\\PoE1".to_string()),
            poe2_install_path: Some("C:\\Games\\PoE2".to_string()),
            search_defaults: SearchDefaults::default(),
            auto_close_on_blur: true,
            descriptive_affix_labels: false,
            last_game_is_poe2: None,
            currency_favorites_poe1: vec!["Divine Orb".to_string()],
            currency_favorites_poe2: vec![],
            currency_history_timeframe: "1w".to_string(),
            poe_session_id: None,
            poe_account_name: None,
        };

        let json = serde_json::to_string(&config).unwrap();
        let parsed: AgoraTauriConfig = serde_json::from_str(&json).unwrap();

        assert_eq!(parsed.selected_league_poe1, Some("Standard".to_string()));
        assert_eq!(parsed.selected_league_poe2, Some("Hardcore".to_string()));
        assert_eq!(parsed.hotkeys.len(), 4);
        assert_eq!(parsed.background_opacity, 80.0);
        assert_eq!(parsed.text_opacity, 100.0);
        assert_eq!(parsed.window_x, Some(100));
        assert_eq!(parsed.window_y, Some(200));
        assert_eq!(parsed.window_width, Some(500));
        assert_eq!(parsed.window_height, Some(700));
        assert_eq!(parsed.poe1_install_path, Some("C:\\Games\\PoE1".to_string()));
        assert_eq!(parsed.poe2_install_path, Some("C:\\Games\\PoE2".to_string()));
    }

    #[test]
    fn test_normalize_mod_text() {
        assert_eq!(
            normalize_mod_text("Monsters deal 150% extra Damage as Fire"),
            "#% extra damage as fire"
        );
        assert_eq!(
            normalize_mod_text("+25% to Monster Physical Damage Reduction"),
            "+#% to monster physical damage reduction"
        );
    }

    #[test]
    fn test_mod_highlight_tier_serialization() {
        let good = ModHighlightTier::Good;
        let json = serde_json::to_string(&good).unwrap();
        assert_eq!(json, "\"Good\"");

        let parsed: ModHighlightTier = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, ModHighlightTier::Good);
    }
}
