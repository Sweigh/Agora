// Config service - persists user preferences for AgoraTauri
// Stores config in %APPDATA%\Agora\AgoraTauri.json (separate from C# Agora's Config.json)

use once_cell::sync::Lazy;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::hash_map::DefaultHasher;
use std::collections::BTreeMap;
use std::hash::{Hash, Hasher};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{PoisonError, RwLock, RwLockWriteGuard};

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
    pub fonction: String,  // Identifier: "run", "quickcheck", "mapcheck", "mapquickcheck", "config", "close", ...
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
        // The quick checks are the plain keys, the full views Shift (user's
        // choice, Dec 5 2026; until then Ctrl+D / Ctrl+X opened Agora and the
        // quick checks were Ctrl+Shift+D / X). Older configs keep their keys:
        // see `fallback_combo`.
        HotkeyConfig { enabled: true, modifier: 0x2, keycode: 68, fonction: "quickcheck".into(), value: None }, // Ctrl+D: price check that searches right away
        HotkeyConfig { enabled: true, modifier: 0x6, keycode: 68, fonction: "run".into(), value: None },      // Ctrl+Shift+D: price check → the Filters tab
        HotkeyConfig { enabled: true, modifier: 0x2, keycode: 88, fonction: "mapquickcheck".into(), value: None }, // Ctrl+X: the map / waystone / tablet's mods in a popup at the cursor
        HotkeyConfig { enabled: true, modifier: 0x6, keycode: 88, fonction: "mapcheck".into(), value: None }, // Ctrl+Shift+X: map check → the Mods view
        HotkeyConfig { enabled: true, modifier: 0x2, keycode: 79, fonction: "config".into(), value: None },   // Ctrl+O
        HotkeyConfig { enabled: true, modifier: 0, keycode: 27, fonction: "close".into(), value: None },       // Escape
        HotkeyConfig { enabled: false, modifier: 0x3, keycode: 68, fonction: "wiki".into(), value: None },    // Ctrl+Alt+D (disabled)
        HotkeyConfig { enabled: false, modifier: 0x3, keycode: 78, fonction: "ninja".into(), value: None },   // Ctrl+Alt+N (disabled; was Ctrl+Shift+D until the quick price check took it, Dec 3 2026)
        HotkeyConfig { enabled: false, modifier: 0x4, keycode: 84, fonction: "coe".into(), value: None },     // Shift+T (disabled)
        HotkeyConfig { enabled: false, modifier: 0, keycode: 116, fonction: "hideout".into(), value: None },  // F5 (disabled)
        HotkeyConfig { enabled: false, modifier: 0x6, keycode: 67, fonction: "signal_summary".into(), value: None }, // Ctrl+Shift+C (disabled)
        HotkeyConfig { enabled: true, modifier: 0x3, keycode: 76, fonction: "live".into(), value: None },     // Ctrl+Alt+L: open Live searches
    ]
}

/// Most transparent the UI can be made, in percent (the UI stays at least 10%
/// opaque, so it never disappears completely)
pub const UI_TRANSPARENCY_MAX: f64 = 90.0;

/// Default text size (100% = the built-in font sizes)
fn default_text_scale() -> f64 {
    100.0
}

/// Allowed text size range in percent
pub const TEXT_SCALE_MIN: f64 = 80.0;
pub const TEXT_SCALE_MAX: f64 = 150.0;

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

    /// LEGACY on/off for the base type (true = normal & magic items only, as
    /// before Dec 2 2026). Read only when `base_type_mode` is missing; kept in
    /// step with it on save so an older Agora still reads something sensible.
    #[serde(default = "default_true")]
    pub include_base_type: bool,

    /// Which items search by their base type: "always", "normal_magic" (rares
    /// and jewels without it: their mods set the price) or "never". Maps and
    /// waystones always do (the base is the map). Empty = derive from
    /// `include_base_type` (files from before the setting).
    #[serde(default)]
    pub base_type_mode: String,

    /// Default Listing type (query.status): "securable" (Instant Buyout),
    /// "available", "onlineleague", "online" or "any"
    #[serde(default = "default_listing_status")]
    pub listing_status: String,

    /// One listing per seller (trade_filters.collapse)
    #[serde(default)]
    pub collapse_by_account: bool,

    /// Include rarity filter in search (e.g., "Rare", "Magic")
    #[serde(default = "default_true")]
    pub include_rarity: bool,

    /// When true, fractured mods default to "Fractured" category in trade search.
    /// When false, they default to "Explicit" (wider search results).
    #[serde(default = "default_true")]
    pub search_fractured_as_fractured: bool,

    /// PoE2: when true, revealed desecrated mods default to the "Desecrated"
    /// category (only items with that mod desecrated). When false, "Explicit"
    /// (the stat from any source: an Explicit filter matches desecrated rolls).
    #[serde(default = "default_true")]
    pub search_desecrated_as_desecrated: bool,

    /// Rare items: affixes up to this tier start enabled (1 = T1 only, 2 = T1-T2,
    /// 3 = T1-T3). Fractured, essence and corrupted-implicit rules apply anyway.
    #[serde(default = "default_rare_max_tier")]
    pub rare_max_tier: u8,

    /// Rare items with no affix up to `rare_max_tier`: enable their best-tier
    /// affixes instead (smartDefaults RARE_FALLBACK_MODS); off = none
    #[serde(default = "default_true")]
    pub rare_best_mods_fallback: bool,

    /// The minimum an enabled mod starts with: "tier_floor" (the bottom of its
    /// tier), "own_value" (the item's roll) or "below_own" (`min_below_pct`
    /// below the roll). Never stricter than the item itself.
    #[serde(default = "default_min_mode")]
    pub min_mode: String,

    /// Percent below the item's own roll for `min_mode` "below_own" (1-50)
    #[serde(default = "default_min_below_pct")]
    pub min_below_pct: f64,

    /// Life and resistance lines: "mods" (each line) or "totals" (GGG's pseudo
    /// totals instead of the flat life / resistance lines they replace)
    #[serde(default = "default_life_res_mode")]
    pub life_res_mode: String,

    /// Uniques: an enabled roll's minimum is the item's roll less this percent
    /// of the roll's RANGE (0 = the exact roll; 0-50). Same idea as Awakened
    /// PoE Trade / Exiled Exchange 2's "±%" (user, Dec 5 2026): copies rolled
    /// almost as well count too. A perfect roll is still searched exactly.
    #[serde(default = "default_unique_roll_tolerance")]
    pub unique_roll_tolerance: f64,

    /// Uniques: filter every roll, not only when there are 3 or fewer (off by
    /// default: minimums on 4+ rolls leave little to price against)
    #[serde(default)]
    pub unique_filter_all_rolls: bool,
}

pub const MIN_MODE_TIER_FLOOR: &str = "tier_floor";
pub const MIN_MODE_OWN_VALUE: &str = "own_value";
pub const MIN_MODE_BELOW_OWN: &str = "below_own";
pub const LIFE_RES_MODS: &str = "mods";
pub const LIFE_RES_TOTALS: &str = "totals";
pub const MIN_BELOW_PCT_MAX: f64 = 50.0;

fn default_rare_max_tier() -> u8 {
    2
}

fn default_min_mode() -> String {
    MIN_MODE_TIER_FLOOR.to_string()
}

fn default_min_below_pct() -> f64 {
    10.0
}

fn default_life_res_mode() -> String {
    LIFE_RES_MODS.to_string()
}

fn default_unique_roll_tolerance() -> f64 {
    10.0
}

pub const UNIQUE_ROLL_TOLERANCE_MAX: f64 = 50.0;

impl Default for SearchDefaults {
    fn default() -> Self {
        Self {
            include_category: true,
            include_base_type: true,
            base_type_mode: BASE_TYPE_NORMAL_MAGIC.to_string(),
            listing_status: default_listing_status(),
            collapse_by_account: false,
            include_rarity: true,
            search_fractured_as_fractured: true,
            search_desecrated_as_desecrated: true,
            rare_max_tier: default_rare_max_tier(),
            rare_best_mods_fallback: true,
            min_mode: default_min_mode(),
            min_below_pct: default_min_below_pct(),
            life_res_mode: default_life_res_mode(),
            unique_roll_tolerance: default_unique_roll_tolerance(),
            unique_filter_all_rolls: false,
        }
    }
}

pub const BASE_TYPE_ALWAYS: &str = "always";
pub const BASE_TYPE_NORMAL_MAGIC: &str = "normal_magic";
pub const BASE_TYPE_NEVER: &str = "never";

/// Listing types GGG's trade API accepts (query.status, both games)
const LISTING_STATUSES: &[&str] = &["securable", "available", "onlineleague", "online", "any"];

