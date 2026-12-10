// Area mod service - identifies map/waystone mods using RePoE datamined game data
//
// Strategy (RePoE-first with filter enrichment):
// 1. Download mods.min.json from RePoE (has domain + text fields)
// 2. Filter: domain=area, generation_type=prefix|suffix
// 3. For each mod: split into individual stat LINES (not one entry per mod)
// 4. Cache to MapModTexts.json (re-checked every 3 h with conditional requests,
//    so waystone/map mod pools follow game patches; the cache once stayed on a
//    March 2026 pool for months and listed 17 waystone lines that no longer exist)
// 5. At query time: match against Filters.json for stat IDs using fuzzy variants
//
// Sources:
// - PoE1: https://repoe-fork.github.io/mods.min.json
// - PoE2: https://repoe-fork.github.io/poe2/mods.min.json

use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::RwLock;

use crate::services::{config_service, filter_service, mod_matching};

// ===== RePoE JSON Structure (partial) =====

/// Mod entry from mods.min.json — only fields we need
#[derive(Deserialize)]
struct RePoEMod {
    /// Affix name ("of Schisms", "Azmeri's"); part of a magic item's name
    #[serde(default)]
    name: String,
    #[serde(default)]
    domain: String,
    #[serde(default)]
    generation_type: String,
    #[serde(default)]
    text: String,
    #[serde(default)]
    spawn_weights: Vec<SpawnWeight>,
    #[serde(default)]
    groups: Vec<String>,
    #[serde(default)]
    stats: Vec<RePoEStat>,
}

#[derive(Deserialize)]
struct RePoEStat {
    #[serde(default)]
    id: String,
    /// Roll range. 0..0 = a hidden stat (the game shows no line for it)
    #[serde(default)]
    min: f64,
    #[serde(default)]
    max: f64,
}

/// One entry of RePoE's `stat_translations/tablet_stat_descriptions.min.json`:
/// the tooltip wordings of one (or several) stats, chosen by the rolled value
/// ("Map contains an additional Essence" for 1, "Map contains {0} additional
/// Essences" for 2+). A mod's own `text` shows only one of them.
#[derive(Deserialize)]
struct StatTranslation {
    #[serde(default)]
    ids: Vec<String>,
    #[serde(default, rename = "English")]
    english: Vec<TranslationVariant>,
}

#[derive(Deserialize)]
struct TranslationVariant {
    /// One condition per id, in `ids` order
    #[serde(default)]
    condition: Vec<TranslationCondition>,
    #[serde(default)]
    string: String,
}

#[derive(Deserialize, Default)]
struct TranslationCondition {
    #[serde(default)]
    min: Option<f64>,
    #[serde(default)]
    max: Option<f64>,
}

#[derive(Deserialize)]
struct SpawnWeight {
    #[serde(default)]
    tag: String,
    #[serde(default)]
    weight: i64,
}

impl RePoEMod {
    /// Can this mod roll on a map / waystone? ("map", "map_key_low" ... with weight > 0)
    fn spawns_on_maps(&self) -> bool {
        self.spawn_weights
            .iter()
            .any(|w| w.weight > 0 && (w.tag == "map" || w.tag.starts_with("map_key")))
    }

    /// Mods listed in the map / waystone pool:
    /// - domain "area": regular prefixes/suffixes, plus Delirium-instilled lines;
    /// - domain "desecrated" (PoE2): desecrated waystone mods (Preserved
    ///   Vertebrae, the Abyss mods) — the same domain also holds desecrated
    ///   EQUIPMENT mods, so only those that spawn on maps count.
    fn is_map_pool_mod(&self) -> bool {
        match self.domain.as_str() {
            "area" => AREA_GENERATION_TYPES.contains(&self.generation_type.as_str()),
            "desecrated" => matches!(self.generation_type.as_str(), "prefix" | "suffix") && self.spawns_on_maps(),
            _ => false,
        }
    }

    /// PoE2 Precursor Tablet mods ("#% increased Experience gain in Map", "Map
    /// contains # additional Azmeri Spirit"). Not waystone mods, but a checked
    /// tablet's lines must be recognised as known (Dec 2 2026: they showed as "New").
    fn is_tablet_mod(&self) -> bool {
        self.domain == "tablet"
    }
}

/// Lines no waystone / map mod is worded like: the seller's price note, and (PoE2)
/// tablet wording. No PoE2 waystone pool line says "in Map" / "Map has" / "Map
/// contains" (RePoE, Dec 2 2026: 0 of the pool; 99 of the 149 tablet lines do:
/// waystones say "in Area"). Never recorded as new pool lines.
fn never_a_pool_line(normalized: &str, is_poe2: bool) -> bool {
    static TABLET_WORDING: Lazy<regex::Regex> =
        Lazy::new(|| regex::Regex::new(r"\bin (this )?map\b|^map (has|contains)\b|\bto a map\b").unwrap());
    normalized.starts_with("note:") || (is_poe2 && TABLET_WORDING.is_match(normalized))
}

// ===== Disk Cache =====

/// Cache version — increment when normalization/format changes to force re-download
/// 7: adds fetch timestamps + `instilled` (Delirium-instilled map/waystone) mods
/// 8: adds PoE2 desecrated waystone mods (domain "desecrated", map spawn tags)
/// 9: keeps each line's physical tooltip lines (`parts`) for the stash regex
/// 10: classifies lines (`kind`: reward / delirium / desecrated); negative ranges
/// 11: keeps PoE2 Precursor Tablet lines (`kind` "tablet", hidden) so a checked
///     tablet's mods are never "New" waystone mods
/// 12: PoE2 tablet mods as their own list (`poe2_tablets`: tablet types, roll
///     ranges, every in-game wording) for the Mods view's Tablets tab
const CACHE_VERSION: u32 = 12;

/// RePoE's tooltip wordings of PoE2 tablet stats
const TABLET_TRANSLATIONS_URL: &str =
    "https://repoe-fork.github.io/poe2/stat_translations/tablet_stat_descriptions.min.json";

/// How often the RePoE pool is re-checked (startup + a background loop while
/// Agora runs). Checks are conditional (ETag / Last-Modified): an unchanged
/// pool costs one tiny "304 Not Modified" response, not a 9-20 MB download.
pub const MAX_CACHE_AGE_SECS: u64 = 3 * 60 * 60;

/// RePoE generation types that roll on maps/waystones (domain = area).
/// `instilled` = the extra lines Delirium instilling adds.
const AREA_GENERATION_TYPES: &[&str] = &["prefix", "suffix", "instilled"];

/// A line shared by this many unrelated waystone mod groups is a reward line
/// (Nov 2026: the 6 reward lines are shared by 4-24 groups; threat lines by 1).
const REWARD_MIN_GROUPS: usize = 3;

/// A single stat line from an area mod
#[derive(Serialize, Deserialize, Clone)]
struct CachedAreaLine {
    /// Clean single-line display text (brackets expanded, values → #, capitalized)
    display: String,
    /// Normalized text for filter matching (lowercase, # placeholders)
    normalized: String,
    /// The tooltip lines as the game shows them (a continuation line such as
    /// "after killing a Rare or Unique monster" is its own line in game). The
    /// stash regex must stay within one of these: search doesn't span lines.
    #[serde(default)]
    parts: Vec<String>,
    /// "" = a regular map/waystone mod line; "reward" = a PoE2 waystone reward
    /// line (shown only as the Pack Size / Monster Rarity / Effectiveness /
    /// Drop Chance properties, never as a mod line); "delirium" = from Delirium
    /// instilling; "desecrated" = a desecrated waystone mod; "tablet" = a PoE2
    /// Precursor Tablet mod (hidden: kept only so tablet lines are never "New").
    #[serde(default)]
    kind: String,
}

/// A PoE2 Precursor Tablet mod (RePoE domain "tablet")
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct CachedTabletMod {
    /// RePoE mod id ("TowerAbyss4AdditionalChance")
    id: String,
    /// Affix name ("of Schisms"); appears in magic tablets' names
    #[serde(default)]
    name: String,
    /// "prefix" / "suffix" (listed), "unique" (unique tablets and the tablets'
    /// built-in "Adds Abysses to a Map" lines: never listed)
    affix: String,
    /// Tooltip text with roll ranges ("Map has (20-40)% chance to contain four
    /// additional Abysses"); several stat lines joined with " / "
    display: String,
    /// Every wording the game can show for this mod at its roll range, each
    /// split into its physical tooltip lines, numbers as "#"
    wordings: Vec<Vec<String>>,
    /// Tablet types it rolls on ("abyss", "breach", "map_boss" …); empty =
    /// every tablet (RePoE spawn tag "default")
    #[serde(default)]
    types: Vec<String>,
    /// No spawn weight: no longer rolls, but older tablets can still have it
    #[serde(default)]
    legacy: bool,
}

