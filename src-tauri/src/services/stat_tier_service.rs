// Stat tier service for stash tab analyzer.
// Determines mod tiers using a three-strategy approach:
//
// Strategy 1 (Primary): Exact filter bridge
//   - Uses filter_service to get stat ID from mod text (exact O(1) lookup)
//   - Bridges stat numbers to StatTiers.json families (built once at startup)
//   - Most accurate: same pipeline used for trade search
//
// Strategy 2 (Fallback): Fuzzy text matching via StatTiers.json
//   - Tokenizes mod text and fuzzy-matches against internal stat ID keys
//   - Used when bridge lookup fails (mod not in filter DB)
//
// Strategy 3 (Last resort): Value-only matching via ModTiers.json
//   - Matches purely on numeric values and stat count
//   - Used when both text-based strategies fail

use once_cell::sync::Lazy;
use regex::Regex;
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::RwLock;

use super::{filter_service, mod_tier_service, trade_api};

// ============================================================
// StatTiers.json types
// ============================================================

#[derive(Debug, Clone, Deserialize)]
struct StatTierData {
    #[allow(dead_code)]
    game_version: Option<String>,
    #[allow(dead_code)]
    generated_at: Option<String>,
    stat_tiers: HashMap<String, Vec<StatTierFamily>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StatTierFamily {
    mod_group: String,
    stat_position: usize,
    /// "prefix" / "suffix" (mods.dat GenerationType, written by Agora.Json since
    /// Dec 5 2026); None in older files and for other generation types
    #[serde(default, skip_serializing_if = "Option::is_none")]
    affix: Option<String>,
    tiers: Vec<StatTierEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StatTierEntry {
    tier: i32,
    level: i32,
    min: i32,
    max: i32,
    #[serde(default, deserialize_with = "deserialize_null_as_empty_vec")]
    available_on: Vec<String>,
}

/// Deserialize a Vec<String> that may be null in JSON (treats null as empty vec).
fn deserialize_null_as_empty_vec<'de, D>(deserializer: D) -> Result<Vec<String>, D::Error>
where
    D: Deserializer<'de>,
{
    Option::<Vec<String>>::deserialize(deserializer).map(|opt| opt.unwrap_or_default())
}

// ============================================================
// Output type
// ============================================================

#[derive(Debug, Clone, Serialize)]
pub struct TierMatch {
    pub tier: i32,
    pub mod_group: String,
    pub level: i32,
    pub min: i32,
    pub max: i32,
    pub total_tiers: i32,
    /// "prefix" / "suffix" of the matched family (None: unknown)
    pub affix: Option<String>,
}

// ============================================================
// Static caches
// ============================================================

/// Bridge: stat_number (from filter ID) -> tier families (from StatTiers.json)
static BRIDGE_POE1: Lazy<RwLock<HashMap<u64, Vec<StatTierFamily>>>> =
    Lazy::new(|| RwLock::new(HashMap::new()));
static BRIDGE_POE2: Lazy<RwLock<HashMap<u64, Vec<StatTierFamily>>>> =
    Lazy::new(|| RwLock::new(HashMap::new()));

/// Stat numbers whose bridge entry is an exact link (RePoE), per game
static EXACT_POE1: Lazy<RwLock<HashSet<u64>>> = Lazy::new(|| RwLock::new(HashSet::new()));
static EXACT_POE2: Lazy<RwLock<HashSet<u64>>> = Lazy::new(|| RwLock::new(HashSet::new()));

fn exact_set(is_poe2: bool) -> &'static RwLock<HashSet<u64>> {
    if is_poe2 { &EXACT_POE2 } else { &EXACT_POE1 }
}

/// Is this trade stat linked to its tier families exactly (not by shared words)?
pub fn is_exact(stat_id: &str, is_poe2: bool) -> bool {
    extract_stat_number(stat_id)
        .and_then(|n| exact_set(is_poe2).read().ok().map(|s| s.contains(&n)))
        .unwrap_or(false)
}

/// Rebuilds the bridge (after the RePoE links changed)
pub fn rebuild_bridge(is_poe2: bool) -> Result<usize, String> {
    build_bridge(is_poe2)
}

/// Fuzzy index: internal stat ID tokens for fallback matching
struct StatTierIndex {
    families: HashMap<String, Vec<StatTierFamily>>,
    key_tokens: HashMap<String, Vec<String>>,
    word_index: HashMap<String, Vec<String>>,
}

static STAT_TIER_INDEX_POE1: Lazy<RwLock<Option<StatTierIndex>>> =
    Lazy::new(|| RwLock::new(None));
static STAT_TIER_INDEX_POE2: Lazy<RwLock<Option<StatTierIndex>>> =
    Lazy::new(|| RwLock::new(None));

// ============================================================
// Bridge disk cache
// ============================================================

/// Bump this whenever the bridge-building algorithm changes (synonyms, thresholds, etc.)
const BRIDGE_VERSION: u32 = 4; // 3: families carry their affix side; 4: exact links (repoe_stats_service)

#[derive(Serialize, Deserialize)]
struct BridgeCache {
    fingerprint: String,
    bridge: HashMap<u64, Vec<StatTierFamily>>,
    /// Stat numbers linked exactly (RePoE), not by shared words
    #[serde(default)]
    exact: HashSet<u64>,
}

fn bridge_cache_filename(is_poe2: bool) -> &'static str {
    if is_poe2 { "BridgeCacheTwo.json" } else { "BridgeCache.json" }
}

fn compute_bridge_fingerprint(is_poe2: bool) -> Option<String> {
    let appdata = get_appdata_path()?;
    let filter_file = appdata.join(if is_poe2 { "FiltersTwo.json" } else { "Filters.json" });
    let stat_file = appdata.join(if is_poe2 { "StatTiersTwo.json" } else { "StatTiers.json" });

    // Use file sizes only — not mtime, since Filters.json is re-downloaded on every startup
    let mut parts = format!("v{};{}", BRIDGE_VERSION, super::repoe_stats_service::fingerprint(is_poe2));
    for path in &[filter_file, stat_file] {
        if let Ok(meta) = std::fs::metadata(path) {
            parts.push_str(&format!(";{}", meta.len()));
        }
    }
    Some(parts)
}