fn default_listing_status() -> String {
    "securable".to_string()
}

impl SearchDefaults {
    /// Fill in / repair the newer fields: a missing or unknown base type mode
    /// comes from the old on/off, an unknown listing type becomes Instant Buyout.
    /// The old on/off follows the mode, so an older Agora reads something close.
    fn normalized(mut self) -> Self {
        if ![BASE_TYPE_ALWAYS, BASE_TYPE_NORMAL_MAGIC, BASE_TYPE_NEVER].contains(&self.base_type_mode.as_str()) {
            self.base_type_mode = if self.include_base_type { BASE_TYPE_NORMAL_MAGIC } else { BASE_TYPE_NEVER }.to_string();
        }
        self.include_base_type = self.base_type_mode != BASE_TYPE_NEVER;
        if !LISTING_STATUSES.contains(&self.listing_status.as_str()) {
            self.listing_status = default_listing_status();
        }
        self.rare_max_tier = self.rare_max_tier.clamp(1, 3);
        if ![MIN_MODE_TIER_FLOOR, MIN_MODE_OWN_VALUE, MIN_MODE_BELOW_OWN].contains(&self.min_mode.as_str()) {
            self.min_mode = default_min_mode();
        }
        self.min_below_pct = if self.min_below_pct.is_finite() {
            self.min_below_pct.round().clamp(1.0, MIN_BELOW_PCT_MAX)
        } else {
            default_min_below_pct()
        };
        if ![LIFE_RES_MODS, LIFE_RES_TOTALS].contains(&self.life_res_mode.as_str()) {
            self.life_res_mode = default_life_res_mode();
        }
        self.unique_roll_tolerance = if self.unique_roll_tolerance.is_finite() {
            self.unique_roll_tolerance.round().clamp(0.0, UNIQUE_ROLL_TOLERANCE_MAX)
        } else {
            default_unique_roll_tolerance()
        };
        self
    }
}

/// One guide's progress (Help → Guides, `src/utils/guides.ts`).
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct GuideProgress {
    /// Id of the step to resume at ("" = from the start)
    #[serde(default)]
    pub step: String,
    /// Finished to the last step
    #[serde(default)]
    pub completed: bool,
    /// Closed before the end ("Not now" / ✕): never started on its own again;
    /// Help → Guides offers Resume
    #[serde(default)]
    pub dismissed: bool,
    /// Last change, Unix seconds
    #[serde(default)]
    pub updated_at: i64,
}

/// Guided tours (Dec 4 2026). `None` in a config = a user from before the
/// guides existed: offered once by toast, never started on their own.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct GuidesConfig {
    /// This config was created by a fresh install (no AgoraTauri.json at the
    /// launch that created it): Getting Started starts on its own
    #[serde(default)]
    pub new_install: bool,
    /// The one-time "guided tours are here" toast was shown (existing users)
    #[serde(default)]
    pub offered: bool,
    /// guide id -> progress
    #[serde(default)]
    pub progress: BTreeMap<String, GuideProgress>,
}

/// The guide that runs on first start
pub const GETTING_STARTED: &str = "getting-started";
/// Most guides kept (ids are a fixed set in the frontend; this only bounds the file)
const MAX_GUIDES: usize = 32;
/// Longest guide or step id
const MAX_GUIDE_ID: usize = 40;

/// Guide and step ids: lowercase letters, digits and "-", 1..=40 characters
fn valid_guide_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_GUIDE_ID
        && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Should Getting Started open on its own at this launch? (pure, for tests)
/// Only while it's neither finished nor put off, and only for a fresh install
/// or when no game folder is known for either game (game data can't be read).
pub fn autostart_getting_started(guides: Option<&GuidesConfig>, has_game_path: bool) -> bool {
    let progress = guides.and_then(|g| g.progress.get(GETTING_STARTED));
    if progress.is_some_and(|p| p.completed || p.dismissed) {
        return false;
    }
    guides.is_some_and(|g| g.new_install) || !has_game_path
}

/// Should the one-time "guided tours are here" toast be shown? (pure)
/// For users from before the guides only, and only once.
pub fn offer_guides(guides: Option<&GuidesConfig>) -> bool {
    match guides {
        None => true,
        Some(g) => !g.new_install && !g.offered,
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

    /// Leagues seen and new leagues not yet answered, per game (see
    /// `league_service::note_new_leagues`). None until the first league download.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub league_watch_poe1: Option<LeagueWatch>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub league_watch_poe2: Option<LeagueWatch>,

    /// PoE2 waystone mod highlighting tiers
    #[serde(default)]
    pub poe2_waystone_mods: Vec<TieredModConfig>,

    /// PoE2 tablet mods the user marked as wanted (Mods view → Tablets).
    /// Kept apart from the waystone tiers: tablet and waystone lines can share
    /// a trade stat ("Map / Area contains an additional Essence"), so one list
    /// would mark both. `id` = "tablet.<RePoE mod id>".
    #[serde(default)]
    pub poe2_tablet_mods: Vec<TieredModConfig>,

    /// PoE1 map mod highlighting tiers (dangerous mods)
    #[serde(default)]
    pub dangerous_map_mods: Vec<TieredModConfig>,

    /// Hotkey shortcuts
    #[serde(default = "default_hotkeys")]
    pub hotkeys: Vec<HotkeyConfig>,

    /// Transparency of the whole Agora UI in percent (0 = solid, up to 90).
    /// Replaced `opacity`, `background_opacity` and `text_opacity` (Dec 2 2026);
    /// those keys are ignored when an older file is read and dropped on save.
    #[serde(default)]
    pub ui_transparency: f64,

    /// With Transparency on: Agora turns solid while the mouse is over it and
    /// fades back when the mouse leaves (default on)
    #[serde(default = "default_true")]
    pub ui_solid_on_hover: bool,

    /// With Transparency on: when a price check or another action shows
    /// something, Agora stays solid until the user clicks outside it (default on)
    #[serde(default = "default_true")]
    pub ui_solid_on_show: bool,

    /// Text size in percent of the built-in font sizes (80-150)
    #[serde(default = "default_text_scale")]
    pub text_scale: f64,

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

    /// Send logged-out searches through the verified search view (`search_view`)
    #[serde(default = "default_true")]
    pub verified_searches: bool,

    /// Searches in the search view run as the user's account (its Trade Site
    /// login): the user's answer, None until they have been asked
    #[serde(default)]
    pub search_account: Option<bool>,

    /// Window maximized when last saved (restored at startup; the saved size
    /// stays the normal, un-maximized size)
    #[serde(default)]
    pub window_maximized: bool,

    /// Window pinned (title-bar pin): stays open (no auto-close, Escape doesn't
    /// hide it, the global close hotkey isn't held) and is shown at startup
    #[serde(default)]
    pub window_pinned: bool,

    /// Use descriptive (full word) affix labels instead of abbreviated
    /// When false (default): "P5", "S2", "Imp", "Craft"
    /// When true: "T5 Prefix", "T2 Suffix", "Implicit", "Crafted"
    #[serde(default)]
    pub descriptive_affix_labels: bool,

    /// Colour theme (Settings > Display > Theme): one of `THEMES`. None = the
    /// default, Agora Dark (not written, so old files stay as they are).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<String>,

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

    /// LEGACY: POESESSID used to be stored here in plain text. It now lives in
    /// Windows Credential Manager (`credential_store`); a value still found here
    /// is moved there by `migrate_legacy_session()` at startup and removed.
    /// Never write a session id to this field.
    #[serde(default, skip_serializing_if = "Option::is_none")]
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

    /// Guided tours: progress, first-run state (see GuidesConfig)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guides: Option<GuidesConfig>,
}

impl Default for AgoraTauriConfig {
    fn default() -> Self {
        Self {
            selected_league_poe1: None,
            selected_league_poe2: None,
            league_watch_poe1: None,
            league_watch_poe2: None,
            poe2_waystone_mods: Vec::new(),
            poe2_tablet_mods: Vec::new(),
            dangerous_map_mods: Vec::new(),
            hotkeys: default_hotkeys(),
            ui_transparency: 0.0,
            ui_solid_on_hover: true,
            ui_solid_on_show: true,
            text_scale: default_text_scale(),
            window_x: None,
            window_y: None,
            window_width: None,
            window_height: None,
            poe1_install_path: None,
            poe2_install_path: None,
            search_defaults: SearchDefaults::default(),
            auto_close_on_blur: true,
            verified_searches: true,
            search_account: None,
            window_pinned: false,
            window_maximized: false,
            descriptive_affix_labels: false,
            theme: None,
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
            guides: None,
        }
    }
}

// ============================================
// Persistence
// ============================================
//
// Invariants:
// - All mutations go through `update_config` (or `save_config`), which hold the
//   write lock across mutate + save so concurrent setters cannot lose updates.
//   Closures passed to `update_config` must NOT call `get_config()` or any other
//   function in this module that takes the lock (RwLock is not re-entrant).
// - A config file that exists but cannot be read/parsed is backed up before it
//   is ever overwritten. Until the backup succeeds, saves are refused.
// - Saves are atomic: write `AgoraTauri.json.tmp`, then rename over the target.

/// In-memory config plus bookkeeping about the file it was loaded from.
struct ConfigState {
    config: AgoraTauriConfig,
    /// Where the config is persisted (None = could not determine; saves fail)
    path: Option<PathBuf>,
    /// True when the on-disk file existed but could not be read/parsed AND has not
    /// yet been backed up. While set, `persist` retries the backup and refuses to
    /// overwrite the file if the backup still fails.
    needs_backup: bool,
    /// Description of a load problem, for surfacing to the user
    load_warning: Option<String>,
}

/// Cached config - loaded once and updated as needed
static CONFIG: Lazy<RwLock<ConfigState>> = Lazy::new(|| RwLock::new(load_state(get_config_path())));

/// Get the config file path
/// Returns: %APPDATA%\Agora\AgoraTauri.json
fn get_config_path() -> Option<PathBuf> {
    dirs::config_dir().map(|p| p.join("Agora").join("AgoraTauri.json"))
}

/// Lock the global state for writing. A poisoned lock is recovered (the config is
/// plain data) rather than silently falling back to defaults.
fn write_state() -> RwLockWriteGuard<'static, ConfigState> {
    CONFIG.write().unwrap_or_else(PoisonError::into_inner)
}