#[derive(Serialize, Deserialize, Default)]
struct AreaModCache {
    #[serde(default)]
    version: u32,
    poe1: Vec<CachedAreaLine>,
    poe2: Vec<CachedAreaLine>,
    /// PoE2 tablet mods (empty for PoE1, which has no tablets of this kind)
    #[serde(default)]
    poe2_tablets: Vec<CachedTabletMod>,
    /// Unix seconds of each game's last successful check (download or 304; 0 = unknown)
    #[serde(default)]
    poe1_fetched: u64,
    #[serde(default)]
    poe2_fetched: u64,
    /// HTTP validators of the downloaded file, for conditional re-checks
    #[serde(default)]
    poe1_validators: Validators,
    #[serde(default)]
    poe2_validators: Validators,
}

#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
struct Validators {
    #[serde(default)]
    etag: Option<String>,
    #[serde(default)]
    last_modified: Option<String>,
}

/// Result of a (conditional) RePoE download
enum Download {
    NotModified,
    Fresh { lines: Vec<CachedAreaLine>, tablets: Vec<CachedTabletMod>, validators: Validators },
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// True when a cache fetched at `fetched` (unix secs) should be re-downloaded.
/// A timestamp in the future (clock change) also counts as stale.
fn is_stale(fetched: u64, now: u64) -> bool {
    fetched == 0 || fetched > now || now - fetched > MAX_CACHE_AGE_SECS
}

// ===== Public API =====

/// Area mod entry with trade API stat ID and highlight tier
#[derive(Serialize, Clone)]
pub struct AreaModEntry {
    pub stat_id: String,
    pub text: String,
    pub tier: u8,
    /// Seen on a map/waystone but not (yet) in RePoE's pool
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub seen: bool,
    /// The game's tooltip text for this entry: one inner list per game line that
    /// maps here (e.g. an "increased" and a "reduced" wording of one stat), each
    /// split into its physical tooltip lines. The stash regex is built from
    /// these, never from the (trade-site) wording, which can differ ("more" vs
    /// the game's "less").
    pub game_lines: Vec<Vec<String>>,
    /// "" (regular), "delirium" or "desecrated" (reward lines aren't listed)
    #[serde(skip_serializing_if = "String::is_empty")]
    pub kind: String,
}

/// A PoE2 tablet mod for the Mods view's Tablets tab
#[derive(Serialize, Clone, Debug)]
pub struct TabletModEntry {
    /// "tablet.<RePoE mod id>": the key the user's mark is saved under
    pub id: String,
    /// Tooltip text with roll ranges
    pub text: String,
    /// Affix name ("of Schisms")
    pub name: String,
    /// "prefix" or "suffix"
    pub affix: String,
    /// Tablet types it rolls on ("abyss", "breach", "delirium", "expedition",
    /// "ritual", "incursion", "map_boss", "generic"); empty = every tablet
    pub types: Vec<String>,
    /// No longer rolls (no spawn weight); older tablets can still have it
    pub legacy: bool,
    /// Marked as wanted by the user
    pub marked: bool,
    /// Every in-game wording (each split into tooltip lines, numbers as "#"):
    /// the stash search must match all of them
    pub game_lines: Vec<Vec<String>>,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct TabletModList {
    pub mods: Vec<TabletModEntry>,
    /// Other text found on tablets: the built-in "Adds Abysses to a Map" /
    /// "# uses remaining" lines and unique tablets' mods. The stash search must
    /// not match these, or it would highlight tablets that have no marked mod.
    pub other_lines: Vec<String>,
}

// ===== Static Caches =====

static TABLET_MODS: Lazy<RwLock<Vec<CachedTabletMod>>> = Lazy::new(|| RwLock::new(Vec::new()));

static AREA_MODS_POE1: Lazy<RwLock<Vec<CachedAreaLine>>> =
    Lazy::new(|| RwLock::new(Vec::new()));
static AREA_MODS_POE2: Lazy<RwLock<Vec<CachedAreaLine>>> =
    Lazy::new(|| RwLock::new(Vec::new()));

// ===== URLs =====

fn get_repoe_mods_url(is_poe2: bool) -> &'static str {
    if is_poe2 {
        "https://repoe-fork.github.io/poe2/mods.min.json"
    } else {
        "https://repoe-fork.github.io/mods.min.json"
    }
}

fn get_cache_path() -> Option<PathBuf> {
    dirs::config_dir().map(|p| p.join("Agora").join("Data").join("MapModTexts.json"))
}

fn get_mods_static(is_poe2: bool) -> &'static Lazy<RwLock<Vec<CachedAreaLine>>> {
    if is_poe2 {
        &AREA_MODS_POE2
    } else {
        &AREA_MODS_POE1
    }
}

// ===== Text Normalization =====

/// Normalize mod text for matching between RePoE and filter entries.
/// - Expand PoE2 bracket placeholders: [word] → word, [id|display] → display
/// - Replace (N-N) ranges with #
/// - Replace standalone numbers with #
/// - Strip +/- signs immediately before #
/// - Collapse whitespace (newlines, tabs, multiple spaces → single space)
/// - Lowercase and trim
fn normalize_for_matching(text: &str) -> String {
    lazy_static::lazy_static! {
        // PoE2 bracket placeholders: [rarity] → rarity, [critical|critical hit] → critical hit
        static ref BRACKET_RE: regex::Regex =
            regex::Regex::new(r"\[(?:[^\]\|]*\|)?([^\]]+)\]").unwrap();
        // Match (N-N) ranges: (20-50), (0.5-1.0), etc.
        static ref RANGE_RE: regex::Regex =
            regex::Regex::new(r"\(-?\d+(?:\.\d+)?\s*[-–—]\s*-?\d+(?:\.\d+)?\)").unwrap();
        // Advanced-copy value with its roll range: "-7(-8--6)" → "-7"; also an
        // already-placeholdered "#(#-#)" from older saved lines → "#"
        static ref VALUE_RANGE_RE: regex::Regex =
            regex::Regex::new(r"(-?\d+(?:\.\d+)?|#)\s*\((?:-?\d+(?:\.\d+)?|#)\s*[-–—]\s*(?:-?\d+(?:\.\d+)?|#)\)").unwrap();
        // Match standalone numbers: 12, 0.5, 150, etc.
        static ref NUM_RE: regex::Regex =
            regex::Regex::new(r"\d+(?:\.\d+)?").unwrap();
        // Match +# or -# (sign immediately before hash)
        static ref SIGN_HASH_RE: regex::Regex =
            regex::Regex::new(r"[+-]#").unwrap();
        // Collapse any whitespace sequence (newlines, tabs, multiple spaces) into single space
        static ref WHITESPACE_RE: regex::Regex =
            regex::Regex::new(r"\s+").unwrap();
    }
    let text = BRACKET_RE.replace_all(text, "$1");
    let text = VALUE_RANGE_RE.replace_all(&text, "$1");
    let text = RANGE_RE.replace_all(&text, "#");
    let text = NUM_RE.replace_all(&text, "#");
    let text = SIGN_HASH_RE.replace_all(&text, "#");
    let text = WHITESPACE_RE.replace_all(&text, " ");
    text.to_lowercase().trim().to_string()
}

/// Clean a single line of mod text for display: expand brackets, replace values with #, capitalize.
fn clean_line_for_display(text: &str) -> String {
    lazy_static::lazy_static! {
        static ref BRACKET_RE: regex::Regex =
            regex::Regex::new(r"\[(?:[^\]\|]*\|)?([^\]]+)\]").unwrap();
        static ref RANGE_RE: regex::Regex =
            regex::Regex::new(r"\(-?\d+(?:\.\d+)?\s*[-–—]\s*-?\d+(?:\.\d+)?\)").unwrap();
        // Advanced-copy value with its roll range: "-7(-8--6)" → "-7"; also an
        // already-placeholdered "#(#-#)" from older saved lines → "#"
        static ref VALUE_RANGE_RE: regex::Regex =
            regex::Regex::new(r"(-?\d+(?:\.\d+)?|#)\s*\((?:-?\d+(?:\.\d+)?|#)\s*[-–—]\s*(?:-?\d+(?:\.\d+)?|#)\)").unwrap();
        static ref NUM_RE: regex::Regex =
            regex::Regex::new(r"\d+(?:\.\d+)?").unwrap();
        static ref SIGN_HASH_RE: regex::Regex =
            regex::Regex::new(r"[+-]#").unwrap();
    }
    let text = text.trim();
    let text = BRACKET_RE.replace_all(text, "$1");
    let text = VALUE_RANGE_RE.replace_all(&text, "$1");
    let text = RANGE_RE.replace_all(&text, "#");
    let text = NUM_RE.replace_all(&text, "#");
    let text = SIGN_HASH_RE.replace_all(&text, "#");
    let text = text.trim().to_string();

    // Capitalize first letter
    let mut chars = text.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().to_string() + chars.as_str(),
        None => text,
    }
}