fn load_bridge_cache(is_poe2: bool, expected_fingerprint: &str) -> Option<(HashMap<u64, Vec<StatTierFamily>>, HashSet<u64>)> {
    let appdata = get_appdata_path()?;
    let cache_path = appdata.join(bridge_cache_filename(is_poe2));
    let contents = std::fs::read_to_string(&cache_path).ok()?;
    let cached: BridgeCache = serde_json::from_str(&contents).ok()?;
    if cached.fingerprint == expected_fingerprint {
        Some((cached.bridge, cached.exact))
    } else {
        None
    }
}

fn save_bridge_cache(is_poe2: bool, fingerprint: &str, bridge: &HashMap<u64, Vec<StatTierFamily>>, exact: &HashSet<u64>) {
    let Some(appdata) = get_appdata_path() else { return };
    let cache_path = appdata.join(bridge_cache_filename(is_poe2));
    let cache = BridgeCache {
        fingerprint: fingerprint.to_string(),
        bridge: bridge.clone(),
        exact: exact.clone(),
    };
    match serde_json::to_string(&cache) {
        Ok(json) => {
            match std::fs::write(&cache_path, &json) {
                Ok(_) => println!("[StatTierService] Cache written to {:?} ({} bytes)", cache_path, json.len()),
                Err(e) => println!("[StatTierService] Failed to write cache to {:?}: {}", cache_path, e),
            }
        }
        Err(e) => println!("[StatTierService] Failed to serialize cache: {}", e),
    }
}

lazy_static::lazy_static! {
    static ref NUMBER_REGEX: Regex = Regex::new(r"-?\d+\.?\d*").unwrap();
    static ref WORD_REGEX: Regex = Regex::new(r"[a-z]+").unwrap();
}

const STAT_ID_STOP_WORDS: &[&str] = &[
    "base", "additional", "local", "global", "skill", "display",
    "virtual", "old", "new", "keystone", "unique",
];

const MOD_TEXT_STOP_WORDS: &[&str] = &[
    "to", "of", "the", "a", "and", "per", "with", "while", "for",
    "by", "as", "or", "on", "in", "is", "from", "you", "your",
    "have", "has", "are", "if", "each", "every", "nearby",
];

// ============================================================
// Loading & Bridge Building
// ============================================================

fn get_appdata_path() -> Option<PathBuf> {
    dirs::config_dir().map(|p| p.join("Agora").join("Data"))
}

/// Extract stat number from a filter ID like "explicit.stat_3299347043" -> Some(3299347043)
fn extract_stat_number(filter_id: &str) -> Option<u64> {
    let pos = filter_id.find("stat_")?;
    filter_id[pos + 5..].parse::<u64>().ok()
}

/// Load StatTiers.json and build the fuzzy matching index.
fn load_stat_tier_data(is_poe2: bool, reload: bool) -> Result<usize, String> {
    let cache = if is_poe2 { &STAT_TIER_INDEX_POE2 } else { &STAT_TIER_INDEX_POE1 };
    let game_label = if is_poe2 { "PoE2" } else { "PoE1" };

    // Check if already loaded (a reload reads the file again; the new index
    // replaces the old one only once it's built)
    if !reload {
        let guard = cache.read().map_err(|e| format!("Lock error: {}", e))?;
        if guard.is_some() {
            return Ok(0);
        }
    }

    let filename = if is_poe2 { "StatTiersTwo.json" } else { "StatTiers.json" };
    let appdata_path = get_appdata_path()
        .ok_or_else(|| "[StatTierService] Cannot find AppData path".to_string())?;

    let file_path = appdata_path.join(filename);
    if !file_path.exists() {
        return Err(format!("[StatTierService] {} not found at {:?}", filename, file_path));
    }

    let contents = std::fs::read_to_string(&file_path)
        .map_err(|e| format!("[StatTierService] Failed to read {:?}: {}", file_path, e))?;
    let contents = contents.trim_start_matches('\u{feff}');

    let data: StatTierData = serde_json::from_str(contents)
        .map_err(|e| format!("[StatTierService] Failed to parse {}: {}", filename, e))?;

    let count = data.stat_tiers.len();

    // Build fuzzy index
    let mut key_tokens: HashMap<String, Vec<String>> = HashMap::new();
    let mut word_index: HashMap<String, Vec<String>> = HashMap::new();

    for key in data.stat_tiers.keys() {
        let tokens = tokenize_stat_id(key);
        for token in &tokens {
            word_index.entry(token.clone()).or_default().push(key.clone());
        }
        key_tokens.insert(key.clone(), tokens);
    }

    let index = StatTierIndex {
        families: data.stat_tiers,
        key_tokens,
        word_index,
    };

    let mut guard = cache.write().map_err(|e| format!("Lock error: {}", e))?;
    *guard = Some(index);

    println!("[StatTierService] Loaded {} {} stat tier patterns from {:?}", count, game_label, file_path);
    Ok(count)
}

