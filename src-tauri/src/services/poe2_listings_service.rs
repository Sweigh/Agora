// PoE2 Listings Service - the PoE2 replacement for the stash analyzer.
//
// PoE2 has no stash API (see CLAUDE.md "PoE2 Stash Is Not Available"). The
// PoE2 trade search, filtered by account with status "any" and sale type "any",
// returns every item the account has listed — including UNPRICED items in
// public stash tabs. This service:
// - scans those listings (1 search + ceil(n/10) fetches, all rate limited),
// - classifies each as Market (instant buyout, listing has a `fee`) or Public
//   (in-person public stash tab, no `fee`, price often null),
// - derives mod tiers from the API's tier strings ("P1", "S3", ...) with the
//   same tier_score rule as the PoE1 stash analyzer,
// - fetches the account's sold history (needs POESESSID, very strict
//   per-account rate limit — explicit user action only, cached on disk).
//
// Every pathofexile.com request goes through the rate limiter: listing scans
// use `send_limited_background` (keeps ~40% of every window free for price
// checks), sold history uses foreground `send_limited`.

use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use super::config_service;
use super::rate_limit_service::{self, EndpointType};
use super::stash_service::{self, ModTierResult, StashItem};

// ============================================================
// Constants
// ============================================================

/// The trade fetch endpoint accepts at most 10 ids per call.
pub const FETCH_BATCH: usize = 10;

/// Safety cap on items fetched per scan (100 fetch requests). The search can
/// return up to 10000 ids; fetching them all would hold the trade fetch budget
/// (shared with price checks) for a very long time.
pub const MAX_SCAN_ITEMS: usize = 1000;

/// A sold-history cache younger than this is returned without a request
/// unless the user forces a refresh.
pub const HISTORY_CACHE_TTL_SECS: i64 = 10 * 60;

/// If the history endpoint would need a longer limiter wait than this, refuse
/// instead of waiting (its windows are up to 3 hours long).
const HISTORY_MAX_WAIT_MS: u64 = 3_000;

const TRADE2_API: &str = "https://www.pathofexile.com/api/trade2";

/// Bumped by every scan start / cancel; a running scan stops when it changes.
static SCAN_GEN: AtomicU64 = AtomicU64::new(0);

/// One sold-history request at a time (the limiter would otherwise queue a
/// second one behind an hours-long wait).
static HISTORY_BUSY: AtomicBool = AtomicBool::new(false);

/// Latest progress of the running scan (None when no scan is running). Lets a
/// re-mounted Stash view pick up a scan that's still running in the backend
/// (switching views does not cancel a scan).
static CURRENT_PROGRESS: std::sync::Mutex<Option<Poe2ScanProgress>> = std::sync::Mutex::new(None);

pub fn set_current_progress(p: Option<Poe2ScanProgress>) {
    if let Ok(mut g) = CURRENT_PROGRESS.lock() {
        *g = p;
    }
}

/// Progress of the scan currently running, if any.
pub fn current_progress() -> Option<Poe2ScanProgress> {
    CURRENT_PROGRESS.lock().ok().and_then(|g| g.clone())
}

/// Serializes cache file writes from overlapping scans.
static CACHE_WRITE_LOCK: Lazy<std::sync::Mutex<()>> = Lazy::new(|| std::sync::Mutex::new(()));