// ===== Public Functions =====

/// Load area mod data from cache or download from RePoE.
/// Should be called after filter data is loaded.
pub async fn load_map_mod_data(is_poe2: bool) {
    let label = if is_poe2 { "PoE2" } else { "PoE1" };

    // Try disk cache first
    if let Some((lines, tablets, _fetched)) = load_from_cache(is_poe2) {
        let count = lines.len();
        if let Ok(mut guard) = get_mods_static(is_poe2).write() {
            *guard = lines;
        }
        set_tablets(is_poe2, tablets);
        println!("[AreaMods] Loaded {} {} area mod lines from cache", count, label);
        return;
    }

    // Download from RePoE
    match download_and_process(is_poe2, None).await {
        Ok(Download::NotModified) => {} // can't happen without validators
        Ok(Download::Fresh { lines, tablets, validators }) => {
            let count = lines.len();
            save_to_cache(is_poe2, &lines, &tablets, &validators);
            if let Ok(mut guard) = get_mods_static(is_poe2).write() {
                *guard = lines;
            }
            set_tablets(is_poe2, tablets);
            println!(
                "[AreaMods] Downloaded and cached {} {} area mod lines from RePoE",
                count, label
            );
        }
        Err(e) => {
            println!("[AreaMods] Failed to load {} area mod data: {}", label, e);
        }
    }
}

/// Re-download the pool if the disk cache is older than a day (or missing).
/// Keeps the current data on failure. Returns true when the pool was replaced.
/// Meant to run in the background after startup, never on the splash path.
pub async fn refresh_map_mod_data_if_stale(is_poe2: bool) -> bool {
    let (fetched, _) = load_cache_meta(is_poe2);
    if !is_stale(fetched, now_secs()) {
        return false;
    }
    recheck_map_mod_data(is_poe2).await
}

/// Ask RePoE now, however recent the last check (a game update or the user's
/// "Update game data now"). Still conditional: an unchanged pool costs a 304.
/// Returns true when the pool was replaced.
pub async fn recheck_map_mod_data(is_poe2: bool) -> bool {
    let label = if is_poe2 { "PoE2" } else { "PoE1" };
    let (_, validators) = load_cache_meta(is_poe2);
    match download_and_process(is_poe2, Some(&validators)).await {
        Ok(Download::NotModified) => {
            touch_cache(is_poe2);
            println!("[AreaMods] {} pool unchanged on RePoE", label);
            false
        }
        Ok(Download::Fresh { lines, tablets, validators }) if !lines.is_empty() => {
            let count = lines.len();
            save_to_cache(is_poe2, &lines, &tablets, &validators);
            if let Ok(mut guard) = get_mods_static(is_poe2).write() {
                *guard = lines;
            }
            set_tablets(is_poe2, tablets);
            prune_seen(is_poe2);
            println!("[AreaMods] Refreshed {} {} area mod lines from RePoE", count, label);
            true
        }
        Ok(Download::Fresh { .. }) => {
            println!("[AreaMods] RePoE returned no {} area mods; keeping cached pool", label);
            false
        }
        Err(e) => {
            println!("[AreaMods] {} refresh failed ({}); keeping cached pool", label, e);
            false
        }
    }
}

/// Get all area mods with tier info.
/// Returns ALL area mods from RePoE as individual stat lines.
/// Lines that match the filter database get the filter's stat_id and display text.
/// Unmatched lines use a hash-based key with RePoE display text.
pub fn get_area_mods(is_poe2: bool) -> Vec<AreaModEntry> {
    let cached_lines = match get_mods_static(is_poe2).read() {
        Ok(guard) => guard.clone(),
        Err(_) => return Vec::new(),
    };

    if cached_lines.is_empty() {
        return Vec::new();
    }

    let is_poe1_map = !is_poe2;
    let categories = ["Explicit", "Enchant"];

    // Build map: normalized_text → (stat_id, filter_display_text) from filter DB
    let mut filter_map: HashMap<String, (String, String)> = HashMap::new();
    let mut total_filter_entries = 0usize;
    for category in &categories {
        let entries = filter_service::find_entries_by_label(category, is_poe2);
        total_filter_entries += entries.len();
        for entry in &entries {
            let norm = normalize_for_matching(&entry.text);
            filter_map
                .entry(norm)
                .or_insert_with(|| (entry.id.clone(), entry.text.clone()));
        }
    }

    let mut results: Vec<AreaModEntry> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut matched_count = 0usize;
    let mut unmatched_count = 0usize;

    for cached_line in cached_lines.iter().filter(|l| l.kind != "reward" && l.kind != "tablet") {
        // Try direct match first, then fuzzy variants
        let variants = mod_matching::generate_match_variants(&cached_line.normalized);
        let mut matched = false;

        let parts = if cached_line.parts.is_empty() { vec![cached_line.display.clone()] } else { cached_line.parts.clone() };
        for variant in &variants {
            if let Some((stat_id, filter_text)) = filter_map.get(variant) {
                if seen.insert(stat_id.clone()) {
                    // Tier: by stat id, then by the game's or the trade site's wording
                    let mut tier = config_service::get_mod_tier(stat_id, &cached_line.display, is_poe1_map) as u8;
                    if tier == 0 {
                        tier = config_service::get_mod_tier(stat_id, filter_text, is_poe1_map) as u8;
                    }
                    results.push(AreaModEntry {
                        stat_id: stat_id.clone(),
                        // Show the game's wording (what the waystone says)
                        text: cached_line.display.clone(),
                        tier,
                        seen: false,
                        game_lines: vec![parts.clone()],
                        kind: cached_line.kind.clone(),
                    });
                    matched_count += 1;
                } else if let Some(e) = results.iter_mut().find(|e| &e.stat_id == stat_id) {
                    // Another game wording of the same stat: the regex must match it too
                    if !e.game_lines.contains(&parts) {
                        e.game_lines.push(parts.clone());
                    }
                }
                matched = true;
                break;
            }
        }

        // If no variant matched filter, include with RePoE display text
        if !matched && !cached_line.display.is_empty() {
            let key = format!("area.{:016x}", hash_text(&cached_line.display));
            if seen.insert(key.clone()) {
                let tier = config_service::get_mod_tier(&key, &cached_line.display, is_poe1_map) as u8;
                results.push(AreaModEntry {
                    stat_id: key,
                    text: cached_line.display.clone(),
                    tier,
                    seen: false,
                    game_lines: vec![parts.clone()],
                    kind: cached_line.kind.clone(),
                });
                unmatched_count += 1;
            }
        }
    }

    // Lines seen on maps/waystones that the pool doesn't have (yet)
    let pool_set: HashSet<&str> = cached_lines.iter().map(|l| l.normalized.as_str()).collect();
    let seen_lines = with_seen(|f| if is_poe2 { f.poe2.clone() } else { f.poe1.clone() }).unwrap_or_default();
    for s in seen_lines.iter().filter(|s| !pool_has(&s.normalized, &pool_set)) {
        let key = seen_key(&s.normalized);
        let tier = config_service::get_mod_tier(&key, &s.display, is_poe1_map) as u8;
        // A seen line is the tooltip text itself (one physical line)
        results.push(AreaModEntry { stat_id: key, text: s.display.clone(), tier, seen: true, game_lines: vec![vec![s.display.clone()]], kind: String::new() });
    }

    results.sort_by(|a, b| a.text.cmp(&b.text));

    println!(
        "[AreaMods] {} total area mods ({} filter-matched + {} unmatched) from {} cached lines, {} filter entries across {:?} ({})",
        results.len(),
        matched_count,
        unmatched_count,
        cached_lines.len(),
        total_filter_entries,
        categories,
        if is_poe2 { "PoE2" } else { "PoE1" }
    );

    results
}

fn set_tablets(is_poe2: bool, tablets: Vec<CachedTabletMod>) {
    if !is_poe2 {
        return;
    }
    if let Ok(mut guard) = TABLET_MODS.write() {
        *guard = tablets;
    }
}

/// PoE2 tablet mods for the Mods view's Tablets tab, with the user's marks.
/// Empty for PoE1 and before the pool has loaded.
pub fn get_tablet_mods(is_poe2: bool) -> TabletModList {
    if !is_poe2 {
        return TabletModList::default();
    }
    let tablets = TABLET_MODS.read().map(|g| g.clone()).unwrap_or_default();
    let mut list = TabletModList::default();
    for t in &tablets {
        if t.affix == "prefix" || t.affix == "suffix" {
            let id = format!("tablet.{}", t.id);
            let marked = config_service::is_tablet_mod_marked(&id, &t.display);
            list.mods.push(TabletModEntry {
                id,
                text: t.display.clone(),
                name: t.name.clone(),
                affix: t.affix.clone(),
                types: t.types.clone(),
                legacy: t.legacy,
                marked,
                game_lines: t.wordings.clone(),
            });
        } else {
            for line in t.wordings.iter().flatten() {
                if !list.other_lines.contains(line) {
                    list.other_lines.push(line.clone());
                }
            }
        }
    }
    list.mods.sort_by(|a, b| a.text.to_lowercase().cmp(&b.text.to_lowercase()));
    list
}