/// Build the bridge mapping stat numbers (from Filters.json) to tier families (from StatTiers.json).
/// This is a one-time fuzzy match done at startup.
fn build_bridge(is_poe2: bool) -> Result<usize, String> {
    let game_label = if is_poe2 { "PoE2" } else { "PoE1" };

    // Try loading from disk cache
    let fingerprint = compute_bridge_fingerprint(is_poe2);
    println!("[StatTierService] {} bridge fingerprint: {:?}", game_label, fingerprint);
    if let Some(ref fp) = fingerprint {
        if let Some((cached, exact)) = load_bridge_cache(is_poe2, fp) {
            let count = cached.len();
            if let Ok(mut g) = exact_set(is_poe2).write() {
                *g = exact;
            }
            let bridge_cache = if is_poe2 { &BRIDGE_POE2 } else { &BRIDGE_POE1 };
            let mut guard = bridge_cache.write().map_err(|e| format!("Lock error: {}", e))?;
            *guard = cached;
            println!(
                "[StatTierService] {} bridge loaded from cache ({} mappings)",
                game_label, count
            );
            return Ok(count);
        }
    }

    // Cache miss — build from scratch
    println!("[StatTierService] {} bridge cache miss, building from scratch...", game_label);

    // Get StatTiers index
    let index_cache = if is_poe2 { &STAT_TIER_INDEX_POE2 } else { &STAT_TIER_INDEX_POE1 };
    let index_guard = index_cache.read().map_err(|e| format!("Lock error: {}", e))?;
    let index = index_guard.as_ref()
        .ok_or_else(|| "[StatTierService] StatTiers not loaded".to_string())?;

    // Get filter data
    let filter_data = filter_service::get_cached_filter_data(is_poe2)
        .ok_or_else(|| format!("[StatTierService] {} filter data not loaded", game_label))?;

    let mut bridge: HashMap<u64, Vec<StatTierFamily>> = HashMap::new();
    let mut exact: HashSet<u64> = HashSet::new();
    let mut total_filter_stats = 0u32;
    let mut bridged = 0u32;

    for category in &filter_data.result {
        for entry in &category.entries {
            let stat_number = match extract_stat_number(&entry.id) {
                Some(n) => n,
                None => continue,
            };
            total_filter_stats += 1;

            // Skip if already bridged (same stat number across categories)
            if bridge.contains_key(&stat_number) {
                continue;
            }

            // Exact link first: RePoE names the game stats behind this trade stat,
            // and StatTiers.json is keyed by those game stat ids
            if let Some(link) = super::repoe_stats_service::exact(&entry.id, is_poe2) {
                let families: Vec<StatTierFamily> = link
                    .ids
                    .iter()
                    .filter_map(|id| index.families.get(id))
                    .flat_map(|f| f.iter().cloned())
                    .collect();
                if !families.is_empty() {
                    bridge.insert(stat_number, families);
                    exact.insert(stat_number);
                    bridged += 1;
                    continue;
                }
            }

            // Tokenize the filter display text (strip #, +, %, numbers, lowercase)
            let filter_tokens = tokenize_filter_text(&entry.text);
            if filter_tokens.is_empty() {
                continue;
            }

            let is_filter_pct = entry.text.contains("% increased")
                || entry.text.contains("% reduced")
                || entry.text.contains("% more")
                || entry.text.contains("% less")
                || entry.text.contains("% chance")
                || entry.text.contains("% to ");

            // Expand filter tokens with synonyms for better matching
            let mut expanded_tokens: Vec<String> = filter_tokens.clone();
            for token in &filter_tokens {
                for &(display_word, internal_words) in DISPLAY_TO_INTERNAL_SYNONYMS {
                    if token == display_word {
                        for &iw in internal_words {
                            if !expanded_tokens.contains(&iw.to_string()) {
                                expanded_tokens.push(iw.to_string());
                            }
                        }
                    }
                }
            }

            // Use word index to narrow candidates instead of O(N×M) iteration
            let mut candidate_keys: HashSet<&str> = HashSet::new();
            for token in &expanded_tokens {
                // Exact token match via word index
                if let Some(keys) = index.word_index.get(token) {
                    for key in keys {
                        candidate_keys.insert(key.as_str());
                    }
                }
                // Also check stem matches against all word index keys
                for (word_key, stat_keys) in &index.word_index {
                    if tokens_stem_match(token, word_key) && token != word_key {
                        for key in stat_keys {
                            candidate_keys.insert(key.as_str());
                        }
                    }
                }
            }

            // Find best matching StatTiers key from narrowed candidates
            let mut best_key: Option<&str> = None;
            let mut best_score: f64 = 0.0;

            for stat_key in &candidate_keys {
                let stat_tokens = match index.key_tokens.get(*stat_key) {
                    Some(t) if !t.is_empty() => t,
                    _ => continue,
                };

                // Enforce percentage/flat type match
                let is_stat_pct = is_percentage_stat(stat_key);
                if is_filter_pct != is_stat_pct {
                    continue;
                }

                // Count shared tokens using stem matching + synonym-expanded tokens
                let shared = count_shared_tokens_stem(&expanded_tokens, stat_tokens);
                if shared == 0 {
                    continue;
                }

                let total = std::cmp::max(expanded_tokens.len(), stat_tokens.len());
                let score = shared as f64 / total as f64;

                if score > best_score {
                    best_score = score;
                    best_key = Some(stat_key);
                }
            }

            // Require reasonable confidence for the bridge
            if best_score >= 0.4 {
                if let Some(key) = best_key {
                    if let Some(families) = index.families.get(key) {
                        let mut merged = families.clone();

                        // For multi-value stats (e.g., "Adds X to Y Damage"), the min and max
                        // values are separate stat keys. Merge the counterpart's families so
                        // find_best_tier_in_families can cross-reference both stat positions.
                        let counterpart_key = if key.contains("minimum") {
                            Some(key.replace("minimum", "maximum"))
                        } else if key.contains("maximum") {
                            Some(key.replace("maximum", "minimum"))
                        } else {
                            None
                        };
                        if let Some(ref ck) = counterpart_key {
                            if let Some(cf) = index.families.get(ck.as_str()) {
                                merged.extend(cf.clone());
                            }
                        }

                        bridge.insert(stat_number, merged);
                        bridged += 1;
                    }
                }
            }
        }
    }

    // Save to disk cache for next launch
    if let Some(ref fp) = fingerprint {
        save_bridge_cache(is_poe2, fp, &bridge, &exact);
        println!("[StatTierService] {} bridge cache saved", game_label);
    }

    // Store bridge in memory
    let bridge_cache = if is_poe2 { &BRIDGE_POE2 } else { &BRIDGE_POE1 };
    let mut guard = bridge_cache.write().map_err(|e| format!("Lock error: {}", e))?;
    let count = bridge.len();
    *guard = bridge;
    drop(guard);
    let exact_count = exact.len();
    if let Ok(mut g) = exact_set(is_poe2).write() {
        *g = exact;
    }
    println!("[StatTierService] {} bridge: {} exact links (RePoE), the rest by shared words", game_label, exact_count);

    println!(
        "[StatTierService] {} bridge built: {}/{} filter stats mapped ({:.1}%)",
        game_label, bridged, total_filter_stats,
        if total_filter_stats > 0 { bridged as f64 / total_filter_stats as f64 * 100.0 } else { 0.0 }
    );

    Ok(count)
}