/// Path next to `path` with `suffix` appended to the file name
/// (e.g. AgoraTauri.json -> AgoraTauri.json.tmp)
fn sibling_path(path: &Path, suffix: &str) -> PathBuf {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "AgoraTauri.json".to_string());
    path.with_file_name(format!("{}{}", name, suffix))
}

/// Parse config JSON (tolerating a leading UTF-8 BOM, which Notepad may add).
fn parse_config(contents: &str) -> Result<AgoraTauriConfig, serde_json::Error> {
    serde_json::from_str(contents.trim_start_matches('\u{feff}'))
}

enum LoadOutcome {
    Loaded(AgoraTauriConfig),
    Missing,
    /// File exists but could not be read or parsed (reason)
    Unreadable(String),
}

fn read_config_file(path: &Path) -> LoadOutcome {
    match fs::read_to_string(path) {
        Ok(contents) => match parse_config(&contents) {
            Ok(config) => LoadOutcome::Loaded(config),
            Err(e) => LoadOutcome::Unreadable(format!("parse error: {}", e)),
        },
        Err(e) if e.kind() == io::ErrorKind::NotFound => LoadOutcome::Missing,
        Err(e) => LoadOutcome::Unreadable(format!("read error: {}", e)),
    }
}

/// Choose a backup path: `AgoraTauri.json.bak`, or a timestamped
/// `AgoraTauri.json.<YYYYMMDD-HHMMSS>.bak` if that already exists, so an older
/// backup (possibly holding the user's real settings) is never overwritten.
fn backup_path_for(path: &Path) -> PathBuf {
    let plain = sibling_path(path, ".bak");
    if !plain.exists() {
        return plain;
    }
    let ts = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
    for n in 0u32.. {
        let suffix = if n == 0 { format!(".{}.bak", ts) } else { format!(".{}-{}.bak", ts, n) };
        let candidate = sibling_path(path, &suffix);
        if !candidate.exists() {
            return candidate;
        }
    }
    unreachable!("exhausted backup file names")
}

/// Copy `path` to a backup file. Ok(None) if there is nothing to back up.
fn backup_file(path: &Path) -> Result<Option<PathBuf>, String> {
    if !path.exists() {
        return Ok(None);
    }
    let bak = backup_path_for(path);
    fs::copy(path, &bak)
        .map_err(|e| format!("failed to copy {} to {}: {}", path.display(), bak.display(), e))?;
    Ok(Some(bak))
}

/// Load config state from `path`. Missing file -> defaults. Unreadable/corrupt file
/// -> defaults in memory, and the file is backed up before anything overwrites it.
fn load_state(path: Option<PathBuf>) -> ConfigState {
    let mut state = ConfigState {
        config: AgoraTauriConfig::default(),
        path: None,
        needs_backup: false,
        load_warning: None,
    };
    let Some(path) = path else {
        eprintln!("[Config] Could not determine config path; settings will not be saved");
        return state;
    };
    state.path = Some(path.clone());

    match read_config_file(&path) {
        LoadOutcome::Loaded(config) => state.config = config,
        // No settings file: a fresh install. Recorded now, because the first
        // setter (game folder auto-detection at startup) writes the file.
        LoadOutcome::Missing => {
            state.config.guides = Some(GuidesConfig { new_install: true, ..Default::default() });
        }
        LoadOutcome::Unreadable(reason) => {
            eprintln!("[Config] Failed to load {} ({}); using defaults", path.display(), reason);
            state.needs_backup = true;
            let warning = match backup_file(&path) {
                Ok(bak) => {
                    state.needs_backup = false;
                    let bak = bak.map(|b| b.display().to_string()).unwrap_or_default();
                    eprintln!("[Config] Backed up unreadable config to {}", bak);
                    format!("Settings file could not be loaded ({}). It was backed up to {} and defaults are in use.", reason, bak)
                }
                Err(e) => {
                    eprintln!("[Config] Could not back up unreadable config: {}; saves are disabled until it can be", e);
                    format!("Settings file could not be loaded ({}) or backed up ({}). Changes will not be saved.", reason, e)
                }
            };
            state.load_warning = Some(warning);
        }
    }
    state
}

/// Write `data` to `path` atomically: write a sibling `.tmp`, flush, rename over.
fn write_atomic(path: &Path, data: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create config directory: {}", e))?;
    }

    let tmp = sibling_path(path, ".tmp");
    let write_tmp = || -> io::Result<()> {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(data)?;
        file.sync_all()
    };
    if let Err(e) = write_tmp() {
        let _ = fs::remove_file(&tmp);
        return Err(format!("Failed to write temp config file: {}", e));
    }

    // std::fs::rename replaces an existing file on Windows (MoveFileEx REPLACE_EXISTING).
    // It can still fail if another process holds the target open without share-delete;
    // in that case fall back to a (non-atomic) copy so the save is not lost.
    if let Err(rename_err) = fs::rename(&tmp, path) {
        eprintln!("[Config] Atomic rename failed ({}); falling back to copy", rename_err);
        let copied = fs::copy(&tmp, path);
        let _ = fs::remove_file(&tmp);
        copied.map_err(|e| format!("Failed to write config file: {} (rename: {})", e, rename_err))?;
    }
    Ok(())
}

/// Persist the in-memory config. Caller must hold the write lock.
fn persist(state: &mut ConfigState) -> Result<(), String> {
    let path = state.path.clone()
        .ok_or_else(|| "Could not determine config path".to_string())?;

    if state.needs_backup {
        match backup_file(&path) {
            Ok(bak) => {
                state.needs_backup = false;
                if let Some(bak) = bak {
                    eprintln!("[Config] Backed up unreadable config to {}", bak.display());
                }
            }
            Err(e) => {
                return Err(format!(
                    "Not saving settings: existing {} could not be loaded and could not be backed up ({})",
                    path.display(), e
                ));
            }
        }
    }

    let json = serde_json::to_string_pretty(&state.config)
        .map_err(|e| format!("Failed to serialize config: {}", e))?;
    write_atomic(&path, json.as_bytes())
}

/// Apply `f` to the config and persist, all under a single lock acquisition.
/// The in-memory change is kept even if persisting fails (matches prior behaviour).
fn update_state<R>(state: &mut ConfigState, f: impl FnOnce(&mut AgoraTauriConfig) -> R) -> Result<R, String> {
    let result = f(&mut state.config);
    persist(state)?;
    Ok(result)
}

/// Atomically read-modify-write the config: holds the write lock through mutate + save.
/// `f` must not call back into this module's locking functions (e.g. `get_config`).
pub fn update_config<R>(f: impl FnOnce(&mut AgoraTauriConfig) -> R) -> Result<R, String> {
    let mut guard = write_state();
    update_state(&mut guard, f)
}

/// Get the current config (cached)
pub fn get_config() -> AgoraTauriConfig {
    CONFIG.read().unwrap_or_else(PoisonError::into_inner).config.clone()
}