// ===== Tablet mods =====

/// "tower_augment_abyss" → "abyss"; "default" (every tablet) → None
fn tablet_type_of_tag(tag: &str) -> Option<&str> {
    tag.strip_prefix("tower_augment_").filter(|t| !t.is_empty())
}

/// The mod's text with its roll ranges, markup expanded, one line per stat
/// ("Map has (20-40)% chance to contain four additional Abysses")
fn tablet_display_text(text: &str) -> String {
    static BRACKET_RE: Lazy<regex::Regex> = Lazy::new(|| regex::Regex::new(r"\[(?:[^\]\|]*\|)?([^\]]+)\]").unwrap());
    text.split('\n')
        .map(|l| BRACKET_RE.replace_all(l.trim(), "$1").into_owned())
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" / ")
}

/// Does a translation condition allow some value of the range `lo..=hi`?
fn condition_overlaps(c: &TranslationCondition, lo: f64, hi: f64) -> bool {
    c.min.map_or(true, |m| hi >= m) && c.max.map_or(true, |m| lo <= m)
}

/// Every tooltip wording the game can show for this mod: for each stat it
/// actually rolls (hidden 0..0 stats show nothing), every translation variant
/// whose condition its roll range can meet. The mod's own RePoE text is always
/// included too (it covers stats missing from the translations file).
/// Each wording is split into its tooltip lines, numbers replaced by "#".
fn tablet_wordings(m: &RePoEMod, translations: &[StatTranslation]) -> Vec<Vec<String>> {
    static PLACEHOLDER_RE: Lazy<regex::Regex> = Lazy::new(|| regex::Regex::new(r"\{\d+(?::[^}]*)?\}").unwrap());
    let mut out: Vec<Vec<String>> = Vec::new();
    let mut push = |raw: &str| {
        let parts: Vec<String> = raw.split('\n').map(clean_line_for_display).filter(|p| !p.is_empty()).collect();
        if !parts.is_empty() && !out.contains(&parts) {
            out.push(parts);
        }
    };
    // RePoE's own text: one tooltip line per stat line
    for line in m.text.split('\n').map(str::trim).filter(|l| !l.is_empty()) {
        push(line);
    }
    let range_of = |id: &str| m.stats.iter().find(|s| s.id == id).map(|s| (s.min.min(s.max), s.min.max(s.max)));
    for t in translations {
        // Only translations of a stat this mod rolls with a non-zero value
        let rolls = t.ids.iter().any(|id| range_of(id).is_some_and(|(lo, hi)| lo != 0.0 || hi != 0.0));
        if !rolls {
            continue;
        }
        let ranges: Vec<(f64, f64)> = t.ids.iter().map(|id| range_of(id).unwrap_or((0.0, 0.0))).collect();
        let reachable: Vec<usize> = if ranges.len() == 1 && ranges[0].1 - ranges[0].0 <= 10_000.0 {
            // The game shows the FIRST variant whose condition the value meets,
            // so a catch-all variant listed after "increased" ({} = any value)
            // only shows for values the earlier ones don't take
            let (lo, hi) = ranges[0];
            let mut hit: Vec<usize> = Vec::new();
            let mut v = lo.ceil();
            while v <= hi {
                let first = t.english.iter().position(|var| {
                    var.condition.first().map_or(true, |c| condition_overlaps(c, v, v))
                });
                if let Some(i) = first {
                    if !hit.contains(&i) {
                        hit.push(i);
                    }
                }
                v += 1.0;
            }
            hit
        } else {
            // Several stats in one line: any variant whose conditions the ranges can meet
            (0..t.english.len())
                .filter(|&i| {
                    ranges.iter().enumerate().all(|(k, (lo, hi))| {
                        t.english[i].condition.get(k).map_or(true, |c| condition_overlaps(c, *lo, *hi))
                    })
                })
                .collect()
        };
        for i in reachable {
            let v = &t.english[i];
            if !v.string.trim().is_empty() {
                push(&PLACEHOLDER_RE.replace_all(&v.string, "#"));
            }
        }
    }
    out
}

/// The tablet mods of RePoE's mod list (domain "tablet")
fn build_tablet_mods(mods: &HashMap<String, RePoEMod>, translations: &[StatTranslation]) -> Vec<CachedTabletMod> {
    let mut out: Vec<CachedTabletMod> = Vec::new();
    for (id, m) in mods {
        if !m.is_tablet_mod() || m.text.trim().is_empty() {
            continue;
        }
        let affix = match m.generation_type.as_str() {
            "prefix" | "suffix" => m.generation_type.clone(),
            _ => "unique".to_string(),
        };
        let weighted: Vec<&SpawnWeight> = m.spawn_weights.iter().filter(|w| w.weight > 0).collect();
        // "default" = every tablet type; otherwise the tablet types listed
        let types: Vec<String> = if weighted.iter().any(|w| w.tag == "default") {
            Vec::new()
        } else {
            let mut t: Vec<String> = weighted.iter().filter_map(|w| tablet_type_of_tag(&w.tag)).map(str::to_string).collect();
            t.sort();
            t.dedup();
            t
        };
        let wordings = tablet_wordings(m, translations);
        if wordings.is_empty() {
            continue;
        }
        out.push(CachedTabletMod {
            id: id.clone(),
            name: m.name.clone(),
            legacy: affix != "unique" && weighted.is_empty(),
            affix,
            display: tablet_display_text(&m.text),
            wordings,
            types,
        });
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}

/// Download RePoE's tablet stat translations (small: ~55 KB). None on failure.
async fn download_tablet_translations() -> Option<Vec<StatTranslation>> {
    let response = super::http::client().get(TABLET_TRANSLATIONS_URL).send().await.ok()?;
    if !response.status().is_success() {
        println!("[AreaMods] Tablet translations: HTTP {}", response.status());
        return None;
    }
    let bytes = response.bytes().await.ok()?;
    match serde_json::from_slice::<Vec<StatTranslation>>(&bytes) {
        Ok(t) if !t.is_empty() => Some(t),
        Ok(_) => None,
        Err(e) => {
            println!("[AreaMods] Tablet translations unreadable: {}", e);
            None
        }
    }
}

// ===== Lines seen on maps/waystones but not in the pool =====
//
// A new league can add waystone mods before RePoE publishes them. Lines Agora
// sees on a checked map/waystone that the pool doesn't know are remembered in
// `Data/SeenAreaMods.json` and listed (marked "seen") so they can be tiered and
// are included in the stash regex. They are dropped once the pool has them.

/// Cap per game: a runaway (e.g. a parser change sending non-mod lines) can't grow the file forever.
const MAX_SEEN_PER_GAME: usize = 300;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct SeenLine {
    display: String,
    normalized: String,
    #[serde(default)]
    first_seen: u64,
}

#[derive(Serialize, Deserialize, Default)]
struct SeenFile {
    #[serde(default)]
    poe1: Vec<SeenLine>,
    #[serde(default)]
    poe2: Vec<SeenLine>,
}

static SEEN: Lazy<RwLock<Option<SeenFile>>> = Lazy::new(|| RwLock::new(None));

fn seen_path() -> Option<PathBuf> {
    dirs::config_dir().map(|p| p.join("Agora").join("Data").join("SeenAreaMods.json"))
}

fn with_seen<R>(f: impl FnOnce(&mut SeenFile) -> R) -> Option<R> {
    let mut guard = SEEN.write().ok()?;
    if guard.is_none() {
        let mut loaded = seen_path()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|c| serde_json::from_str::<SeenFile>(&c).ok())
            .unwrap_or_default();
        // Normalisation can improve between versions (e.g. negative ranges)
        for l in loaded.poe1.iter_mut().chain(loaded.poe2.iter_mut()) {
            l.display = clean_line_for_display(&l.display);
            l.normalized = normalize_for_matching(&l.display);
        }
        // Lines recorded before these were filtered (price notes; a tablet's mods
        // recorded as waystone mods, Dec 2 2026): dropped for good
        let before = loaded.poe1.len() + loaded.poe2.len();
        loaded.poe1.retain(|l| !never_a_pool_line(&l.normalized, false));
        loaded.poe2.retain(|l| !never_a_pool_line(&l.normalized, true));
        let dropped = before - loaded.poe1.len() - loaded.poe2.len();
        if dropped > 0 {
            println!("[AreaMods] Dropped {} stored line(s) that aren't map/waystone mods", dropped);
            save_seen(&loaded);
        }
        *guard = Some(loaded);
    }
    guard.as_mut().map(f)
}