// ============================================================
// Tokenization
// ============================================================

fn tokenize_stat_id(s: &str) -> Vec<String> {
    let lower = s.to_lowercase();
    WORD_REGEX
        .find_iter(&lower)
        .map(|m| m.as_str().to_string())
        .filter(|w| !STAT_ID_STOP_WORDS.contains(&w.as_str()))
        .collect()
}

/// Tokenize a filter display text like "+# to maximum Life" -> ["maximum", "life"]
fn tokenize_filter_text(s: &str) -> Vec<String> {
    let lower = s.to_lowercase();
    WORD_REGEX
        .find_iter(&lower)
        .map(|m| m.as_str().to_string())
        .filter(|w| !MOD_TEXT_STOP_WORDS.contains(&w.as_str()))
        .collect()
}

fn tokenize_mod_text(s: &str) -> Vec<String> {
    let no_nums = NUMBER_REGEX.replace_all(s, "");
    let lower = no_nums.to_lowercase();
    WORD_REGEX
        .find_iter(&lower)
        .map(|m| m.as_str().to_string())
        .filter(|w| !MOD_TEXT_STOP_WORDS.contains(&w.as_str()))
        .collect()
}

fn is_percentage_mod(mod_text: &str) -> bool {
    mod_text.contains("% increased")
        || mod_text.contains("% reduced")
        || mod_text.contains("% more")
        || mod_text.contains("% less")
        || mod_text.contains("% chance")
        || mod_text.contains("% to ")
}

fn is_percentage_stat(stat_id: &str) -> bool {
    stat_id.contains("+%") || stat_id.contains("-%") || stat_id.contains("_%")
}

/// Check if two tokens match via common prefix (stem matching).
/// Returns true if tokens share a prefix of at least 5 chars that covers
/// most of the shorter token. Catches: regenerate/regeneration, resist/resistance,
/// element/elemental/elements, etc.
fn tokens_stem_match(a: &str, b: &str) -> bool {
    if a == b { return true; }
    let common: usize = a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count();
    let min_len = a.len().min(b.len());
    // Common prefix must be at least 5 chars and cover the shorter word minus 3 chars
    common >= 5 && min_len > 0 && common + 3 >= min_len
}

/// Count shared tokens between two token lists using stem matching.
fn count_shared_tokens_stem(a: &[String], b: &[String]) -> usize {
    a.iter()
        .filter(|at| b.iter().any(|bt| tokens_stem_match(at, bt)))
        .count()
}

/// Synonym dictionary: maps display text words → internal stat name words.
/// Used to expand filter tokens to match StatTiers internal stat keys where
/// the vocabulary is completely different.
static DISPLAY_TO_INTERNAL_SYNONYMS: &[(&str, &[&str])] = &[
    ("armour", &["physical", "damage", "reduction", "rating"]),
    ("armor", &["physical", "damage", "reduction", "rating"]),
    ("evasion", &["evasion"]),
    ("regenerate", &["regeneration", "rate"]),
    ("second", &["minute"]),  // PoE display uses "per second", internal uses "per minute"
];

// ============================================================
// Item class detection from base type
// ============================================================

/// Maps a PoE item base type name to its item class tag for spawn weight filtering.
/// Returns None for unknown/unrecognized base types (falls back to unfiltered matching).
fn base_type_to_item_tag(base_type: &str) -> Option<&'static str> {
    // Primary: lookup from Bases.json data (covers all known base types accurately)
    if let Some(tag) = super::base_service::get_item_tag(base_type) {
        return match tag.as_str() {
            "dagger" => Some("dagger"),
            "claw" => Some("claw"),
            "wand" => Some("wand"),
            "sceptre" => Some("sceptre"),
            "bow" => Some("bow"),
            "staff" => Some("staff"),
            "sword" => Some("sword"),
            "axe" => Some("axe"),
            "mace" => Some("mace"),
            "body_armour" => Some("body_armour"),
            "helmet" => Some("helmet"),
            "gloves" => Some("gloves"),
            "boots" => Some("boots"),
            "shield" => Some("shield"),
            "quiver" => Some("quiver"),
            "ring" => Some("ring"),
            "amulet" => Some("amulet"),
            "belt" => Some("belt"),
            "jewel" => Some("jewel"),
            "focus" => Some("focus"),
            _ => None,
        };
    }

    // Fallback: substring matching for base types not in Bases.json
    let bt = base_type.to_lowercase();
    // Body armour MUST be checked before "ring" to avoid Ringmail → "ring" misclassification
    if bt.contains("ringmail") || bt.contains("brigandine") || bt.contains("doublet")
        || bt.contains("tunic") || bt.contains("lamellar") || bt.contains("wyrmscale")
        || bt.contains("dragonscale") || bt.contains("silken") || bt.contains("hauberk")
        || bt.contains("chestplate") || bt.contains("full plate") || bt.contains("body")
        || bt.contains("vest") || bt.contains("robe") || bt.contains("coat")
        || bt.contains("regalia") || bt.contains("garb") || bt.contains("chainmail")
        || bt.contains("necromancer silks") || bt.contains("sadist garb")
        || bt.contains("occultist") || bt.contains("widowsilk") || bt.contains("vaal regalia")
        || bt.contains("astral plate") || bt.contains("gladiator plate")
        || bt.contains("glorious plate") || bt.contains("golden mantle")
        { return Some("body_armour"); }
    // Accessories — now safe to check "ring" since Ringmail is handled above
    if bt.contains("ring") { return Some("ring"); }
    if bt.contains("amulet") || bt.contains("talisman") { return Some("amulet"); }
    if bt.contains("belt") || bt.contains("sash") || bt.contains("stygian") { return Some("belt"); }
    if bt.contains("quiver") { return Some("quiver"); }
    // Armour — remaining types
    if bt.contains("shield") || bt.contains("buckler") || bt.contains("spirit shield") { return Some("shield"); }
    if bt.contains("gloves") || bt.contains("gauntlets") || bt.contains("mitts") { return Some("gloves"); }
    if bt.contains("boots") || bt.contains("greaves") || bt.contains("slippers") || bt.contains("shoes") { return Some("boots"); }
    if bt.contains("helmet") || bt.contains("circlet") || bt.contains("crown") || bt.contains("mask")
        || bt.contains("hood") || bt.contains("cap") || bt.contains("helm") || bt.contains("cage")
        || bt.contains("tricorne") || bt.contains("bascinet") || bt.contains("burgonet")
        || bt.contains("sallet") || bt.contains("coif") { return Some("helmet"); }
    // Catch-all for body armour keywords that don't conflict with other types
    if bt.contains("plate") || bt.contains("armour") { return Some("body_armour"); }
    // Jewels
    if bt.contains("jewel") { return Some("jewel"); }
    // PoE2 item types
    if bt.contains("focus") || bt.contains("focii") { return Some("focus"); }
    if bt.contains("charm") { return Some("charm"); }
    if bt.contains("tincture") { return Some("tincture"); }
    if bt.contains("crossbow") { return Some("crossbow"); }
    // Weapons — check compound types before simple ones
    if bt.contains("bow") && !bt.contains("elbow") { return Some("bow"); }
    if bt.contains("claw") { return Some("claw"); }
    if bt.contains("dagger") { return Some("dagger"); }
    if bt.contains("staff") || bt.contains("stave") || bt.contains("warstaff") || bt.contains("quarterstaff") { return Some("staff"); }
    if bt.contains("wand") { return Some("wand"); }
    if bt.contains("sceptre") { return Some("sceptre"); }
    if bt.contains("sword") || bt.contains("rapier") || bt.contains("sabre") || bt.contains("falchion")
        || bt.contains("cutlass") || bt.contains("baselard") { return Some("sword"); }
    if bt.contains("axe") || bt.contains("chopper") || bt.contains("hatchet") || bt.contains("cleaver")
        || bt.contains("tomahawk") || bt.contains("labrys") || bt.contains("poleaxe") { return Some("axe"); }
    if bt.contains("mace") || bt.contains("hammer") || bt.contains("flail") || bt.contains("morning star")
        || bt.contains("pernach") || bt.contains("gavel") || bt.contains("tenderizer") { return Some("mace"); }
    None
}

