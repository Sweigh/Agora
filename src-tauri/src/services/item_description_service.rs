// In-game descriptions of currency-type items (Currency view icon tooltips).
//
// Source: RePoE (repoe-fork.github.io), generated from the game files:
// - base_items.min.json: per base item `properties.description` (what it does),
//   `directions` (how to use it) and `stack_size`. Covers currency, omens,
//   fragments, runes, soul cores, uncut gems, breachstones, incubators...
// - augments.min.json (PoE2 only): what a rune / soul core / talisman does in
//   each equipment slot ("Martial Weapon: Adds 7 to 11 Fire Damage").
// - skill_gems.min.json (PoE2 only): support gem text, for the lineage gems
//   PoE2 trades on the currency exchange.
//
// Not covered (no text there): waystones, reliquary keys, wombgifts and PoE1
// divination cards. The tooltip then shows only what the row already knows.
//
// Cached as Data/ItemDescriptions_poe{1,2}.json (only the fields Agora shows,
// ~1,000-1,500 entries). Re-checked once a day with conditional requests, so
// unchanged files cost a 304 each, not a 5 MB download.

use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use super::poe2_listings_service::strip_markup;

/// Re-check RePoE at most this often
pub const MAX_CACHE_AGE_SECS: u64 = 24 * 3600;
/// Bump when the cached shape changes
const CACHE_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AugmentEffect {
    /// Slot or item group, e.g. "Martial Weapon", "Armour", "Helmet"
    pub target: String,
    pub lines: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ItemDescription {
    pub item_class: String,
    /// What the item does (tooltip body), one entry per line
    #[serde(default)]
    pub description: Vec<String>,
    /// How to use it ("Right click this item then...")
    #[serde(default)]
    pub directions: String,
    #[serde(default)]
    pub stack_size: Option<u32>,
    /// Runes / soul cores: effect per equipment slot
    #[serde(default)]
    pub effects: Vec<AugmentEffect>,
    #[serde(default)]
    pub required_level: Option<u32>,
    /// e.g. "1 Ancient Augment"
    #[serde(default)]
    pub limit: Option<String>,
    /// Gem tags ("Support", "Lineage", "Attack")
    #[serde(default)]
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
struct Validators {
    etag: Option<String>,
    last_modified: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Cache {
    version: u32,
    /// Unix seconds of the last check (download or 304)
    checked: u64,
    /// HTTP validators per source URL
    #[serde(default)]
    validators: HashMap<String, Validators>,
    entries: HashMap<String, ItemDescription>,
}

static CACHES: Lazy<RwLock<HashMap<bool, Arc<Cache>>>> = Lazy::new(|| RwLock::new(HashMap::new()));
static DOWNLOAD_LOCK: Lazy<tokio::sync::Mutex<()>> = Lazy::new(|| tokio::sync::Mutex::new(()));
static REFRESHING: Lazy<std::sync::Mutex<[bool; 2]>> = Lazy::new(|| std::sync::Mutex::new([false; 2]));

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn cache_path(is_poe2: bool) -> Option<PathBuf> {
    let game = if is_poe2 { "poe2" } else { "poe1" };
    dirs::config_dir().map(|p| p.join("Agora").join("Data").join(format!("ItemDescriptions_{}.json", game)))
}

#[derive(Clone, Copy, PartialEq)]
enum Source {
    BaseItems,
    /// PoE2 only (PoE1 has no augments file: 404)
    Augments,
    /// PoE2 only (PoE1's gems file is ~30 MB and its currency table has no gems)
    SkillGems,
}

fn sources(is_poe2: bool) -> Vec<(Source, &'static str)> {
    if is_poe2 {
        vec![
            (Source::BaseItems, "https://repoe-fork.github.io/poe2/base_items.min.json"),
            (Source::Augments, "https://repoe-fork.github.io/poe2/augments.min.json"),
            (Source::SkillGems, "https://repoe-fork.github.io/poe2/skill_gems.min.json"),
        ]
    } else {
        vec![(Source::BaseItems, "https://repoe-fork.github.io/base_items.min.json")]
    }
}

// ===== RePoE shapes (only the fields used) =====

#[derive(Deserialize)]
struct RePoEBaseItem {
    name: Option<String>,
    item_class: Option<String>,
    release_state: Option<String>,
    #[serde(default)]
    properties: RePoEProperties,
}

#[derive(Deserialize, Default)]
struct RePoEProperties {
    description: Option<String>,
    directions: Option<String>,
    stack_size: Option<u32>,
}

#[derive(Deserialize)]
struct RePoEAugment {
    #[serde(default)]
    categories: serde_json::Map<String, serde_json::Value>,
    limit: Option<String>,
    required_level: Option<u32>,
}

#[derive(Deserialize)]
struct RePoEGem {
    base_item: Option<RePoEGemBase>,
    support_text: Option<String>,
    #[serde(default)]
    is_lineage: bool,
    #[serde(default)]
    tags: Vec<String>,
}

#[derive(Deserialize)]
struct RePoEGemBase {
    display_name: Option<String>,
    release_state: Option<String>,
}

#[derive(Default)]
struct Inputs {
    base_items: HashMap<String, RePoEBaseItem>,
    augments: HashMap<String, RePoEAugment>,
    gems: HashMap<String, RePoEGem>,
}

/// Item classes whose tooltip isn't a tradeable item description
const SKIPPED_CLASSES: &[&str] = &["Microtransaction", "InstanceLocalItem", "HideoutDoodad"];

fn clean_lines(text: &str) -> Vec<String> {
    text.split('\n')
        .map(|l| strip_markup(l).trim().to_string())
        .filter(|l| !l.is_empty())
        .collect()
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

fn richness(e: &ItemDescription) -> usize {
    e.description.len() + e.effects.len() + usize::from(!e.directions.is_empty())
}

/// Keep one entry per name: a released entry wins over a legacy one, then the
/// one with more to show
fn offer(out: &mut HashMap<String, (ItemDescription, bool)>, name: &str, entry: ItemDescription, released: bool) {
    let keep_existing = match out.get(name) {
        Some((existing, existing_released)) => {
            (*existing_released && !released) || (*existing_released == released && richness(existing) >= richness(&entry))
        }
        None => false,
    };
    if !keep_existing {
        out.insert(name.to_string(), (entry, released));
    }
}

/// Build the name → description table from RePoE's files.
fn build_entries(inputs: &Inputs) -> HashMap<String, ItemDescription> {
    let mut out: HashMap<String, (ItemDescription, bool)> = HashMap::new();

    for (id, item) in &inputs.base_items {
        let Some(name) = item.name.as_deref().map(str::trim).filter(|n| !n.is_empty()) else { continue };
        let item_class = item.item_class.clone().unwrap_or_default();
        if SKIPPED_CLASSES.contains(&item_class.as_str()) {
            continue;
        }

        let description = item.properties.description.as_deref().map(clean_lines).unwrap_or_default();
        let directions = item
            .properties
            .directions
            .as_deref()
            .map(|d| clean_lines(d).join(" "))
            .unwrap_or_default();

        let mut effects = Vec::new();
        let mut required_level = None;
        let mut limit = None;
        if let Some(aug) = inputs.augments.get(id) {
            for (target, cat) in &aug.categories {
                let lines: Vec<String> = cat
                    .get("stat_text")
                    .and_then(|v| v.as_array())
                    .map(|arr| arr.iter().filter_map(|t| t.as_str()).flat_map(clean_lines).collect())
                    .unwrap_or_default();
                if !lines.is_empty() {
                    effects.push(AugmentEffect { target: strip_markup(target), lines });
                }
            }
            effects.sort_by(|a, b| a.target.cmp(&b.target));
            required_level = aug.required_level.filter(|l| *l > 1);
            limit = aug.limit.as_deref().map(strip_markup).filter(|l| !l.is_empty());
        }

        // Only items with something to say (currency-type items); equipment bases
        // have empty properties here
        if description.is_empty() && directions.is_empty() && effects.is_empty() {
            continue;
        }

        let entry = ItemDescription {
            item_class,
            description,
            directions,
            stack_size: item.properties.stack_size.filter(|s| *s > 1),
            effects,
            required_level,
            limit,
            tags: Vec::new(),
        };
        let released = item.release_state.as_deref().map_or(true, |s| s == "released");
        offer(&mut out, name, entry, released);
    }

    // Support gems (PoE2 trades lineage gems on the currency exchange)
    for gem in inputs.gems.values() {
        let Some(base) = &gem.base_item else { continue };
        let Some(name) = base.display_name.as_deref().map(str::trim).filter(|n| !n.is_empty()) else { continue };
        let Some(text) = gem.support_text.as_deref() else { continue };
        let description = clean_lines(text);
        if description.is_empty() {
            continue;
        }
        let entry = ItemDescription {
            item_class: if gem.is_lineage { "Lineage Support Gem".into() } else { "Support Gem".into() },
            description,
            directions: String::new(),
            stack_size: None,
            effects: Vec::new(),
            required_level: None,
            limit: None,
            tags: gem.tags.iter().map(|t| capitalize(&strip_markup(t))).collect(),
        };
        let released = base.release_state.as_deref().map_or(true, |s| s == "released");
        offer(&mut out, name, entry, released);
    }

    out.into_iter().map(|(k, (v, _))| (k, v)).collect()
}

// ===== Download =====

enum Fetched {
    NotModified,
    Body(Vec<u8>, Validators),
}

async fn fetch(url: &str, validators: Option<&Validators>) -> Result<Fetched, String> {
    let mut request = super::http::client().get(url).timeout(std::time::Duration::from_secs(90));
    if let Some(v) = validators {
        if let Some(etag) = &v.etag {
            request = request.header("If-None-Match", etag);
        }
        if let Some(lm) = &v.last_modified {
            request = request.header("If-Modified-Since", lm);
        }
    }
    let response = request.send().await.map_err(|e| format!("{}: {}", url, e))?;
    if response.status() == reqwest::StatusCode::NOT_MODIFIED {
        return Ok(Fetched::NotModified);
    }
    if !response.status().is_success() {
        return Err(format!("{}: status {}", url, response.status()));
    }
    let header = |name: &str| response.headers().get(name).and_then(|v| v.to_str().ok()).map(str::to_string);
    let validators = Validators { etag: header("etag"), last_modified: header("last-modified") };
    let bytes = response.bytes().await.map_err(|e| format!("{}: {}", url, e))?.to_vec();
    Ok(Fetched::Body(bytes, validators))
}

fn parse<T: serde::de::DeserializeOwned>(bytes: &[u8], url: &str) -> Result<HashMap<String, T>, String> {
    serde_json::from_slice(bytes).map_err(|e| format!("{}: {}", url, e))
}

/// Download (or confirm unchanged) and store. Returns true when the entries changed.
async fn refresh(is_poe2: bool, previous: Option<Arc<Cache>>) -> Result<bool, String> {
    let srcs = sources(is_poe2);
    let prev_validators = |url: &str| previous.as_ref().and_then(|c| c.validators.get(url)).cloned();

    let mut fetched = Vec::with_capacity(srcs.len());
    for (_, url) in &srcs {
        fetched.push(fetch(url, prev_validators(url).as_ref()).await?);
    }

    if fetched.iter().all(|f| matches!(f, Fetched::NotModified)) {
        if let Some(prev) = previous {
            store(is_poe2, Cache { checked: now_secs(), ..(*prev).clone() });
        }
        return Ok(false);
    }

    // Something changed: the unchanged files are needed in full to rebuild the table
    let mut inputs = Inputs::default();
    let mut validators = HashMap::new();
    for ((source, url), f) in srcs.iter().zip(fetched) {
        let (bytes, v) = match f {
            Fetched::Body(b, v) => (b, v),
            Fetched::NotModified => match fetch(url, None).await? {
                Fetched::Body(b, v) => (b, v),
                Fetched::NotModified => return Err(format!("{}: unexpected 304", url)),
            },
        };
        match source {
            Source::BaseItems => inputs.base_items = parse(&bytes, url)?,
            Source::Augments => inputs.augments = parse(&bytes, url)?,
            Source::SkillGems => inputs.gems = parse(&bytes, url)?,
        }
        validators.insert(url.to_string(), v);
    }

    let entries = build_entries(&inputs);
    if entries.len() < 50 {
        // Something is off with the download: keep what we have
        return Err(format!("only {} descriptions found", entries.len()));
    }
    let changed = previous.as_ref().map_or(true, |p| p.entries != entries);
    println!("[ItemDescriptions] {} entries for {}", entries.len(), if is_poe2 { "PoE2" } else { "PoE1" });
    store(is_poe2, Cache { version: CACHE_VERSION, checked: now_secs(), validators, entries });
    Ok(changed)
}

fn store(is_poe2: bool, cache: Cache) {
    if let Some(path) = cache_path(is_poe2) {
        if let Ok(json) = serde_json::to_vec(&cache) {
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            if let Err(e) = super::fs_util::write_atomic(&path, &json) {
                eprintln!("[ItemDescriptions] Failed to save cache: {}", e);
            }
        }
    }
    if let Ok(mut caches) = CACHES.write() {
        caches.insert(is_poe2, Arc::new(cache));
    }
}

fn load_from_disk(is_poe2: bool) -> Option<Arc<Cache>> {
    let path = cache_path(is_poe2)?;
    let text = std::fs::read_to_string(path).ok()?;
    let cache: Cache = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    if cache.version != CACHE_VERSION {
        return None;
    }
    let cache = Arc::new(cache);
    if let Ok(mut caches) = CACHES.write() {
        caches.insert(is_poe2, cache.clone());
    }
    Some(cache)
}

fn current(is_poe2: bool) -> Option<Arc<Cache>> {
    let cached = CACHES.read().ok().and_then(|c| c.get(&is_poe2).cloned());
    cached.or_else(|| load_from_disk(is_poe2))
}

/// The description table for a game. Returns at once when any copy exists (a
/// stale copy is refreshed in the background and `on_updated` runs if it
/// changed); waits for the download only the very first time.
pub async fn get_descriptions<F>(is_poe2: bool, on_updated: F) -> Result<HashMap<String, ItemDescription>, String>
where
    F: FnOnce() + Send + 'static,
{
    if let Some(cache) = current(is_poe2) {
        if now_secs().saturating_sub(cache.checked) > MAX_CACHE_AGE_SECS {
            let slot = usize::from(is_poe2);
            let start = REFRESHING.lock().map(|mut r| !std::mem::replace(&mut r[slot], true)).unwrap_or(false);
            if start {
                let previous = cache.clone();
                tauri::async_runtime::spawn(async move {
                    let result = {
                        let _guard = DOWNLOAD_LOCK.lock().await;
                        refresh(is_poe2, Some(previous)).await
                    };
                    if let Ok(mut r) = REFRESHING.lock() {
                        r[slot] = false;
                    }
                    match result {
                        Ok(true) => on_updated(),
                        Ok(false) => {}
                        Err(e) => eprintln!("[ItemDescriptions] Refresh failed: {}", e),
                    }
                });
            }
        }
        return Ok(cache.entries.clone());
    }

    let _guard = DOWNLOAD_LOCK.lock().await;
    // Another caller may have finished the download while we waited
    if let Some(cache) = current(is_poe2) {
        return Ok(cache.entries.clone());
    }
    refresh(is_poe2, None).await?;
    current(is_poe2)
        .map(|c| c.entries.clone())
        .ok_or_else(|| "Item descriptions unavailable".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base(name: &str, class: &str, desc: &str, dirs: &str, stack: u32, state: &str) -> RePoEBaseItem {
        RePoEBaseItem {
            name: Some(name.into()),
            item_class: Some(class.into()),
            release_state: Some(state.into()),
            properties: RePoEProperties {
                description: Some(desc.into()),
                directions: Some(dirs.into()),
                stack_size: Some(stack),
            },
        }
    }

    fn with_bases(items: Vec<(&str, RePoEBaseItem)>) -> Inputs {
        Inputs { base_items: items.into_iter().map(|(k, v)| (k.to_string(), v)).collect(), ..Default::default() }
    }

    #[test]
    fn builds_currency_descriptions_without_markup() {
        let inputs = with_bases(vec![
            (
                "Metadata/Items/Currency/CurrencyAddModToRare",
                base(
                    "Exalted Orb",
                    "StackableCurrency",
                    "Augments a [ItemRarity|Rare] item with a new random modifier",
                    "Right click this item then left click a rare item to apply it.",
                    20,
                    "released",
                ),
            ),
            // Equipment base: nothing to show, left out
            ("Metadata/Items/Rings/Ring1", base("Iron Ring", "Ring", "", "", 1, "released")),
        ]);
        let entries = build_entries(&inputs);
        assert_eq!(entries.len(), 1);
        let ex = &entries["Exalted Orb"];
        assert_eq!(ex.description, vec!["Augments a Rare item with a new random modifier"]);
        assert_eq!(ex.stack_size, Some(20));
    }

    #[test]
    fn multi_line_descriptions_are_split() {
        let inputs = with_bases(vec![(
            "a",
            base(
                "Omen of Whittling",
                "Omen",
                "While this item is active in your inventory your next\nChaos Orb will remove the lowest level modifier",
                "",
                10,
                "released",
            ),
        )]);
        assert_eq!(build_entries(&inputs)["Omen of Whittling"].description.len(), 2);
    }

    #[test]
    fn augment_effects_attach_to_their_base() {
        let mut inputs = with_bases(vec![(
            "Metadata/Items/SoulCores/RuneFire",
            base("Desert Rune", "SoulCore", "Place into an empty [Augment] Socket", "", 10, "released"),
        )]);
        inputs.augments = serde_json::from_str(
            r#"{"Metadata/Items/SoulCores/RuneFire": {"categories": {
                "Martial Weapon": {"stat_text": ["Adds 7 to 11 [Fire] Damage"]},
                "Armour": {"stat_text": ["+12% to [Fire] Resistance"]}
            }, "limit": "1 [Ancient|Ancient Augment]", "required_level": 1}}"#,
        )
        .unwrap();
        let entries = build_entries(&inputs);
        let rune = &entries["Desert Rune"];
        assert_eq!(rune.description, vec!["Place into an empty Augment Socket"]);
        assert_eq!(rune.effects.len(), 2);
        assert_eq!(rune.effects[0].target, "Armour");
        assert_eq!(rune.effects[1].lines, vec!["Adds 7 to 11 Fire Damage"]);
        assert_eq!(rune.limit.as_deref(), Some("1 Ancient Augment"));
        assert_eq!(rune.required_level, None, "level 1 is not worth showing");
    }

    #[test]
    fn lineage_gems_use_their_support_text() {
        let mut inputs = Inputs::default();
        inputs.gems = serde_json::from_str(
            r#"{"Metadata/Items/Gem/SupportGemGarukhansResolve": {
                "base_item": {"display_name": "Garukhan's Resolve", "release_state": "released"},
                "is_lineage": true, "tags": ["support", "lineage", "attack"],
                "support_text": "Supports [Attack] Skills you use yourself."}}"#,
        )
        .unwrap();
        let entries = build_entries(&inputs);
        let gem = &entries["Garukhan's Resolve"];
        assert_eq!(gem.item_class, "Lineage Support Gem");
        assert_eq!(gem.description, vec!["Supports Attack Skills you use yourself."]);
        assert_eq!(gem.tags, vec!["Support", "Lineage", "Attack"]);
    }

    #[test]
    fn released_entry_wins_over_legacy_duplicate() {
        let inputs = with_bases(vec![
            ("old", base("Orb of X", "StackableCurrency", "Old text\nwith two lines", "", 10, "legacy")),
            ("new", base("Orb of X", "StackableCurrency", "New text", "", 10, "released")),
        ]);
        assert_eq!(build_entries(&inputs)["Orb of X"].description, vec!["New text"]);
    }
}