/// Replace the whole config and persist it.
/// Prefer `update_config` - a get_config() -> modify -> save_config() sequence can
/// lose concurrent updates.
#[allow(dead_code)]
pub fn save_config(config: &AgoraTauriConfig) -> Result<(), String> {
    update_config(|c| *c = config.clone())
}

/// Warning describing a problem loading the config file at startup (if any),
/// e.g. so the UI can tell the user their settings were reset and where the backup is.
#[allow(dead_code)]
pub fn get_config_load_warning() -> Option<String> {
    CONFIG.read().unwrap_or_else(PoisonError::into_inner).load_warning.clone()
}

// ============================================
// Guided tours
// ============================================

/// Save one guide's progress
pub fn set_guide_progress(id: &str, step: &str, completed: bool, dismissed: bool) -> Result<(), String> {
    if !valid_guide_id(id) {
        return Err(format!("Invalid guide id: {:?}", id));
    }
    if !step.is_empty() && !valid_guide_id(step) {
        return Err(format!("Invalid guide step: {:?}", step));
    }
    let now = chrono::Utc::now().timestamp();
    update_config(|c| {
        let guides = c.guides.get_or_insert_with(GuidesConfig::default);
        if !guides.progress.contains_key(id) && guides.progress.len() >= MAX_GUIDES {
            return Err("Too many guides".to_string());
        }
        guides.progress.insert(
            id.to_string(),
            GuideProgress { step: step.to_string(), completed, dismissed, updated_at: now },
        );
        Ok(())
    })?
}

/// The one-time "guided tours are here" toast was shown
pub fn mark_guides_offered() -> Result<(), String> {
    update_config(|c| {
        c.guides.get_or_insert_with(GuidesConfig::default).offered = true;
    })
}

/// Should Getting Started open on its own at this launch?
pub fn should_autostart_getting_started() -> bool {
    let c = get_config();
    let has_path = c.poe1_install_path.is_some() || c.poe2_install_path.is_some();
    autostart_getting_started(c.guides.as_ref(), has_path)
}

/// Should the one-time "guided tours are here" toast be shown?
pub fn should_offer_guides() -> bool {
    offer_guides(get_config().guides.as_ref())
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
    update_config(|config| {
        if is_poe2 {
            config.selected_league_poe2 = Some(league.to_string());
        } else {
            config.selected_league_poe1 = Some(league.to_string());
        }
    })
}

/// The leagues Agora has seen for a game, and the new ones the user hasn't answered yet
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct LeagueWatch {
    /// Every league id GGG has listed at a successful download (kept, so a league
    /// missing from one download isn't announced as new when it comes back)
    #[serde(default)]
    pub known: Vec<String>,
    /// New league ids found, offered in the window until the user picks one or dismisses them
    #[serde(default)]
    pub pending: Vec<String>,
}

pub fn get_league_watch(is_poe2: bool) -> Option<LeagueWatch> {
    let config = get_config();
    if is_poe2 { config.league_watch_poe2 } else { config.league_watch_poe1 }
}

/// Change a game's league watch in one config update (no lost write between read and save)
pub fn update_league_watch<R>(is_poe2: bool, f: impl FnOnce(&mut Option<LeagueWatch>) -> R) -> Result<R, String> {
    update_config(|config| {
        f(if is_poe2 { &mut config.league_watch_poe2 } else { &mut config.league_watch_poe1 })
    })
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
    update_config(|config| {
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

        favorites.clone()
    })
}

/// Normalize mod text for comparison (replace numbers with #). Also used by
/// trade_api for stat matching, where the sign matters ("+#%" filter texts).
pub(crate) fn normalize_mod_text(text: &str) -> String {
    lazy_static::lazy_static! {
        static ref NUM_RE: Regex = Regex::new(r"\d+(\.\d+)?").unwrap();
    }
    NUM_RE.replace_all(text, "#").to_lowercase()
}

/// Map/waystone highlight tiers: like normalize_mod_text, but the sign in front
/// of a number is dropped ("+21%", "-10%" → "#%") and whitespace collapsed, as
/// in area_mod_service. A tier set on a waystone line ("Monsters have +21%
/// Critical Damage Bonus") then also highlights the mod-pool entry ("Monsters
/// have #% Critical Damage Bonus"), and vice versa: the same stat line only
/// differs in its rolled value.
fn normalize_tier_text(text: &str) -> String {
    lazy_static::lazy_static! {
        static ref SIGN_HASH_RE: Regex = Regex::new(r"[+-]#").unwrap();
        static ref WS_RE: Regex = Regex::new(r"\s+").unwrap();
    }
    let t = normalize_mod_text(text);
    let t = SIGN_HASH_RE.replace_all(&t, "#");
    WS_RE.replace_all(t.trim(), " ").into_owned()
}

/// Generate a text-based ID for mods without stat IDs
fn generate_text_id(mod_text: &str) -> String {
    let normalized = normalize_tier_text(mod_text);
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
    tier_in(mods, stat_id, mod_text)
}

/// `get_mod_tier` for several lines at once (the quick map check), reading the
/// config once instead of once per line.
pub fn get_mod_tiers(mod_texts: &[String], is_poe1_map: bool) -> Vec<ModHighlightTier> {
    let config = get_config();
    let mods = if is_poe1_map {
        &config.dangerous_map_mods
    } else {
        &config.poe2_waystone_mods
    };
    mod_texts.iter().map(|t| tier_in(mods, "", t)).collect()
}