fn save_seen(file: &SeenFile) {
    if let (Some(path), Ok(json)) = (seen_path(), serde_json::to_string_pretty(file)) {
        if let Err(e) = super::fs_util::write_atomic(&path, json.as_bytes()) {
            println!("[AreaMods] Failed to save seen lines: {}", e);
        }
    }
}

/// Is this (normalized) line in the pool? Same fuzzy variants as filter matching.
fn pool_has(normalized: &str, pool: &HashSet<&str>) -> bool {
    // (`pool` includes reward lines: a reward line seen on an item isn't new)
    mod_matching::generate_match_variants(normalized).iter().any(|v| pool.contains(v.as_str()))
}

/// Pure merge step: the lines of `incoming` that are neither in the pool nor
/// already seen, as new SeenLines (capped). Returns them in input order.
fn new_seen_lines(incoming: &[String], pool: &[CachedAreaLine], seen: &[SeenLine], now: u64, is_poe2: bool) -> Vec<SeenLine> {
    let pool_set: HashSet<&str> = pool.iter().map(|l| l.normalized.as_str()).collect();
    let mut known: HashSet<String> = seen.iter().map(|s| s.normalized.clone()).collect();
    let room = MAX_SEEN_PER_GAME.saturating_sub(seen.len());
    let mut out = Vec::new();
    for line in incoming {
        if out.len() >= room {
            break;
        }
        let display = clean_line_for_display(line);
        let normalized = normalize_for_matching(line);
        // Need some text, not just a number ("#") or punctuation
        if normalized.chars().filter(|c| c.is_alphabetic()).count() < 4 || display.len() > 200 {
            continue;
        }
        if never_a_pool_line(&normalized, is_poe2) {
            continue;
        }
        if pool_has(&normalized, &pool_set) || !known.insert(normalized.clone()) {
            continue;
        }
        out.push(SeenLine { display, normalized, first_seen: now });
    }
    out
}

/// Remember the lines of a checked map/waystone that the pool doesn't know.
/// Returns true when the list changed (the UI then reloads it).
pub fn record_seen_lines(lines: &[String], is_poe2: bool) -> bool {
    let pool = get_mods_static(is_poe2).read().map(|g| g.clone()).unwrap_or_default();
    if pool.is_empty() {
        return false; // pool not loaded yet: everything would look new
    }
    with_seen(|file| {
        let list = if is_poe2 { &mut file.poe2 } else { &mut file.poe1 };
        let new = new_seen_lines(lines, &pool, list, now_secs(), is_poe2);
        if new.is_empty() {
            return false;
        }
        for s in &new {
            println!("[AreaMods] New {} map/waystone line not in the pool: {}", if is_poe2 { "PoE2" } else { "PoE1" }, s.display);
        }
        list.extend(new);
        save_seen(file);
        true
    })
    .unwrap_or(false)
}

/// After a pool refresh: forget seen lines the pool now has.
fn prune_seen(is_poe2: bool) {
    let pool = get_mods_static(is_poe2).read().map(|g| g.clone()).unwrap_or_default();
    let pool_set: HashSet<&str> = pool.iter().map(|l| l.normalized.as_str()).collect();
    with_seen(|file| {
        let list = if is_poe2 { &mut file.poe2 } else { &mut file.poe1 };
        let before = list.len();
        list.retain(|s| !pool_has(&s.normalized, &pool_set));
        if list.len() != before {
            println!("[AreaMods] {} seen line(s) are now in the pool", before - list.len());
            save_seen(file);
        }
    });
}

/// Stable key for a seen line (FNV-1a; DefaultHasher isn't stable across Rust versions)
fn seen_key(normalized: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in normalized.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("seen.{:016x}", h)
}

// ===== Internal Functions =====

/// Simple hash for generating stable text-based keys
fn hash_text(text: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

/// Download mods.min.json from RePoE and extract individual stat lines from area mods
async fn download_and_process(is_poe2: bool, validators: Option<&Validators>) -> Result<Download, String> {
    let url = get_repoe_mods_url(is_poe2);
    let label = if is_poe2 { "PoE2" } else { "PoE1" };

    println!("[AreaMods] Checking {} mods at {}", label, url);

    // Shared client; mods.min.json is large, so allow longer than the 30s default
    let mut request = super::http::client()
        .get(url)
        .timeout(std::time::Duration::from_secs(120));
    if let Some(v) = validators {
        if let Some(etag) = &v.etag {
            request = request.header("If-None-Match", etag);
        }
        if let Some(lm) = &v.last_modified {
            request = request.header("If-Modified-Since", lm);
        }
    }
    let response = request
        .send()
        .await
        .map_err(|e| format!("Failed to download mods: {}", e))?;

    if response.status() == reqwest::StatusCode::NOT_MODIFIED {
        return Ok(Download::NotModified);
    }
    let header = |name: &str| {
        response.headers().get(name).and_then(|v| v.to_str().ok()).map(str::to_string)
    };
    let new_validators = Validators { etag: header("etag"), last_modified: header("last-modified") };

    if !response.status().is_success() {
        return Err(format!(
            "RePoE returned status {} for {}",
            response.status(),
            url
        ));
    }

    let bytes = response
        .bytes()
        .await
        .map_err(|e| format!("Failed to read response: {}", e))?;

    println!(
        "[AreaMods] Downloaded {} bytes of {} mods data",
        bytes.len(),
        label
    );

    // Parse as HashMap<String, RePoEMod> — each key is a mod name
    let mods: std::collections::HashMap<String, RePoEMod> = serde_json::from_slice(&bytes)
        .map_err(|e| format!("Failed to parse mods JSON: {}", e))?;

    // Filter domain=area, generation_type=prefix|suffix
    // Split each mod into individual stat lines, dedup by normalized text
    let mut area_lines: Vec<CachedAreaLine> = Vec::new();
    let mut seen_normalized: HashSet<String> = HashSet::new();
    let mut raw_mod_count = 0u32;
    // normalized line → mod groups it appears in (mods with *_final_from_map stats)
    let mut reward_groups: HashMap<String, HashSet<String>> = HashMap::new();
    let mut raw_line_count = 0u32;

    // Tablet lines, added after the pool (a pool line with the same text wins)
    let mut tablet_lines: Vec<CachedAreaLine> = Vec::new();

    for (_name, m) in &mods {
        if m.is_tablet_mod() {
            for line in m.text.split('\n').map(str::trim).filter(|l| !l.is_empty()) {
                let (display, normalized) = (clean_line_for_display(line), normalize_for_matching(line));
                if !display.is_empty() && !normalized.is_empty() {
                    tablet_lines.push(CachedAreaLine { display, normalized, parts: Vec::new(), kind: "tablet".into() });
                }
            }
            continue;
        }
        if m.is_map_pool_mod() {
            raw_mod_count += 1;

            // Split into individual stat lines.
            // Join continuation lines: a line is a continuation of the previous if:
            //   - The previous line ended with comma (e.g., "inflicted on a Player,")
            //   - This line starts with a lowercase letter (e.g., "multiplied by...", "and their...")
            // New stats start with uppercase or numbers (e.g., "Monsters Maim on Hit").
            let raw_lines: Vec<&str> = m.text.split('\n').collect();
            // (joined line, its physical tooltip lines)
            let mut joined_lines: Vec<(String, Vec<String>)> = Vec::new();
            let mut current = String::new();
            let mut current_parts: Vec<String> = Vec::new();

            for raw_line in &raw_lines {
                let trimmed = raw_line.trim();
                if trimmed.is_empty() {
                    continue;
                }

                let should_join = !current.is_empty() && (
                    current.ends_with(',')
                    || trimmed.chars().next().map_or(false, |c| c.is_lowercase())
                );

                if should_join {
                    current.push(' ');
                    current.push_str(trimmed);
                    current_parts.push(trimmed.to_string());
                } else {
                    if !current.is_empty() {
                        joined_lines.push((current.clone(), std::mem::take(&mut current_parts)));
                    }
                    current = trimmed.to_string();
                    current_parts = vec![trimmed.to_string()];
                }
            }
            if !current.is_empty() {
                joined_lines.push((current, current_parts));
            }

            // Line kind (see CachedAreaLine::kind). Reward lines are found after
            // the loop: they are the lines many unrelated waystone mods share.
            let kind = match (m.domain.as_str(), m.generation_type.as_str()) {
                ("desecrated", _) => "desecrated",
                (_, "instilled") => "delirium",
                _ => "",
            };
            let has_final_stats = m.stats.iter().any(|st| st.id.ends_with("_final_from_map"));
            let group = m.groups.first().cloned().unwrap_or_else(|| _name.clone());
            for (line, raw_parts) in &joined_lines {
                raw_line_count += 1;
                let display = clean_line_for_display(line);
                let normalized = normalize_for_matching(line);

                if display.is_empty() || normalized.is_empty() {
                    continue;
                }
                let parts: Vec<String> = raw_parts.iter().map(|p| clean_line_for_display(p)).filter(|p| !p.is_empty()).collect();

                if kind.is_empty() && has_final_stats {
                    reward_groups.entry(normalized.clone()).or_default().insert(group.clone());
                }
                // Dedup by normalized text
                if seen_normalized.insert(normalized.clone()) {
                    area_lines.push(CachedAreaLine { display, normalized, parts, kind: kind.to_string() });
                }
            }
        }
    }

    // PoE2 waystone reward lines ("#% more Pack size", "#% more Waystones found
    // in Area", "Monsters have #% more Effectiveness", ...) come from
    // *_final_from_map stats that the game sums into the waystone's properties;
    // they are never shown as mod lines. They are the lines shared by many
    // unrelated mod groups (threat lines belong to one group).
    for line in area_lines.iter_mut() {
        if line.kind.is_empty() && reward_groups.get(&line.normalized).is_some_and(|g| g.len() >= REWARD_MIN_GROUPS) {
            line.kind = "reward".to_string();
        }
    }

    let mut tablet_count = 0usize;
    for t in tablet_lines {
        if seen_normalized.insert(t.normalized.clone()) {
            area_lines.push(t);
            tablet_count += 1;
        }
    }
    if tablet_count > 0 {
        println!("[AreaMods] + {} tablet lines (hidden; recognised, never \"New\")", tablet_count);
    }

    // The Tablets tab's list. Without the translations file each mod keeps only
    // its RePoE wording, which can miss the game's wording for some rolls
    // ("an additional Essence" vs "2 additional Essences"): keep the previous
    // list then, if there is one.
    let tablets = if is_poe2 {
        match download_tablet_translations().await {
            Some(translations) => build_tablet_mods(&mods, &translations),
            None => {
                let previous = TABLET_MODS.read().map(|g| g.clone()).unwrap_or_default();
                if previous.is_empty() {
                    println!("[AreaMods] Tablet translations unavailable: tablet mods use RePoE's text only");
                    build_tablet_mods(&mods, &[])
                } else {
                    println!("[AreaMods] Tablet translations unavailable: keeping the previous tablet list");
                    previous
                }
            }
        }
    } else {
        Vec::new()
    };
    if is_poe2 {
        println!("[AreaMods] {} tablet mods ({} listed)", tablets.len(), tablets.iter().filter(|t| t.affix != "unique").count());
    }

    println!(
        "[AreaMods] Found {} raw area mods → {} raw lines → {} unique lines for {}",
        raw_mod_count,
        raw_line_count,
        area_lines.len(),
        label
    );

    Ok(Download::Fresh { lines: area_lines, tablets, validators: new_validators })
}

/// Load cached area mod lines, tablet mods and the download time from disk
fn load_from_cache(is_poe2: bool) -> Option<(Vec<CachedAreaLine>, Vec<CachedTabletMod>, u64)> {
    let path = get_cache_path()?;
    if !path.exists() {
        return None;
    }

    let contents = std::fs::read_to_string(&path).ok()?;
    let cache: AreaModCache = serde_json::from_str(&contents).ok()?;

    // Invalidate cache if format/normalization changed
    if cache.version != CACHE_VERSION {
        println!(
            "[AreaMods] Cache version mismatch (have {}, want {}), will re-download",
            cache.version, CACHE_VERSION
        );
        return None;
    }

    let (lines, tablets, fetched) = if is_poe2 {
        (cache.poe2, cache.poe2_tablets, cache.poe2_fetched)
    } else {
        (cache.poe1, Vec::new(), cache.poe1_fetched)
    };
    if lines.is_empty() {
        return None;
    }

    Some((lines, tablets, fetched))
}

/// Save area mod lines to disk cache (preserves other game version's data)
/// Last check time + validators of a game's cached pool (0 / none if no cache)
fn load_cache_meta(is_poe2: bool) -> (u64, Validators) {
    let cache = get_cache_path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|c| serde_json::from_str::<AreaModCache>(&c).ok())
        .filter(|c| c.version == CACHE_VERSION);
    match cache {
        Some(c) if is_poe2 && !c.poe2.is_empty() => (c.poe2_fetched, c.poe2_validators),
        Some(c) if !is_poe2 && !c.poe1.is_empty() => (c.poe1_fetched, c.poe1_validators),
        _ => (0, Validators::default()),
    }
}