/// Coverage check against downloaded RePoE files and a pricing cache:
/// `AGORA_REPOE_DIR=<dir with bi2.json, aug2.json, sg2.json> AGORA_PRICING=<PricingCache_*.json>
///  cargo test real_repoe_coverage -- --ignored --nocapture`
#[cfg(test)]
mod real_data_tests {
    use super::*;

    #[test]
    #[ignore]
    fn real_repoe_coverage() {
        let dir = std::env::var("AGORA_REPOE_DIR").expect("AGORA_REPOE_DIR");
        let read = |f: &str| std::fs::read(std::path::Path::new(&dir).join(f)).unwrap();
        let inputs = Inputs {
            base_items: serde_json::from_slice(&read("bi2.json")).unwrap(),
            augments: serde_json::from_slice(&read("aug2.json")).unwrap(),
            gems: serde_json::from_slice(&read("sg2.json")).unwrap(),
        };
        let entries = build_entries(&inputs);
        println!("entries: {}", entries.len());
        let pricing: serde_json::Value =
            serde_json::from_slice(&std::fs::read(std::env::var("AGORA_PRICING").unwrap()).unwrap()).unwrap();
        let mut missing: HashMap<String, Vec<String>> = HashMap::new();
        let mut found = 0;
        let items = pricing["items"].as_array().unwrap();
        for it in items {
            let name = it["name"].as_str().unwrap();
            if entries.contains_key(name) {
                found += 1;
            } else {
                missing.entry(it["category"].as_str().unwrap().to_string()).or_default().push(name.to_string());
            }
        }
        println!("found {} of {}", found, items.len());
        for (cat, names) in &missing {
            println!("  missing {} ({}): {:?}", cat, names.len(), &names[..names.len().min(6)]);
        }
        println!("json size: {}", serde_json::to_vec(&entries).unwrap().len());
        for n in ["Garukhan's Resolve", "Uul-Netol's Embrace"] {
            println!("{} => {:?}", n, entries.get(n));
        }
    }
}