/// The saved tier for a mod in one game's list (see `get_mod_tier`)
fn tier_in(mods: &[TieredModConfig], stat_id: &str, mod_text: &str) -> ModHighlightTier {
    // Try stat ID first. Exact match: `contains` let "explicit.stat_123" pick up
    // the tier saved for "explicit.stat_1234567".
    if !stat_id.is_empty() {
        if let Some(found) = mods.iter().find(|m| m.id == stat_id) {
            return found.tier;
        }
    }

    // Direct text match (normalized)
    let normalized = normalize_tier_text(mod_text);
    if let Some(found) = mods.iter().find(|m| normalize_tier_text(&m.text) == normalized) {
        return found.tier;
    }

    // Fuzzy variant matching: e.g., clipboard "monsters maim on hit with attacks"
    // → variant "monsters have #% chance to maim on hit with attacks"
    // which matches stored filter text from the area mod pool
    let variants = mod_matching::generate_match_variants(&normalized);
    for variant in &variants[1..] { // Skip index 0 (original, already tried above)
        if let Some(found) = mods.iter().find(|m| normalize_tier_text(&m.text) == *variant) {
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
    let id = if stat_id.is_empty() {
        generate_text_id(mod_text)
    } else {
        stat_id.to_string()
    };

    let normalized = normalize_tier_text(mod_text);

    update_config(|config| {
        let mods = if is_poe1_map {
            &mut config.dangerous_map_mods
        } else {
            &mut config.poe2_waystone_mods
        };

        // Remove existing entry if any (by ID or normalized text)
        mods.retain(|m| m.id != id && normalize_tier_text(&m.text) != normalized);

        // Add new entry if tier is not None
        if tier != ModHighlightTier::None {
            mods.push(TieredModConfig {
                id,
                text: mod_text.to_string(),
                tier,
            });
        }
    })
}

/// Is this PoE2 tablet mod marked as wanted? By id, else by its text (a mod
/// RePoE renamed keeps its mark while the wording is unchanged).
pub fn is_tablet_mod_marked(id: &str, text: &str) -> bool {
    let config = get_config();
    let normalized = normalize_tier_text(text);
    config.poe2_tablet_mods.iter().any(|m| m.id == id)
        || (!normalized.is_empty() && config.poe2_tablet_mods.iter().any(|m| normalize_tier_text(&m.text) == normalized))
}

/// Mark / unmark a PoE2 tablet mod as wanted.
pub fn set_tablet_mod_marked(id: &str, text: &str, marked: bool) -> Result<(), String> {
    if id.is_empty() {
        return Err("Missing tablet mod id".into());
    }
    let normalized = normalize_tier_text(text);
    update_config(|config| {
        config.poe2_tablet_mods.retain(|m| m.id != id && normalize_tier_text(&m.text) != normalized);
        if marked {
            config.poe2_tablet_mods.push(TieredModConfig {
                id: id.to_string(),
                text: text.to_string(),
                tier: ModHighlightTier::Good,
            });
        }
    })
}

// ============================================
// Hotkey Configuration Functions
// ============================================

/// Get all configured hotkeys, merging in any new defaults that were added since the config was saved.
/// This ensures new hotkeys appear in the settings panel for existing users.
pub fn get_hotkeys() -> Vec<HotkeyConfig> {
    merge_default_hotkeys(get_config().hotkeys, &default_hotkeys())
}

/// Add the default hotkeys a saved config doesn't have yet (functions added
/// since it was saved). A new default whose combination the user already uses
/// for an enabled hotkey (e.g. poe.ninja moved to Ctrl+Shift+D, the quick price
/// check's default) is added switched off: the user's own binding wins. Pure.
fn merge_default_hotkeys(mut hotkeys: Vec<HotkeyConfig>, defaults: &[HotkeyConfig]) -> Vec<HotkeyConfig> {
    for default_hk in defaults {
        if hotkeys.iter().any(|h| h.fonction == default_hk.fonction) {
            continue;
        }
        let mut hk = default_hk.clone();
        if find_hotkey_conflict(&hotkeys, &hk.fonction, hk.enabled, hk.modifier, hk.keycode).is_some() {
            match fallback_combo(&hk.fonction) {
                Some((modifier, keycode))
                    if find_hotkey_conflict(&hotkeys, &hk.fonction, true, modifier, keycode).is_none() =>
                {
                    hk.modifier = modifier;
                    hk.keycode = keycode;
                }
                _ => hk.enabled = false,
            }
        }
        hotkeys.push(hk);
    }
    hotkeys
}

/// Where a default hotkey goes when its own keys are taken. A config from
/// before Dec 5 2026 has Price Check on Ctrl+D and Map Check on Ctrl+X (the
/// old defaults), and the quick checks aren't saved in it (they were always
/// merged in): they keep the keys those users had, Ctrl+Shift+D and
/// Ctrl+Shift+X (the quick map check is new; it gets the same pattern).
fn fallback_combo(fonction: &str) -> Option<(u8, u32)> {
    match fonction {
        "quickcheck" => Some((0x6, 68)),    // Ctrl+Shift+D
        "mapquickcheck" => Some((0x6, 88)), // Ctrl+Shift+X
        _ => None,
    }
}

/// Find another ENABLED hotkey already bound to the same (modifier, keycode) combo.
/// Returns that hotkey's fonction name. A disabled or unbound (keycode 0) candidate
/// never conflicts. Pure — used by `set_hotkey` and unit tests.
pub fn find_hotkey_conflict(
    hotkeys: &[HotkeyConfig],
    fonction: &str,
    enabled: bool,
    modifier: u8,
    keycode: u32,
) -> Option<String> {
    if !enabled || keycode == 0 {
        return None;
    }
    hotkeys
        .iter()
        .find(|h| {
            h.fonction != fonction
                && h.enabled
                && h.keycode != 0
                && h.keycode == keycode
                && h.modifier == modifier
        })
        .map(|h| h.fonction.clone())
}

/// Set a hotkey configuration by fonction identifier.
/// Rejects a combination already used by another enabled hotkey (two functions on
/// one combo can't both be registered with RegisterHotKey — the second silently failed).
pub fn set_hotkey(fonction: &str, enabled: bool, modifier: u8, keycode: u32) -> Result<(), String> {
    if let Some(other) = find_hotkey_conflict(&get_hotkeys(), fonction, enabled, modifier, keycode) {
        return Err(format!(
            "That key combination is already assigned to '{}'",
            other
        ));
    }
    update_config(|config| {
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
    })
}

/// Get a specific hotkey by fonction identifier
#[allow(dead_code)]
pub fn get_hotkey(fonction: &str) -> Option<HotkeyConfig> {
    get_config().hotkeys.into_iter().find(|h| h.fonction == fonction)
}

// ============================================
// Transparency
// ============================================

/// Clamp a transparency percentage to 0..=UI_TRANSPARENCY_MAX (NaN → 0 = solid)
fn clamp_ui_transparency(t: f64) -> f64 {
    if t.is_finite() { t.clamp(0.0, UI_TRANSPARENCY_MAX) } else { 0.0 }
}

/// Get the UI transparency (percent, 0 = solid). A hand-edited or corrupt value
/// must never make the UI invisible.
pub fn get_ui_transparency() -> f64 {
    clamp_ui_transparency(get_config().ui_transparency)
}

/// Set the UI transparency (percent), clamped to 0..=90
pub fn set_ui_transparency(transparency: f64) -> Result<(), String> {
    if !transparency.is_finite() {
        return Err("invalid transparency".to_string());
    }
    update_config(|config| config.ui_transparency = clamp_ui_transparency(transparency))
}

/// Solid while the mouse is over Agora (only matters with Transparency above 0)
pub fn get_ui_solid_on_hover() -> bool {
    get_config().ui_solid_on_hover
}

pub fn set_ui_solid_on_hover(enabled: bool) -> Result<(), String> {
    update_config(|config| config.ui_solid_on_hover = enabled)
}

/// Solid after showing something, until a click outside Agora (only matters
/// with Transparency above 0)
pub fn get_ui_solid_on_show() -> bool {
    get_config().ui_solid_on_show
}

pub fn set_ui_solid_on_show(enabled: bool) -> Result<(), String> {
    update_config(|config| config.ui_solid_on_show = enabled)
}

/// Get the text size setting (percent of the built-in font sizes)
pub fn get_text_scale() -> f64 {
    let s = get_config().text_scale;
    // A hand-edited or corrupt value must never make the UI unreadable
    if s.is_finite() { s.clamp(TEXT_SCALE_MIN, TEXT_SCALE_MAX) } else { default_text_scale() }
}

/// Set the text size (percent), clamped to 80-150
pub fn set_text_scale(scale: f64) -> Result<(), String> {
    if !scale.is_finite() {
        return Err("invalid text size".to_string());
    }
    update_config(|config| config.text_scale = scale.clamp(TEXT_SCALE_MIN, TEXT_SCALE_MAX))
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
    update_config(|config| {
        config.window_x = Some(x);
        config.window_y = Some(y);
    })
}

/// Get the saved window size (width, height)
/// Returns None for either dimension if not previously saved
pub fn get_window_size() -> (Option<u32>, Option<u32>) {
    let config = get_config();
    (config.window_width, config.window_height)
}

/// Save the window size
pub fn set_window_size(width: u32, height: u32) -> Result<(), String> {
    update_config(|config| {
        config.window_width = Some(width);
        config.window_height = Some(height);
    })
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
    update_config(|config| config.poe1_install_path = path)
}

/// Get the PoE2 installation path
pub fn get_poe2_install_path() -> Option<String> {
    get_config().poe2_install_path
}

/// Set the PoE2 installation path
pub fn set_poe2_install_path(path: Option<String>) -> Result<(), String> {
    update_config(|config| config.poe2_install_path = path)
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
    get_config().search_defaults.normalized()
}

/// Set the search defaults settings
pub fn set_search_defaults(defaults: SearchDefaults) -> Result<(), String> {
    update_config(|config| config.search_defaults = defaults.normalized())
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
    update_config(|config| config.auto_close_on_blur = enabled)
}

pub fn get_verified_searches() -> bool {
    get_config().verified_searches
}

pub fn set_verified_searches(enabled: bool) -> Result<(), String> {
    update_config(|config| config.verified_searches = enabled)
}

pub fn get_search_account() -> Option<bool> {
    get_config().search_account
}

pub fn set_search_account(use_account: bool) -> Result<(), String> {
    update_config(|config| config.search_account = Some(use_account))
}

pub fn get_window_maximized() -> bool {
    get_config().window_maximized
}

pub fn set_window_maximized(maximized: bool) -> Result<(), String> {
    if get_config().window_maximized == maximized {
        return Ok(());
    }
    update_config(|config| config.window_maximized = maximized)
}

pub fn get_window_pinned() -> bool {
    get_config().window_pinned
}

pub fn set_window_pinned(pinned: bool) -> Result<(), String> {
    update_config(|config| config.window_pinned = pinned)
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
    update_config(|config| config.descriptive_affix_labels = enabled)
}

// ============================================
// Display: Theme
// ============================================

/// Themes the frontend offers: the same ids, in the same order, as
/// src/themes/registry.ts (the first is the default). A theme missing here
/// isn't saved; `themes_match_the_frontend_registry` and `npm run
/// check:colours` catch a mismatch.
pub const THEMES: &[&str] = &["agora-dark", "agora-light", "obsidian", "scholars-ledger"];

/// A known theme id, or None for an unknown one (a file edited by hand, or a
/// theme from a newer version): the default is used then.
fn known_theme(id: &str) -> Option<&'static str> {
    THEMES.iter().copied().find(|t| *t == id)
}

/// The saved theme, if it's one this version knows
pub fn get_theme() -> Option<String> {
    get_config().theme.as_deref().and_then(known_theme).map(str::to_string)
}

/// Save the theme. The default is stored as "not set".
pub fn set_theme(id: &str) -> Result<(), String> {
    let theme = known_theme(id).ok_or_else(|| format!("Unknown theme: {id}"))?;
    let value = (theme != THEMES[0]).then(|| theme.to_string());
    update_config(|config| config.theme = value)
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
    update_config(|config| config.last_game_is_poe2 = Some(is_poe2))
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
    update_config(|config| config.currency_history_timeframe = timeframe.to_string())
}

// ============================================
// PoE Session (POESESSID) Configuration Functions
// ============================================

/// Get the saved PoE session ID (from Windows Credential Manager).
/// Falls back to a legacy plain-text value only if migrating it failed.
pub fn get_poe_session_id() -> Option<String> {
    match super::credential_store::read(super::credential_store::POESESSID_TARGET) {
        Ok(Some(sid)) => Some(sid),
        Ok(None) => legacy_session_id(),
        Err(e) => {
            eprintln!("[Config] {}", e);
            legacy_session_id()
        }
    }
}

fn legacy_session_id() -> Option<String> {
    get_config().poe_session_id.filter(|s| !s.trim().is_empty())
}

/// Move a plain-text POESESSID from AgoraTauri.json into Windows Credential
/// Manager (called once at startup). The config copy is removed only after the
/// credential is safely stored. If Credential Manager already holds a session
/// (e.g. an old config was restored from backup), that newer value wins and the
/// config copy is just dropped.
pub fn migrate_legacy_session() {
    use super::credential_store::{self, POESESSID_TARGET};
    let Some(legacy) = legacy_session_id() else { return };
    let stored = match credential_store::read(POESESSID_TARGET) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("[Config] POESESSID migration skipped (kept in config): {}", e);
            return;
        }
    };
    if stored.is_none() {
        if let Err(e) = credential_store::write(POESESSID_TARGET, legacy.trim()) {
            eprintln!("[Config] POESESSID migration failed (kept in config): {}", e);
            return;
        }
    }
    match update_config(|c| c.poe_session_id = None) {
        Ok(()) => println!("[Config] POESESSID moved from AgoraTauri.json to Windows Credential Manager"),
        Err(e) => eprintln!("[Config] POESESSID stored securely, but removing it from the config failed: {}", e),
    }
}