/// RePoE answered "not modified": record the check time only.
fn touch_cache(is_poe2: bool) {
    let Some(path) = get_cache_path() else { return };
    let Some(mut cache) = std::fs::read_to_string(&path)
        .ok()
        .and_then(|c| serde_json::from_str::<AreaModCache>(&c).ok())
        .filter(|c| c.version == CACHE_VERSION)
    else {
        return;
    };
    if is_poe2 { cache.poe2_fetched = now_secs(); } else { cache.poe1_fetched = now_secs(); }
    if let Ok(json) = serde_json::to_string_pretty(&cache) {
        let _ = super::fs_util::write_atomic(&path, json.as_bytes());
    }
}

fn save_to_cache(is_poe2: bool, lines: &[CachedAreaLine], tablets: &[CachedTabletMod], validators: &Validators) {
    let Some(path) = get_cache_path() else {
        return;
    };

    // Load existing cache to preserve the other game version's data.
    // IMPORTANT: Only preserve if the existing version matches — otherwise stale data
    // from the other game would get "promoted" to the new version without re-downloading.
    let mut cache = if path.exists() {
        let existing = std::fs::read_to_string(&path)
            .ok()
            .and_then(|c| serde_json::from_str::<AreaModCache>(&c).ok())
            .unwrap_or_default();
        if existing.version == CACHE_VERSION {
            existing
        } else {
            AreaModCache::default()
        }
    } else {
        AreaModCache::default()
    };

    cache.version = CACHE_VERSION;
    if is_poe2 {
        cache.poe2 = lines.to_vec();
        cache.poe2_tablets = tablets.to_vec();
        cache.poe2_fetched = now_secs();
        cache.poe2_validators = validators.clone();
    } else {
        cache.poe1 = lines.to_vec();
        cache.poe1_fetched = now_secs();
        cache.poe1_validators = validators.clone();
    }

    if let Ok(json) = serde_json::to_string_pretty(&cache) {
        match super::fs_util::write_atomic(&path, json.as_bytes()) {
            Ok(()) => println!("[AreaMods] Saved cache to {:?}", path),
            Err(e) => println!("[AreaMods] Failed to save cache {:?}: {}", path, e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Translations in RePoE's tablet_stat_descriptions shape (real entries, Dec 2 2026)
    fn tablet_translations() -> Vec<StatTranslation> {
        serde_json::from_str(r#"[
          {"ids":["maps_with_powerful_bosses_additional_essence_+"],"English":[
            {"condition":[{"min":1,"max":1}],"string":"Map contains an additional [Essence]"},
            {"condition":[{}],"string":"Map contains {0} additional [Essence|Essences]"}]},
          {"ids":["map_item_drop_rarity_+%"],"English":[
            {"condition":[{"min":1}],"string":"{0}% increased [Rarity] of Items found in Map"},
            {"condition":[{"max":-1}],"string":"{0}% reduced [Rarity] of Items found in Map"}]},
          {"ids":["map_extra_monoliths"],"English":[
            {"condition":[{"min":1,"max":1}],"string":"Map contains an additional [Essence]"},
            {"condition":[{"min":2}],"string":"Map contains {0} additional [Essence|Essences]"}]},
          {"ids":["map_chance_for_4_additional_abysses_%"],"English":[
            {"condition":[{"min":1,"max":99}],"string":"Map has {0}% chance to contain four additional [ContainsAbyss|Abysses]"},
            {"condition":[{"min":100}],"string":"Map contains four additional [ContainsAbyss|Abysses]"}]},
          {"ids":["map_pack_size_+%"],"English":[
            {"condition":[{"min":1}],"string":"{0}% increased Pack Size in Map"},
            {"condition":[{}],"string":"{0}% reduced Pack Size in Map"}]},
          {"ids":["map_affliction_secondary_wave_acceleration_+%"],"English":[
            {"condition":[{"min":1}],"string":"[ContainsDelirium|Delirium] Fog in Map dissipates {0}% faster"},
            {"condition":[{"max":-1}],"string":"[ContainsDelirium|Delirium] Fog in Map dissipates {0}% slower"}]}
        ]"#).unwrap()
    }

    fn tablet_mods() -> HashMap<String, RePoEMod> {
        serde_json::from_str(r#"{
          "TowerMapBossAdditionalEssence": {"name":"of Crystals","domain":"tablet","generation_type":"suffix",
            "text":"Map contains (1-2) additional [Essence|Essences]",
            "spawn_weights":[{"tag":"tower_augment_map_boss","weight":1},{"tag":"default","weight":0}],
            "stats":[{"id":"maps_with_powerful_bosses_additional_essence_+","min":1,"max":2},{"id":"map_contains_powerful_map_boss","min":0,"max":0}]},
          "TowerAdditionalEssence1": {"name":"Crystallised","domain":"tablet","generation_type":"prefix",
            "text":"Map contains an additional [Essence]",
            "spawn_weights":[{"tag":"default","weight":1}],
            "stats":[{"id":"map_extra_monoliths","min":1,"max":1},{"id":"map_item_drop_rarity_+%","min":0,"max":0}]},
          "TowerAbyss4AdditionalChance": {"name":"of Schisms","domain":"tablet","generation_type":"suffix",
            "text":"Map has (20-40)% chance to contain four additional [ContainsAbyss|Abysses]",
            "spawn_weights":[{"tag":"tower_augment_abyss","weight":1}],
            "stats":[{"id":"map_chance_for_4_additional_abysses_%","min":20,"max":40}]},
          "TowerDeliriumFogPersistence": {"name":"of the Unending","domain":"tablet","generation_type":"suffix",
            "text":"[ContainsDelirium|Delirium] Fog in Map dissipates (30-20)% slower",
            "spawn_weights":[{"tag":"tower_augment_delirium","weight":1}],
            "stats":[{"id":"map_affliction_secondary_wave_acceleration_+%","min":-30,"max":-20}]},
          "TowerPackSizeIncrease1": {"name":"Breeding","domain":"tablet","generation_type":"prefix",
            "text":"(5-7)% increased Pack Size in Map","spawn_weights":[{"tag":"default","weight":1}],
            "stats":[{"id":"map_pack_size_+%","min":5,"max":7}]},
          "TowerExpeditionRareMonsters": {"name":"of Ancient Fiends","domain":"tablet","generation_type":"suffix",
            "text":"(25-35)% increased number of [Rarity|Rare] [ContainsExpedition|Expedition] Monsters in Map",
            "spawn_weights":[],"stats":[{"id":"map_expedition_rare_monsters_+%","min":25,"max":35}]},
          "TowerAddAbyssToMapsImplicit": {"name":"","domain":"tablet","generation_type":"unique",
            "text":"Adds [ContainsAbyss|Abysses] to a Map \n10 uses remaining","spawn_weights":[],"stats":[]},
          "SomeWaystoneMod": {"name":"x","domain":"area","generation_type":"prefix","text":"Area has patches of Ignited Ground","spawn_weights":[],"stats":[]}
        }"#).unwrap()
    }

    fn tablet<'a>(list: &'a [CachedTabletMod], id: &str) -> &'a CachedTabletMod {
        list.iter().find(|t| t.id == id).unwrap_or_else(|| panic!("{} missing", id))
    }

    /// Dec 2 2026: the game words a line by its value ("an additional Essence"
    /// for 1, "2 additional Essences"), and RePoE's mod text shows only one form.
    /// The stash search must match every form a marked mod can show.
    #[test]
    fn tablet_wordings_cover_every_roll_and_skip_hidden_stats() {
        let list = build_tablet_mods(&tablet_mods(), &tablet_translations());
        let boss = tablet(&list, "TowerMapBossAdditionalEssence");
        assert_eq!(boss.wordings, vec![
            vec!["Map contains # additional Essences".to_string()],
            vec!["Map contains an additional Essence".to_string()],
        ]);
        assert_eq!(boss.types, vec!["map_boss".to_string()]);
        assert_eq!(boss.display, "Map contains (1-2) additional Essences");

        // The hidden 0..0 rarity stat shows no line
        let prefix = tablet(&list, "TowerAdditionalEssence1");
        assert_eq!(prefix.wordings, vec![vec!["Map contains an additional Essence".to_string()]]);
        assert!(prefix.types.is_empty(), "default tag = every tablet");
        assert!(!prefix.legacy);

        // 20-40% never reaches the 100% wording
        let abyss = tablet(&list, "TowerAbyss4AdditionalChance");
        assert_eq!(abyss.wordings, vec![vec!["Map has #% chance to contain four additional Abysses".to_string()]]);

        // The game shows the first variant that fits: the catch-all "reduced"
        // after "increased" never shows for a 5-7% roll
        let pack = tablet(&list, "TowerPackSizeIncrease1");
        assert_eq!(pack.wordings, vec![vec!["#% increased Pack Size in Map".to_string()]]);

        // A negative roll uses the "slower" wording, not "faster"
        let fog = tablet(&list, "TowerDeliriumFogPersistence");
        assert_eq!(fog.wordings, vec![vec!["Delirium Fog in Map dissipates #% slower".to_string()]]);
    }

    #[test]
    fn tablet_mods_flag_legacy_and_unique_and_ignore_other_domains() {
        let list = build_tablet_mods(&tablet_mods(), &tablet_translations());
        assert!(list.iter().all(|t| t.id != "SomeWaystoneMod"));
        let legacy = tablet(&list, "TowerExpeditionRareMonsters");
        assert!(legacy.legacy, "no spawn weight = no longer rolls");
        // Not in the translations: falls back to RePoE's text
        assert_eq!(legacy.wordings, vec![vec!["#% increased number of Rare Expedition Monsters in Map".to_string()]]);
        let implicit = tablet(&list, "TowerAddAbyssToMapsImplicit");
        assert_eq!(implicit.affix, "unique");
        assert!(!implicit.legacy);
        assert_eq!(implicit.wordings, vec![
            vec!["Adds Abysses to a Map".to_string()],
            vec!["# uses remaining".to_string()],
        ]);
    }

    #[test]
    fn test_cache_staleness() {
        let now = 1_800_000_000;
        assert!(is_stale(0, now)); // never fetched / pre-v7 cache
        assert!(!is_stale(now - 60, now));
        assert!(is_stale(now - MAX_CACHE_AGE_SECS - 1, now));
        assert!(is_stale(now + 3600, now)); // clock went backwards
    }

    #[test]
    fn test_normalize_ranges() {
        assert_eq!(
            normalize_for_matching("(20-50)% increased Pack size"),
            "#% increased pack size"
        );
        assert_eq!(
            normalize_for_matching("(0.5-1.0)% of Damage Leeched as Life"),
            "#% of damage leeched as life"
        );
    }

    #[test]
    fn test_normalize_numbers() {
        assert_eq!(
            normalize_for_matching("12% increased Monster Damage"),
            "#% increased monster damage"
        );
        assert_eq!(
            normalize_for_matching("Area contains 2 additional packs"),
            "area contains # additional packs"
        );
    }

    #[test]
    fn test_normalize_signs() {
        assert_eq!(
            normalize_for_matching("+75% Monster Fire Resistance"),
            "#% monster fire resistance"
        );
        assert_eq!(
            normalize_for_matching("-20% maximum Player Resistances"),
            "#% maximum player resistances"
        );
    }

    #[test]
    fn test_normalize_filter_text() {
        assert_eq!(
            normalize_for_matching("#% increased Monster Damage"),
            "#% increased monster damage"
        );
        assert_eq!(
            normalize_for_matching("+#% Monster Fire Resistance"),
            "#% monster fire resistance"
        );
    }

    #[test]
    fn test_normalize_brackets() {
        assert_eq!(
            normalize_for_matching("[rarity] items"),
            "rarity items"
        );
        assert_eq!(
            normalize_for_matching("[critical|critical hit] chance"),
            "critical hit chance"
        );
        assert_eq!(
            normalize_for_matching("[curse|cursed] with [temporalchains|Temporal Chains]"),
            "cursed with temporal chains"
        );
    }

    #[test]
    fn test_clean_line_for_display() {
        assert_eq!(
            clean_line_for_display("(20-50)% increased Monster Damage"),
            "#% increased Monster Damage"
        );
        assert_eq!(
            clean_line_for_display("[curse|Cursed] with [temporalchains|Temporal Chains]"),
            "Cursed with Temporal Chains"
        );
    }

    #[test]
    fn test_per_line_splitting() {
        // Simulate what download_and_process does: split multi-stat mod into lines
        let text =
            "12% increased Quantity of Items found in this Area\nArea contains many Totems";
        let lines: Vec<String> = text
            .split('\n')
            .map(|l| l.trim())
            .filter(|l| !l.is_empty())
            .map(|l| normalize_for_matching(l))
            .filter(|l| !l.is_empty())
            .collect();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0], "#% increased quantity of items found in this area");
        assert_eq!(lines[1], "area contains many totems");
    }

    /// Helper that replicates the joining logic from download_and_process
    fn join_lines(text: &str) -> Vec<String> {
        let raw_lines: Vec<&str> = text.split('\n').collect();
        let mut joined_lines: Vec<String> = Vec::new();
        let mut current = String::new();

        for raw_line in &raw_lines {
            let trimmed = raw_line.trim();
            if trimmed.is_empty() {
                continue;
            }

            let should_join = !current.is_empty() && (
                current.ends_with(',')
                || trimmed.chars().next().map_or(false, |c| c.is_lowercase())
            );

            if should_join {
                current.push(' ');
                current.push_str(trimmed);
            } else {
                if !current.is_empty() {
                    joined_lines.push(current.clone());
                }
                current = trimmed.to_string();
            }
        }
        if !current.is_empty() {
            joined_lines.push(current);
        }
        joined_lines
    }

    #[test]
    fn test_continuation_comma() {
        // Lines ending with comma join with the next line
        let result = join_lines(
            "When a fifth Impale is inflicted on a Player,\nImpales are removed to Reflect their Physical Damage"
        );
        assert_eq!(result.len(), 1);
        assert_eq!(
            result[0],
            "When a fifth Impale is inflicted on a Player, Impales are removed to Reflect their Physical Damage"
        );
    }

    #[test]
    fn test_continuation_lowercase() {
        // Lines starting with lowercase are continuations
        let result = join_lines(
            "When a fifth Impale is inflicted on a Player,\nImpales are removed to Reflect their Physical Damage\nmultiplied by their remaining Hits to that Player\nand their Allies within (1.5-1.8) metres"
        );
        assert_eq!(result.len(), 1);
        assert_eq!(
            result[0],
            "When a fifth Impale is inflicted on a Player, Impales are removed to Reflect their Physical Damage multiplied by their remaining Hits to that Player and their Allies within (1.5-1.8) metres"
        );
    }

    #[test]
    fn test_impale_exact_repoe_text() {
        // Exact text from RePoE mods.min.json for MapUberModImpaleDetonation
        // This is the real-world case that was failing due to cache version promotion bug
        let result = join_lines(
            "When a fifth Impale is inflicted on a Player,\n\
             Impales are removed to Reflect their Physical Damage multiplied\n\
             by their remaining Hits to that Player and their Allies within 1.8 metres\n\
             Monsters' Attacks Impale on Hit\n\
             5% increased Pack size\n\
             13% increased Quantity of Items found in this Area\n\
             11% increased Rarity of Items found in this Area\n\
             84% more Currency found in Area"
        );
        // First 3 lines join: comma + lowercase continuation
        assert!(result[0].contains("by their remaining Hits"),
            "First entry should contain full impale text, got: {}", result[0]);
        assert!(result[0].contains("1.8 metres"),
            "First entry should contain '1.8 metres', got: {}", result[0]);
        // Remaining lines are separate stats
        assert_eq!(result.len(), 6, "Expected 6 entries: impale + 5 separate stats, got {:?}", result);
        assert_eq!(result[1], "Monsters' Attacks Impale on Hit");
        assert_eq!(result[2], "5% increased Pack size");
    }

    #[test]
    fn test_multistat_split() {
        // Multi-stat mods with each line starting uppercase should be separate entries
        let result = join_lines(
            "20% increased Quantity of Items found in this Area\nArea contains many Totems\nMonsters Maim on Hit with Attacks"
        );
        assert_eq!(result.len(), 3);
        assert_eq!(result[0], "20% increased Quantity of Items found in this Area");
        assert_eq!(result[1], "Area contains many Totems");
        assert_eq!(result[2], "Monsters Maim on Hit with Attacks");
    }

    #[test]
    fn map_pool_includes_desecrated_waystone_mods_but_not_desecrated_equipment() {
        let mods: std::collections::HashMap<String, RePoEMod> = serde_json::from_str(r#"{
            "MapMonsterFire": {"domain": "area", "generation_type": "prefix", "text": "x",
                "spawn_weights": [{"tag": "map_key_low", "weight": 1000}]},
            "MapAbyssModManaSiphonGround": {"domain": "desecrated", "generation_type": "suffix", "text": "x",
                "spawn_weights": [{"tag": "map", "weight": 1000}, {"tag": "default", "weight": 0}]},
            "DesecratedLife": {"domain": "desecrated", "generation_type": "prefix", "text": "x",
                "spawn_weights": [{"tag": "body_armour", "weight": 1000}, {"tag": "map", "weight": 0}]},
            "UniqueBoss": {"domain": "area", "generation_type": "unique", "text": "x", "spawn_weights": []}
        }"#).unwrap();
        assert!(mods["MapMonsterFire"].is_map_pool_mod());
        assert!(mods["MapAbyssModManaSiphonGround"].is_map_pool_mod());
        assert!(!mods["DesecratedLife"].is_map_pool_mod(), "desecrated equipment mods stay out");
        assert!(!mods["UniqueBoss"].is_map_pool_mod());
    }


    fn pool(lines: &[&str]) -> Vec<CachedAreaLine> {
        lines.iter().map(|l| CachedAreaLine { display: clean_line_for_display(l), normalized: normalize_for_matching(l), parts: vec![clean_line_for_display(l)], kind: String::new() }).collect()
    }

    #[test]
    fn only_unknown_waystone_lines_are_remembered() {
        let p = pool(&["Monsters have (20-30)% increased Critical Hit Chance", "Monsters have +(21-25)% Critical Damage Bonus"]);
        let incoming = vec![
            "Monsters have 210% increased Critical Hit Chance".to_string(), // known
            "Monsters have +22% Critical Damage Bonus".to_string(),          // known (sign ignored)
            "Monsters summon 3 Brand New Things".to_string(),               // new
            "Monsters summon 5 Brand New Things".to_string(),               // same line, other roll
            "15".to_string(),                                                // not a mod line
        ];
        let new = new_seen_lines(&incoming, &p, &[], 1, true);
        assert_eq!(new.len(), 1);
        assert_eq!(new[0].display, "Monsters summon # Brand New Things");
        // already seen → nothing new
        assert!(new_seen_lines(&incoming, &p, &new, 2, true).is_empty());
        // once the pool has it, it counts as known
        let p2 = pool(&["Monsters summon (2-4) Brand New Things"]);
        let set: HashSet<&str> = p2.iter().map(|l| l.normalized.as_str()).collect();
        assert!(pool_has(&new[0].normalized, &set));
    }

    /// Dec 2 2026: a checked Precursor Tablet's mods and a listing's price note
    /// were recorded as "New" waystone mods
    #[test]
    fn tablet_lines_and_price_notes_are_never_new_waystone_mods() {
        let p = pool(&["Monsters have (20-30)% increased Critical Hit Chance"]);
        let incoming: Vec<String> = [
            "25% increased Experience gain in Map",                         // tablet
            "Map contains 1 additional Azmeri Spirit",                       // tablet
            "Ritual Favours in Map have 50% increased chance to be Omens",   // tablet
            "12% increased Quantity of Waystones found in Map",              // tablet (not in RePoE)
            "Adds an Otherworldy Breach to a Map",                           // tablet
            "Note: ~b/o 46 vaal",                                            // price note
            "Monsters summon 3 Brand New Things",                            // a real new waystone line
            "30% increased Waystones found in Area",                         // waystone wording ("in Area")
        ].iter().map(|s| s.to_string()).collect();
        let new: Vec<String> = new_seen_lines(&incoming, &p, &[], 1, true).into_iter().map(|s| s.display).collect();
        assert_eq!(new, vec!["Monsters summon # Brand New Things".to_string(), "#% increased Waystones found in Area".to_string()]);
        // PoE1 maps do say "map" ("Map has # additional ..."): only notes are dropped there
        assert!(never_a_pool_line("note: ~b/o # chaos", false));
        assert!(!never_a_pool_line("area has # additional map bosses in map", false));
    }

    #[test]
    fn seen_keys_are_stable() {
        assert_eq!(seen_key("monsters summon # brand new things"), seen_key("monsters summon # brand new things"));
        assert!(seen_key("a").starts_with("seen."));
    }


    #[test]
    fn negative_value_ranges_normalise_like_the_pool() {
        let pool_line = normalize_for_matching("(-10--5)% maximum Player Resistances");
        assert_eq!(normalize_for_matching("-7(-8--6)% maximum Player Resistances"), pool_line);
        assert_eq!(clean_line_for_display("-7(-8--6)% maximum Player Resistances"), "#% maximum Player Resistances");
        // a line saved with the old normalisation cleans up too
        assert_eq!(clean_line_for_display("#(#-#)% maximum Player Resistances"), "#% maximum Player Resistances");
        assert_eq!(normalize_for_matching("Monsters have 209(200-240)% increased Critical Hit Chance"),
                   normalize_for_matching("Monsters have (200-240)% increased Critical Hit Chance"));
    }

}