// ============================================================
// Types (sent to the UI and cached on disk)
// ============================================================

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Poe2Price {
    #[serde(rename = "type", default)]
    pub price_type: Option<String>,
    pub amount: f64,
    pub currency: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ListingKind {
    /// Instant buyout via the Currency Exchange / Market (listing has a `fee`)
    Market,
    /// Public stash tab, in-person trade (no `fee`; price may be null)
    Public,
}

/// PoE2 item in the PoE1 `StashItem` shape (flattened), plus PoE2-only mod lists.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Poe2Item {
    #[serde(flatten)]
    pub base: StashItem,
    #[serde(default)]
    pub rune_mods: Vec<String>,
    #[serde(default)]
    pub enchant_mods: Vec<String>,
    #[serde(default)]
    pub desecrated_mods: Vec<String>,
    #[serde(default)]
    pub corrupted: bool,
    /// Where `mod_tiers` came from: "api" (trade API tier strings), "text"
    /// (stash_service::analyze_item_tiers fallback) or "none".
    #[serde(default)]
    pub tier_source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Poe2ListedItem {
    #[serde(flatten)]
    pub item: Poe2Item,
    pub kind: ListingKind,
    #[serde(default)]
    pub price: Option<Poe2Price>,
    #[serde(default)]
    pub listed_at: Option<String>,
    #[serde(default)]
    pub stash_x: Option<i32>,
    #[serde(default)]
    pub stash_y: Option<i32>,
    /// Trade listing id (the id the search returned; may differ from the
    /// item id). Used to resume a partial scan. Empty in pre-Nov-30 caches.
    #[serde(default)]
    pub listing_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Poe2SoldItem {
    pub sold_at: String,
    #[serde(default)]
    pub price: Option<Poe2Price>,
    pub item: Poe2Item,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Poe2ListingsCache {
    pub league: String,
    /// RFC 3339 UTC
    pub scanned_at: String,
    /// `total` reported by the search
    pub total: u32,
    /// True when more ids than MAX_SCAN_ITEMS were returned
    #[serde(default)]
    pub truncated: bool,
    pub items: Vec<Poe2ListedItem>,
    /// Accepted (non-empty) leaf partitions of this scan. The next scan seeds
    /// its split with these instead of re-discovering them from the root.
    #[serde(default)]
    pub partitions: Vec<Partition>,
    /// The scan stopped during the fetch phase (429, Stop, error): `items` are
    /// only those fetched so far. A scan within RESUME_MAX_AGE_SECS re-uses
    /// them and fetches only the rest.
    #[serde(default)]
    pub partial: bool,
}

/// A partial cache younger than this is resumed by the next scan.
const RESUME_MAX_AGE_SECS: i64 = 60 * 60;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Poe2SoldHistoryCache {
    pub league: String,
    /// RFC 3339 UTC
    pub fetched_at: String,
    pub items: Vec<Poe2SoldItem>,
    /// Set on responses served from the cache without a request (not persisted
    /// meaningfully; always false on disk).
    #[serde(default)]
    pub from_cache: bool,
}

/// Payload of the `poe2-listings-progress` event.
#[derive(Debug, Clone, Serialize)]
pub struct Poe2ScanProgress {
    pub league: String,
    /// "search" | "fetch"
    pub phase: String,
    /// search phase: unique listings found so far; fetch phase: items fetched
    pub fetched: u32,
    /// search phase: account's total listings; fetch phase: items to fetch
    pub total: u32,
    /// Number of trade searches made so far (split scan)
    #[serde(default)]
    pub searches: u32,
    /// Seconds the scan is currently waiting for the rate limiter (0 = not waiting)
    #[serde(default)]
    pub wait_secs: u32,
}

// ============================================================
// Text helpers
// ============================================================

/// Strip trade API markup: "[Key|Display]" -> "Display", "[Key]" -> "Key".
/// An unmatched '[' is kept literally.
pub(crate) fn strip_markup(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(open) = rest.find('[') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        match after.find(']') {
            Some(close) => {
                let inner = &after[..close];
                let shown = match inner.find('|') {
                    Some(bar) => &inner[bar + 1..],
                    None => inner,
                };
                out.push_str(shown);
                rest = &after[close + 1..];
            }
            None => {
                out.push('[');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// 'P' -> "prefix", 'S' -> "suffix" (`ModTierResult.affix`)
pub(crate) fn affix_word(c: char) -> String {
    if c == 'P' { "prefix" } else { "suffix" }.to_string()
}

/// "P1" -> (Some('P'), 1), "S12" -> (Some('S'), 12), "3" -> (None, 3).
pub(crate) fn parse_tier(s: &str) -> Option<(Option<char>, i32)> {
    let s = s.trim();
    let mut chars = s.chars();
    let first = chars.next()?;
    let (affix, digits) = if first.is_ascii_alphabetic() {
        (Some(first.to_ascii_uppercase()), chars.as_str())
    } else {
        (None, s)
    };
    if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    digits.parse::<i32>().ok().map(|n| (affix, n))
}

fn value_f64(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse::<f64>().ok(),
        _ => None,
    }
}

fn str_field(v: &Value, key: &str) -> String {
    v.get(key).and_then(|x| x.as_str()).unwrap_or("").to_string()
}

fn i32_field(v: &Value, key: &str) -> Option<i32> {
    v.get(key).and_then(value_f64).map(|f| f as i32)
}

/// Lenient price parse: null / missing amount -> None.
pub(crate) fn parse_price(v: Option<&Value>) -> Option<Poe2Price> {
    let v = v?;
    if !v.is_object() {
        return None;
    }
    let amount = v.get("amount").and_then(value_f64)?;
    let currency = str_field(v, "currency");
    if currency.is_empty() {
        return None;
    }
    let price_type = v.get("type").and_then(|t| t.as_str()).map(|s| s.to_string());
    Some(Poe2Price { price_type, amount, currency })
}

// ============================================================
// Mod parsing
// ============================================================

/// One mod entry (one `description`, possibly several display lines).
/// Shared with the PoE1 stash (`stash_service`), whose items use the same form.
#[derive(Debug, Clone, Default)]
pub(crate) struct ParsedMod {
    pub(crate) lines: Vec<String>,
    pub(crate) tier: Option<i32>,
    /// 'P' prefix / 'S' suffix of the best-tier source (GGG's "P1" / "S3")
    pub(crate) affix: Option<char>,
    pub(crate) name: Option<String>,
    pub(crate) stat_id: Option<String>,
    pub(crate) range: Option<(f64, f64)>,
    /// Every underlying mod feeding this line that has a tier: (affix name, tier, side).
    pub(crate) sources: Vec<(Option<String>, i32, Option<char>)>,
}

/// Number of explicit MODS (not display lines) at tier 1 or 2. In PoE2's
/// trade data each entry is one stat line listing the mods that feed it, so a
/// hybrid mod (e.g. Cerberus' = % Armour and Evasion + maximum Mana) appears
/// under two lines and must count once (deduped by affix name, unique per
/// item); a line fed by two different mods counts both.
fn top_tier_mod_count(explicit: &[ParsedMod]) -> u32 {
    let mut named = std::collections::HashSet::new();
    let mut score = 0u32;
    for m in explicit {
        if m.sources.is_empty() {
            // Plain-string mods with PoE1-style extended tiers: one mod per entry
            if matches!(m.tier, Some(t) if t <= 2) {
                score += 1;
            }
            continue;
        }
        for (name, tier, _) in &m.sources {
            if *tier > 2 {
                continue;
            }
            match name {
                Some(n) => {
                    if named.insert(n.clone()) {
                        score += 1;
                    }
                }
                None => score += 1,
            }
        }
    }
    score
}

fn split_lines(text: &str) -> Vec<String> {
    strip_markup(text)
        .split('\n')
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect()
}

/// Parse a mod entry in either form:
/// - plain string ("+25 to [Strength|Strength]")
/// - object `{description, hash, mods:[{name, tier, magnitudes:[{min,max}]}]}`
/// When several underlying mods feed one line, the best (lowest) tier wins.
pub(crate) fn parse_mod_entry(v: &Value) -> Option<ParsedMod> {
    if let Some(s) = v.as_str() {
        let lines = split_lines(s);
        return if lines.is_empty() { None } else { Some(ParsedMod { lines, ..Default::default() }) };
    }
    let obj = v.as_object()?;
    let desc = obj
        .get("description")
        .or_else(|| obj.get("text"))
        .and_then(|d| d.as_str())?;
    let lines = split_lines(desc);
    if lines.is_empty() {
        return None;
    }
    let stat_id = obj
        .get("hash")
        .and_then(|h| h.as_str())
        .map(|h| h.strip_prefix("stat.").unwrap_or(h).to_string());

    let mut best: Option<(i32, &Value, Option<char>)> = None;
    let mut first_mod: Option<&Value> = None;
    let mut sources = Vec::new();
    if let Some(mods) = obj.get("mods").and_then(|m| m.as_array()) {
        for m in mods {
            if first_mod.is_none() {
                first_mod = Some(m);
            }
            let parsed = m.get("tier").and_then(|t| t.as_str()).and_then(parse_tier);
            if let Some((side, n)) = parsed {
                let side = side.filter(|c| *c == 'P' || *c == 'S');
                let mod_name = m
                    .get("name")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_string());
                sources.push((mod_name, n, side));
                if best.map_or(true, |(b, _, _)| n < b) {
                    best = Some((n, m, side));
                }
            }
        }
    }
    let source = best.map(|(_, m, _)| m).or(first_mod);
    let name = source
        .and_then(|m| m.get("name"))
        .and_then(|n| n.as_str())
        .filter(|n| !n.is_empty())
        .map(|n| n.to_string());
    let range = source
        .and_then(|m| m.get("magnitudes"))
        .and_then(|mg| mg.as_array())
        .and_then(|arr| arr.first())
        .and_then(|mg| Some((value_f64(mg.get("min")?)?, value_f64(mg.get("max")?)?)));

    Some(ParsedMod { lines, tier: best.map(|(n, _, _)| n), affix: best.and_then(|(_, _, a)| a), name, stat_id, range, sources })
}

fn parse_mod_list(item: &Value, key: &str) -> Vec<ParsedMod> {
    item.get(key)
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().filter_map(parse_mod_entry).collect())
        .unwrap_or_default()
}

pub(crate) fn lines_of(mods: &[ParsedMod]) -> Vec<String> {
    mods.iter().flat_map(|m| m.lines.iter().cloned()).collect()
}

/// PoE1-style trade responses keep tiers in `extended.mods.<cat>[i].tier` with
/// `extended.hashes.<cat>` giving display order. Returns one tier per
/// displayed mod (None where unknown). Used when mods arrive as plain strings.
fn extended_tiers(item: &Value, category: &str) -> Vec<Option<i32>> {
    let Some(ext) = item.get("extended") else { return Vec::new() };
    let Some(mods) = ext.get("mods").and_then(|m| m.get(category)).and_then(|m| m.as_array()) else {
        return Vec::new();
    };
    let tier_at = |idx: usize| -> Option<i32> {
        mods.get(idx)
            .and_then(|m| m.get("tier"))
            .and_then(|t| t.as_str())
            .and_then(parse_tier)
            .map(|(_, n)| n)
    };
    match ext.get("hashes").and_then(|h| h.get(category)).and_then(|h| h.as_array()) {
        Some(hashes) => hashes
            .iter()
            .map(|entry| {
                entry
                    .get(1)
                    .and_then(|v| v.as_array())
                    .and_then(|arr| arr.first())
                    .and_then(|v| v.as_u64())
                    .and_then(|idx| tier_at(idx as usize))
            })
            .collect(),
        None => (0..mods.len()).map(tier_at).collect(),
    }
}

/// The API's magnitude range is in internal units for some stats (e.g. per-minute
/// regen). Only show it when the displayed value actually lies inside it and
/// both bounds are whole numbers (ModTierResult stores i32).
fn display_range(line: &str, range: Option<(f64, f64)>) -> (Option<i32>, Option<i32>) {
    let Some((a, b)) = range else { return (None, None) };
    let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
    if lo.fract() != 0.0 || hi.fract() != 0.0 {
        return (None, None);
    }
    let first = stash_service::extract_mod_values(line).into_iter().next();
    match first {
        Some(v) if v >= lo && v <= hi => (Some(lo as i32), Some(hi as i32)),
        Some(v) if -v >= lo && -v <= hi => (Some(lo as i32), Some(hi as i32)),
        _ => (None, None),
    }
}

fn frame_type_rarity(item: &Value) -> Option<String> {
    if let Some(r) = item.get("rarity").and_then(|r| r.as_str()) {
        if !r.is_empty() {
            return Some(r.to_string());
        }
    }
    match item.get("frameType").and_then(|f| f.as_u64()) {
        Some(0) => Some("Normal".into()),
        Some(1) => Some("Magic".into()),
        Some(2) => Some("Rare".into()),
        Some(3) => Some("Unique".into()),
        _ => None,
    }
}

/// Convert a trade/history item JSON into a `Poe2Item`.
///
/// Tiers: if any explicit mod carries an API tier, `mod_tiers` comes from the
/// API and `tier_score` = number of explicit mods at tier 1 or 2 (the PoE1
/// `analyze_item_tiers` rule). Otherwise identified rares fall back to the
/// text-based `stash_service::analyze_item_tiers(item, true)`.
pub(crate) fn parse_item(item: &Value, fallback_id: &str, tab_name: &str) -> Poe2Item {
    let id = {
        let id = str_field(item, "id");
        if id.is_empty() { fallback_id.to_string() } else { id }
    };
    let type_line = strip_markup(&str_field(item, "typeLine"));
    let base_type = {
        let b = strip_markup(&str_field(item, "baseType"));
        if b.is_empty() { type_line.clone() } else { b }
    };
    let rarity = frame_type_rarity(item);
    let identified = item.get("identified").and_then(|v| v.as_bool()).unwrap_or(true);

    let mut explicit = parse_mod_list(item, "explicitMods");
    let implicit = parse_mod_list(item, "implicitMods");
    let crafted = parse_mod_list(item, "craftedMods");
    let fractured = parse_mod_list(item, "fracturedMods");
    let enchant = parse_mod_list(item, "enchantMods");
    let rune = parse_mod_list(item, "runeMods");
    let desecrated = parse_mod_list(item, "desecratedMods");

    // Plain-string explicit mods: try PoE1-style extended tier data
    if !explicit.is_empty() && explicit.iter().all(|m| m.tier.is_none()) {
        let ext = extended_tiers(item, "explicit");
        if ext.len() == explicit.len() {
            for (m, t) in explicit.iter_mut().zip(ext) {
                m.tier = t;
            }
        }
    }

    let mut base = StashItem {
        id,
        name: strip_markup(&str_field(item, "name")),
        type_line,
        base_type,
        rarity,
        ilvl: i32_field(item, "ilvl").or_else(|| i32_field(item, "itemLevel")).unwrap_or(0),
        icon: str_field(item, "icon"),
        identified,
        explicit_mods: lines_of(&explicit),
        implicit_mods: lines_of(&implicit),
        crafted_mods: lines_of(&crafted),
        fractured_mods: lines_of(&fractured),
        w: item.get("w").and_then(|v| v.as_u64()).unwrap_or(1) as u32,
        h: item.get("h").and_then(|v| v.as_u64()).unwrap_or(1) as u32,
        mod_tiers: Vec::new(),
        tier_score: 0,
        tab_id: tab_name.to_string(),
        tab_name: tab_name.to_string(),
        slot: String::new(),
        affixes: None,
        analysis: 0,
        explicit_api: Vec::new(),
        veiled: false,
    };

    let has_api_tiers = explicit.iter().any(|m| m.tier.is_some());
    let tier_source = if has_api_tiers {
        let mut results = Vec::new();
        let score = top_tier_mod_count(&explicit);
        for m in &explicit {
            for (i, line) in m.lines.iter().enumerate() {
                let (min, max) = if i == 0 { display_range(line, m.range) } else { (None, None) };
                results.push(ModTierResult {
                    mod_text: line.clone(),
                    stat_id: m.stat_id.clone(),
                    tier: m.tier,
                    values: stash_service::extract_mod_values(line),
                    mod_group: m.name.clone(),
                    min,
                    max,
                    affix: m.affix.map(affix_word),
                });
            }
        }
        results.sort_by_key(|r| r.tier.unwrap_or(99));
        base.mod_tiers = results;
        base.tier_score = score;
        "api"
    } else if base.rarity.as_deref() == Some("Rare") && base.identified && !base.explicit_mods.is_empty() {
        stash_service::analyze_item_tiers(&mut base, true);
        "text"
    } else {
        "none"
    };

    let corrupted = item.get("corrupted").and_then(|v| v.as_bool()).unwrap_or(false);

    Poe2Item {
        base,
        rune_mods: lines_of(&rune),
        enchant_mods: lines_of(&enchant),
        desecrated_mods: lines_of(&desecrated),
        corrupted,
        tier_source: tier_source.to_string(),
    }
}

/// Market listings carry a `fee` (gold); public stash tab listings don't.
pub(crate) fn classify_listing(listing: &Value) -> ListingKind {
    match listing.get("fee") {
        Some(v) if !v.is_null() => ListingKind::Market,
        _ => ListingKind::Public,
    }
}

/// Parse one entry of a fetch response's `result` array. Null entries
/// (delisted between search and fetch) yield None.
pub(crate) fn parse_fetch_result(entry: &Value) -> Option<Poe2ListedItem> {
    let item_json = entry.get("item").filter(|v| v.is_object())?;
    let listing = entry.get("listing").cloned().unwrap_or(Value::Null);
    let result_id = str_field(entry, "id");
    let stash = listing.get("stash");
    let tab_name = stash
        .and_then(|s| s.get("name"))
        .and_then(|n| n.as_str())
        .filter(|n| !n.is_empty())
        .unwrap_or("(unknown tab)")
        .to_string();

    let item = parse_item(item_json, &result_id, &tab_name);
    Some(Poe2ListedItem {
        item,
        kind: classify_listing(&listing),
        price: parse_price(listing.get("price")),
        listed_at: listing.get("indexed").and_then(|v| v.as_str()).map(|s| s.to_string()),
        stash_x: stash.and_then(|s| i32_field(s, "x")),
        stash_y: stash.and_then(|s| i32_field(s, "y")),
        listing_id: result_id,
    })
}

/// Parse a whole fetch response body.
pub(crate) fn parse_fetch_response(body: &Value) -> Vec<Poe2ListedItem> {
    body.get("result")
        .and_then(|r| r.as_array())
        .map(|arr| arr.iter().filter_map(parse_fetch_result).collect())
        .unwrap_or_default()
}

fn sort_key(ts: &str) -> i64 {
    chrono::DateTime::parse_from_rfc3339(ts)
        .map(|d| d.timestamp_millis())
        .unwrap_or(i64::MIN)
}

/// Parse a sold-history response (`{"result":[...]}` or a bare array),
/// newest first.
pub(crate) fn parse_history_response(body: &Value) -> Vec<Poe2SoldItem> {
    let entries = body
        .get("result")
        .and_then(|r| r.as_array())
        .or_else(|| body.as_array());
    let mut items: Vec<Poe2SoldItem> = entries
        .map(|arr| {
            arr.iter()
                .filter_map(|e| {
                    let item_json = e.get("item").filter(|v| v.is_object())?;
                    let item_id = str_field(e, "item_id");
                    Some(Poe2SoldItem {
                        sold_at: str_field(e, "time"),
                        price: parse_price(e.get("price")),
                        item: parse_item(item_json, &item_id, ""),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    items.sort_by(|a, b| sort_key(&b.sold_at).cmp(&sort_key(&a.sold_at)));
    items
}

/// Pull a readable message out of a trade API error body
/// (`{"error":{"code":..,"message":".."}}`), else a truncated body.
fn api_error_message(body: &str) -> String {
    serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| v.get("error").and_then(|e| e.get("message")).and_then(|m| m.as_str()).map(|s| s.to_string()))
        .unwrap_or_else(|| body.chars().take(200).collect())
}

// ============================================================
// Disk cache
// ============================================================

fn data_dir() -> Option<PathBuf> {
    dirs::config_dir().map(|p| p.join("Agora").join("Data"))
}

/// League name -> safe file-name fragment ("Rise of the Abyssal" -> "Rise_of_the_Abyssal").
pub(crate) fn league_slug(league: &str) -> String {
    let slug: String = league
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' })
        .collect();
    if slug.is_empty() { "_".to_string() } else { slug }
}

fn listings_path(dir: &Path, league: &str) -> PathBuf {
    dir.join(format!("Poe2Listings_{}.json", league_slug(league)))
}

fn history_path(dir: &Path, league: &str) -> PathBuf {
    dir.join(format!("Poe2SoldHistory_{}.json", league_slug(league)))
}

fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    let json = serde_json::to_string(value).map_err(|e| format!("Failed to serialize cache: {}", e))?;
    let _guard = CACHE_WRITE_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    super::fs_util::write_atomic(path, json.as_bytes())
        .map_err(|e| format!("Failed to write {}: {}", path.display(), e))
}

fn read_json<T: for<'de> Deserialize<'de>>(path: &Path) -> Option<T> {
    let contents = std::fs::read_to_string(path).ok()?;
    match serde_json::from_str(contents.trim_start_matches('\u{feff}')) {
        Ok(v) => Some(v),
        Err(e) => {
            // Regenerable cache: ignore (the next scan overwrites it)
            eprintln!("[Poe2Listings] Ignoring unreadable cache {}: {}", path.display(), e);
            None
        }
    }
}

pub(crate) fn save_listings_cache_in(dir: &Path, cache: &Poe2ListingsCache) -> Result<(), String> {
    write_json(&listings_path(dir, &cache.league), cache)
}

pub(crate) fn load_listings_cache_in(dir: &Path, league: &str) -> Option<Poe2ListingsCache> {
    read_json::<Poe2ListingsCache>(&listings_path(dir, league))
        .filter(|c| c.league.eq_ignore_ascii_case(league))
}

pub(crate) fn save_history_cache_in(dir: &Path, cache: &Poe2SoldHistoryCache) -> Result<(), String> {
    let mut on_disk = cache.clone();
    on_disk.from_cache = false;
    write_json(&history_path(dir, &cache.league), &on_disk)
}

pub(crate) fn load_history_cache_in(dir: &Path, league: &str) -> Option<Poe2SoldHistoryCache> {
    read_json::<Poe2SoldHistoryCache>(&history_path(dir, league))
        .filter(|c| c.league.eq_ignore_ascii_case(league))
}

/// True if `fetched_at` (RFC 3339) is less than `ttl_secs` before `now`.
pub(crate) fn is_fresh(fetched_at: &str, now: chrono::DateTime<chrono::Utc>, ttl_secs: i64) -> bool {
    match chrono::DateTime::parse_from_rfc3339(fetched_at) {
        Ok(t) => {
            let age = now.signed_duration_since(t.with_timezone(&chrono::Utc)).num_seconds();
            (0..ttl_secs).contains(&age)
        }
        Err(_) => false,
    }
}

pub fn get_cached_listings(league: &str) -> Option<Poe2ListingsCache> {
    load_listings_cache_in(&data_dir()?, league)
}

pub fn get_cached_history(league: &str) -> Option<Poe2SoldHistoryCache> {
    load_history_cache_in(&data_dir()?, league)
}

// ============================================================
// Network: listings scan
// ============================================================

fn account_name() -> Result<String, String> {
    config_service::get_poe_account_name()
        .map(|a| a.trim().to_string())
        .filter(|a| !a.is_empty())
        .ok_or_else(|| "Set your account name (Name#1234) in the Stash tab first.".to_string())
}

/// Search body: every listing of `account`, any status, any sale type
/// (includes unpriced public stash items), newest first. Test-only: the scan
/// builds its bodies per partition (the root partition is this body).
#[cfg(test)]
pub(crate) fn build_search_body(account: &str) -> Value {
    build_partition_body(account, &Partition::default())
}

// ============================================================
// Split scan: the trade search returns at most 100 ids per search
// ============================================================

/// GGG's trade search returns at most this many ids in `result`, however
/// large `total` is. Larger result sets must be split into narrower searches.
pub const SEARCH_RESULT_CAP: usize = 100;

/// PoE2 top-level item categories (type_filters.category), from
/// GET /api/trade2/data/filters (Nov 2026). Together they cover every listing.
const POE2_TOP_CATEGORIES: &[&str] = &[
    "weapon", "armour", "accessory", "gem", "jewel", "flask", "map", "card", "sanctum.relic", "currency",
];

/// Leaf subcategories per top-level category (grouping ids like
/// "weapon.onemelee"/"weapon.caster" deliberately omitted - they overlap).
fn poe2_subcategories(top: &str) -> &'static [&'static str] {
    match top {
        "weapon" => &[
            "weapon.unarmed", "weapon.claw", "weapon.dagger", "weapon.onesword", "weapon.oneaxe",
            "weapon.onemace", "weapon.spear", "weapon.flail", "weapon.twosword", "weapon.twoaxe",
            "weapon.twomace", "weapon.warstaff", "weapon.talisman", "weapon.bow", "weapon.crossbow",
            "weapon.wand", "weapon.sceptre", "weapon.staff", "weapon.rod",
        ],
        "armour" => &[
            "armour.helmet", "armour.chest", "armour.gloves", "armour.boots", "armour.quiver",
            "armour.shield", "armour.focus", "armour.buckler",
        ],
        "accessory" => &["accessory.amulet", "accessory.belt", "accessory.ring"],
        "gem" => &["gem.activegem", "gem.supportgem", "gem.metagem"],
        "flask" => &["flask.life", "flask.mana", "flask.charm"],
        "map" => &[
            "map.waystone", "map.fragment", "map.logbook", "map.breachstone", "map.barya",
            "map.bosskey", "map.ultimatum", "map.tablet",
        ],
        "currency" => &["currency.omen", "currency.socketable", "currency.rune", "currency.soulcore", "currency.idol"],
        _ => &[],
    }
}

const RARITIES: &[&str] = &["normal", "magic", "rare", "unique"];

/// Categories whose items have no normal/magic/rare/unique rarity (gems,
/// currency, fragments...), so the rarity split can't reach them. Searched only
/// when the rarity split leaves listings unaccounted for.
const NO_RARITY_CATEGORIES: &[&str] = &["gem", "currency", "map", "card"];

/// Full item level range searched when a rarity is split by item level.
const ILVL_FULL: (u32, u32) = (1, 100);

/// Split an item level range in two. The first cut is at 74/75 (endgame items
/// cluster at 75+), then halves.
fn split_ilvl((lo, hi): (u32, u32)) -> [(u32, u32); 2] {
    let mid = if lo < 75 && hi >= 75 { 74 } else { (lo + hi) / 2 };
    [(lo, mid), (mid + 1, hi)]
}

/// One narrowed search. Fields are added as the scan splits deeper.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct Partition {
    pub category: Option<String>,
    pub rarity: Option<String>,
    pub ilvl: Option<(u32, u32)>,
}

impl Partition {
    /// Narrower partitions to try when this one has more than SEARCH_RESULT_CAP
    /// results. Empty = can't split further.
    ///
    /// Order: rarity -> item level range, halved until it fits or is a single
    /// level -> top category -> leaf subcategory. Rarity and item level are
    /// dense (almost every search finds listings); splitting by category first
    /// cost ~45 searches for 447 listings, most of them empty (19 weapon types).
    /// Items without a rarity (gems, currency) come from NO_RARITY_CATEGORIES
    /// partitions (category only), which split into subcategories.
    pub(crate) fn split(&self) -> Vec<Partition> {
        let with_category = |cats: &[&str]| -> Vec<Partition> {
            cats.iter()
                .map(|c| Partition { category: Some(c.to_string()), ..self.clone() })
                .collect()
        };
        match (&self.category, &self.rarity, self.ilvl) {
            // all -> rarity
            (None, None, None) => RARITIES
                .iter()
                .map(|r| Partition { rarity: Some(r.to_string()), ..Default::default() })
                .collect(),
            // rarity -> item level halves
            (None, Some(_), None) => split_ilvl(ILVL_FULL)
                .iter()
                .map(|r| Partition { ilvl: Some(*r), ..self.clone() })
                .collect(),
            (None, Some(_), Some(range)) if range.0 < range.1 => split_ilvl(range)
                .iter()
                .map(|r| Partition { ilvl: Some(*r), ..self.clone() })
                .collect(),
            // single item level still > 100 -> top categories
            (None, Some(_), Some(_)) => with_category(POE2_TOP_CATEGORIES),
            // top category -> leaf subcategories
            (Some(cat), _, _) if !cat.contains('.') => with_category(poe2_subcategories(cat)),
            _ => Vec::new(),
        }
    }

    /// Category-only partitions for items the rarity split can't reach.
    pub(crate) fn no_rarity_partitions() -> Vec<Partition> {
        NO_RARITY_CATEGORIES
            .iter()
            .map(|c| Partition { category: Some(c.to_string()), ..Default::default() })
            .collect()
    }

    fn describe(&self) -> String {
        let mut parts = Vec::new();
        if let Some(c) = &self.category { parts.push(c.clone()); }
        if let Some(r) = &self.rarity { parts.push(r.clone()); }
        if let Some((a, b)) = self.ilvl { parts.push(format!("ilvl {}-{}", a, b)); }
        if parts.is_empty() { "all".to_string() } else { parts.join(" / ") }
    }
}

pub(crate) fn build_partition_body(account: &str, part: &Partition) -> Value {
    let mut type_filters = serde_json::Map::new();
    if let Some(c) = &part.category {
        type_filters.insert("category".into(), serde_json::json!({ "option": c }));
    }
    if let Some(r) = &part.rarity {
        type_filters.insert("rarity".into(), serde_json::json!({ "option": r }));
    }
    if let Some((min, max)) = part.ilvl {
        type_filters.insert("ilvl".into(), serde_json::json!({ "min": min, "max": max }));
    }
    let mut filters = serde_json::json!({
        "trade_filters": {
            "filters": {
                "account": { "input": account },
                "sale_type": { "option": "any" }
            }
        }
    });
    if !type_filters.is_empty() {
        filters["type_filters"] = serde_json::json!({ "filters": Value::Object(type_filters) });
    }
    serde_json::json!({
        "query": { "status": { "option": "any" }, "filters": filters },
        "sort": { "indexed": "desc" }
    })
}

/// Result of one partition search.
struct PartitionResult {
    query_id: String,
    ids: Vec<String>,
    total: u32,
}

async fn search_partition(
    client: &reqwest::Client,
    league_enc: &str,
    account: &str,
    part: &Partition,
    bg: &rate_limit_service::BackgroundOptions<'_>,
) -> Result<PartitionResult, String> {
    let search_url = format!("{}/search/poe2/{}", TRADE2_API, league_enc);
    let request = client
        .post(&search_url)
        .header("Content-Type", "application/json")
        .json(&build_partition_body(account, part));
    let response = rate_limit_service::send_limited_background(EndpointType::TradeSearch, request, bg).await?;
    let status = response.status();
    let body = response.text().await.map_err(|e| format!("Failed to read search response: {}", e))?;
    if !status.is_success() {
        return Err(format!(
            "Listing search ({}) failed (HTTP {}): {}",
            part.describe(), status.as_u16(), api_error_message(&body)
        ));
    }
    let search: Value = serde_json::from_str(&body).map_err(|e| format!("Failed to parse search response: {}", e))?;
    let ids: Vec<String> = search
        .get("result")
        .and_then(|r| r.as_array())
        .map(|arr| arr.iter().filter_map(|v| v.as_str().map(|s| s.to_string())).collect())
        .unwrap_or_default();
    let total = search.get("total").and_then(|t| t.as_u64()).unwrap_or(ids.len() as u64) as u32;
    Ok(PartitionResult { query_id: str_field(&search, "id"), ids, total })
}

/// Stop the running scan (if any) before its next request.
pub fn cancel_scan() {
    SCAN_GEN.fetch_add(1, Ordering::SeqCst);
}

/// A background limiter wait longer than this stops the scan with a message
/// instead of sitting for hours behind a long-window rule.
const SCAN_MAX_WAIT_MS: u64 = 10 * 60 * 1000;

/// Partition searches assumed when no partitions are remembered.
const DEFAULT_SPLIT_ESTIMATE: u32 = 20;

/// The pre-scan budget check only looks at rules whose window is LONGER than
/// SCAN_MAX_WAIT_MS (in practice the 6 h rule). Shorter windows (10 s / 60 s /
/// 300 s) can never make the scan wait more than their window, so the scan just
/// paces itself through them; refusing on them would let one recent price
/// check block a first scan for 5 minutes.
const BUDGET_MIN_WINDOW_SECS: u32 = (SCAN_MAX_WAIT_MS / 1000) as u32 + 1;

/// Trade searches a scan is expected to need: the root search plus one per
/// remembered partition (or DEFAULT_SPLIT_ESTIMATE without any).
pub(crate) fn estimate_searches(remembered: &[Partition]) -> u32 {
    1 + if remembered.is_empty() { DEFAULT_SPLIT_ESTIMATE } else { remembered.len() as u32 }
}

/// Refusal message if a long-window TradeSearch rule lacks background room
/// (i.e. keeping the background reserve) for `estimate` searches. A rule whose
/// usable count is below the estimate only has to be fully available — the
/// scan then spreads over more than one window via its own waits.
pub(crate) fn budget_refusal(estimate: u32, budget: &[rate_limit_service::RuleBudget]) -> Option<String> {
    let short: Vec<&rate_limit_service::RuleBudget> = budget
        .iter()
        .filter(|b| b.window_secs >= BUDGET_MIN_WINDOW_SECS && b.available < estimate.min(b.usable))
        .collect();
    if short.is_empty() {
        return None;
    }
    let available = short.iter().map(|b| b.available).min().unwrap_or(0);
    let secs = short.iter().map(|b| b.secs_until_enough).max().unwrap_or(60);
    let mins = ((secs + 59) / 60).max(1);
    Some(format!(
        "A listing scan needs about {} trade searches, but only {} are available right now without risking a penalty. Try again in about {} min.",
        estimate, available, mins
    ))
}

/// Work for an overflowing root search: the remembered leaf partitions (minus
/// the root itself, de-duplicated), or the root's normal split if none.
/// Returns (partitions, came_from_memory).
pub(crate) fn seed_partitions(root: &Partition, remembered: &[Partition]) -> (Vec<Partition>, bool) {
    let mut seen = std::collections::HashSet::new();
    let seeds: Vec<Partition> = remembered
        .iter()
        .filter(|p| *p != root && seen.insert((*p).clone()))
        .cloned()
        .collect();
    if seeds.is_empty() {
        (root.split(), false)
    } else {
        (seeds, true)
    }
}

/// Items to carry over from `old` when it is a PARTIAL cache younger than
/// RESUME_MAX_AGE_SECS: those whose listing id is still listed (`seen` by this
/// scan's searches). Returns (items, their listing ids). Complete caches are
/// never resumed (their prices/details are re-fetched).
pub(crate) fn resumable_items(
    old: Option<&Poe2ListingsCache>,
    seen: &std::collections::HashSet<String>,
    now: chrono::DateTime<chrono::Utc>,
) -> (Vec<Poe2ListedItem>, std::collections::HashSet<String>) {
    let mut items = Vec::new();
    let mut ids = std::collections::HashSet::new();
    if let Some(old) = old.filter(|c| c.partial && is_fresh(&c.scanned_at, now, RESUME_MAX_AGE_SECS)) {
        for it in &old.items {
            if !it.listing_id.is_empty() && seen.contains(&it.listing_id) && ids.insert(it.listing_id.clone()) {
                items.push(it.clone());
            }
        }
    }
    (items, ids)
}

/// After the remembered partitions are done: explore the full split too if
/// they didn't account for every listing. Ids in leaves that can't be split
/// further (`unreachable`) are not counted as missing.
pub(crate) fn needs_fallback(found: usize, unreachable: u32, total: u32) -> bool {
    (found as u64) + (unreachable as u64) < total as u64
}

/// Scan all of the account's PoE2 trade listings for `league` (plain league
/// name, e.g. "Standard"): split searches (TradeSearch) + fetches of 10
/// (TradeFetch), all at BACKGROUND priority (keeps ~40% of every rate-limit
/// window free for price checks and yields to them). Refuses up front when the
/// long-window search budget can't cover the expected searches, and stops when
/// a limiter wait would exceed SCAN_MAX_WAIT_MS. Starting a scan cancels any
/// scan still running. On success the result (incl. the accepted partitions,
/// re-used by the next scan) is cached to disk.
pub async fn scan_listings<F>(league: &str, progress: F) -> Result<Poe2ListingsCache, String>
where
    F: Fn(Poe2ScanProgress) + Send + Sync,
{
    let account = account_name()?;
    let gen = SCAN_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    let cancelled = move || SCAN_GEN.load(Ordering::SeqCst) != gen;
    let league_enc = urlencoding::encode(league).into_owned();
    let client = super::http::client();

    // ---- Pre-scan budget check (nothing sent yet) ----
    let old_cache = get_cached_listings(league);
    let remembered: Vec<Partition> = old_cache.as_ref().map(|c| c.partitions.clone()).unwrap_or_default();
    let estimate = estimate_searches(&remembered);
    let budget = rate_limit_service::background_budget(EndpointType::TradeSearch, estimate).await?;
    if let Some(msg) = budget_refusal(estimate, &budget) {
        println!("[Poe2Listings] Scan refused before starting: {} (budget: {:?})", msg, budget);
        return Err(msg);
    }

    // Progress: keep the last report so limiter waits can be shown on top of it
    let last = std::sync::Mutex::new(Poe2ScanProgress {
        league: league.to_string(),
        phase: "search".into(),
        fetched: 0,
        total: 0,
        searches: 0,
        wait_secs: 0,
    });
    let report = |p: Poe2ScanProgress| {
        if let Ok(mut g) = last.lock() {
            *g = p.clone();
        }
        progress(p);
    };
    let on_wait = |ms: u64| {
        let snapshot = last.lock().ok().map(|g| g.clone());
        if let Some(mut p) = snapshot {
            p.wait_secs = ((ms + 999) / 1000) as u32;
            progress(p);
        }
    };
    let bg = rate_limit_service::BackgroundOptions {
        max_wait_ms: SCAN_MAX_WAIT_MS,
        cancelled: &cancelled,
        on_wait: &on_wait,
    };
    let stop_err = |what: String, e: String| -> String {
        if cancelled() {
            "Scan cancelled".to_string()
        } else {
            format!("{}: {}", what, e)
        }
    };

    report(Poe2ScanProgress {
        league: league.to_string(),
        phase: "search".into(),
        fetched: 0,
        total: 0,
        searches: 0,
        wait_secs: 0,
    });

    // ---- Search (split until every search fits in SEARCH_RESULT_CAP ids) ----
    // GGG returns at most 100 ids per search even when `total` is larger, so a
    // single search only ever saw the newest 100 listings. Narrow the search
    // (category -> subcategory -> rarity -> item level) until each piece fits.
    // When the root overflows, the previous scan's accepted partitions are
    // tried first; the full split is explored only if they miss listings.
    let root = Partition::default();
    let mut searches = 0u32;
    let mut overall_total = 0u32;
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    // (query_id, ids): fetches use the query id of the search that found them
    let mut batches_src: Vec<(String, Vec<String>)> = Vec::new();
    let mut incomplete: Vec<String> = Vec::new();
    let mut unreachable = 0u32;
    let mut searched: std::collections::HashSet<Partition> = std::collections::HashSet::new();
    let mut leaves: Vec<Partition> = Vec::new();
    let mut used_remembered = false;
    let mut fell_back = false;
    let mut no_rarity_done = false;
    let mut stack: Vec<Partition> = vec![root.clone()];

    loop {
        while let Some(part) = stack.pop() {
            if cancelled() {
                return Err("Scan cancelled".to_string());
            }
            if !searched.insert(part.clone()) {
                continue; // already searched in this scan (fallback overlap)
            }
            let res = search_partition(client, &league_enc, &account, &part, &bg)
                .await
                .map_err(|e| stop_err(format!("Scan stopped after {} searches", searches), e))?;
            searches += 1;
            let is_root = part == root;
            if is_root {
                overall_total = res.total;
            }
            let fits = (res.total as usize) <= res.ids.len() || res.ids.len() < SEARCH_RESULT_CAP;
            let children = if fits {
                Vec::new()
            } else if is_root {
                let (seeds, from_memory) = seed_partitions(&root, &remembered);
                used_remembered = from_memory;
                if from_memory {
                    println!(
                        "[Poe2Listings] all has {} listings > {} - re-using {} remembered partitions",
                        res.total, SEARCH_RESULT_CAP, seeds.len()
                    );
                } else {
                    println!(
                        "[Poe2Listings] all has {} listings > {} - no remembered partitions, full split into {}",
                        res.total, SEARCH_RESULT_CAP, seeds.len()
                    );
                }
                seeds
            } else {
                part.split()
            };
            if fits || children.is_empty() {
                if is_root {
                    println!("[Poe2Listings] all {} listings fit in one search", res.total);
                }
                if !fits {
                    // Can't narrow further: keep the newest 100 and report the gap
                    incomplete.push(format!("{} ({} of {})", part.describe(), res.ids.len(), res.total));
                    unreachable += res.total.saturating_sub(res.ids.len() as u32);
                }
                if res.total > 0 {
                    leaves.push(part.clone());
                }
                let fresh: Vec<String> = res.ids.into_iter().filter(|id| seen.insert(id.clone())).collect();
                if !fresh.is_empty() {
                    batches_src.push((res.query_id, fresh));
                }
            } else {
                if !is_root {
                    println!(
                        "[Poe2Listings] {} has {} listings > {} - splitting into {}",
                        part.describe(), res.total, SEARCH_RESULT_CAP, children.len()
                    );
                }
                stack.extend(children.into_iter().rev());
            }
            report(Poe2ScanProgress {
                league: league.to_string(),
                phase: "search".into(),
                fetched: seen.len() as u32,
                total: overall_total,
                searches,
                wait_secs: 0,
            });
        }

        if needs_fallback(seen.len(), unreachable, overall_total) {
            if used_remembered && !fell_back {
                println!(
                    "[Poe2Listings] Remembered partitions found {} of {} listings - exploring the full split too",
                    seen.len(),
                    overall_total
                );
                fell_back = true;
                stack.extend(root.split().into_iter().rev());
                continue;
            }
            if !no_rarity_done && searches > 1 {
                println!(
                    "[Poe2Listings] Rarity split found {} of {} listings - searching gems/currency/fragments",
                    seen.len(),
                    overall_total
                );
                no_rarity_done = true;
                stack.extend(Partition::no_rarity_partitions().into_iter().rev());
                continue;
            }
        }
        break;
    }

    let path = match (used_remembered, fell_back) {
        (true, true) => "remembered partitions + full split fallback",
        (true, false) => "remembered partitions",
        (false, _) if searches > 1 => "full split",
        _ => "single search",
    };
    let path = if no_rarity_done { format!("{} + no-rarity categories", path) } else { path.to_string() };
    let found = seen.len();
    let truncated = found > MAX_SCAN_ITEMS || (found as u32) < overall_total;
    if (found as u32) < overall_total {
        eprintln!(
            "[Poe2Listings] Found {} of {} listings after {} searches; incomplete: {:?}",
            found, overall_total, searches, incomplete
        );
    }
    // Remember the partitions NOW: if the fetch phase fails (429...), the next
    // scan still skips the exploration searches. Only updates an existing cache
    // (its items/scanned_at stay as they were).
    if searches > 1 && !leaves.is_empty() {
        if let Some(dir) = data_dir() {
            if let Some(mut old) = load_listings_cache_in(&dir, league) {
                old.partitions = leaves.clone();
                if let Err(e) = save_listings_cache_in(&dir, &old) {
                    eprintln!("[Poe2Listings] {}", e);
                }
            }
        }
    }

    // Resume: items a recent PARTIAL scan already fetched (and that are still
    // listed, i.e. found again by this search phase) are kept, not re-fetched.
    let (mut items, resumed_ids) = resumable_items(old_cache.as_ref(), &seen, chrono::Utc::now());
    let resumed = items.len() as u32;

    let mut pairs: Vec<(String, String)> = Vec::new();
    for (qid, ids) in batches_src {
        for id in ids {
            if !resumed_ids.contains(&id) {
                pairs.push((qid.clone(), id));
            }
        }
    }
    pairs.truncate(MAX_SCAN_ITEMS.saturating_sub(items.len()));
    let total = overall_total;
    // Progress and messages count resumed items as already done
    let to_fetch = resumed + pairs.len() as u32;

    println!(
        "[Poe2Listings] {} listings, {} found via {} searches ({}; estimate was {}), {} partitions remembered, {} resumed from the last partial scan, fetching {} for league {}",
        total, found, searches, path, estimate, leaves.len(), resumed, pairs.len(), league
    );
    report(Poe2ScanProgress {
        league: league.to_string(),
        phase: "fetch".into(),
        fetched: resumed,
        total: to_fetch,
        searches,
        wait_secs: 0,
    });

    // ---- Fetch in batches of 10 ----
    // Batches of up to 10 ids that share a query id
    let mut batches: Vec<(String, Vec<String>)> = Vec::new();
    for (qid, id) in pairs {
        match batches.last_mut() {
            Some((last_q, ids)) if *last_q == qid && ids.len() < FETCH_BATCH => ids.push(id),
            _ => batches.push((qid, vec![id])),
        }
    }
    items.reserve((to_fetch - resumed) as usize);
    let mut done = resumed;
    let fetch_result: Result<(), String> = async {
        for (query_id, batch) in &batches {
            if cancelled() {
                return Err("Scan cancelled".to_string());
            }
            let url = format!(
                "{}/fetch/{}?query={}",
                TRADE2_API,
                batch.join(","),
                urlencoding::encode(query_id)
            );
            let response = rate_limit_service::send_limited_background(EndpointType::TradeFetch, client.get(&url), &bg)
                .await
                .map_err(|e| stop_err(format!("Scan stopped after {} / {}", done, to_fetch), e))?;
            let status = response.status();
            let body = response.text().await.map_err(|e| format!("Failed to read fetch response: {}", e))?;
            if !status.is_success() {
                return Err(format!(
                    "Scan stopped after {} / {}: fetch failed (HTTP {}): {}",
                    done, to_fetch, status.as_u16(), api_error_message(&body)
                ));
            }
            let parsed: Value = serde_json::from_str(&body).map_err(|e| format!("Failed to parse fetch response: {}", e))?;
            items.extend(parse_fetch_response(&parsed));
            done += batch.len() as u32;
            report(Poe2ScanProgress {
                league: league.to_string(),
                phase: "fetch".into(),
                fetched: done,
                total: to_fetch,
                searches,
                wait_secs: 0,
            });
        }
        if cancelled() {
            return Err("Scan cancelled".to_string());
        }
        Ok(())
    }
    .await;

    let complete = fetch_result.is_ok();
    if !complete && items.is_empty() {
        return Err(fetch_result.unwrap_err());
    }
    // Stopped mid-fetch: keep what was fetched (partial cache) so the view shows
    // it and the next scan only fetches the rest.
    let kept = items.len();
    let cache = Poe2ListingsCache {
        league: league.to_string(),
        scanned_at: chrono::Utc::now().to_rfc3339(),
        total,
        truncated: truncated || !complete,
        items,
        partitions: leaves,
        partial: !complete,
    };
    if let Err(e) = fetch_result {
        if let Some(dir) = data_dir() {
            if let Err(se) = save_listings_cache_in(&dir, &cache) {
                eprintln!("[Poe2Listings] {}", se);
            }
        }
        println!("[Poe2Listings] Scan stopped during fetch; kept {} items as a partial result", kept);
        if e == "Scan cancelled" {
            return Err(e); // the view treats this exact text as a quiet stop
        }
        return Err(format!(
            "{} — kept the {} items fetched so far; Scan listings continues from there.",
            e, kept
        ));
    }
    if let Some(dir) = data_dir() {
        if let Err(e) = save_listings_cache_in(&dir, &cache) {
            eprintln!("[Poe2Listings] {}", e);
        }
    }
    Ok(cache)
}

// ============================================================
// Network: sold history
// ============================================================

struct BusyGuard;
impl Drop for BusyGuard {
    fn drop(&mut self) {
        HISTORY_BUSY.store(false, Ordering::SeqCst);
    }
}

fn format_wait(ms: u64) -> String {
    let secs = (ms + 999) / 1000;
    if secs >= 120 {
        format!("{} min", (secs + 59) / 60)
    } else {
        format!("{}s", secs)
    }
}

/// Fetch the 100 most recent sales for `league` (needs POESESSID).
/// Without `force`, a cache younger than 10 minutes is returned without a
/// request. Refuses (instead of waiting hours) when the per-account history
/// limit is exhausted.
pub async fn fetch_sold_history(league: &str, force: bool) -> Result<Poe2SoldHistoryCache, String> {
    let dir = data_dir();
    if !force {
        if let Some(mut cached) = dir.as_deref().and_then(|d| load_history_cache_in(d, league)) {
            if is_fresh(&cached.fetched_at, chrono::Utc::now(), HISTORY_CACHE_TTL_SECS) {
                cached.from_cache = true;
                return Ok(cached);
            }
        }
    }

    let session_id = config_service::get_poe_session_id()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "Set your POESESSID in the Stash tab to load sold history.".to_string())?;
    let cookie = stash_service::session_cookie(&session_id)?;

    if HISTORY_BUSY.swap(true, Ordering::SeqCst) {
        return Err("Sold history is already being refreshed.".to_string());
    }
    let _busy = BusyGuard;

    let wait = rate_limit_service::peek_wait_ms(EndpointType::TradeHistory).await?;
    if wait > HISTORY_MAX_WAIT_MS {
        return Err(format!(
            "Sold-history refresh limit reached (GGG allows 15 per 3 hours). Try again in {}.",
            format_wait(wait)
        ));
    }

    let url = format!("{}/history/poe2/{}", TRADE2_API, urlencoding::encode(league));
    let request = super::http::client().get(&url).header(reqwest::header::COOKIE, cookie);
    let response = rate_limit_service::send_limited(EndpointType::TradeHistory, request)
        .await
        .map_err(|e| {
            if e.starts_with("Rate limited (429)") {
                format!("Rate limited by GGG's sold-history limit. {}", e)
            } else {
                e
            }
        })?;
    let status = response.status();
    let body = response.text().await.map_err(|e| format!("Failed to read history response: {}", e))?;
    if status.as_u16() == 401 || status.as_u16() == 403 {
        return Err("Session expired — update your POESESSID in the Stash tab.".to_string());
    }
    if !status.is_success() {
        return Err(format!("Sold history request failed (HTTP {}): {}", status.as_u16(), api_error_message(&body)));
    }
    let parsed: Value = serde_json::from_str(&body).map_err(|e| format!("Failed to parse history response: {}", e))?;
    let cache = Poe2SoldHistoryCache {
        league: league.to_string(),
        fetched_at: chrono::Utc::now().to_rfc3339(),
        items: parse_history_response(&parsed),
        from_cache: false,
    };
    if let Some(dir) = dir {
        if let Err(e) = save_history_cache_in(&dir, &cache) {
            eprintln!("[Poe2Listings] {}", e);
        }
    }
    Ok(cache)
}

// ============================================================
// Tests (no network)
// ============================================================

#[cfg(test)]
mod tests {
    use super::*;

    /// Realistic PoE2 fetch response: market (fee, tiered object mods with
    /// markup), public unpriced, public "~price", and a null (delisted) entry.
    const FETCH_JSON: &str = r#"{"result":[
      {"id":"aaa111","listing":{"method":"psapi","indexed":"2026-09-21T14:08:07Z",
         "stash":{"name":"11","x":2,"y":10},
         "price":{"type":"~b/o","amount":3,"currency":"chaos"},"fee":2772},
       "item":{"rarity":"Rare","name":"Doom Clasp","typeLine":"Ornate Belt","baseType":"Ornate Belt",
         "ilvl":81,"icon":"https://web.poecdn.com/belt.png","w":2,"h":1,"identified":true,
         "implicitMods":[{"description":"+8% to [Resistances|Chaos Resistance]","domain":"implicit",
            "hash":"stat.implicit.stat_2923486259","mods":[{"level":25,"magnitudes":[{"min":"7","max":"13"}]}]}],
         "explicitMods":[
           {"description":"+25 to [Strength|Strength]","domain":"explicit","hash":"stat.explicit.stat_4080418644",
            "mods":[{"name":"of the Goliath","tier":"S3","level":55,"magnitudes":[{"min":"25","max":"27"}]}]},
           {"description":"+16% to all [ElementalDamage|Elemental] [Resistances]","domain":"explicit",
            "hash":"stat.explicit.stat_2901986750",
            "mods":[{"name":"of the Rainbow","tier":"S1","level":75,"magnitudes":[{"min":"16","max":"18"}]}]},
           {"description":"+120 to maximum [Life]","domain":"explicit","hash":"stat.explicit.stat_3299347043",
            "mods":[{"name":"Prime","tier":"P2","level":70,"magnitudes":[{"min":"110","max":"124"}]}]}
         ],
         "runeMods":[{"description":"+10% to [Resistances|Fire Resistance]","domain":"rune"}]}},
      {"id":"bbb222","listing":{"method":"psapi","indexed":"2026-11-30T02:17:32Z",
         "stash":{"name":"Q1","x":21,"y":4},"price":null},
       "item":{"rarity":"Unique","name":"Bramblejack","typeLine":"Rough Leather","baseType":"Rough Leather",
         "ilvl":60,"icon":"x.png","w":2,"h":3,"identified":true,
         "explicitMods":[{"description":"+50 to maximum [Life]","mods":[{"level":1,"magnitudes":[{"min":"40","max":"60"}]}]}]}},
      {"id":"ccc333","listing":{"method":"psapi","indexed":"2026-11-29T10:00:00Z",
         "stash":{"name":"Q1","x":0,"y":0},"price":{"type":"~price","amount":1.5,"currency":"divine"}},
       "item":{"rarity":"Magic","name":"","typeLine":"Sapphire Ring of the Penguin","baseType":"Sapphire Ring",
         "ilvl":40,"icon":"r.png","w":1,"h":1,"identified":true,
         "explicitMods":["+20% to [Resistances|Cold Resistance]"]}},
      null
    ]}"#;

    fn fetch_items() -> Vec<Poe2ListedItem> {
        parse_fetch_response(&serde_json::from_str(FETCH_JSON).unwrap())
    }

    #[test]
    fn strip_markup_handles_key_display_and_bare_key() {
        assert_eq!(strip_markup("+25 to [Strength|Strength]"), "+25 to Strength");
        assert_eq!(
            strip_markup("+16% to all [ElementalDamage|Elemental] [Resistances]"),
            "+16% to all Elemental Resistances"
        );
        assert_eq!(strip_markup("no markup"), "no markup");
        assert_eq!(strip_markup("broken [bracket"), "broken [bracket");
        assert_eq!(strip_markup("[A|B]x[C]"), "BxC");
    }

    #[test]
    fn parse_tier_strings() {
        assert_eq!(parse_tier("P1"), Some((Some('P'), 1)));
        assert_eq!(parse_tier("S12"), Some((Some('S'), 12)));
        assert_eq!(parse_tier("3"), Some((None, 3)));
        assert_eq!(parse_tier(""), None);
        assert_eq!(parse_tier("P"), None);
        assert_eq!(parse_tier("Px"), None);
    }

    #[test]
    fn fetch_result_parses_market_public_and_skips_null() {
        let items = fetch_items();
        assert_eq!(items.len(), 3, "null entry must be skipped");

        let market = &items[0];
        assert_eq!(market.kind, ListingKind::Market);
        assert_eq!(market.item.base.id, "aaa111");
        assert_eq!(market.item.base.tab_name, "11");
        assert_eq!((market.stash_x, market.stash_y), (Some(2), Some(10)));
        assert_eq!(market.listed_at.as_deref(), Some("2026-09-21T14:08:07Z"));
        assert_eq!(
            market.price,
            Some(Poe2Price { price_type: Some("~b/o".into()), amount: 3.0, currency: "chaos".into() })
        );
        assert_eq!(market.item.base.rarity.as_deref(), Some("Rare"));
        assert_eq!(market.item.base.implicit_mods, vec!["+8% to Chaos Resistance"]);
        assert_eq!(market.item.rune_mods, vec!["+10% to Fire Resistance"]);
        assert!(market.item.base.explicit_mods.contains(&"+16% to all Elemental Resistances".to_string()));

        let unpriced = &items[1];
        assert_eq!(unpriced.kind, ListingKind::Public);
        assert_eq!(unpriced.price, None);
        assert_eq!(unpriced.item.base.tab_name, "Q1");

        let priced_public = &items[2];
        assert_eq!(priced_public.kind, ListingKind::Public);
        assert_eq!(priced_public.price.as_ref().unwrap().amount, 1.5);
        assert_eq!(priced_public.price.as_ref().unwrap().price_type.as_deref(), Some("~price"));
        assert_eq!(priced_public.item.base.explicit_mods, vec!["+20% to Cold Resistance"]);
        assert_eq!(priced_public.item.tier_source, "none"); // magic, no tiers
    }

    #[test]
    fn api_tiers_and_tier_score_rule() {
        let items = fetch_items();
        let rare = &items[0].item;
        assert_eq!(rare.tier_source, "api");
        // S1 + P2 count, S3 doesn't; the implicit (no tier) never counts
        assert_eq!(rare.base.tier_score, 2);
        let tiers: Vec<Option<i32>> = rare.base.mod_tiers.iter().map(|m| m.tier).collect();
        assert_eq!(tiers, vec![Some(1), Some(2), Some(3)], "sorted best first like PoE1");
        let life = rare.base.mod_tiers.iter().find(|m| m.mod_text == "+120 to maximum Life").unwrap();
        assert_eq!((life.min, life.max), (Some(110), Some(124)));
        assert_eq!(life.stat_id.as_deref(), Some("explicit.stat_3299347043"));
        assert_eq!(life.mod_group.as_deref(), Some("Prime"));

        // Unique without tiers: no fallback analysis, score 0
        let unique = &items[1].item;
        assert_eq!(unique.tier_source, "none");
        assert_eq!(unique.base.tier_score, 0);
        assert!(unique.base.mod_tiers.is_empty());
    }

    #[test]
    fn best_tier_wins_when_several_mods_feed_one_line() {
        let v: Value = serde_json::from_str(r#"{"description":"+30 to maximum [Life]",
            "mods":[{"tier":"P4","magnitudes":[{"min":"10","max":"19"}]},
                    {"tier":"P2","magnitudes":[{"min":"20","max":"29"}]}]}"#).unwrap();
        let m = parse_mod_entry(&v).unwrap();
        assert_eq!(m.tier, Some(2));
        assert_eq!(m.range, Some((20.0, 29.0)));
    }

    #[test]
    fn display_range_only_when_value_inside_integer_range() {
        assert_eq!(display_range("+25 to Strength", Some((25.0, 27.0))), (Some(25), Some(27)));
        // internal units (e.g. per-minute) don't match the displayed value
        assert_eq!(display_range("Regenerate 1.5% of Life per second", Some((60.0, 90.0))), (None, None));
        assert_eq!(display_range("+1.5 to x", Some((1.2, 1.8))), (None, None));
        assert_eq!(display_range("x", None), (None, None));
    }

    #[test]
    fn listing_kind_classification() {
        let j = |s: &str| serde_json::from_str::<Value>(s).unwrap();
        assert_eq!(classify_listing(&j(r#"{"method":"psapi","fee":2772}"#)), ListingKind::Market);
        assert_eq!(classify_listing(&j(r#"{"method":"psapi","fee":0}"#)), ListingKind::Market);
        assert_eq!(classify_listing(&j(r#"{"method":"psapi","price":null}"#)), ListingKind::Public);
        assert_eq!(classify_listing(&j(r#"{"method":"psapi","fee":null}"#)), ListingKind::Public);
        assert_eq!(classify_listing(&Value::Null), ListingKind::Public);
        assert_eq!(serde_json::to_string(&ListingKind::Market).unwrap(), "\"market\"");
    }

    #[test]
    fn extended_tier_fallback_for_string_mods() {
        let v: Value = serde_json::from_str(r#"{"rarity":"Rare","name":"X","typeLine":"Gold Ring","baseType":"Gold Ring",
            "identified":true,"explicitMods":["+10 to Strength","+60 to maximum Life"],
            "extended":{"mods":{"explicit":[{"name":"a","tier":"P1"},{"name":"b","tier":"S5"}]},
                        "hashes":{"explicit":[["explicit.stat_1",[1]],["explicit.stat_2",[0]]]}}}"#).unwrap();
        let item = parse_item(&v, "id1", "T");
        assert_eq!(item.tier_source, "api");
        // display order: Strength -> mods[1] (S5), Life -> mods[0] (P1)
        let str_tier = item.base.mod_tiers.iter().find(|m| m.mod_text.contains("Strength")).unwrap().tier;
        let life_tier = item.base.mod_tiers.iter().find(|m| m.mod_text.contains("Life")).unwrap().tier;
        assert_eq!((str_tier, life_tier), (Some(5), Some(1)));
        assert_eq!(item.base.tier_score, 1);
        assert_eq!(item.base.id, "id1");
    }

    #[test]
    fn history_parses_string_and_object_mods_newest_first() {
        let body: Value = serde_json::from_str(r#"{"result":[
          {"time":"2026-11-27T10:00:00+00:00","item_id":"old1",
           "item":{"rarity":"Rare","name":"Old","typeLine":"Gold Ring","baseType":"Gold Ring","ilvl":80,
                   "identified":true,"explicitMods":["+20 to [Strength|Strength]","+30% to [Resistances|Fire Resistance]"]},
           "price":{"amount":3,"currency":"chaos"}},
          {"time":"2026-11-28T00:17:48+00:00","item_id":"new1",
           "item":{"rarity":"Rare","name":"New","typeLine":"Ornate Belt","baseType":"Ornate Belt","ilvl":82,
                   "identified":true,"explicitMods":[{"description":"+90 to maximum [Life]","hash":"stat.explicit.stat_3299347043"}]},
           "price":{"amount":1,"currency":"divine"}},
          {"time":"2026-11-28T01:00:00+00:00","item_id":"bad"}
        ]}"#).unwrap();
        let sold = parse_history_response(&body);
        assert_eq!(sold.len(), 2, "entry without item skipped");
        assert_eq!(sold[0].item.base.name, "New");
        assert_eq!(sold[0].item.base.id, "new1", "item_id used when item has no id");
        assert_eq!(sold[0].price.as_ref().unwrap().currency, "divine");
        assert_eq!(sold[0].item.base.explicit_mods, vec!["+90 to maximum Life"]);
        assert_eq!(sold[1].item.base.explicit_mods, vec!["+20 to Strength", "+30% to Fire Resistance"]);
        // No API tiers on history items -> text-based analysis for rares
        for s in &sold {
            assert_eq!(s.item.tier_source, "text");
            assert_eq!(s.item.base.mod_tiers.len(), s.item.base.explicit_mods.len());
        }
        // bare array also accepted
        let arr: Value = serde_json::from_str(r#"[{"time":"2026-11-28T00:00:00Z","item":{"typeLine":"Gold Ring"},"price":null}]"#).unwrap();
        let sold = parse_history_response(&arr);
        assert_eq!(sold.len(), 1);
        assert!(sold[0].price.is_none());
    }

    #[test]
    fn partition_splits_rarity_then_ilvl_halves_then_category() {
        let root = Partition::default();
        let rar = root.split();
        assert_eq!(rar.len(), RARITIES.len());
        assert!(rar.iter().all(|p| p.rarity.is_some() && p.category.is_none() && p.ilvl.is_none()));

        // rarity -> 1-74 / 75-100, then halves
        let magic = rar.iter().find(|p| p.rarity.as_deref() == Some("magic")).unwrap();
        let il: Vec<_> = magic.split().iter().map(|p| p.ilvl.unwrap()).collect();
        assert_eq!(il, vec![(1, 74), (75, 100)]);
        let p = Partition { ilvl: Some((75, 100)), ..magic.clone() };
        let il: Vec<_> = p.split().iter().map(|p| p.ilvl.unwrap()).collect();
        assert_eq!(il, vec![(75, 87), (88, 100)]);
        assert!(p.split().iter().all(|c| c.rarity.as_deref() == Some("magic")));
        let p = Partition { ilvl: Some((80, 81)), ..magic.clone() };
        let il: Vec<_> = p.split().iter().map(|p| p.ilvl.unwrap()).collect();
        assert_eq!(il, vec![(80, 80), (81, 81)]);

        // single item level -> top categories (rarity + ilvl kept) -> subcategories -> end
        let single = Partition { ilvl: Some((82, 82)), ..magic.clone() };
        let tops = single.split();
        assert_eq!(tops.len(), POE2_TOP_CATEGORIES.len());
        let weapon = tops.iter().find(|p| p.category.as_deref() == Some("weapon")).unwrap();
        assert_eq!(weapon.ilvl, Some((82, 82)));
        let subs = weapon.split();
        assert!(subs.iter().any(|p| p.category.as_deref() == Some("weapon.wand")));
        assert!(subs.iter().all(|p| p.rarity.as_deref() == Some("magic") && p.ilvl == Some((82, 82))));
        assert!(subs[0].split().is_empty());
        let jewel = Partition { category: Some("jewel".into()), ..single.clone() };
        assert!(jewel.split().is_empty(), "no subcategories -> can't split");

        // no-rarity catch-all: category only -> subcategories
        let nr = Partition::no_rarity_partitions();
        assert!(nr.iter().all(|p| p.rarity.is_none() && p.ilvl.is_none()));
        let currency = nr.iter().find(|p| p.category.as_deref() == Some("currency")).unwrap();
        assert!(currency.split().iter().any(|p| p.category.as_deref() == Some("currency.rune")));
        assert!(Partition { category: Some("currency.rune".into()), ..Default::default() }.split().is_empty());
    }

    #[test]
    fn hybrid_mod_counts_once_in_tier_score() {
        // Shapes from real PoE2 listings (Nov 2026): Cerberus' (T1 hybrid) feeds
        // two stat lines; Predator's (T1 hybrid) the same; the resistance is a
        // separate T2 suffix. A line fed by two mods counts both mods.
        let helm: Value = serde_json::from_str(r#"{
            "id":"h1","rarity":"Magic","typeLine":"Cerberus' Champion Helm","baseType":"Champion Helm","ilvl":80,"identified":true,
            "explicitMods":[
              {"description":"42% increased [Armour|Armour] and [Evasion|Evasion]","hash":"stat.a","mods":[{"name":"Cerberus'","tier":"P1","magnitudes":[{"min":39,"max":42}]}]},
              {"description":"+35 to maximum Mana","hash":"stat.b","mods":[{"name":"Cerberus'","tier":"P1","magnitudes":[{"min":33,"max":39}]}]}
            ]}"#).unwrap();
        assert_eq!(parse_item(&helm, "x", "Tab").base.tier_score, 1, "one hybrid mod = 1");

        let gloves: Value = serde_json::from_str(r#"{
            "id":"g1","rarity":"Rare","typeLine":"Commander Gauntlets","ilvl":80,"identified":true,
            "explicitMods":[
              {"description":"39% increased Armour and Evasion","mods":[{"name":"Predator's","tier":"P1"}]},
              {"description":"+45 to maximum Life","mods":[{"name":"Predator's","tier":"P1"}]},
              {"description":"+38% to Lightning Resistance","mods":[{"name":"of the Lightning","tier":"S2"}]}
            ]}"#).unwrap();
        let g = parse_item(&gloves, "x", "Tab");
        assert_eq!(g.base.tier_score, 2);
        assert_eq!(g.base.mod_tiers.len(), 3, "still one row per displayed line");

        let stacked: Value = serde_json::from_str(r#"{
            "id":"s1","rarity":"Rare","typeLine":"X","ilvl":80,"identified":true,
            "explicitMods":[
              {"description":"+150 to maximum Life","mods":[{"name":"Virile","tier":"P1"},{"name":"Predator's","tier":"P2"}]}
            ]}"#).unwrap();
        assert_eq!(parse_item(&stacked, "x", "Tab").base.tier_score, 2, "two mods on one line");
    }

    #[test]
    fn partial_cache_is_resumed_only_when_recent_and_still_listed() {
        let items = fetch_items();
        assert_eq!(items[0].listing_id, "aaa111", "listing id = fetch result id");
        let now = chrono::DateTime::parse_from_rfc3339("2026-11-30T12:00:00+00:00").unwrap().with_timezone(&chrono::Utc);
        let mut cache = Poe2ListingsCache {
            league: "Standard".into(),
            scanned_at: "2026-11-30T11:30:00+00:00".into(),
            total: 3,
            truncated: true,
            items,
            partitions: vec![],
            partial: true,
        };
        // bbb222 was delisted since (not found by this scan's searches)
        let seen: std::collections::HashSet<String> = ["aaa111", "ccc333", "new999"].iter().map(|s| s.to_string()).collect();
        let (kept, ids) = resumable_items(Some(&cache), &seen, now);
        assert_eq!(kept.len(), 2);
        assert!(ids.contains("aaa111") && ids.contains("ccc333") && !ids.contains("bbb222"));

        // Too old -> nothing resumed
        let later = now + chrono::Duration::seconds(RESUME_MAX_AGE_SECS + 1800);
        assert!(resumable_items(Some(&cache), &seen, later).0.is_empty());
        // Complete caches are never resumed (details re-fetched)
        cache.partial = false;
        assert!(resumable_items(Some(&cache), &seen, now).0.is_empty());
        assert!(resumable_items(None, &seen, now).0.is_empty());
        // Pre-Nov-30 items without a listing id can't be resumed
        cache.partial = true;
        for it in &mut cache.items { it.listing_id.clear(); }
        assert!(resumable_items(Some(&cache), &seen, now).0.is_empty());
    }

    #[test]
    fn partition_body_adds_type_filters() {
        let p = Partition { category: Some("armour.focus".into()), rarity: Some("rare".into()), ilvl: Some((75, 79)) };
        let b = build_partition_body("Name#1234", &p);
        let tf = &b["query"]["filters"]["type_filters"]["filters"];
        assert_eq!(tf["category"]["option"], "armour.focus");
        assert_eq!(tf["rarity"]["option"], "rare");
        assert_eq!(tf["ilvl"]["min"], 75);
        assert_eq!(b["query"]["filters"]["trade_filters"]["filters"]["account"]["input"], "Name#1234");
        assert!(build_partition_body("A#1", &Partition::default())["query"]["filters"].get("type_filters").is_none());
    }

    #[test]
    fn search_body_matches_verified_shape() {
        let body = build_search_body("Someone#1234");
        assert_eq!(body["query"]["status"]["option"], "any");
        assert_eq!(body["query"]["filters"]["trade_filters"]["filters"]["account"]["input"], "Someone#1234");
        assert_eq!(body["query"]["filters"]["trade_filters"]["filters"]["sale_type"]["option"], "any");
        assert_eq!(body["sort"]["indexed"], "desc");
    }

    fn temp_dir(name: &str) -> PathBuf {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("agora_poe2_listings_test_{}_{}_{}", name, std::process::id(), n));
        let _ = std::fs::remove_dir_all(&dir);
        dir // write_atomic creates it
    }

    #[test]
    fn listings_cache_round_trip() {
        let dir = temp_dir("listings");
        let cache = Poe2ListingsCache {
            league: "Rise of the Abyssal".into(),
            scanned_at: "2026-11-29T12:00:00+00:00".into(),
            total: 3,
            truncated: false,
            items: fetch_items(),
            partitions: vec![
                Partition { category: Some("armour.helmet".into()), ..Default::default() },
                Partition { category: Some("weapon.bow".into()), rarity: Some("rare".into()), ilvl: Some((82, 100)) },
            ],
            partial: false,
        };
        save_listings_cache_in(&dir, &cache).unwrap();
        assert!(dir.join("Poe2Listings_Rise_of_the_Abyssal.json").exists());

        let loaded = load_listings_cache_in(&dir, "rise of the abyssal").expect("case-insensitive league");
        assert_eq!(loaded.items.len(), 3);
        assert_eq!(loaded.items[0].kind, ListingKind::Market);
        assert_eq!(loaded.items[0].item.base.tier_score, 2);
        assert_eq!(loaded.items[0].item.base.mod_tiers.len(), 3);
        assert_eq!(loaded.items[1].price, None);
        assert_eq!(loaded.items[0].item.rune_mods, cache.items[0].item.rune_mods);
        assert_eq!(loaded.partitions, cache.partitions, "remembered partitions round-trip");

        // Flattened JSON: StashItem fields at the top level (frontend reuses StashItem)
        let json = serde_json::to_value(&loaded.items[0]).unwrap();
        assert_eq!(json["tab_name"], "11");
        assert_eq!(json["kind"], "market");
        assert_eq!(json["price"]["type"], "~b/o");

        assert!(load_listings_cache_in(&dir, "Standard").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn history_cache_round_trip_and_freshness() {
        let dir = temp_dir("history");
        let now = chrono::Utc::now();
        let cache = Poe2SoldHistoryCache {
            league: "Standard".into(),
            fetched_at: now.to_rfc3339(),
            items: Vec::new(),
            from_cache: true,
        };
        save_history_cache_in(&dir, &cache).unwrap();
        let loaded = load_history_cache_in(&dir, "Standard").unwrap();
        assert!(!loaded.from_cache, "from_cache is never persisted as true");
        assert_eq!(loaded.fetched_at, cache.fetched_at);
        assert!(load_history_cache_in(&dir, "Hardcore").is_none());

        assert!(is_fresh(&loaded.fetched_at, now + chrono::Duration::seconds(599), HISTORY_CACHE_TTL_SECS));
        assert!(!is_fresh(&loaded.fetched_at, now + chrono::Duration::seconds(600), HISTORY_CACHE_TTL_SECS));
        assert!(!is_fresh("garbage", now, HISTORY_CACHE_TTL_SECS));

        // Corrupt cache file is ignored, not a panic
        std::fs::write(history_path(&dir, "Standard"), "{ nope").unwrap();
        assert!(load_history_cache_in(&dir, "Standard").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn old_cache_without_partitions_still_loads() {
        let json = r#"{"league":"Standard","scanned_at":"2026-11-29T12:00:00+00:00","total":0,"items":[]}"#;
        let c: Poe2ListingsCache = serde_json::from_str(json).unwrap();
        assert!(c.partitions.is_empty());
        // Partition fields are all optional on disk
        let p: Partition = serde_json::from_str(r#"{"category":"map.waystone"}"#).unwrap();
        assert_eq!(p, Partition { category: Some("map.waystone".into()), ..Default::default() });
    }

    #[test]
    fn seed_partitions_prefers_memory_and_drops_root() {
        let root = Partition::default();
        let helmet = Partition { category: Some("armour.helmet".into()), ..Default::default() };
        let (seeds, from_memory) = seed_partitions(&root, &[root.clone(), helmet.clone(), helmet.clone()]);
        assert!(from_memory);
        assert_eq!(seeds, vec![helmet]);
        // Nothing remembered (or only the root) -> normal split
        let (seeds, from_memory) = seed_partitions(&root, &[root.clone()]);
        assert!(!from_memory);
        assert_eq!(seeds, root.split());
    }

    #[test]
    fn fallback_only_when_listings_are_missing() {
        assert!(!needs_fallback(447, 0, 447));
        assert!(needs_fallback(440, 0, 447));
        // gap explained by unsplittable leaves -> no fallback
        assert!(!needs_fallback(440, 7, 447));
        assert!(!needs_fallback(450, 0, 447), "delistings between searches");
    }

    fn rb(window: u32, usable: u32, available: u32, secs: u64) -> rate_limit_service::RuleBudget {
        rate_limit_service::RuleBudget { window_secs: window, max_hits: 0, usable, available, secs_until_enough: secs }
    }

    #[test]
    fn scan_estimate_and_budget_refusal() {
        let p = Partition { category: Some("gem".into()), ..Default::default() };
        assert_eq!(estimate_searches(&[]), 21);
        assert_eq!(estimate_searches(&[p.clone(), p]), 3);

        // Windows <= the scan's max wait (10/60/300 s) are ignored even when
        // short of room: the scan paces itself through them
        assert_eq!(budget_refusal(13, &[rb(10, 3, 0, 9), rb(60, 9, 0, 50), rb(300, 18, 0, 290)]), None);
        // 6 h rule short of room -> refused with minutes from secs_until_enough
        let msg = budget_refusal(13, &[rb(300, 18, 18, 0), rb(21600, 360, 5, 130)]).expect("refused");
        assert!(msg.contains("about 13 trade searches"), "{}", msg);
        assert!(msg.contains("only 5 are available"), "{}", msg);
        assert!(msg.contains("about 3 min"), "{}", msg);
        assert_eq!(budget_refusal(13, &[rb(21600, 360, 13, 0)]), None);
        // Estimate above a rule's usable count: needs the whole usable count only
        assert_eq!(budget_refusal(21, &[rb(21600, 18, 18, 0)]), None);
        assert!(budget_refusal(21, &[rb(21600, 18, 17, 20)]).is_some());
        // No knowledge (fresh install) -> no refusal
        assert_eq!(budget_refusal(21, &[]), None);
    }

    #[test]
    fn league_slug_is_file_safe() {
        assert_eq!(league_slug("Standard"), "Standard");
        assert_eq!(league_slug("HC Rise of the Abyssal"), "HC_Rise_of_the_Abyssal");
        assert_eq!(league_slug("a/b\\c:d"), "a_b_c_d");
        assert_eq!(league_slug(""), "_");
    }

    #[test]
    fn api_error_message_extracts_message() {
        assert_eq!(api_error_message(r#"{"error":{"code":2,"message":"Invalid query"}}"#), "Invalid query");
        assert_eq!(api_error_message("plain"), "plain");
    }
}