// ============================================================
// Tier matching logic (shared by all strategies)
// ============================================================

/// Returns true if the mod group is a standard player-craftable mod family.
/// Filters out monster archnemesis, torment, heist, sentinel, and other
/// non-player families that share stat IDs but have different tier structures.
fn is_player_mod_family(mod_group: &str) -> bool {
    let mg = mod_group.to_lowercase();
    !mg.starts_with("monster")
        && !mg.starts_with("torment")
        && !mg.starts_with("heist")
        && !mg.starts_with("sentinel")
        && !mg.starts_with("sanctumspecial")
        && !mg.starts_with("animalcharm")
        && !mg.starts_with("necropoliscrafting")
}

/// Strip trailing `\d+_*` from a mod_group name to get its base group.
/// e.g., "ChanceToIgnite3_" → "ChanceToIgnite", "SpellAddedLightningDamageUber" unchanged.
fn extract_base_group(mod_group: &str) -> &str {
    let trimmed = mod_group.trim_end_matches('_');
    let end = trimmed.len() - trimmed.chars().rev().take_while(|c| c.is_ascii_digit()).count();
    if end == 0 { mod_group } else { &mod_group[..end] }
}

/// Given tier families and mod values, find the best tier match.
///
/// Handles two complexities:
/// 1. Multi-value mods (e.g., "Adds X to Y"): families with different stat_positions
///    are cross-referenced — a tier matches only when ALL stat positions agree.
/// 2. Split mod groups: multiple families for the same stat get their tiers merged
///    into one level-sorted list. The AMD tier = position in this merged list.
fn find_best_tier_in_families(
    families: &[StatTierFamily],
    values: &[f64],
    item_level: i32,
    item_tag: Option<&str>,
) -> Option<TierMatch> {
    if values.is_empty() {
        return None;
    }

    // ── Step 1: Collect all applicable tiers across all player families ──
    // Each entry: (level, mod_group, original_tier, stat_position, min, max, has_class_data)
    struct TierInfo<'a> {
        level: i32,
        mod_group: &'a str,
        original_tier: i32,
        stat_position: usize,
        min: i32,
        max: i32,
        has_class_data: bool,
        affix: Option<&'a str>,
    }

    let mut all_tiers: Vec<TierInfo> = Vec::new();

    for family in families {
        if !is_player_mod_family(&family.mod_group) {
            continue;
        }

        let has_class_data = family.tiers.iter().any(|t| !t.available_on.is_empty());

        for tier in &family.tiers {
            // Filter by item class
            if let (Some(tag), true) = (item_tag, has_class_data) {
                if !tier.available_on.is_empty()
                    && !tier.available_on.iter().any(|a| a == tag)
                {
                    continue;
                }
            }

            all_tiers.push(TierInfo {
                level: tier.level,
                mod_group: &family.mod_group,
                original_tier: tier.tier,
                stat_position: family.stat_position,
                min: tier.min,
                max: tier.max,
                has_class_data,
                affix: family.affix.as_deref(),
            });
        }
    }

    if all_tiers.is_empty() {
        return None;
    }

    // ── Step 2: Find matching tiers with multi-stat cross-referencing ──
    // Group by (mod_group, original_tier). A tier matches only if ALL stat_positions
    // have their respective values within range.

    // First, find which (mod_group, original_tier) combinations have all values matching.
    struct MatchCandidate {
        level: i32,
        mod_group: String,
        min: i32,
        max: i32,
        has_class_data: bool,
        affix: Option<String>,
    }

    let mut matches: Vec<MatchCandidate> = Vec::new();

    // Collect unique (mod_group, original_tier) pairs
    let mut seen_pairs: Vec<(&str, i32)> = Vec::new();
    for t in &all_tiers {
        let pair = (t.mod_group, t.original_tier);
        if !seen_pairs.contains(&pair) {
            seen_pairs.push(pair);
        }
    }

    for &(mg, ot) in &seen_pairs {
        // Get all entries for this (mod_group, original_tier) — may span multiple stat_positions
        let entries: Vec<&TierInfo> = all_tiers.iter()
            .filter(|t| t.mod_group == mg && t.original_tier == ot)
            .collect();

        if entries.is_empty() {
            continue;
        }

        // Check item_level against the tier's level requirement
        let level = entries[0].level;
        if item_level < level {
            continue;
        }

        // Check ALL stat_positions: each must have its value in range
        let all_match = entries.iter().all(|e| {
            let vi = e.stat_position.min(values.len().saturating_sub(1));
            // The text shows a magnitude ("32% reduced"); a negative range is the
            // game's own sign for it (local_attribute_requirements_+% -32)
            let magnitude = values[vi].abs().round() as i32;
            let check = if e.max < 0 { -magnitude } else { magnitude };
            check >= e.min && check <= e.max
        });

        if all_match {
            // Use the first entry's min/max for reporting (stat_position 0 or lowest available)
            let report_entry = entries.iter()
                .min_by_key(|e| e.stat_position)
                .unwrap();

            matches.push(MatchCandidate {
                level,
                mod_group: mg.to_string(),
                min: report_entry.min,
                max: report_entry.max,
                has_class_data: report_entry.has_class_data,
                affix: report_entry.affix.map(|a| a.to_string()),
            });
        }
    }

    if matches.is_empty() {
        return None;
    }

    // ── Step 3: Determine AMD tier number ──
    // Pick the best match: prefer class-aware, then higher level
    matches.sort_by(|a, b| {
        let a_class = a.has_class_data as u8;
        let b_class = b.has_class_data as u8;
        b_class.cmp(&a_class)
            .then(b.level.cmp(&a.level))
    });

    let best = &matches[0];

    // Scope tier counting to the same base group as the matched mod.
    // e.g., "ChanceToIgnite3_" shares base group "ChanceToIgnite" with "ChanceToIgnite".
    // Unrelated mods like "SpellAddedLightningDamageUber" are excluded.
    let best_base = extract_base_group(&best.mod_group);

    let mut unique_levels: Vec<i32> = all_tiers.iter()
        .filter(|t| extract_base_group(t.mod_group) == best_base)
        .map(|t| t.level)
        .collect::<Vec<_>>();
    unique_levels.sort_unstable_by(|a, b| b.cmp(a)); // descending
    unique_levels.dedup();

    let total_tiers = unique_levels.len() as i32;

    // AMD tier = position of this level in the sorted unique levels list (1-based)
    let amd_tier = unique_levels.iter()
        .position(|&l| l == best.level)
        .map(|pos| (pos as i32) + 1)
        .unwrap_or(1);

    Some(TierMatch {
        tier: amd_tier,
        mod_group: best.mod_group.clone(),
        level: best.level,
        min: best.min,
        max: best.max,
        total_tiers,
        affix: best.affix.clone(),
    })
}