/// Get the saved PoE account name
pub fn get_poe_account_name() -> Option<String> {
    get_config().poe_account_name
}

/// Set the PoE session ID and account name.
/// An empty `session_id` keeps the saved POESESSID (the PoE2 listings view lets
/// the user change only the account name; the PoE1 form always sends both).
pub fn set_poe_session(session_id: &str, account_name: &str) -> Result<(), String> {
    let session_id = session_id.trim().to_string();
    let account_name = account_name.trim().to_string();
    if !session_id.is_empty() {
        super::credential_store::write(super::credential_store::POESESSID_TARGET, &session_id)?;
    }
    update_config(|config| {
        config.poe_session_id = None; // never kept in the config file
        config.poe_account_name = Some(account_name);
    })
}

/// Clear the PoE session (logout)
pub fn clear_poe_session() -> Result<(), String> {
    super::credential_store::delete(super::credential_store::POESESSID_TARGET)?;
    update_config(|config| {
        config.poe_session_id = None;
        config.poe_account_name = None;
    })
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
    update_config(|config| {
        config.stash_monitored_tabs = prefs.monitored_tabs.clone();
        config.stash_min_score = prefs.min_score;
        config.stash_view_mode = prefs.view_mode.clone();
        config.stash_auto_poll = prefs.auto_poll;
        config.stash_item_filter = prefs.item_filter.clone();
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_known_themes_are_accepted() {
        assert_eq!(super::known_theme("agora-light"), Some("agora-light"));
        assert_eq!(super::known_theme("agora-dark"), Some("agora-dark"));
        assert_eq!(super::known_theme("wraeclast"), None);
        assert_eq!(super::known_theme(""), None);
    }

    /// THEMES lists the frontend's themes (src/themes/registry.ts), default first
    #[test]
    fn themes_match_the_frontend_registry() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/themes/registry.ts");
        let src = std::fs::read_to_string(&path).expect("read src/themes/registry.ts");
        let ids: Vec<&str> = src
            .match_indices("id: '")
            .map(|(i, m)| {
                let rest = &src[i + m.len()..];
                &rest[..rest.find('\'').unwrap()]
            })
            .collect();
        assert_eq!(ids, super::THEMES, "config_service::THEMES and src/themes/registry.ts list different themes");
        let default = src.split("DEFAULT_THEME: ThemeId = '").nth(1).and_then(|r| r.split('\'').next());
        assert_eq!(default, super::THEMES.first().copied(), "the default theme must be first in THEMES");
    }

    use super::*;

    #[test]
    fn waystone_tier_text_matches_regardless_of_sign() {
        // Saved from a waystone line vs the mod-pool entry (pool text drops signs)
        assert_eq!(
            normalize_tier_text("Monsters have +21% Critical Damage Bonus"),
            normalize_tier_text("Monsters have #% Critical Damage Bonus"),
        );
        assert_eq!(normalize_tier_text("-10% maximum Player Resistances"), "#% maximum player resistances");
        assert_eq!(normalize_tier_text("+55%  Monster Elemental Resistances "), "#% monster elemental resistances");
        // different stats still differ
        assert_ne!(normalize_tier_text("Monsters have 210% increased Critical Hit Chance"),
                   normalize_tier_text("Monsters have +22% Critical Damage Bonus"));
    }

    #[test]
    fn test_find_hotkey_conflict() {
        let hks = default_hotkeys();
        // Ctrl+D is the quick price check
        assert_eq!(find_hotkey_conflict(&hks, "config", true, 0x2, 68), Some("quickcheck".to_string()));
        // Re-saving its own combo is not a conflict
        assert_eq!(find_hotkey_conflict(&hks, "quickcheck", true, 0x2, 68), None);
        // Different modifier = different combo (Ctrl+Shift+D is the price check → Filters)
        assert_eq!(find_hotkey_conflict(&hks, "config", true, 0x6, 68), Some("run".to_string()));
        assert_eq!(find_hotkey_conflict(&hks, "config", true, 0x4, 68), None);
        // Disabled or unbound candidates never conflict
        assert_eq!(find_hotkey_conflict(&hks, "config", false, 0x2, 68), None);
        assert_eq!(find_hotkey_conflict(&hks, "config", true, 0, 0), None);
        // Disabled existing hotkeys don't block (wiki = Ctrl+Alt+D, disabled by default)
        assert_eq!(find_hotkey_conflict(&hks, "config", true, 0x3, 68), None);
        // Close (Escape) counts too
        assert_eq!(find_hotkey_conflict(&hks, "hideout", true, 0, 27), Some("close".to_string()));
    }

    /// A config saved before the Dec 5 2026 defaults: Price Check on Ctrl+D,
    /// Map Check on Ctrl+X, no quick checks stored
    fn old_saved_hotkeys() -> Vec<HotkeyConfig> {
        default_hotkeys()
            .into_iter()
            .filter(|h| h.fonction != "quickcheck" && h.fonction != "mapquickcheck")
            .map(|mut h| {
                if h.fonction == "run" || h.fonction == "mapcheck" {
                    h.modifier = 0x2;
                }
                h
            })
            .collect()
    }

    fn combo(hks: &[HotkeyConfig], fonction: &str) -> (bool, u8, u32) {
        let h = hks.iter().find(|h| h.fonction == fonction).expect("hotkey present");
        (h.enabled, h.modifier, h.keycode)
    }

    #[test]
    fn older_configs_keep_their_keys_and_get_the_quick_checks_on_shift() {
        let merged = merge_default_hotkeys(old_saved_hotkeys(), &default_hotkeys());
        assert_eq!(combo(&merged, "run"), (true, 0x2, 68));
        assert_eq!(combo(&merged, "mapcheck"), (true, 0x2, 88));
        assert_eq!(combo(&merged, "quickcheck"), (true, 0x6, 68));
        assert_eq!(combo(&merged, "mapquickcheck"), (true, 0x6, 88));
        // An existing entry is never touched
        assert_eq!(merge_default_hotkeys(merged.clone(), &default_hotkeys()).len(), merged.len());
    }

    #[test]
    fn new_default_hotkey_never_takes_a_users_combination() {
        // An older config where the user enabled poe.ninja on Ctrl+Shift+D: the
        // quick check's default (Ctrl+D) and fallback are both taken
        let saved: Vec<HotkeyConfig> = old_saved_hotkeys()
            .into_iter()
            .map(|mut h| {
                if h.fonction == "ninja" {
                    h.enabled = true;
                    h.modifier = 0x6;
                    h.keycode = 68;
                }
                h
            })
            .collect();
        let merged = merge_default_hotkeys(saved, &default_hotkeys());
        assert!(!combo(&merged, "quickcheck").0, "the user's bindings must win");
        assert!(combo(&merged, "ninja").0);
        assert_eq!(combo(&merged, "run"), (true, 0x2, 68));

        // A fresh install: the defaults as they are
        let merged = merge_default_hotkeys(Vec::new(), &default_hotkeys());
        assert_eq!(combo(&merged, "quickcheck"), (true, 0x2, 68));
        assert_eq!(combo(&merged, "run"), (true, 0x6, 68));
        assert_eq!(combo(&merged, "mapquickcheck"), (true, 0x2, 88));
        assert_eq!(combo(&merged, "mapcheck"), (true, 0x6, 88));
    }

    #[test]
    fn test_default_hotkeys_have_no_conflicts() {
        let hks = default_hotkeys();
        for hk in &hks {
            assert_eq!(
                find_hotkey_conflict(&hks, &hk.fonction, hk.enabled, hk.modifier, hk.keycode),
                None,
                "default hotkey '{}' conflicts",
                hk.fonction
            );
        }
    }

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
            ui_transparency: 40.0,
            window_x: Some(100),
            window_y: Some(200),
            window_width: Some(500),
            window_height: Some(700),
            poe1_install_path: Some("C:\\Games\\PoE1".to_string()),
            poe2_install_path: Some("C:\\Games\\PoE2".to_string()),
            currency_favorites_poe1: vec!["Divine Orb".to_string()],
            stash_monitored_tabs: vec!["tab1".to_string()],
            stash_min_score: Some(5),
            ..Default::default()
        };

        let json = serde_json::to_string(&config).unwrap();
        let parsed: AgoraTauriConfig = serde_json::from_str(&json).unwrap();

        assert_eq!(parsed.selected_league_poe1, Some("Standard".to_string()));
        assert_eq!(parsed.selected_league_poe2, Some("Hardcore".to_string()));
        assert_eq!(parsed.hotkeys.len(), default_hotkeys().len());
        assert_eq!(parsed.hotkeys.len(), 12);
        assert_eq!(parsed.currency_favorites_poe1, vec!["Divine Orb".to_string()]);
        assert_eq!(parsed.stash_monitored_tabs, vec!["tab1".to_string()]);
        assert_eq!(parsed.stash_min_score, Some(5));
        assert_eq!(parsed.currency_history_timeframe, "7d");
        assert_eq!(parsed.ui_transparency, 40.0);
        assert_eq!(parsed.text_scale, 100.0);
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
            "monsters deal #% extra damage as fire"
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

    // ---- Persistence tests: all use temp dirs, never the real %APPDATA% config ----

    fn temp_dir(name: &str) -> PathBuf {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir()
            .join(format!("agora_config_test_{}_{}_{}", name, std::process::id(), n));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn bak_files(dir: &Path) -> Vec<PathBuf> {
        let mut v: Vec<PathBuf> = fs::read_dir(dir).unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.to_string_lossy().ends_with(".bak"))
            .collect();
        v.sort();
        v
    }

    #[test]
    fn test_config_missing_file_uses_defaults() {
        let dir = temp_dir("missing");
        let path = dir.join("AgoraTauri.json");
        let state = load_state(Some(path.clone()));
        assert!(!state.needs_backup);
        assert!(state.load_warning.is_none());
        assert_eq!(state.config.hotkeys.len(), default_hotkeys().len());
        assert!(!path.exists());
        assert!(bak_files(&dir).is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_fresh_install_is_marked_new_and_an_existing_config_is_not() {
        let dir = temp_dir("guides_new");
        let path = dir.join("AgoraTauri.json");
        let fresh = load_state(Some(path.clone()));
        assert!(fresh.config.guides.as_ref().is_some_and(|g| g.new_install), "no file = a fresh install");

        // A config from before the guides: no "guides" key = an existing user
        fs::write(&path, "{\"selected_league_poe2\":\"Standard\"}").unwrap();
        let existing = load_state(Some(path.clone()));
        assert!(existing.config.guides.is_none());
        // ... and it stays absent when saved (no surprise guide after an update)
        let json = serde_json::to_string(&existing.config).unwrap();
        assert!(!json.contains("\"guides\""), "{json}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn getting_started_starts_only_for_new_installs_or_missing_game_folders() {
        let fresh = GuidesConfig { new_install: true, ..Default::default() };
        assert!(autostart_getting_started(Some(&fresh), true), "fresh install");
        assert!(!autostart_getting_started(None, true), "existing user with a game folder");
        assert!(autostart_getting_started(None, false), "existing user without any game folder");

        // Finished or put off: never on its own again
        for (completed, dismissed) in [(true, false), (false, true)] {
            let mut g = fresh.clone();
            g.progress.insert(GETTING_STARTED.into(), GuideProgress { completed, dismissed, ..Default::default() });
            assert!(!autostart_getting_started(Some(&g), false));
        }
        // Half done (the app closed mid-guide): resumes
        let mut g = fresh.clone();
        g.progress.insert(GETTING_STARTED.into(), GuideProgress { step: "league".into(), ..Default::default() });
        assert!(autostart_getting_started(Some(&g), true));
    }

    #[test]
    fn the_guides_toast_is_offered_once_to_existing_users_only() {
        assert!(offer_guides(None), "user from before the guides");
        assert!(!offer_guides(Some(&GuidesConfig { new_install: true, ..Default::default() })), "new users get the guide itself");
        assert!(!offer_guides(Some(&GuidesConfig { offered: true, ..Default::default() })), "only once");
        assert!(offer_guides(Some(&GuidesConfig::default())));
    }

    #[test]
    fn guide_ids_are_checked() {
        assert!(valid_guide_id("getting-started"));
        assert!(valid_guide_id("step-2"));
        let long = "x".repeat(41);
        for bad in ["", "Getting", "a b", "../x", "a\u{0}", long.as_str()] {
            assert!(!valid_guide_id(bad), "{bad:?}");
        }
    }

    #[test]
    fn test_config_bom_prefixed_file_loads() {
        let dir = temp_dir("bom");
        let path = dir.join("AgoraTauri.json");
        fs::write(&path, "\u{feff}{\"selected_league_poe2\":\"Hardcore\",\"poe_session_id\":\"abc\"}").unwrap();

        let state = load_state(Some(path.clone()));
        assert!(state.load_warning.is_none(), "{:?}", state.load_warning);
        assert_eq!(state.config.selected_league_poe2.as_deref(), Some("Hardcore"));
        assert_eq!(state.config.poe_session_id.as_deref(), Some("abc"));
        assert!(bak_files(&dir).is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_config_corrupt_file_backed_up_not_clobbered() {
        let dir = temp_dir("corrupt");
        let path = dir.join("AgoraTauri.json");
        let corrupt = "{ \"poe_session_id\": \"secret\", oops";
        fs::write(&path, corrupt).unwrap();

        let mut state = load_state(Some(path.clone()));
        assert!(state.load_warning.is_some());
        assert!(!state.needs_backup);
        assert!(state.config.poe_session_id.is_none()); // defaults in memory
        // Loading alone must not modify the original
        assert_eq!(fs::read_to_string(&path).unwrap(), corrupt);
        let baks = bak_files(&dir);
        assert_eq!(baks, vec![dir.join("AgoraTauri.json.bak")]);
        assert_eq!(fs::read_to_string(&baks[0]).unwrap(), corrupt);

        // A later save overwrites the file, but the backup is preserved
        update_state(&mut state, |c| c.selected_league_poe1 = Some("Standard".into())).unwrap();
        assert!(matches!(read_config_file(&path), LoadOutcome::Loaded(c) if c.selected_league_poe1.as_deref() == Some("Standard")));
        assert_eq!(fs::read_to_string(dir.join("AgoraTauri.json.bak")).unwrap(), corrupt);

        // A second corruption gets its own timestamped backup, keeping the first
        fs::write(&path, "garbage2").unwrap();
        let _state2 = load_state(Some(path.clone()));
        let baks = bak_files(&dir);
        assert_eq!(baks.len(), 2);
        assert_eq!(fs::read_to_string(dir.join("AgoraTauri.json.bak")).unwrap(), corrupt);
        assert!(baks.iter().any(|b| fs::read_to_string(b).unwrap() == "garbage2"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_config_save_refused_while_backup_pending() {
        // Simulate an unreadable original whose backup cannot be made:
        // the "file" is a directory, so fs::copy fails.
        let dir = temp_dir("nobackup");
        let path = dir.join("AgoraTauri.json");
        fs::create_dir_all(&path).unwrap();
        let mut state = ConfigState {
            config: AgoraTauriConfig::default(),
            path: Some(path.clone()),
            needs_backup: true,
            load_warning: None,
        };
        let err = update_state(&mut state, |c| c.ui_transparency = 50.0).unwrap_err();
        assert!(err.starts_with("Not saving settings"), "{}", err);
        assert!(state.needs_backup);
        assert!(path.is_dir());
        assert!(!sibling_path(&path, ".tmp").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_config_atomic_save_round_trip() {
        let dir = temp_dir("roundtrip");
        let path = dir.join("sub").join("AgoraTauri.json"); // parent dir created on save
        let mut state = load_state(Some(path.clone()));

        update_state(&mut state, |c| {
            c.poe_session_id = Some("sess".into());
            c.hotkeys[0].keycode = 70;
            c.stash_item_filter = Some("jewels".into());
        }).unwrap();
        // Overwrite an existing file (rename-over-existing)
        let favs = update_state(&mut state, |c| {
            c.currency_favorites_poe2.push("Exalted Orb".into());
            c.currency_favorites_poe2.clone()
        }).unwrap();
        assert_eq!(favs, vec!["Exalted Orb".to_string()]);

        assert!(!sibling_path(&path, ".tmp").exists());
        let reloaded = load_state(Some(path.clone()));
        assert!(reloaded.load_warning.is_none());
        let c = reloaded.config;
        assert_eq!(c.poe_session_id.as_deref(), Some("sess"));
        assert_eq!(c.hotkeys[0].keycode, 70);
        assert_eq!(c.stash_item_filter.as_deref(), Some("jewels"));
        assert_eq!(c.currency_favorites_poe2, vec!["Exalted Orb".to_string()]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_config_old_opacity_settings_dropped() {
        // The three opacity settings were replaced by one Transparency setting:
        // an older file still loads, starts solid, and loses the old keys on save
        let config = parse_config(
            "{\"opacity\": 55.0, \"background_opacity\": 40.0, \"text_opacity\": 60.0}",
        ).unwrap();
        assert_eq!(config.ui_transparency, 0.0);
        assert!(config.ui_solid_on_hover, "solid on hover defaults to on");
        assert!(config.ui_solid_on_show, "solid on show defaults to on");
        let json = serde_json::to_string(&config).unwrap();
        assert!(!json.contains("opacity"), "{}", json);
        assert!(json.contains("\"ui_transparency\":0.0"), "{}", json);
    }

    #[test]
    fn test_search_defaults_base_type_mode_and_listing() {
        // Files from before the setting: the old on/off decides
        let on: SearchDefaults = serde_json::from_str(r#"{"include_base_type": true}"#).unwrap();
        assert_eq!(on.normalized().base_type_mode, BASE_TYPE_NORMAL_MAGIC);
        let off: SearchDefaults = serde_json::from_str(r#"{"include_base_type": false}"#).unwrap();
        let off = off.normalized();
        assert_eq!(off.base_type_mode, BASE_TYPE_NEVER);
        assert_eq!(off.listing_status, "securable");
        assert!(!off.collapse_by_account);

        // The mode wins, and the old on/off follows it
        let always: SearchDefaults = serde_json::from_str(
            r#"{"include_base_type": false, "base_type_mode": "always", "listing_status": "online"}"#,
        ).unwrap();
        let always = always.normalized();
        assert_eq!(always.base_type_mode, BASE_TYPE_ALWAYS);
        assert!(always.include_base_type);
        assert_eq!(always.listing_status, "online");

        // Unknown values are repaired
        let bad: SearchDefaults = serde_json::from_str(
            r#"{"base_type_mode": "sometimes", "listing_status": "whenever"}"#,
        ).unwrap();
        let bad = bad.normalized();
        assert_eq!(bad.base_type_mode, BASE_TYPE_NORMAL_MAGIC);
        assert_eq!(bad.listing_status, "securable");
    }

    #[test]
    fn test_search_defaults_mod_choices() {
        // Files from before the settings: today's behaviour
        let old: SearchDefaults = serde_json::from_str(r#"{"include_category": true}"#).unwrap();
        let old = old.normalized();
        assert_eq!(old.rare_max_tier, 2);
        assert!(old.rare_best_mods_fallback);
        assert_eq!(old.min_mode, MIN_MODE_TIER_FLOOR);
        assert_eq!(old.min_below_pct, 10.0);
        assert_eq!(old.life_res_mode, LIFE_RES_MODS);

        // Kept when valid
        let set: SearchDefaults = serde_json::from_str(
            r#"{"rare_max_tier": 3, "rare_best_mods_fallback": false, "min_mode": "below_own", "min_below_pct": 15, "life_res_mode": "totals"}"#,
        ).unwrap();
        let set = set.normalized();
        assert_eq!((set.rare_max_tier, set.rare_best_mods_fallback), (3, false));
        assert_eq!((set.min_mode.as_str(), set.min_below_pct, set.life_res_mode.as_str()), ("below_own", 15.0, "totals"));

        // Repaired when not
        let bad: SearchDefaults = serde_json::from_str(
            r#"{"rare_max_tier": 9, "min_mode": "exact", "min_below_pct": 80.4, "life_res_mode": "both"}"#,
        ).unwrap();
        let bad = bad.normalized();
        assert_eq!(bad.rare_max_tier, 3);
        assert_eq!(bad.min_mode, MIN_MODE_TIER_FLOOR);
        assert_eq!(bad.min_below_pct, MIN_BELOW_PCT_MAX);
        assert_eq!(bad.life_res_mode, LIFE_RES_MODS);
        let zero: SearchDefaults = serde_json::from_str(r#"{"rare_max_tier": 0, "min_below_pct": 0}"#).unwrap();
        let zero = zero.normalized();
        assert_eq!((zero.rare_max_tier, zero.min_below_pct), (1, 1.0));
    }

    #[test]
    fn test_search_defaults_unique_choices() {
        // Files from before: 10% tolerance, filter all rolls off
        let old: SearchDefaults = serde_json::from_str(r#"{"include_category": true}"#).unwrap();
        let old = old.normalized();
        assert_eq!((old.unique_roll_tolerance, old.unique_filter_all_rolls), (10.0, false));
        // Kept when valid, 0 = the exact roll
        let set: SearchDefaults = serde_json::from_str(r#"{"unique_roll_tolerance": 0, "unique_filter_all_rolls": true}"#).unwrap();
        let set = set.normalized();
        assert_eq!((set.unique_roll_tolerance, set.unique_filter_all_rolls), (0.0, true));
        // Repaired when not
        let bad: SearchDefaults = serde_json::from_str(r#"{"unique_roll_tolerance": 75.6}"#).unwrap();
        assert_eq!(bad.normalized().unique_roll_tolerance, UNIQUE_ROLL_TOLERANCE_MAX);
        let neg: SearchDefaults = serde_json::from_str(r#"{"unique_roll_tolerance": -3}"#).unwrap();
        assert_eq!(neg.normalized().unique_roll_tolerance, 0.0);
    }

    #[test]
    fn test_ui_transparency_clamped() {
        assert_eq!(clamp_ui_transparency(-5.0), 0.0);
        assert_eq!(clamp_ui_transparency(35.0), 35.0);
        assert_eq!(clamp_ui_transparency(100.0), UI_TRANSPARENCY_MAX);
        assert_eq!(clamp_ui_transparency(f64::NAN), 0.0);
        assert_eq!(clamp_ui_transparency(f64::INFINITY), 0.0);
    }

    #[test]
    fn test_config_concurrent_updates_not_lost() {
        let dir = temp_dir("concurrent");
        let path = dir.join("AgoraTauri.json");
        let lock = std::sync::Arc::new(RwLock::new(load_state(Some(path.clone()))));
        let handles: Vec<_> = (0..4).map(|t| {
            let lock = lock.clone();
            std::thread::spawn(move || {
                for i in 0..5 {
                    let mut g = lock.write().unwrap();
                    update_state(&mut g, |c| c.currency_favorites_poe1.push(format!("{}-{}", t, i))).unwrap();
                }
            })
        }).collect();
        for h in handles { h.join().unwrap(); }
        match read_config_file(&path) {
            LoadOutcome::Loaded(c) => assert_eq!(c.currency_favorites_poe1.len(), 20),
            _ => panic!("config not saved"),
        }
        let _ = fs::remove_dir_all(&dir);
    }
}