/// The side ("prefix" / "suffix") of a trade stat on an item (e.g.
/// "crafted.stat_3299347043"), from the tier families it's bridged to: only
/// player-mod families available on the item's class, and only when they all
/// agree (a stat that is a prefix in one family and a suffix in another, like
/// some hybrids, is unknown). For lines no tier matches: crafted, fractured.
/// Families with no item class at all (grafts, abyss-jewel stats) never roll
/// on gear and are left out; Jun's veiled crafts (`JunMaster…`) only count for
/// a crafted line (`crafted`), since an explicit line can't come from them.
pub fn affix_for_stat_id(stat_id: &str, is_poe2: bool, base_type: &str, crafted: bool) -> Option<String> {
    // Only exact links: a word-matched stat can point at another stat's families
    if !is_exact(stat_id, is_poe2) {
        return None;
    }
    let bridge_cache = if is_poe2 { &BRIDGE_POE2 } else { &BRIDGE_POE1 };
    let guard = bridge_cache.read().ok()?;
    let families = guard.get(&extract_stat_number(stat_id)?)?;
    let item_tag = base_type_to_item_tag(base_type);
    let candidates: Vec<&StatTierFamily> = families
        .iter()
        .filter(|f| is_player_mod_family(&f.mod_group) && !f.mod_group.starts_with("Graft"))
        .filter(|f| crafted || !f.mod_group.starts_with("JunMaster"))
        .collect();
    let on_class: Vec<&StatTierFamily> = match item_tag {
        Some(tag) => candidates
            .iter()
            .copied()
            .filter(|f| f.tiers.iter().any(|t| t.available_on.iter().any(|a| a == tag)))
            .collect(),
        None => candidates.clone(),
    };
    // StatTiers' "available on" misses classes it doesn't recognise (spell
    // suppression: body armour only, though shields and helmets roll it; checked
    // against advanced copies, Dec 5 2026): with no family listed for the item's
    // class, every family of the stat must agree instead
    let pool = if on_class.is_empty() { &candidates } else { &on_class };
    let mut side: Option<&str> = None;
    for family in pool {
        let Some(a) = family.affix.as_deref() else { continue };
        match side {
            None => side = Some(a),
            Some(s) if s != a => return None,
            _ => {}
        }
    }
    side.map(|s| s.to_string())
}

// ============================================================
// Strategy 1: Exact filter bridge
// ============================================================

fn determine_tier_via_bridge(
    mod_text: &str,
    values: &[f64],
    item_level: i32,
    is_poe2: bool,
    base_type: &str,
) -> Option<TierMatch> {
    if values.is_empty() {
        return None;
    }

    // Normalize mod text to lookup key (same as trade search)
    let lookup_key = trade_api::normalize_mod_to_lookup_key(mod_text);

    // Exact lookup in filter service
    let mut candidates = filter_service::lookup_by_normalized_text(&lookup_key, is_poe2);

    // Try antonym swap if no match
    if candidates.is_empty() {
        if let Some(swapped) = trade_api::swap_mod_antonyms(&lookup_key) {
            candidates = filter_service::lookup_by_normalized_text(&swapped, is_poe2);
        }
    }

    if candidates.is_empty() {
        return None;
    }

    // Get bridge cache
    let bridge_cache = if is_poe2 { &BRIDGE_POE2 } else { &BRIDGE_POE1 };
    let guard = bridge_cache.read().ok()?;

    // Try each filter candidate (prefer Explicit, then any)
    // Sort: Explicit first, then others
    let mut sorted_candidates = candidates;
    sorted_candidates.sort_by(|a, b| {
        let a_explicit = a.category_label.eq_ignore_ascii_case("Explicit");
        let b_explicit = b.category_label.eq_ignore_ascii_case("Explicit");
        b_explicit.cmp(&a_explicit)
    });

    let item_tag = base_type_to_item_tag(base_type);

    for candidate in &sorted_candidates {
        if let Some(stat_number) = extract_stat_number(&candidate.entry.id) {
            if let Some(families) = guard.get(&stat_number) {
                if let Some(result) = find_best_tier_in_families(families, values, item_level, item_tag) {
                    return Some(result);
                }
            }
        }
    }

    None
}

// ============================================================
// Strategy 2: Fuzzy text matching via StatTiers.json
// ============================================================

fn determine_tier_from_stat_tiers(
    mod_text: &str,
    values: &[f64],
    item_level: i32,
    is_poe2: bool,
    base_type: &str,
) -> Option<TierMatch> {
    if values.is_empty() {
        return None;
    }

    let cache = if is_poe2 { &STAT_TIER_INDEX_POE2 } else { &STAT_TIER_INDEX_POE1 };
    let guard = cache.read().ok()?;
    let index = guard.as_ref()?;

    let mod_tokens = tokenize_mod_text(mod_text);
    if mod_tokens.is_empty() {
        return None;
    }

    let is_pct = is_percentage_mod(mod_text);

    // Expand mod tokens with synonyms
    let mut expanded_tokens: Vec<String> = mod_tokens.clone();
    for token in &mod_tokens {
        for &(display_word, internal_words) in DISPLAY_TO_INTERNAL_SYNONYMS {
            if token == display_word {
                for &iw in internal_words {
                    if !expanded_tokens.contains(&iw.to_string()) {
                        expanded_tokens.push(iw.to_string());
                    }
                }
            }
        }
    }

    // Collect candidate stat keys from word index (exact + stem matches)
    let mut candidate_keys: HashSet<&str> = HashSet::new();
    for token in &expanded_tokens {
        if let Some(keys) = index.word_index.get(token) {
            for key in keys {
                candidate_keys.insert(key.as_str());
            }
        }
        // Stem matches
        for (word_key, stat_keys) in &index.word_index {
            if tokens_stem_match(token, word_key) && token != word_key {
                for key in stat_keys {
                    candidate_keys.insert(key.as_str());
                }
            }
        }
    }

    struct Candidate {
        text_score: f64,
        tier_match: TierMatch,
    }

    let mut candidates: Vec<Candidate> = Vec::new();

    for key in &candidate_keys {
        let key_toks = match index.key_tokens.get(*key) {
            Some(t) if !t.is_empty() => t,
            _ => continue,
        };

        // Enforce percentage/flat type match
        let is_stat_pct = is_percentage_stat(key);
        if is_pct != is_stat_pct {
            continue;
        }

        // Count shared tokens using stem matching
        let shared = count_shared_tokens_stem(&expanded_tokens, key_toks);
        if shared == 0 {
            continue;
        }

        let total = std::cmp::max(expanded_tokens.len(), key_toks.len());
        if total == 0 {
            continue;
        }
        let text_score = shared as f64 / total as f64;

        if text_score < 0.35 {
            continue;
        }

        let families = match index.families.get(*key) {
            Some(f) => f,
            None => continue,
        };

        let item_tag = base_type_to_item_tag(base_type);
        if let Some(tier_match) = find_best_tier_in_families(families, values, item_level, item_tag) {
            candidates.push(Candidate { text_score, tier_match });
        }
    }

    if candidates.is_empty() {
        return None;
    }

    candidates.sort_by(|a, b| {
        b.text_score
            .partial_cmp(&a.text_score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(b.tier_match.total_tiers.cmp(&a.tier_match.total_tiers))
            .then(b.tier_match.tier.cmp(&a.tier_match.tier))
    });

    Some(candidates.into_iter().next().unwrap().tier_match)
}

// ============================================================
// Strategy 3: Value-only matching via ModTiers.json
// ============================================================

fn determine_tier_from_values_only(
    values: &[f64],
    item_level: i32,
    is_poe2: bool,
    _base_type: &str,
) -> Option<TierMatch> {
    if values.is_empty() {
        return None;
    }

    let primary_value = values[0].abs() as i32;
    let stat_count = values.len();

    let cache = if is_poe2 {
        &mod_tier_service::TIER_DATA_POE2
    } else {
        &mod_tier_service::TIER_DATA_POE1
    };

    let guard = cache.read().ok()?;
    let mut candidates: Vec<TierMatch> = Vec::new();

    for (group_key, group) in guard.iter() {
        let group_stat_count = group.tiers.first()
            .map(|t| t.stat_min.len())
            .unwrap_or(0);

        if group_stat_count == 0 || group_stat_count != stat_count {
            continue;
        }
        if group.absolute_stat_min.is_empty() || group.absolute_stat_max.is_empty() {
            continue;
        }
        if primary_value < group.absolute_stat_min[0] || primary_value > group.absolute_stat_max[0] {
            continue;
        }

        let total_tiers = group.tiers.len() as i32;
        let mut best_in_group: Option<TierMatch> = None;

        for entry in &group.tiers {
            if item_level < entry.level {
                continue;
            }
            let tier_min = entry.stat_min.first().copied().unwrap_or(0);
            let tier_max = entry.stat_max.first().copied().unwrap_or(0);

            if primary_value >= tier_min && primary_value <= tier_max {
                let is_better = best_in_group.as_ref().map_or(true, |b| entry.level > b.level);
                if is_better {
                    best_in_group = Some(TierMatch {
                        tier: entry.tier as i32,
                        mod_group: group_key.clone(),
                        level: entry.level,
                        min: tier_min,
                        max: tier_max,
                        total_tiers,
                        affix: None,
                    });
                }
            }
        }

        if let Some(candidate) = best_in_group {
            candidates.push(candidate);
        }
    }

    if candidates.is_empty() {
        return None;
    }

    candidates.sort_by(|a, b| {
        b.total_tiers.cmp(&a.total_tiers).then(b.tier.cmp(&a.tier))
    });

    Some(candidates.into_iter().next().unwrap())
}

// ============================================================
// Public API
// ============================================================

/// Initialize the stat tier service.
/// Loads StatTiers.json, builds the filter bridge, and ensures ModTiers.json is loaded.
/// After the game data was regenerated: read ModTiers and StatTiers again and
/// rebuild the bridge from scratch (its disk cache is matched by file sizes only,
/// so it's deleted first). Lookups keep the old tables until the new ones are ready.
pub fn reload(is_poe2: bool) -> Result<usize, String> {
    mod_tier_service::reload_tier_data(is_poe2)?;
    let count = load_stat_tier_data(is_poe2, true)?;
    if let Some(dir) = get_appdata_path() {
        let _ = std::fs::remove_file(dir.join(bridge_cache_filename(is_poe2)));
    }
    let bridged = build_bridge(is_poe2)?;
    println!("[StatTierService] Reloaded: {} stat tier patterns, {} stat numbers mapped", count, bridged);
    Ok(count)
}

pub fn init(is_poe2: bool) -> Result<usize, String> {
    // Ensure ModTiers.json is loaded for fallback
    let _ = mod_tier_service::load_tier_data(is_poe2);

    // Load StatTiers.json
    let count = load_stat_tier_data(is_poe2, false)?;

    // Build bridge from filter stat numbers to StatTiers families
    match build_bridge(is_poe2) {
        Ok(bridged) => println!(
            "[StatTierService] Bridge ready: {} stat numbers mapped",
            bridged
        ),
        Err(e) => println!(
            "[StatTierService] Bridge build failed (will use fuzzy fallback): {}",
            e
        ),
    }

    Ok(count)
}

/// Determine the tier for a mod given its display text, extracted values, and item level.
///
/// Determine tier directly from a filter stat ID (e.g., "explicit.stat_3299347043").
/// Used by stash service when the stat ID is already known from the trade_api matching pipeline.
pub fn determine_tier_from_stat_id(
    stat_id: &str,
    values: &[f64],
    item_level: i32,
    is_poe2: bool,
    base_type: &str,
) -> Option<TierMatch> {
    if values.is_empty() {
        return None;
    }
    let bridge_cache = if is_poe2 { &BRIDGE_POE2 } else { &BRIDGE_POE1 };
    let guard = bridge_cache.read().ok()?;
    let item_tag = base_type_to_item_tag(base_type);
    let stat_number = extract_stat_number(stat_id)?;
    let families = guard.get(&stat_number)?;
    // An exact link knows how the game stores each value (per minute shown per
    // second …): compare in the game's unit
    let converted: Vec<f64>;
    let values = match super::repoe_stats_service::exact(stat_id, is_poe2) {
        Some(link) if !link.handlers.is_empty() && is_exact(stat_id, is_poe2) => {
            converted = values
                .iter()
                .enumerate()
                .map(|(i, v)| super::repoe_stats_service::display_to_game(*v, link.handlers.get(i).map(|h| h.as_slice()).unwrap_or(&[])))
                .collect();
            &converted[..]
        }
        _ => values,
    };
    find_best_tier_in_families(families, values, item_level, item_tag)
}

/// Strategy chain:
/// 1. Exact filter bridge (normalize text -> filter lookup -> stat number -> tier families)
/// 2. Fuzzy text matching (tokenized StatTiers.json keys)
/// 3. Value-only matching (ModTiers.json)
pub fn determine_tier(
    mod_text: &str,
    values: &[f64],
    item_level: i32,
    is_poe2: bool,
    base_type: &str,
) -> Option<TierMatch> {
    if base_type.is_empty() {
        println!("[StatTierService] Warning: empty base_type for mod '{}' — using unfiltered tiers", mod_text);
    }

    // Strategy 1: Exact filter bridge
    if let Some(result) = determine_tier_via_bridge(mod_text, values, item_level, is_poe2, base_type) {
        return Some(result);
    }

    // Strategy 2: Fuzzy text matching via StatTiers.json
    if let Some(result) = determine_tier_from_stat_tiers(mod_text, values, item_level, is_poe2, base_type) {
        return Some(result);
    }

    // Strategy 3: Value-only fallback via ModTiers.json (no item class filtering available)
    println!("[StatTierService] Strategy 3 fallback for: '{}' (base_type={})", mod_text, base_type);
    determine_tier_from_values_only(values, item_level, is_poe2, base_type)
}

/// For the ground-truth check: the families `affix_for_stat_id` looks at for a
/// stat on an item, with their side and whether they're available on its class
#[cfg(test)]
pub fn debug_affix_families(stat_id: &str, is_poe2: bool, base_type: &str) -> (bool, Option<&'static str>, Vec<(String, Option<String>, bool)>) {
    let exact = is_exact(stat_id, is_poe2);
    let item_tag = base_type_to_item_tag(base_type);
    let bridge_cache = if is_poe2 { &BRIDGE_POE2 } else { &BRIDGE_POE1 };
    let guard = bridge_cache.read().unwrap();
    let fams = extract_stat_number(stat_id).and_then(|n| guard.get(&n)).cloned().unwrap_or_default();
    let out = fams
        .iter()
        .filter(|f| is_player_mod_family(&f.mod_group) && !f.mod_group.starts_with("JunMaster"))
        .map(|f| {
            let avail = match item_tag {
                Some(tag) => f.tiers.iter().any(|t| t.available_on.iter().any(|a| a == tag)),
                None => true,
            };
            (f.mod_group.clone(), f.affix.clone(), avail)
        })
        .collect();
    (exact, item_tag, out)
}
