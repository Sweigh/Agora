// Trade API service - builds and sends search requests to PoE Trade API
// Ports JsonDataTwo.cs and NetService.cs logic

use regex::Regex;
use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};
use std::sync::Mutex;
use std::time::Instant;

use crate::parser::ItemData;
use crate::parser::item_modifier::{ItemModifier, ModKind};
use crate::services::filter_service::FilterData;
use super::rate_limit_service;

/// Cached copy of the last TradeRequest built by search_trade.
/// Used by search_for_purchase to make a seller-specific search with the same filters.
/// Last search's request JSON (as sent) + is_poe2: the purchase flow's targeted
/// search reuses it. JSON rather than TradeRequest so saved / imported queries
/// (sent as-is) work too.
static LAST_TRADE_REQUEST: Lazy<Mutex<Option<(serde_json::Value, bool)>>> = Lazy::new(|| Mutex::new(None));

/// Newest search ticket the page has issued (`supersede_searches`). A search
/// sent with an older ticket is for an item the user has moved on from: it
/// gives up while it waits in the rate limiter instead of being sent.
static LATEST_SEARCH_TICKET: AtomicU64 = AtomicU64::new(0);

/// Error of a search given up because a newer lookup replaced it
pub const SEARCH_SUPERSEDED: &str = "Search replaced by a newer lookup";

/// The page invalidated its trade requests (new item, Clear, league change):
/// searches with an older ticket give up. `fetch_max`, so the order in which
/// concurrent IPC calls arrive doesn't matter.
pub fn supersede_searches(ticket: u64) {
    LATEST_SEARCH_TICKET.fetch_max(ticket, AtomicOrdering::SeqCst);
}

fn is_superseded(ticket: u64) -> bool {
    LATEST_SEARCH_TICKET.load(AtomicOrdering::SeqCst) > ticket
}

/// Options of a search from the Trade tab (`send_search_json_with`)
#[derive(Debug, Clone, Copy, Default)]
pub struct SearchOptions {
    /// The page's trade ticket when the search started (see `supersede_searches`)
    pub ticket: Option<u64>,
    /// Quick price check: an identical search (same request, game and league)
    /// answered this recently is reused instead of searching again
    pub reuse_within: Option<std::time::Duration>,
    /// Started by a hotkey (quick price check), not by a click on Search /
    /// Search again / Run: a repeat waits longer each time (`repeat_wait`)
    pub accidental: bool,
}

/// How long a quick price check reuses an identical search's result. The
/// listings themselves are fetched fresh (current prices; sold ones come back
/// empty), only the list of matching ids is this old at most.
pub const QUICK_CHECK_REUSE: std::time::Duration = std::time::Duration::from_secs(180);

/// Recently answered searches, newest last (`RECENT_SEARCH_LIMIT`)
static RECENT_SEARCHES: Lazy<Mutex<VecDeque<RecentSearch>>> = Lazy::new(|| Mutex::new(VecDeque::new()));
const RECENT_SEARCH_LIMIT: usize = 20;

#[derive(Debug, Clone)]
struct RecentSearch {
    key: String,
    at: Instant,
    result: SearchResult,
}

/// When each search (by `recent_search_key`) was sent, for `repeat_wait`
static SEARCH_SENDS: Lazy<Mutex<std::collections::HashMap<String, Vec<Instant>>>> =
    Lazy::new(|| Mutex::new(std::collections::HashMap::new()));

/// How often a search the user starts on purpose may repeat (`repeat_wait`)
const DELIBERATE_REPEAT_GAP: std::time::Duration = std::time::Duration::from_secs(30);

/// How far back identical sends are counted
const REPEAT_WINDOW: std::time::Duration = std::time::Duration::from_secs(600);

/// GGG blocks an IP for 10 minutes (429, code 3, Retry-After 600, and NO
/// X-Rate-Limit headers) when the same request is sent again and again, while
/// every published rule still has room (Dec 5 2026, twice in one day: the same
/// fetch 13 times in 14 s; the same search three times in seven minutes, the
/// last 92 s after the one before, with GGG's own counters at 2/5, 4/15, 8/30;
/// six DIFFERENT searches in 30 s earlier that day went through; both repeats
/// that day came from the quick check hotkey).
///
/// A search the user started on purpose (Search, Search again, a saved
/// search's Run: `accidental` false) may repeat every `DELIBERATE_REPEAT_GAP`
/// (30 s): high-turnover items need frequent refreshes (user's decision, Dec 5
/// 2026, knowing GGG's threshold is unknown). A repeat from a hotkey (quick
/// check pressed again on the same item, or on an item checked a few minutes
/// ago) waits longer each time within `REPEAT_WINDOW`: 1 min after the first
/// send, 2 after the second, 4, then 5. Sends of either kind count.
/// Returns how long it must still wait (None = it can go). Pure.
fn repeat_wait(sends: &[Instant], now: Instant, accidental: bool) -> Option<std::time::Duration> {
    let recent: Vec<&Instant> = sends.iter().filter(|t| now.saturating_duration_since(**t) < REPEAT_WINDOW).collect();
    let last = **recent.iter().max()?;
    let gap = if accidental {
        std::time::Duration::from_secs((60u64 << (recent.len() - 1).min(3)).min(300))
    } else {
        DELIBERATE_REPEAT_GAP
    };
    let since = now.saturating_duration_since(last);
    (since < gap).then(|| gap - since)
}

/// Identity of a search for reuse: game, league and the exact request JSON
fn recent_search_key(request_json: &serde_json::Value, is_poe2: bool, league: &str) -> String {
    format!("{}|{}|{}", if is_poe2 { 2 } else { 1 }, league, request_json)
}

/// The newest entry for `key` answered within `within` of `now`. Pure.
fn find_recent(entries: &VecDeque<RecentSearch>, key: &str, now: Instant, within: std::time::Duration) -> Option<SearchResult> {
    entries
        .iter()
        .rev()
        .find(|e| e.key == key && now.saturating_duration_since(e.at) <= within)
        .map(|e| e.result.clone())
}

/// Add an answer, replacing an older one for the same key, keeping `limit`. Pure.
fn remember_recent(entries: &mut VecDeque<RecentSearch>, entry: RecentSearch, limit: usize) {
    entries.retain(|e| e.key != entry.key);
    entries.push_back(entry);
    while entries.len() > limit {
        entries.pop_front();
    }
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Get the log file path in AppData
fn get_log_path() -> PathBuf {
    let appdata = dirs::data_dir().unwrap_or_else(|| PathBuf::from("."));
    appdata.join("Agora").join("api_trade_log.txt")
}

/// Write a line to the API log file
fn log_to_file(message: &str) {
    // Unit tests build real trade requests; keep them out of the user's AppData log.
    if cfg!(test) {
        return;
    }
    let path = get_log_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&path) {
        let timestamp = chrono::Local::now().format("%Y-%m-%d %H:%M:%S%.3f");
        let _ = writeln!(file, "[{}] {}", timestamp, message);
    }
}

/// Write a separator at the start of a new search (rolling log — no longer truncates).
/// If the file exceeds 1MB, truncate it first to prevent unbounded growth.
fn clear_log() {
    if cfg!(test) {
        return;
    }
    let path = get_log_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    // Cap file size at 1MB — truncate if exceeded
    if let Ok(meta) = std::fs::metadata(&path) {
        if meta.len() > 1_048_576 {
            let _ = File::create(&path);
        }
    }
    // Append a separator instead of truncating
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&path) {
        let timestamp = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
        let _ = writeln!(file, "\n================================================================================");
        let _ = writeln!(file, "=== NEW SEARCH === {}", timestamp);
        let _ = writeln!(file, "================================================================================");
    }
}

/// Regex to match decimal numbers for normalization (includes optional sign)
static DECIMAL_PATTERN: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"[+-]?\d+(?:\.\d+)?").unwrap()
});

/// Regex to match ONLY digit sequences (NOT including preceding signs)
/// Used for HashMap key normalization. Matches digit sequences only; signs (+/-)
/// are stripped separately in normalize_mod_to_lookup_key() after replacement.
static DIGITS_ONLY_PATTERN: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"\d+(?:\.\d+)?").unwrap()
});

/// Regex to find # placeholders in filter text
static HASH_PATTERN: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"#").unwrap()
});

/// Regex to strip inline tier ranges: "10(9-10)" → "10"
/// Matches: number followed by (min-max) or (value)
static TIER_RANGE_PATTERN: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(\d+(?:\.\d+)?)\s*\([\d.]+\s*[-–—]\s*[\d.]+\)").unwrap()
});

/// Regex to strip single-value tier: "10(10)" → "10"
static TIER_SINGLE_PATTERN: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(\d+(?:\.\d+)?)\s*\([\d.]+\)").unwrap()
});

/// Regex to strip inline parenthetical annotations from clipboard text.
/// E.g., "(Animated Weapons-Summoned Spectral Wolves)" in unique variant mods.
/// Used as a fallback when normal matching fails — safe because known markers
/// like (crafted), (implicit) are already stripped by AffixFlag::parse().
static INLINE_PAREN_PATTERN: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"\s*\([^)]+\)").unwrap()
});

/// Regex to normalize option text for comparison: replaces digit sequences (with optional %) to "#"
static OPTION_TEXT_DIGITS: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"\d+(\.\d+)?%?").unwrap()
});

// ============================================================================
// MOD TEXT NORMALIZATION
// ============================================================================
// PoE uses the same stat ID for opposite modifier variants (increased/reduced,
// more/less). The filter database may store either form. When a lookup fails,
// we try swapping antonyms to find a match in the opposite direction.
// ============================================================================

/// Generate an alternate lookup key by swapping antonym pairs.
/// PoE uses the same stat ID for both directions (increased/reduced, more/less).
/// The filter DB may store either form. Returns None if no swap applies.
pub(crate) fn swap_mod_antonyms(text: &str) -> Option<String> {
    // Whole-word matching only: a plain substring replace turned "against" into
    // "alosest" (gain→lose) and "unless" into "unmore" (less→more).
    static ANTONYM_PAIRS: Lazy<Vec<(Regex, &'static str)>> = Lazy::new(|| {
        [
            ("increased", "reduced"),
            ("reduced", "increased"),
            ("more", "less"),
            ("less", "more"),
            ("decreased", "increased"),
            ("lose", "gain"),
            ("gain", "lose"),
        ]
        .iter()
        .map(|(from, to)| (Regex::new(&format!(r"\b{}\b", from)).unwrap(), *to))
        .collect()
    });
    for (from, to) in ANTONYM_PAIRS.iter() {
        if from.is_match(text) {
            return Some(from.replacen(text, 1, *to).into_owned());
        }
    }
    None
}

/// Generate an alternate lookup key by swapping plural↔singular forms of
/// nouns that follow the `#` placeholder.
///
/// PoE uses the same stat ID for both singular and plural forms. When the
/// item value is > 1 the game shows plural text, but the filter DB may
/// store either form. Returns None if no swap applies.
pub(crate) fn swap_plural_singular(text: &str) -> Option<String> {
    // Pairs: (plural, singular) — all lowercase since lookup keys are lowercased.
    // Only match words immediately following # to avoid false positives.
    static PLURAL_PAIRS: &[(&str, &str)] = &[
        ("# charges", "# charge"),
        ("# seconds", "# second"),
        ("# metres", "# metre"),
        ("# stacks", "# stack"),
        ("# remnants", "# remnant"),
        ("# times", "# time"),
        ("# targets", "# target"),
        ("# souls", "# soul"),
        ("# corpses", "# corpse"),
        ("# bolts", "# bolt"),
        // PoE2 tablets: the item says "7 uses remaining", the trade stat
        // "# use remaining". Last, since "# use" is also the start of "# used".
        ("# uses", "# use"),
    ];

    for (plural, singular) in PLURAL_PAIRS {
        if text.contains(plural) {
            return Some(text.replacen(plural, singular, 1));
        }
        if text.contains(singular) {
            return Some(text.replacen(singular, plural, 1));
        }
    }
    None
}

/// Normalize mod text into a HashMap lookup key.
///
/// Pipeline:
/// 1. Strip inline tier ranges: "10(9-10)%" → "10%"
/// 2. Replace digit sequences with #, then strip leading signs: "+40" → "#"
/// 3. Lowercase for case-insensitive matching
///
/// Note: Antonym swapping (increased↔reduced, more↔less) is NOT done here.
/// It's handled as a retry in lookup functions via swap_mod_antonyms().
pub(crate) fn normalize_mod_to_lookup_key(mod_text: &str) -> String {
    // Step 0: Normalize Unicode characters to ASCII equivalents
    let text = normalize_unicode(mod_text);

    // Step 1: Strip inline tier ranges
    let stripped = TIER_RANGE_PATTERN.replace_all(&text, "$1");
    let stripped = TIER_SINGLE_PATTERN.replace_all(&stripped, "$1");

    // Step 2: Replace digit sequences with #
    let with_hashes = DIGITS_ONLY_PATTERN.replace_all(&stripped, "#");

    // Step 2b: Strip signs (+/-) before # — PoE uses the same stat ID for both
    // positive and negative values. Filter DB uses "+#" canonically, but clipboard
    // may show "-4" (normalized to "-#"). Stripping signs ensures both sides match.
    let with_hashes = with_hashes.replace("+#", "#").replace("-#", "#");

    // Step 3: Lowercase
    with_hashes.to_lowercase()
}

/// Normalize Unicode characters to ASCII equivalents for matching.
/// Both clipboard text and filter DB text may use different Unicode variants
/// (e.g., fancy quotes, em-dashes). This ensures consistent comparison.
fn normalize_unicode(text: &str) -> String {
    text.replace('\u{2019}', "'")   // Right single quotation mark → apostrophe
        .replace('\u{2018}', "'")   // Left single quotation mark → apostrophe
        .replace('\u{201C}', "\"")  // Left double quotation mark → quote
        .replace('\u{201D}', "\"")  // Right double quotation mark → quote
        .replace('\u{2014}', "-")   // Em dash → hyphen
        .replace('\u{2013}', "-")   // En dash → hyphen
        .replace('\u{00A0}', " ")   // Non-breaking space → space
}

/// Fallback for the PoE "an additional" convention (both directions).
/// Forward: clipboard "# additional Xs" → DB "an additional X" (value>1, number+plural vs article+singular).
/// Reverse: clipboard "an additional X" → DB "# additional Xs" (value=1, article+singular vs placeholder+plural).
fn try_article_number_fallback(
    lookup_key: &str,
    is_poe2: bool,
) -> Vec<crate::services::filter_service::FilterLookupEntry> {
    // Forward direction: clipboard "# additional Xs" → DB "an additional X"
    if lookup_key.contains("# additional ") {
        let base = lookup_key.replace("# additional ", "an additional ");

        // Try direct lookup with article replacement (works if noun is already singular)
        let candidates = crate::services::filter_service::lookup_by_normalized_text(&base, is_poe2);
        if !candidates.is_empty() {
            return candidates;
        }

        // Try singularizing words after "an additional" — handles both
        // 1-word nouns ("projectiles"→"projectile") and
        // 2-word nouns ("power charges"→"power charge")
        if let Some(pos) = base.find("an additional ") {
            let start = pos + "an additional ".len();
            let rest = &base[start..];
            let words: Vec<&str> = rest.split_whitespace().collect();

            // Try singularizing 1st word (e.g., "projectiles" → "projectile")
            if !words.is_empty() && words[0].ends_with('s') && words[0].len() > 2 {
                let singular = &words[0][..words[0].len() - 1];
                let new_rest = std::iter::once(singular)
                    .chain(words[1..].iter().copied())
                    .collect::<Vec<&str>>()
                    .join(" ");
                let attempt = format!("{}{}", &base[..start], new_rest);
                let candidates = crate::services::filter_service::lookup_by_normalized_text(&attempt, is_poe2);
                if !candidates.is_empty() {
                    return candidates;
                }
            }

            // Try singularizing 2nd word (e.g., "power charges" → "power charge")
            if words.len() >= 2 && words[1].ends_with('s') && words[1].len() > 2 {
                let singular = &words[1][..words[1].len() - 1];
                let new_rest = std::iter::once(words[0])
                    .chain(std::iter::once(singular))
                    .chain(words[2..].iter().copied())
                    .collect::<Vec<&str>>()
                    .join(" ");
                let attempt = format!("{}{}", &base[..start], new_rest);
                let candidates = crate::services::filter_service::lookup_by_normalized_text(&attempt, is_poe2);
                if !candidates.is_empty() {
                    return candidates;
                }
            }
        }
    }

    // Reverse direction: clipboard has "an additional X" (value=1, article+singular),
    // but DB uses "# additional Xs" (placeholder+plural).
    if lookup_key.contains("an additional ") {
        let base = lookup_key.replace("an additional ", "# additional ");

        // Try direct lookup
        let candidates = crate::services::filter_service::lookup_by_normalized_text(&base, is_poe2);
        if !candidates.is_empty() {
            return candidates;
        }

        // Try pluralizing words after "# additional"
        if let Some(pos) = base.find("# additional ") {
            let start = pos + "# additional ".len();
            let rest = &base[start..];
            let words: Vec<&str> = rest.split_whitespace().collect();

            // Try pluralizing 1st word (e.g., "curse" → "curses")
            if !words.is_empty() && !words[0].ends_with('s') {
                let plural = format!("{}s", words[0]);
                let new_rest = std::iter::once(plural.as_str())
                    .chain(words[1..].iter().copied())
                    .collect::<Vec<&str>>()
                    .join(" ");
                let attempt = format!("{}{}", &base[..start], new_rest);
                let candidates = crate::services::filter_service::lookup_by_normalized_text(&attempt, is_poe2);
                if !candidates.is_empty() {
                    return candidates;
                }
            }

            // Try pluralizing 2nd word (for multi-word nouns)
            if words.len() >= 2 && !words[1].ends_with('s') {
                let plural = format!("{}s", words[1]);
                let new_rest = std::iter::once(words[0])
                    .chain(std::iter::once(plural.as_str()))
                    .chain(words[2..].iter().copied())
                    .collect::<Vec<&str>>()
                    .join(" ");
                let attempt = format!("{}{}", &base[..start], new_rest);
                let candidates = crate::services::filter_service::lookup_by_normalized_text(&attempt, is_poe2);
                if !candidates.is_empty() {
                    return candidates;
                }
            }
        }
    }

    vec![]
}

/// Fallback for the PoE "chance to" convention.
/// When a mod has 100% value, PoE omits the percentage prefix from the clipboard.
/// Five patterns:
/// 1. Prefix: "#% chance to X" → clipboard shows "X"
/// 1b. Prefix: "#% of X" → clipboard shows "X"
/// 1c. Reverse: clipboard has "#% chance to X" but DB has just "X"
/// 2. Infix: "Subject have a #% chance to X" → clipboard shows "Subject X"
/// 3. Infix (no article): "Subject have #% chance to X" → clipboard shows "Subject X"
fn try_chance_prefix_fallback(
    lookup_key: &str,
    is_poe2: bool,
) -> Vec<crate::services::filter_service::FilterLookupEntry> {
    // 1. Try prepending "#% chance to " (e.g., "Steal X on Hit" → "#% chance to Steal X on Hit")
    let prefixed = format!("#% chance to {}", lookup_key);
    let candidates = crate::services::filter_service::lookup_by_normalized_text(&prefixed, is_poe2);
    if !candidates.is_empty() {
        return candidates;
    }

    // 1b. Try prepending "#% of " (e.g., "Chaos Damage is taken..." → "#% of Chaos Damage is taken...")
    let prefixed_of = format!("#% of {}", lookup_key);
    let candidates = crate::services::filter_service::lookup_by_normalized_text(&prefixed_of, is_poe2);
    if !candidates.is_empty() {
        return candidates;
    }

    // 1c. Reverse: try stripping "#% chance to " prefix
    //     Some DB entries omit the chance prefix entirely
    if let Some(stripped) = lookup_key.strip_prefix("#% chance to ") {
        let candidates = crate::services::filter_service::lookup_by_normalized_text(stripped, is_poe2);
        if !candidates.is_empty() {
            return candidates;
        }
    }

    // 2. Try inserting "have a #% chance to " at each word boundary
    //    e.g., "summoned skeletons cover enemies..." → "summoned skeletons have a #% chance to cover enemies..."
    let words: Vec<&str> = lookup_key.split_whitespace().collect();
    for i in 1..words.len() {
        let subject = words[..i].join(" ");
        let action = words[i..].join(" ");
        let attempt = format!("{} have a #% chance to {}", subject, action);
        let candidates = crate::services::filter_service::lookup_by_normalized_text(&attempt, is_poe2);
        if !candidates.is_empty() {
            return candidates;
        }
    }

    // 3. Try inserting "have #% chance to " (without article "a") at each word boundary
    //    e.g., "melee hits which stun fortify" → "melee hits which stun have #% chance to fortify"
    for i in 1..words.len() {
        let subject = words[..i].join(" ");
        let action = words[i..].join(" ");
        let attempt = format!("{} have #% chance to {}", subject, action);
        let candidates = crate::services::filter_service::lookup_by_normalized_text(&attempt, is_poe2);
        if !candidates.is_empty() {
            return candidates;
        }
    }

    vec![]
}

/// Static text aliases: clipboard display text → filter DB text.
/// PoE sometimes shows shortened/different text on the clipboard compared to
/// the filter database entry for the same stat.
static TEXT_ALIASES: &[(&str, &str)] = &[
    ("no physical damage", "#% increased physical damage"),
    // Inextricable Fate — Grasping Vine mods
    ("you gain # grasping vines when you take a critical strike", "you gain a grasping vine when you take a critical strike"),
    ("nearby stationary enemies gain a grasping vine every # seconds", "nearby stationary enemies gain a grasping vine every second"),
    ("all damage inflicts poison against enemies affected by at least # grasping vines", "all damage inflicts poison against enemies affected by at least # grasping vine"),
    // Lightpoacher — Abyssal Socket (singular→plural, # not adjacent to socket)
    ("has # abyssal socket", "has # abyssal sockets"),
    // Cluster Jewel — Jewel Socket (singular→plural when count=1)
    ("# added passive skill is a jewel socket", "# added passive skills are jewel sockets"),
    // PoE2 belts: the game pluralises ("Has 2 Charm Slots"), the trade site's
    // stat is always singular ("Has # Charm Slot", implicit.stat_1416292992)
    ("has # charm slots", "has # charm slot"),
    ("# charm slots", "# charm slot"),
    // The Eternal Apple — prefix + wording difference (on losing → when you lose)
    ("trigger a socketed warcry skill on losing endurance charges, with a # second cooldown",
     "#% chance to trigger a socketed warcry skill when you lose endurance charges, with a # second cooldown"),
];

/// Fallback for known PoE text aliases where clipboard wording differs from
/// the filter DB entry for the same stat.
fn try_text_alias_fallback(
    lookup_key: &str,
    is_poe2: bool,
) -> Vec<crate::services::filter_service::FilterLookupEntry> {
    for (from, to) in TEXT_ALIASES {
        if lookup_key == *from {
            let candidates = crate::services::filter_service::lookup_by_normalized_text(to, is_poe2);
            if !candidates.is_empty() {
                return candidates;
            }
        }
    }
    // General singular / plural mismatch on the last word: the game writes the
    // count's plural ("Charm Slots", "Sockets") where the trade site's "#"
    // template has one form. Only tried after the exact and alias lookups failed.
    for variant in plural_variants(lookup_key) {
        let candidates = crate::services::filter_service::lookup_by_normalized_text(&variant, is_poe2);
        if !candidates.is_empty() {
            return candidates;
        }
    }
    vec![]
}

/// The key with its last word's plural "s" removed or added ("has # charm slots"
/// ↔ "has # charm slot"). Words ending in "ss" ("loss") are left alone.
fn plural_variants(key: &str) -> Vec<String> {
    let Some(last) = key.split_whitespace().last() else { return Vec::new() };
    if !last.chars().all(|c| c.is_ascii_alphabetic()) || last.len() < 3 {
        return Vec::new();
    }
    let stem = &key[..key.len() - last.len()];
    if last.ends_with("ss") {
        Vec::new()
    } else if let Some(singular) = last.strip_suffix('s') {
        vec![format!("{stem}{singular}")]
    } else {
        vec![format!("{stem}{last}s")]
    }
}

/// Fallback for flat-to-range damage values.
/// When min=max in a damage range, PoE shows "X Damage" but the DB has "# to # Damage".
fn try_flat_to_range_fallback(
    lookup_key: &str,
    is_poe2: bool,
) -> Vec<crate::services::filter_service::FilterLookupEntry> {
    static DAMAGE_TYPES: &[&str] = &[
        "# physical", "# fire", "# cold", "# lightning", "# chaos",
    ];
    for dt in DAMAGE_TYPES {
        if lookup_key.contains(dt) {
            let expanded = lookup_key.replacen(dt, &dt.replace("# ", "# to # "), 1);
            let candidates = crate::services::filter_service::lookup_by_normalized_text(&expanded, is_poe2);
            if !candidates.is_empty() {
                return candidates;
            }
        }
    }
    vec![]
}

// ============================================================================
// Trade Request Structures (matching PoE Trade API format)
// ============================================================================

/// Top-level trade request
#[derive(Debug, Clone, Serialize, Default)]
pub struct TradeRequest {
    pub query: TradeQuery,
    pub sort: TradeSort,
    /// Values from the data-driven filter UI (GGG's own filter ids). Not
    /// serialized directly: `to_json()` merges them over the typed filters.
    #[serde(skip)]
    pub selections: Option<FilterSelections>,
    /// Extra stat groups (Not / If / Count / Weighted Sum ...) from the stat
    /// group editor, appended after the item's own "and" group by `to_json()`.
    #[serde(skip)]
    pub extra_stat_groups: Vec<StatGroupInput>,
}

// ============================================================================
// Extra stat groups (in-game "Stat Filters" group types)
// ============================================================================

/// GGG's stat group types: and, not, if, count, weight (Weighted Sum),
/// weight2 (Weighted Sum v2). Anything else is dropped.
pub const STAT_GROUP_TYPES: &[&str] = &["and", "not", "if", "count", "weight", "weight2"];

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct StatGroupFilterInput {
    pub id: String,
    #[serde(default)]
    pub min: Option<f64>,
    #[serde(default)]
    pub max: Option<f64>,
    #[serde(default)]
    pub option: Option<String>,
    /// Weighted Sum groups: this stat's weight
    #[serde(default)]
    pub weight: Option<f64>,
    #[serde(default)]
    pub disabled: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct StatGroupInput {
    #[serde(rename = "type")]
    pub group_type: String,
    /// Count: how many of the stats must match; Weighted Sum: the sum's range
    #[serde(default)]
    pub min: Option<f64>,
    #[serde(default)]
    pub max: Option<f64>,
    #[serde(default)]
    pub disabled: bool,
    #[serde(default)]
    pub filters: Vec<StatGroupFilterInput>,
}

/// Stat ids look like "explicit.stat_123" / "pseudo.pseudo_total_life".
fn is_stat_id(s: &str) -> bool {
    !s.is_empty() && s.len() <= 96 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == '|')
}

impl StatGroupInput {
    /// JSON for one group, or None when it is invalid or has no stats.
    fn to_json(&self) -> Option<serde_json::Value> {
        use serde_json::{json, Map, Value};
        if !STAT_GROUP_TYPES.contains(&self.group_type.as_str()) {
            return None;
        }
        let weighted = self.group_type.starts_with("weight");
        let filters: Vec<Value> = self
            .filters
            .iter()
            .filter(|f| is_stat_id(&f.id))
            .map(|f| {
                let mut v = Map::new();
                if let Some(x) = f.min.filter(|x| x.is_finite()) { v.insert("min".into(), x.into()); }
                if let Some(x) = f.max.filter(|x| x.is_finite()) { v.insert("max".into(), x.into()); }
                if let Some(o) = f.option.as_deref().filter(|o| !o.is_empty()) { v.insert("option".into(), o.into()); }
                if weighted {
                    if let Some(w) = f.weight.filter(|x| x.is_finite()) { v.insert("weight".into(), w.into()); }
                }
                let mut out = json!({ "id": f.id, "disabled": f.disabled });
                if !v.is_empty() { out["value"] = Value::Object(v); }
                out
            })
            .collect();
        if filters.is_empty() {
            return None;
        }
        let mut g = json!({ "type": self.group_type, "filters": filters, "disabled": self.disabled });
        if matches!(self.group_type.as_str(), "count" | "weight" | "weight2") {
            let mut v = Map::new();
            if let Some(x) = self.min.filter(|x| x.is_finite()) { v.insert("min".into(), x.into()); }
            if let Some(x) = self.max.filter(|x| x.is_finite()) { v.insert("max".into(), x.into()); }
            if !v.is_empty() { g["value"] = Value::Object(v); }
        }
        Some(g)
    }
}

// ============================================================================
// Data-driven filter selections
// ============================================================================
//
// The filter UI is rendered from GGG's /api/trade2/data/filters (and
// /api/trade/data/filters) definitions, so every filter the trade site offers
// is available, including ones added by future leagues. Filters Agora already
// models (ItemStatFilters / SearchToggles: item level, defences, DPS, map
// stats, corrupted, ...) keep their typed, item-aware path; everything else
// arrives here keyed by GGG's group/filter ids and is merged into the request
// JSON as-is. A selection for a filter that also has a typed value wins.

/// One filter's value. Which fields apply depends on the definition:
/// minMax → min/max; option → option (price: min/max + currency option);
/// input → input (seller account).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct FilterValue {
    #[serde(default)]
    pub min: Option<f64>,
    #[serde(default)]
    pub max: Option<f64>,
    #[serde(default)]
    pub option: Option<String>,
    #[serde(default)]
    pub input: Option<String>,
    /// PoE1 Sockets / Link Groups: required socket colours (red/green/blue/white)
    #[serde(default)]
    pub r: Option<f64>,
    #[serde(default)]
    pub g: Option<f64>,
    #[serde(default)]
    pub b: Option<f64>,
    #[serde(default)]
    pub w: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct GroupSelection {
    /// The section's on/off checkbox is off: GGG ignores the whole group.
    #[serde(default)]
    pub disabled: bool,
    #[serde(default)]
    pub filters: std::collections::HashMap<String, FilterValue>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct FilterSelections {
    /// Listing type → `query.status.option`: "securable" (Instant Buyout),
    /// "available", "onlineleague", "online", "any". None = keep the default.
    #[serde(default)]
    pub status: Option<String>,
    /// "Search Items" picked a unique: query.name (its base goes in base_type_value)
    #[serde(default)]
    pub name: Option<String>,
    /// group id (e.g. "trade_filters") → its filters
    #[serde(default)]
    pub groups: std::collections::HashMap<String, GroupSelection>,
}

/// GGG ids are lowercase snake_case; anything else is dropped rather than sent.
fn is_filter_id(s: &str) -> bool {
    !s.is_empty() && s.len() <= 64 && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// A filter number as JSON: a whole number as an integer ("min": 6, not 6.0).
/// GGG refuses a decimal for some filters: a 6-link quick check failed with
/// 400 "Link min must be an integer" (user report, Dec 5 2026).
fn filter_number(v: f64) -> serde_json::Value {
    if v.fract() == 0.0 && v.abs() < 9.0e15 {
        serde_json::Value::from(v as i64)
    } else {
        serde_json::Value::from(v)
    }
}

impl FilterValue {
    /// JSON for one filter, or None when nothing is set (the filter is not sent).
    fn to_json(&self) -> Option<serde_json::Value> {
        let mut o = serde_json::Map::new();
        if let Some(input) = self.input.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            o.insert("input".into(), input.into());
        }
        if let Some(v) = self.min.filter(|v| v.is_finite()) {
            o.insert("min".into(), filter_number(v));
        }
        if let Some(v) = self.max.filter(|v| v.is_finite()) {
            o.insert("max".into(), filter_number(v));
        }
        if let Some(opt) = self.option.as_deref().filter(|s| !s.is_empty()) {
            o.insert("option".into(), opt.into());
        }
        for (k, v) in [("r", self.r), ("g", self.g), ("b", self.b), ("w", self.w)] {
            if let Some(v) = v.filter(|v| v.is_finite()) {
                o.insert(k.into(), filter_number(v));
            }
        }
        (!o.is_empty()).then(|| serde_json::Value::Object(o))
    }
}

impl TradeRequest {
    /// The JSON sent to the trade API: typed request + filter selections.
    pub fn to_json(&self) -> serde_json::Value {
        let mut v = serde_json::to_value(self).unwrap_or_else(|_| serde_json::json!({}));
        if let Some(sel) = &self.selections {
            apply_selections(&mut v["query"], sel);
        }
        let extra: Vec<serde_json::Value> = self.extra_stat_groups.iter().filter_map(|g| g.to_json()).collect();
        if !extra.is_empty() {
            if !v["query"]["stats"].is_array() {
                v["query"]["stats"] = serde_json::json!([]);
            }
            if let Some(stats) = v["query"]["stats"].as_array_mut() {
                stats.extend(extra);
            }
        }
        v
    }
}

fn apply_selections(query: &mut serde_json::Value, sel: &FilterSelections) {
    use serde_json::{json, Value};
    if let Some(status) = sel.status.as_deref().filter(|s| is_filter_id(s)) {
        query["status"] = json!({ "option": status });
    }
    if let Some(name) = sel.name.as_deref().map(str::trim).filter(|n| !n.is_empty() && n.len() <= 100) {
        query["name"] = json!(name);
    }
    for (gid, group) in &sel.groups {
        if !is_filter_id(gid) {
            continue;
        }
        let values: Vec<(&String, Value)> = group
            .filters
            .iter()
            .filter(|(fid, _)| is_filter_id(fid))
            .filter_map(|(fid, fv)| fv.to_json().map(|j| (fid, j)))
            .collect();
        if values.is_empty() && !group.disabled {
            continue;
        }
        if !query["filters"].is_object() {
            query["filters"] = json!({});
        }
        let g = &mut query["filters"][gid.as_str()];
        if !g.is_object() {
            *g = json!({});
        }
        if !g["filters"].is_object() {
            g["filters"] = json!({});
        }
        // Field-wise merge: a selection overrides the typed value's fields it sets
        for (fid, j) in values {
            let slot = &mut g["filters"][fid.as_str()];
            match (slot.as_object_mut(), j) {
                (Some(existing), Value::Object(new)) => existing.extend(new),
                (_, j) => *slot = j,
            }
        }
        if group.disabled {
            g["disabled"] = Value::Bool(true);
        } else if g.get("disabled").is_some() {
            g["disabled"] = Value::Bool(false);
        }
    }
}

/// Type query - supports both simple string and discriminator object format.
/// The trade API accepts either `"type": "Spark"` or `"type": {"discriminator": "alt_y", "option": "Spark"}`.
/// The discriminator format is required for transfigured gems to identify the specific variant.
#[derive(Debug, Clone, Serialize)]
#[serde(untagged)]
pub enum TypeQuery {
    Simple(String),
    WithDisc { discriminator: String, option: String },
}

/// Query section of trade request
#[derive(Debug, Clone, Serialize, Default)]
pub struct TradeQuery {
    pub status: StatusOption,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(rename = "type")]
    pub item_type: Option<TypeQuery>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub stats: Vec<StatGroup>,
    pub filters: TradeFilters,
}

/// Status option (online/any)
#[derive(Debug, Clone, Serialize)]
pub struct StatusOption {
    pub option: String,
}

impl Default for StatusOption {
    fn default() -> Self {
        Self {
            option: "securable".to_string(),
        }
    }
}

/// Sort options
#[derive(Debug, Clone, Serialize, Default)]
pub struct TradeSort {
    pub price: String,
}

impl TradeSort {
    fn ascending() -> Self {
        Self {
            price: "asc".to_string(),
        }
    }
}

/// Group of stat filters
#[derive(Debug, Clone, Serialize)]
pub struct StatGroup {
    #[serde(rename = "type")]
    pub group_type: String, // "and", "or", "count", "weight2"
    pub filters: Vec<StatFilter>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<MinMax>,
}

/// Individual stat filter
#[derive(Debug, Clone, Serialize)]
pub struct StatFilter {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<MinMax>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disabled: Option<bool>,
}

/// Min/max values for filters
#[derive(Debug, Clone, Serialize, Default)]
pub struct MinMax {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub option: Option<String>,
}

/// All filter categories
#[derive(Debug, Clone, Serialize, Default)]
pub struct TradeFilters {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trade_filters: Option<TradeFilterGroup>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub type_filters: Option<TypeFilterGroup>,
    // PoE2 only: combined equipment filters
    #[serde(skip_serializing_if = "Option::is_none")]
    pub equipment_filters: Option<EquipmentFilterGroup>,
    // PoE1 only: separate armour and weapon filter groups
    #[serde(skip_serializing_if = "Option::is_none")]
    pub armour_filters: Option<ArmourFilterGroup>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weapon_filters: Option<WeaponFilterGroup>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub map_filters: Option<MapFilterGroup>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub misc_filters: Option<MiscFilterGroup>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub socket_filters: Option<SocketFilterGroup>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub req_filters: Option<ReqFilterGroup>,
}

/// Socket filter group (PoE1: socket count & link count)
#[derive(Debug, Clone, Serialize, Default)]
pub struct SocketFilterGroup {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disabled: Option<bool>,
    pub filters: SocketFilterOptions,
}

/// Integer min/max (trade API requires integers for sockets/links)
#[derive(Debug, Clone, Serialize, Default)]
pub struct MinMaxInt {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max: Option<i32>,
}

/// Socket filter options
#[derive(Debug, Clone, Serialize, Default)]
pub struct SocketFilterOptions {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sockets: Option<MinMaxInt>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub links: Option<MinMaxInt>,
}

/// Requirement filter group (level, str, dex, int)
#[derive(Debug, Clone, Serialize, Default)]
pub struct ReqFilterGroup {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disabled: Option<bool>,
    pub filters: ReqFilterOptions,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct ReqFilterOptions {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lvl: Option<MinMax>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub str: Option<MinMax>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dex: Option<MinMax>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub int: Option<MinMax>,
}

/// Trade filters (indexed, price)
#[derive(Debug, Clone, Serialize, Default)]
pub struct TradeFilterGroup {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disabled: Option<bool>,
    pub filters: TradeFilterOptions,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct TradeFilterOptions {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub indexed: Option<OptionTxt>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sale_type: Option<OptionTxt>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub price: Option<MinMax>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub account: Option<InputTxt>,
}

/// Type filters (rarity, category, ilvl, quality)
#[derive(Debug, Clone, Serialize, Default)]
pub struct TypeFilterGroup {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disabled: Option<bool>,
    pub filters: TypeFilterOptions,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct TypeFilterOptions {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rarity: Option<OptionTxt>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category: Option<OptionTxt>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ilvl: Option<MinMax>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quality: Option<MinMax>,
}

/// Equipment filters (armour, es, evasion, dps)
#[derive(Debug, Clone, Serialize, Default)]
pub struct EquipmentFilterGroup {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disabled: Option<bool>,
    pub filters: EquipmentFilterOptions,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct EquipmentFilterOptions {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ar: Option<MinMax>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub es: Option<MinMax>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ev: Option<MinMax>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ward: Option<MinMax>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dps: Option<MinMax>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pdps: Option<MinMax>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub edps: Option<MinMax>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub crit: Option<MinMax>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub block: Option<MinMax>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aps: Option<MinMax>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spirit: Option<MinMax>,
    /// "Total Augment Sockets" — all sockets incl. ones holding socket-bound augments.
    /// (PoE2 has no socket_filters group; `rune_sockets` = "Augmentable Sockets" only.)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total_augment_sockets: Option<MinMaxInt>,
}

/// PoE1 Armour filters (defensive stats - ar, es, ev, block, ward)
#[derive(Debug, Clone, Serialize, Default)]
pub struct ArmourFilterGroup {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disabled: Option<bool>,
    pub filters: ArmourFilterOptions,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct ArmourFilterOptions {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ar: Option<MinMax>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub es: Option<MinMax>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ev: Option<MinMax>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ward: Option<MinMax>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub block: Option<MinMax>,
}

/// PoE1 Weapon filters (offensive stats - dps, pdps, edps, crit, aps)
#[derive(Debug, Clone, Serialize, Default)]
pub struct WeaponFilterGroup {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disabled: Option<bool>,
    pub filters: WeaponFilterOptions,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct WeaponFilterOptions {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub damage: Option<MinMax>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pdps: Option<MinMax>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub edps: Option<MinMax>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub crit: Option<MinMax>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aps: Option<MinMax>,
}

/// Map/Waystone filters
#[derive(Debug, Clone, Serialize, Default)]
pub struct MapFilterGroup {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disabled: Option<bool>,
    pub filters: MapFilterOptions,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct MapFilterOptions {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub map_tier: Option<MinMax>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub map_packsize: Option<MinMax>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub map_iir: Option<MinMax>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub map_bonus: Option<MinMax>,           // Drop Chance
    #[serde(skip_serializing_if = "Option::is_none")]
    pub map_magic_monsters: Option<MinMax>,  // Magic Monsters
    #[serde(skip_serializing_if = "Option::is_none")]
    pub map_rare_monsters: Option<MinMax>,   // Rare Monsters
    #[serde(skip_serializing_if = "Option::is_none")]
    pub map_iiq: Option<MinMax>,             // Item Quantity (PoE1 maps)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub map_blighted: Option<OptionTxt>,     // PoE1 "Blighted" maps
    #[serde(skip_serializing_if = "Option::is_none")]
    pub map_uberblighted: Option<OptionTxt>, // PoE1 "Blight-ravaged" maps
    #[serde(skip_serializing_if = "Option::is_none")]
    pub area_level: Option<MinMax>,          // PoE1 only (PoE2: misc_filters.area_level)
}

/// Misc filters
#[derive(Debug, Clone, Serialize, Default)]
pub struct MiscFilterGroup {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disabled: Option<bool>,
    pub filters: MiscFilterOptions,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct MiscFilterOptions {
    // MinMax filters
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ilvl: Option<MinMax>,       // PoE1: ilvl is in misc_filters
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quality: Option<MinMax>,    // PoE1: quality is in misc_filters
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gem_level: Option<MinMax>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub area_level: Option<MinMax>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gem_experience: Option<MinMax>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub talisman_tier: Option<MinMax>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scourge_tier: Option<MinMax>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub memory_level: Option<MinMax>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stored_experience: Option<MinMax>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stack_size: Option<MinMax>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gem_sockets: Option<MinMax>,         // PoE2
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sanctum_gold: Option<MinMax>,        // PoE2
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unidentified_tier: Option<MinMax>,   // PoE2

    // Boolean/tri-state filters (OptionTxt with "true" or "false")
    #[serde(skip_serializing_if = "Option::is_none")]
    pub corrupted: Option<OptionTxt>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub synthesised_item: Option<OptionTxt>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mirrored: Option<OptionTxt>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub split: Option<OptionTxt>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fractured_item: Option<OptionTxt>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub identified: Option<OptionTxt>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub crafted: Option<OptionTxt>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub veiled: Option<OptionTxt>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub foreseeing: Option<OptionTxt>,
    /// PoE1 "Foulborn" — the API id is `mutated` (PoE2's `mutated` means something else; PoE1-only here)
    #[serde(rename = "mutated", skip_serializing_if = "Option::is_none")]
    pub foulborn_item: Option<OptionTxt>,
    /// PoE1 `foil_variation`: options are variants ("none", "0" rainbow, "voidborn", ...);
    /// there is no "any foil" option, so only "No" (→ "none") can be expressed.
    #[serde(rename = "foil_variation", skip_serializing_if = "Option::is_none")]
    pub foil: Option<OptionTxt>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alternate_art: Option<OptionTxt>,
    #[serde(rename = "gem_transfigured", skip_serializing_if = "Option::is_none")]
    pub transfigured: Option<OptionTxt>,
    #[serde(rename = "gem_vaal", skip_serializing_if = "Option::is_none")]
    pub gem_soulcore: Option<OptionTxt>,     // "Vaal Gem" (API id gem_vaal)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub crucible_item: Option<OptionTxt>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub searing_item: Option<OptionTxt>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tangled_item: Option<OptionTxt>,

    /// Built-in support for imbued gems (PoE1 3.28+)
    /// Value is the support gem name, not "true"/"false"
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Imbued gem (API id `gem_imbued`, options true/false — the specific support can't be filtered)
    #[serde(rename = "gem_imbued")]
    pub built_in_support: Option<OptionTxt>,

}

/// Simple option text wrapper
#[derive(Debug, Clone, Serialize)]
pub struct OptionTxt {
    pub option: String,
}

impl OptionTxt {
    pub fn new(s: &str) -> Self {
        Self {
            option: s.to_string(),
        }
    }
}

/// Input text wrapper (used for account filter)
#[derive(Debug, Clone, Serialize)]
pub struct InputTxt {
    pub input: String,
}

// ============================================================================
// Trade Response Structures
// ============================================================================

/// Response from trade search API
#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)]
pub struct TradeResponse {
    pub id: String,
    #[serde(default)]
    pub complexity: i32,
    #[serde(default)]
    pub result: Vec<String>,
    #[serde(default)]
    pub total: i32,
}

/// Search result returned to frontend (includes query info for fetching)
#[derive(Debug, Clone, Serialize)]
pub struct SearchResult {
    pub trade_url: String,
    pub query_id: String,
    pub result_ids: Vec<String>,
    pub total: i32,
    /// What the search filtered on: the result list's columns (see `result_columns`)
    pub columns: Vec<ResultColumn>,
    /// The request's `query` object, for the "Searched with" line above the results
    pub query: serde_json::Value,
    /// When GGG answered this search (unix seconds). Older than "now" when a
    /// quick price check reused an identical recent search.
    pub searched_at: u64,
    /// Set when this is a reused answer because the same search was sent too
    /// often (`repeat_wait`): unix seconds from which it can be sent again
    pub fresh_after: Option<u64>,
}

/// Response from trade fetch API (getting item details)
#[derive(Debug, Clone, Deserialize)]
pub struct FetchResponse {
    /// `null` for a listing that is gone (sold/removed) by the time it's fetched
    pub result: Vec<Option<FetchResultItem>>,
}

/// Individual item result from fetch API
#[derive(Debug, Clone, Deserialize)]
pub struct FetchResultItem {
    pub id: String,
    pub listing: FetchListing,
    /// Item data as raw JSON - we'll extract fields manually for resilience
    /// Note: the "extended" field (with tier data) is nested inside "item", not at this level
    pub item: serde_json::Value,
}

/// Listing info (price, seller, time)
#[derive(Debug, Clone, Deserialize)]
pub struct FetchListing {
    pub price: Option<FetchPrice>,
    pub account: FetchAccount,
    pub indexed: String,
    /// Token the trade site's "Travel to Hideout" button sends (instant-buyout
    /// listings only). Lets a purchase skip the search + page load.
    #[serde(default)]
    pub hideout_token: Option<String>,
}

/// Price info
#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)]
pub struct FetchPrice {
    #[serde(rename = "type")]
    pub price_type: String,
    pub amount: f64,
    pub currency: String,
}

/// Account/seller info
#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)]
pub struct FetchAccount {
    pub name: String,
    #[serde(default)]
    pub online: Option<OnlineStatus>,
}

/// Online status (can be bool or object with "league" field)
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
#[allow(dead_code)]
pub enum OnlineStatus {
    Bool(bool),
    Object { league: Option<String> },
}

/// Item property from fetch API (e.g., "Armour", "Quality")
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ItemProperty {
    pub name: String,
    #[serde(default)]
    pub values: Vec<(String, i32)>,
    #[serde(rename = "displayMode", default)]
    pub display_mode: i32,
    #[serde(rename = "type", default)]
    pub property_type: Option<i32>,
}

/// Item requirement from fetch API
#[derive(Debug, Clone, Deserialize, Serialize)]
#[allow(dead_code)]
pub struct ItemRequirement {
    pub name: String,
    #[serde(default)]
    pub values: Vec<(String, i32)>,
    #[serde(rename = "displayMode", default)]
    pub display_mode: i32,
}

/// Item socket from fetch API
#[derive(Debug, Clone, Deserialize, Serialize)]
#[allow(dead_code)]
pub struct ItemSocket {
    #[serde(default)]
    pub group: i32,
    #[serde(default)]
    pub attr: Option<String>,
    #[serde(rename = "sColour", default)]
    pub s_colour: Option<String>,
    /// Socket type (e.g., "rune" for PoE2)
    #[serde(rename = "type", default)]
    pub socket_type: Option<String>,
    /// Item in socket (e.g., "rune" when a rune is socketed)
    #[serde(default)]
    pub item: Option<String>,
}

/// Item influences from fetch API
#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct ItemInfluences {
    #[serde(default)]
    pub shaper: Option<bool>,
    #[serde(default)]
    pub elder: Option<bool>,
    #[serde(default)]
    pub crusader: Option<bool>,
    #[serde(default)]
    pub hunter: Option<bool>,
    #[serde(default)]
    pub redeemer: Option<bool>,
    #[serde(default)]
    pub warlord: Option<bool>,
}

/// Item data from fetch API (expanded for full details)
/// Note: Uses serde(default) on all optional fields to handle missing/extra API fields gracefully
#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)]
pub struct FetchItemData {
    // Basic item info
    #[serde(default)]
    pub name: Option<String>,
    #[serde(rename = "typeLine", default)]
    pub type_line: String,
    #[serde(rename = "baseType", default)]
    pub base_type: Option<String>,
    #[serde(rename = "frameType", default)]
    pub frame_type: i32,
    #[serde(default)]
    pub ilvl: Option<i32>,

    // Item dimensions and display
    #[serde(default)]
    pub w: Option<i32>,
    #[serde(default)]
    pub h: Option<i32>,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub league: Option<String>,
    #[serde(default)]
    pub realm: Option<String>,

    // Item flags
    #[serde(default)]
    pub verified: Option<bool>,
    #[serde(default)]
    pub corrupted: Option<bool>,
    #[serde(default)]
    pub mirrored: Option<bool>,
    #[serde(default)]
    pub identified: Option<bool>,
    #[serde(default)]
    pub synthesised: Option<bool>,
    #[serde(default)]
    pub duplicated: Option<bool>,
    #[serde(default)]
    pub split: Option<bool>,
    #[serde(default)]
    pub unmodifiable: Option<bool>,

    // Notes
    #[serde(default)]
    pub note: Option<String>,

    // Mods - all types
    #[serde(rename = "implicitMods", default)]
    pub implicit_mods: Option<Vec<String>>,
    #[serde(rename = "explicitMods", default)]
    pub explicit_mods: Option<Vec<String>>,
    #[serde(rename = "craftedMods", default)]
    pub crafted_mods: Option<Vec<String>>,
    #[serde(rename = "enchantMods", default)]
    pub enchant_mods: Option<Vec<String>>,
    #[serde(rename = "fracturedMods", default)]
    pub fractured_mods: Option<Vec<String>>,
    #[serde(rename = "runeMods", default)]
    pub rune_mods: Option<Vec<String>>,
    #[serde(rename = "utilityMods", default)]
    pub utility_mods: Option<Vec<String>>,
    #[serde(rename = "desecrated", default)]
    pub desecrated_mods: Option<Vec<String>>,
    #[serde(rename = "scourgeMods", default)]
    pub scourge_mods: Option<Vec<String>>,

    // Properties, requirements, sockets
    #[serde(default)]
    pub properties: Option<Vec<ItemProperty>>,
    #[serde(default)]
    pub requirements: Option<Vec<ItemRequirement>>,
    #[serde(default)]
    pub sockets: Option<Vec<ItemSocket>>,
    #[serde(default)]
    pub influences: Option<ItemInfluences>,

    // Socketed items (nested items like runes) - use Value to accept any structure
    #[serde(rename = "socketedItems", default)]
    pub socketed_items: Option<serde_json::Value>,
}

/// An item art address Agora may show: https on GGG's image server only
pub(crate) fn is_item_art_url(url: &str) -> bool {
    url.starts_with("https://web.poecdn.com/") && !url.contains(['"', '\'', '<', '>', ' '])
}

/// Enhanced result item for frontend display (includes full item details)
#[derive(Debug, Clone, Serialize)]
pub struct TradeResultItem {
    pub id: String,
    pub name: String,
    pub type_line: String,
    /// The item's art on GGG's image server (the listing's `icon`); only an
    /// https address on web.poecdn.com: a trade listing's art is always GGG's (the
    /// window's CSP also allows assets.poe.ninja, for poe.ninja's price icons only)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// GGG's `baseType` (a magic item's type line carries its affixes)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_type: Option<String>,
    pub price_amount: Option<f64>,
    pub price_currency: Option<String>,
    pub seller: String,
    pub listed_time: String,
    pub frame_type: i32,
    /// GGG's rarity text ("Normal", "Magic", "Rare", "Unique"). More reliable
    /// than `frame_type`: some bases (PoE2 Runeforged, Dec 2026) carry a frame
    /// value Agora didn't know, and showed as normal items.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rarity: Option<String>,
    // Enhanced item fields
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ilvl: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub corrupted: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mirrored: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub identified: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub synthesised: Option<bool>,
    /// Item states GGG marks with a true flag (`ITEM_STATES`): corrupted,
    /// duplicated (mirrored), split, sanctified, unmodifiable, mutated (Foulborn) ...
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub states: Vec<String>,
    // Mod arrays
    #[serde(skip_serializing_if = "Option::is_none")]
    pub implicit_mods: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub explicit_mods: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub crafted_mods: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enchant_mods: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fractured_mods: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rune_mods: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub utility_mods: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub desecrated_mods: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scourge_mods: Option<Vec<String>>,
    // Properties and influences
    #[serde(skip_serializing_if = "Option::is_none")]
    pub properties: Option<Vec<ItemProperty>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub influences: Option<ItemInfluences>,
    // Tier counts from extended.mods data
    pub tier_t1_count: u32,
    pub tier_t2_count: u32,
    pub tier_t3plus_count: u32,
    // Per-mod tier labels (parallel arrays to mod text arrays)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub explicit_mod_tiers: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fractured_mod_tiers: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub implicit_mod_tiers: Option<Vec<String>>,
    /// Requirements as GGG lists them (Level, Str, Dex, Int ...), same shape as
    /// properties. The expanded view shows every item detail (user, Dec 5 2026).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub requirements: Option<Vec<ItemProperty>>,
    /// Sockets, written like the game: PoE1 "R-G-B B" (links "-"), PoE2 the
    /// count ("3"). See `format_sockets`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sockets: Option<String>,
    /// The listing's note ("~b/o 1 divine")
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// Inventory size in cells (the item art's shape: sockets are drawn on it)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub w: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub h: Option<i32>,
    /// Every socket in order, with what sits in it (`socket_slots`): the
    /// expanded view draws them over the item art like the game
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub socket_slots: Vec<SocketSlot>,
    /// See FetchListing::hideout_token
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hideout_token: Option<String>,
    /// Per explicit line: its domain when not plain "explicit" (e.g. "desecrated");
    /// None when every line is a plain explicit.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub explicit_mod_domains: Option<Vec<String>>,
    pub is_poe2: bool,
    /// Lines matching the searched stats (shown on the result card)
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub matched_mods: Vec<MatchedMod>,
    /// Every mod line with tier, affix side, roll range and searched flag (expanded view)
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub mod_details: Vec<ModDetail>,
}

// ============================================================================
// Mod Matching Result
// ============================================================================

/// Result of matching a mod against the filter database
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct ModMatchResult {
    pub id: String,
    pub affix_type: String, // "explicit", "implicit", "rune", etc.
    /// Default search bounds in STAT space (ready to send to the trade API)
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub is_fetched: bool,
    pub original_text: String,
    pub antonym_swapped: bool, // true if match required increased↔reduced swap
    /// For multi-value mods ("Adds # to #"): average(values) − first value.
    /// User adjustments arrive in first-value space (the UI slider is fed by
    /// `values[0]`/`tier_min`), so this offset translates them to the average
    /// the trade API compares against. 0.0 for single-value mods.
    pub value_offset: f64,
    /// The trade stat's wording has a "#": it can be searched with a value. A
    /// stat without one is yes/no ("Ignites you inflict spread to other Enemies
    /// that stay within 1.5 metres for 1 second"): sending a value with it
    /// matched nothing (Dec 3 2026, The Searing Touch), so none is sent.
    pub valued: bool,
}

impl ModMatchResult {
    fn unfetched(text: &str) -> Self {
        Self {
            id: String::new(),
            affix_type: String::new(),
            min: None,
            max: None,
            is_fetched: false,
            original_text: text.to_string(),
            antonym_swapped: false,
            value_offset: 0.0,
            valued: true,
        }
    }
}

// ============================================================================
// SEARCH THRESHOLD RULE (sign handling, antonym swap, multi-value averaging)
// ============================================================================
// 1. DISPLAY space: values are taken as the clipboard shows them, sign included
//    ("-10% to Fire Resistance" → -10, "20% reduced X" → 20).
//    Multi-value stats ("Adds # to #") use the AVERAGE of their values, because
//    the trade API compares multi-value stats against the average.
// 2. Threshold: search for items AT LEAST AS STRONG as this one in the direction
//    the value is displayed:   v >= 0 → {min: v}     v < 0 → {max: v}
//    e.g. "-10% to Fire Resistance" → {max: -10} (≥10% negative).
// 3. STAT space: when the match needed an antonym swap (clipboard "reduced X",
//    DB only has "#% increased X"), the stat value is −display, so the bounds are
//    negated AND swapped: (min, max) → (−max, −min).
//    e.g. "20% reduced Attribute Requirements" → display {min: 20}
//         → stat {max: -20} = "at least 20% reduced".
// User adjustments (mod_adjustments) are display-space values too and go through
// the same conversion (plus `value_offset` for multi-value mods).
// ============================================================================

/// Display-space threshold for a single value: at least this strong in its direction.
fn display_threshold(value: f64) -> (Option<f64>, Option<f64>) {
    if value < 0.0 {
        (None, Some(value))
    } else {
        (Some(value), None)
    }
}

/// Convert display-space bounds to stat-space bounds.
fn display_to_stat_bounds(
    min: Option<f64>,
    max: Option<f64>,
    antonym_swapped: bool,
) -> (Option<f64>, Option<f64>) {
    if antonym_swapped {
        (max.map(|v| -v), min.map(|v| -v))
    } else {
        (min, max)
    }
}

/// Final stat-space bounds for a matched mod, applying a user adjustment if present.
/// An adjustment replaces the defaults entirely (its fields are display-space,
/// first-value based) and is translated with the same rule as the defaults.
fn resolve_search_bounds(
    result: &ModMatchResult,
    adjustment: Option<&ModAdjustment>,
) -> (Option<f64>, Option<f64>) {
    // A yes/no stat (no "#" in its wording) never gets a value, typed or not
    if !result.valued {
        return (None, None);
    }
    match adjustment {
        Some(adj) if adj.min.is_some() || adj.max.is_some() => {
            let off = result.value_offset;
            let dmin = adj.min.map(|v| v + off);
            let dmax = adj.max.map(|v| v + off);
            log_to_file(&format!(
                "         USER ADJUSTMENT: min={:?}, max={:?} (offset {:+}, antonym={})",
                adj.min, adj.max, off, result.antonym_swapped
            ));
            display_to_stat_bounds(dmin, dmax, result.antonym_swapped)
        }
        _ => (result.min, result.max),
    }
}

/// User adjustment for a mod's min/max search values
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModAdjustment {
    pub mod_index: usize,
    pub min: Option<f64>,
    pub max: Option<f64>,
}

/// A manually-added filter from the filter database search UI.
/// The stat ID is already known (user selected it), so no text matching is needed.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdditionalFilter {
    pub id: String,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub option: Option<String>,
}

/// Single stat filter value
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ItemStatFilter {
    pub enabled: bool,
    pub min: Option<f64>,
    pub max: Option<f64>,
}

fn default_any() -> String {
    "any".to_string()
}

/// Toggle settings for search parameters
/// Value fields for category/base type/rarity: empty or "any" = no filter, non-empty = apply.
/// Tri-state filters use "any" / "true" / "false" for misc trade filters.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchToggles {
    /// API category value to filter by (e.g., "accessory.ring"); empty = no filter
    #[serde(default)]
    pub category_value: String,
    /// Base type name to filter by (e.g., "Hubris Circlet"); empty = no filter
    #[serde(default)]
    pub base_type_value: String,
    /// Rarity to filter by: "any"|"normal"|"magic"|"rare"|"unique"|"foil"|"nonunique"
    #[serde(default = "default_any")]
    pub rarity_value: String,

    // Tri-state misc filters: "any" = don't send, "true" = send true, "false" = send false
    /// Corrupted filter
    #[serde(default = "default_any")]
    pub corrupted: String,
    /// Mirrored filter
    #[serde(default = "default_any")]
    pub mirrored: String,
    /// Identified filter
    #[serde(default = "default_any")]
    pub identified: String,
    /// Synthesised item filter
    #[serde(default = "default_any")]
    pub synthesised: String,
    /// Fractured item filter (PoE1)
    #[serde(default = "default_any")]
    pub fractured: String,
    /// Split item filter (PoE1)
    #[serde(default = "default_any")]
    pub split: String,
    /// Crafted mod filter (PoE1)
    #[serde(default = "default_any")]
    pub crafted: String,
    /// Veiled mod filter (PoE1)
    #[serde(default = "default_any")]
    pub veiled: String,
    /// Foulborn item filter (PoE1 unique items)
    #[serde(default = "default_any")]
    pub foulborn: String,
    /// Foreseeing filter (PoE1)
    #[serde(default = "default_any")]
    pub foreseeing: String,
    /// Foil variant filter (PoE1)
    #[serde(default = "default_any")]
    pub foil: String,
    /// Alternate art filter
    #[serde(default = "default_any")]
    pub alternate_art: String,
    /// Transfigured gem filter (PoE1)
    #[serde(default = "default_any")]
    pub transfigured: String,
    /// Vaal gem filter (PoE1)
    #[serde(default = "default_any")]
    pub vaal_gem: String,
    /// Crucible item filter (PoE1)
    #[serde(default = "default_any")]
    pub crucible: String,
    /// Searing Exarch influence filter (PoE1)
    #[serde(default = "default_any")]
    pub searing: String,
    /// Eater of Worlds influence filter (PoE1)
    #[serde(default = "default_any")]
    pub tangled: String,
    /// Scourged item filter (PoE1)
    #[serde(default = "default_any")]
    pub scourged: String,

    /// Built-in support filter for imbued gems (PoE1 3.28+)
    /// Value is "any" (don't filter) or the support gem name
    #[serde(default = "default_any")]
    pub built_in_support: String,

    // Influence filters (PoE1)
    #[serde(default = "default_any")]
    pub shaper: String,
    #[serde(default = "default_any")]
    pub elder: String,
    #[serde(default = "default_any")]
    pub crusader: String,
    #[serde(default = "default_any")]
    pub redeemer: String,
    #[serde(default = "default_any")]
    pub hunter: String,
    #[serde(default = "default_any")]
    pub warlord: String,

    // Backward compat: old boolean field, ignored if new tri-state field is set
    #[serde(default, skip_serializing)]
    pub include_synthesised: Option<bool>,
}

impl Default for SearchToggles {
    fn default() -> Self {
        Self {
            category_value: String::new(),
            base_type_value: String::new(),
            rarity_value: "any".to_string(),
            corrupted: "any".to_string(),
            mirrored: "any".to_string(),
            identified: "any".to_string(),
            synthesised: "any".to_string(),
            fractured: "any".to_string(),
            split: "any".to_string(),
            crafted: "any".to_string(),
            veiled: "any".to_string(),
            foulborn: "any".to_string(),
            foreseeing: "any".to_string(),
            foil: "any".to_string(),
            alternate_art: "any".to_string(),
            transfigured: "any".to_string(),
            vaal_gem: "any".to_string(),
            crucible: "any".to_string(),
            searing: "any".to_string(),
            tangled: "any".to_string(),
            scourged: "any".to_string(),
            built_in_support: "any".to_string(),
            shaper: "any".to_string(),
            elder: "any".to_string(),
            crusader: "any".to_string(),
            redeemer: "any".to_string(),
            hunter: "any".to_string(),
            warlord: "any".to_string(),
            include_synthesised: None,
        }
    }
}

/// Item stat filters for trade search (equipment_filters + misc_filters)
/// These are the toggleable item stats that the user can include in searches
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ItemStatFilters {
    // misc_filters
    pub item_level: ItemStatFilter,
    pub quality: ItemStatFilter,
    // equipment_filters - defensive
    pub armour: ItemStatFilter,
    pub energy_shield: ItemStatFilter,
    pub evasion: ItemStatFilter,
    pub ward: ItemStatFilter,
    pub spirit: ItemStatFilter,
    pub block: ItemStatFilter,
    // equipment_filters - weapon
    pub physical_dps: ItemStatFilter,
    pub elemental_dps: ItemStatFilter,
    pub total_dps: ItemStatFilter,    // PoE2 only
    pub crit_chance: ItemStatFilter,
    pub attack_speed: ItemStatFilter,
    // map filters
    pub map_tier: ItemStatFilter,
    pub area_level: ItemStatFilter,
    // waystone stats (map_filters)
    pub waystone_drop_chance: ItemStatFilter,  // → map_bonus
    pub monster_pack_size: ItemStatFilter,     // → map_packsize
    pub magic_monsters: ItemStatFilter,        // → map_magic_monsters
    pub rare_monsters: ItemStatFilter,         // → map_rare_monsters
    pub item_rarity_bonus: ItemStatFilter,     // → map_iir
    pub item_quantity_bonus: ItemStatFilter,   // → map_iiq (PoE1 maps)
    pub more_maps: ItemStatFilter,            // → map_more_maps (Nightmare Maps)
    pub more_scarabs: ItemStatFilter,         // → map_more_scarabs (Nightmare Maps)
    // socket_filters (PoE1)
    pub sockets: ItemStatFilter,
    pub links: ItemStatFilter,
    // gem filters
    pub gem_level: ItemStatFilter,
    // memory filters (PoE1)
    pub memory_strands: ItemStatFilter,
    // requirement filters
    pub req_level: ItemStatFilter,
    pub req_str: ItemStatFilter,
    pub req_dex: ItemStatFilter,
    pub req_int: ItemStatFilter,
}

// ============================================================================
// Core Functions
// ============================================================================

/// Build a trade request from parsed item data
/// Ports JsonDataTwo constructor logic
/// enabled_mod_indices: Optional list of mod indices to include (None = all mods)
/// mod_adjustments: Optional user-provided min/max overrides for specific mods
/// additional_filters: Optional manually-added filters from the stat filter search UI
/// stat_filters: Optional item stat filter settings (equipment/misc filters)
/// search_toggles: Optional toggles for category/base type/rarity filters
/// fractured_as_explicit_indices: Optional list of fractured mod indices to search as Explicit
pub fn build_trade_request(
    item: Option<&ItemData>,
    is_poe2: bool,
    _league: &str,
    enabled_mod_indices: Option<&[usize]>,
    mod_adjustments: Option<&[ModAdjustment]>,
    additional_filters: Option<&[AdditionalFilter]>,
    stat_filters: Option<&ItemStatFilters>,
    search_toggles: Option<&SearchToggles>,
    fractured_as_explicit_indices: Option<&[usize]>,
) -> TradeRequest {
    let mut request = TradeRequest {
        query: TradeQuery::default(),
        sort: TradeSort::ascending(),
        selections: None,
        extra_stat_groups: Vec::new(),
    };

    // "securable" = Instant Buyout only (excludes in-person trades)
    request.query.status = StatusOption {
        option: "securable".to_string(),
    };

    // Get toggle settings (default to all enabled if not provided)
    let toggles = search_toggles.cloned().unwrap_or_default();

    // Set name/type based on item rarity and toggles (only when an item is loaded)
    if let Some(item) = item {
        if item.flag.unique && !item.flag.identified {
            // Unidentified uniques: the clipboard has no unique name — the parser's
            // display-name fallback is the base type, and name=<base type> matches
            // nothing. Search by base type restricted to unique rarity instead.
            request.query.item_type = Some(TypeQuery::Simple(item.type_line.clone()));
        } else if item.flag.unique {
            // Unique items always search by name (toggles don't apply)
            request.query.name = Some(item.name.clone());
            request.query.item_type = Some(TypeQuery::Simple(item.type_line.clone()));
        } else if item.flag.gem && item.flag.transfigured && !item.type_line.is_empty() {
            // Transfigured gems: look up discriminator for exact variant matching
            // The trade API requires the base gem name + discriminator to identify specific variants
            if let Some(info) = crate::services::gem_data_service::get_gem_disc_info(&item.type_line, is_poe2) {
                request.query.item_type = Some(TypeQuery::WithDisc {
                    discriminator: info.discriminator,
                    option: info.base_type,
                });
            } else {
                // Fallback: strip "of <Variant>" suffix to get base gem name
                let base_name = item.type_line.rfind(" of ")
                    .map(|pos| item.type_line[..pos].to_string())
                    .unwrap_or_else(|| item.type_line.clone());
                request.query.item_type = Some(TypeQuery::Simple(base_name));
            }
        } else if item.flag.currency && !item.type_line.is_empty() {
            // Currency items always search by type — category-only search is too broad
            // (without type, searching "currency" returns ALL currency items)
            request.query.item_type = Some(TypeQuery::Simple(item.type_line.clone()));
        }
    }

    // Base type from user selection (applies when item loaded or in blank mode)
    if request.query.item_type.is_none() && !toggles.base_type_value.is_empty() {
        request.query.item_type = Some(TypeQuery::Simple(toggles.base_type_value.clone()));
    }

    // Build stat filters from item mods (only when item is loaded)
    let mut all_stat_filters: Vec<StatFilter> = Vec::new();
    if let Some(item) = item {
        if let Some(filter_data) = crate::services::filter_service::get_cached_filter_data(is_poe2) {
            all_stat_filters = build_stat_filters(item, &filter_data, enabled_mod_indices, mod_adjustments, fractured_as_explicit_indices);
        }
    }

    // Append manually-added additional filters (ID already resolved, no text matching needed)
    if let Some(additional) = additional_filters {
        for af in additional {
            log_to_file(&format!("[Additional] id='{}' min={:?} max={:?} option={:?}", af.id, af.min, af.max, af.option));
            all_stat_filters.push(StatFilter {
                id: af.id.clone(),
                value: if af.min.is_some() || af.max.is_some() || af.option.is_some() {
                    Some(MinMax { min: af.min, max: af.max, option: af.option.clone() })
                } else {
                    None
                },
                disabled: None,
            });
        }
    }

    // Influence pseudo stat filters (PoE1 only)
    if !is_poe2 {
        let influence_map = [
            (&toggles.shaper, "pseudo.pseudo_has_shaper_influence"),
            (&toggles.elder, "pseudo.pseudo_has_elder_influence"),
            (&toggles.crusader, "pseudo.pseudo_has_crusader_influence"),
            (&toggles.redeemer, "pseudo.pseudo_has_redeemer_influence"),
            (&toggles.hunter, "pseudo.pseudo_has_hunter_influence"),
            (&toggles.warlord, "pseudo.pseudo_has_warlord_influence"),
        ];
        for (toggle_val, pseudo_id) in &influence_map {
            if *toggle_val == "true" {
                all_stat_filters.push(StatFilter {
                    id: pseudo_id.to_string(),
                    value: None,
                    disabled: None,
                });
            }
        }
    }

    if !all_stat_filters.is_empty() {
        request.query.stats.push(StatGroup {
            group_type: "and".to_string(),
            filters: all_stat_filters,
            value: None,
        });
    }

    // Type filters
    let mut type_filters = TypeFilterOptions::default();
    let mut has_type_filter = false;

    // Category filter — from user-selected value
    if !toggles.category_value.is_empty() {
        type_filters.category = Some(OptionTxt::new(&toggles.category_value));
        has_type_filter = true;
    }

    // Rarity filter — from user-selected value ("any" = no filter)
    if toggles.rarity_value != "any" && !toggles.rarity_value.is_empty() {
        // "foil" was Agora's old id; GGG's is "uniquefoil" (unknown ids are silently ignored)
        let rarity = if toggles.rarity_value == "foil" { "uniquefoil" } else { toggles.rarity_value.as_str() };
        type_filters.rarity = Some(OptionTxt::new(rarity));
        has_type_filter = true;
    } else if item.map(|i| i.flag.unique && !i.flag.identified).unwrap_or(false) {
        // Unidentified unique searched by base type (no name) — restrict to uniques
        type_filters.rarity = Some(OptionTxt::new("unique"));
        has_type_filter = true;
    }

    // Item level and quality filters
    // PoE2: goes in type_filters; PoE1: goes in misc_filters
    let mut misc_ilvl: Option<MinMax> = None;
    let mut misc_quality: Option<MinMax> = None;

    if let Some(sf) = stat_filters {
        if sf.item_level.enabled {
            let item_ilvl = item.and_then(|i| i.item_level).map(|v| v as f64);
            let min_val = sf.item_level.min.or(item_ilvl);
            if min_val.is_some() || sf.item_level.max.is_some() {
                let ilvl_filter = MinMax { min: min_val, max: sf.item_level.max, option: None };
                if is_poe2 {
                    type_filters.ilvl = Some(ilvl_filter);
                    has_type_filter = true;
                } else {
                    misc_ilvl = Some(ilvl_filter);
                }
            }
        }
        if sf.quality.enabled {
            let item_quality = item.and_then(|i| i.quality).map(|v| v as f64);
            let min_val = sf.quality.min.or(item_quality);
            if min_val.is_some() || sf.quality.max.is_some() {
                let quality_filter = MinMax { min: min_val, max: sf.quality.max, option: None };
                if is_poe2 {
                    type_filters.quality = Some(quality_filter);
                    has_type_filter = true;
                } else {
                    misc_quality = Some(quality_filter);
                }
            }
        }
    }

    if has_type_filter {
        request.query.filters.type_filters = Some(TypeFilterGroup {
            disabled: Some(false),
            filters: type_filters,
        });
    }

    // Equipment/armour/weapon filters - only add if user explicitly enabled them
    if let Some(sf) = stat_filters {
        if is_poe2 {
            // PoE2: all equipment stats go in equipment_filters
            let mut equip_filters = EquipmentFilterOptions::default();
            let mut has_equip_filter = false;

            if sf.armour.enabled {
                let min_val = sf.armour.min.or(item.and_then(|i| i.armour).map(|v| v as f64));
                equip_filters.ar = Some(MinMax { min: min_val, max: sf.armour.max, option: None });
                has_equip_filter = true;
            }
            if sf.energy_shield.enabled {
                let min_val = sf.energy_shield.min.or(item.and_then(|i| i.energy_shield).map(|v| v as f64));
                equip_filters.es = Some(MinMax { min: min_val, max: sf.energy_shield.max, option: None });
                has_equip_filter = true;
            }
            if sf.evasion.enabled {
                let min_val = sf.evasion.min.or(item.and_then(|i| i.evasion).map(|v| v as f64));
                equip_filters.ev = Some(MinMax { min: min_val, max: sf.evasion.max, option: None });
                has_equip_filter = true;
            }
            if sf.ward.enabled {
                let min_val = sf.ward.min.or(item.and_then(|i| i.ward).map(|v| v as f64));
                equip_filters.ward = Some(MinMax { min: min_val, max: sf.ward.max, option: None });
                has_equip_filter = true;
            }
            if sf.block.enabled {
                let min_val = sf.block.min.or(item.and_then(|i| i.block).map(|v| v as f64));
                equip_filters.block = Some(MinMax { min: min_val, max: sf.block.max, option: None });
                has_equip_filter = true;
            }
            if sf.physical_dps.enabled {
                let min_val = sf.physical_dps.min.or_else(|| {
                    item.and_then(|i| match (i.physical_damage, i.attack_speed) {
                        (Some((lo, hi)), Some(aps)) => Some(((lo as f64 + hi as f64) / 2.0) * aps),
                        _ => None,
                    })
                });
                if min_val.is_some() || sf.physical_dps.max.is_some() {
                    equip_filters.pdps = Some(MinMax { min: min_val, max: sf.physical_dps.max, option: None });
                    has_equip_filter = true;
                }
            }
            if sf.elemental_dps.enabled {
                if sf.elemental_dps.min.is_some() || sf.elemental_dps.max.is_some() {
                    equip_filters.edps = Some(MinMax { min: sf.elemental_dps.min, max: sf.elemental_dps.max, option: None });
                    has_equip_filter = true;
                }
            }
            if sf.total_dps.enabled {
                if sf.total_dps.min.is_some() || sf.total_dps.max.is_some() {
                    equip_filters.dps = Some(MinMax { min: sf.total_dps.min, max: sf.total_dps.max, option: None });
                    has_equip_filter = true;
                }
            }
            if sf.crit_chance.enabled {
                let min_val = sf.crit_chance.min.or(item.and_then(|i| i.crit_chance));
                equip_filters.crit = Some(MinMax { min: min_val, max: sf.crit_chance.max, option: None });
                has_equip_filter = true;
            }
            // Spirit and attack speed had UI chips but were never sent for PoE2
            if sf.spirit.enabled {
                let min_val = sf.spirit.min.or(item.and_then(|i| i.spirit).map(|v| v as f64));
                equip_filters.spirit = Some(MinMax { min: min_val, max: sf.spirit.max, option: None });
                has_equip_filter = true;
            }
            if sf.attack_speed.enabled {
                let min_val = sf.attack_speed.min.or(item.and_then(|i| i.attack_speed));
                if min_val.is_some() || sf.attack_speed.max.is_some() {
                    equip_filters.aps = Some(MinMax { min: min_val, max: sf.attack_speed.max, option: None });
                    has_equip_filter = true;
                }
            }
            // PoE2 sockets live in equipment_filters (PoE1 uses socket_filters below)
            if sf.sockets.enabled {
                let min_val = sf.sockets.min.or(item.and_then(|i| i.socket_count).map(|v| v as f64));
                if min_val.is_some() || sf.sockets.max.is_some() {
                    equip_filters.total_augment_sockets = Some(MinMaxInt {
                        min: min_val.map(|v| v as i32),
                        max: sf.sockets.max.map(|v| v as i32),
                    });
                    has_equip_filter = true;
                }
            }

            if has_equip_filter {
                request.query.filters.equipment_filters = Some(EquipmentFilterGroup {
                    disabled: Some(false),
                    filters: equip_filters,
                });
            }
        } else {
            // PoE1: defensive stats go in armour_filters, weapon stats go in weapon_filters
            let mut armour_opts = ArmourFilterOptions::default();
            let mut has_armour_filter = false;

            if sf.armour.enabled {
                let min_val = sf.armour.min.or(item.and_then(|i| i.armour).map(|v| v as f64));
                armour_opts.ar = Some(MinMax { min: min_val, max: sf.armour.max, option: None });
                has_armour_filter = true;
            }
            if sf.energy_shield.enabled {
                let min_val = sf.energy_shield.min.or(item.and_then(|i| i.energy_shield).map(|v| v as f64));
                armour_opts.es = Some(MinMax { min: min_val, max: sf.energy_shield.max, option: None });
                has_armour_filter = true;
            }
            if sf.evasion.enabled {
                let min_val = sf.evasion.min.or(item.and_then(|i| i.evasion).map(|v| v as f64));
                armour_opts.ev = Some(MinMax { min: min_val, max: sf.evasion.max, option: None });
                has_armour_filter = true;
            }
            if sf.ward.enabled {
                let min_val = sf.ward.min.or(item.and_then(|i| i.ward).map(|v| v as f64));
                armour_opts.ward = Some(MinMax { min: min_val, max: sf.ward.max, option: None });
                has_armour_filter = true;
            }
            if sf.block.enabled {
                let min_val = sf.block.min.or(item.and_then(|i| i.block).map(|v| v as f64));
                armour_opts.block = Some(MinMax { min: min_val, max: sf.block.max, option: None });
                has_armour_filter = true;
            }

            if has_armour_filter {
                request.query.filters.armour_filters = Some(ArmourFilterGroup {
                    disabled: Some(false),
                    filters: armour_opts,
                });
            }

            let mut weapon_opts = WeaponFilterOptions::default();
            let mut has_weapon_filter = false;

            if sf.physical_dps.enabled {
                let min_val = sf.physical_dps.min.or_else(|| {
                    item.and_then(|i| match (i.physical_damage, i.attack_speed) {
                        (Some((lo, hi)), Some(aps)) => Some(((lo as f64 + hi as f64) / 2.0) * aps),
                        _ => None,
                    })
                });
                if min_val.is_some() || sf.physical_dps.max.is_some() {
                    weapon_opts.pdps = Some(MinMax { min: min_val, max: sf.physical_dps.max, option: None });
                    has_weapon_filter = true;
                }
            }
            if sf.elemental_dps.enabled {
                if sf.elemental_dps.min.is_some() || sf.elemental_dps.max.is_some() {
                    weapon_opts.edps = Some(MinMax { min: sf.elemental_dps.min, max: sf.elemental_dps.max, option: None });
                    has_weapon_filter = true;
                }
            }
            if sf.crit_chance.enabled {
                let min_val = sf.crit_chance.min.or(item.and_then(|i| i.crit_chance));
                weapon_opts.crit = Some(MinMax { min: min_val, max: sf.crit_chance.max, option: None });
                has_weapon_filter = true;
            }
            if sf.attack_speed.enabled {
                let min_val = sf.attack_speed.min.or(item.and_then(|i| i.attack_speed));
                if min_val.is_some() || sf.attack_speed.max.is_some() {
                    weapon_opts.aps = Some(MinMax { min: min_val, max: sf.attack_speed.max, option: None });
                    has_weapon_filter = true;
                }
            }

            if has_weapon_filter {
                request.query.filters.weapon_filters = Some(WeaponFilterGroup {
                    disabled: Some(false),
                    filters: weapon_opts,
                });
            }
        }
    }

    // PoE1 Blighted / Blight-ravaged maps: the parser strips the prefix from the
    // type line (the trade API base type is e.g. "Strand Map"), so the blight
    // state must be expressed via map filters instead.
    let mut blight_opts = MapFilterOptions::default();
    let mut has_blight_filter = false;
    if let Some(i) = item {
        if i.flag.map && !is_poe2 {
            if i.flag.blight_ravaged {
                blight_opts.map_uberblighted = Some(OptionTxt::new("true"));
                has_blight_filter = true;
            } else if i.flag.blighted {
                blight_opts.map_blighted = Some(OptionTxt::new("true"));
                has_blight_filter = true;
            }
        }
    }
    if has_blight_filter && stat_filters.is_none() {
        request.query.filters.map_filters = Some(MapFilterGroup {
            disabled: Some(false),
            filters: blight_opts.clone(),
        });
    }

    // Map/Waystone filters - only if user enabled them
    if let Some(sf) = stat_filters {
        let mut map_opts = blight_opts.clone();
        let mut has_map_filter = has_blight_filter;

        // PoE1: Area Level belongs in map_filters (PoE1 misc_filters has no area_level,
        // so it was silently ignored there). PoE2 keeps it in misc_filters (below).
        if !is_poe2 && sf.area_level.enabled {
            let item_area = item.and_then(|i| i.area_level).map(|v| v as f64);
            let min_val = sf.area_level.min.or(item_area);
            if min_val.is_some() || sf.area_level.max.is_some() {
                map_opts.area_level = Some(MinMax { min: min_val, max: sf.area_level.max, option: None });
                has_map_filter = true;
            }
        }

        // Map Tier - allow in blank mode if user sets a value
        if sf.map_tier.enabled {
            let item_tier = item.and_then(|i| i.map_tier).map(|v| v as f64);
            let min_val = sf.map_tier.min.or(item_tier);
            if min_val.is_some() || sf.map_tier.max.is_some() {
                map_opts.map_tier = Some(MinMax { min: min_val, max: sf.map_tier.max, option: None });
                has_map_filter = true;
            }
        }

        // Waystone/Map stats - shown for map items, or in blank mode for all
        let is_map_item = item.map(|i| i.flag.waystones || i.flag.map).unwrap_or(false);
        if is_map_item || item.is_none() {
            // Pack Size → map_packsize
            if sf.monster_pack_size.enabled {
                let min_val = sf.monster_pack_size.min.or(item.and_then(|i| i.monster_pack_size).map(|v| v as f64));
                if min_val.is_some() || sf.monster_pack_size.max.is_some() {
                    map_opts.map_packsize = Some(MinMax { min: min_val, max: sf.monster_pack_size.max, option: None });
                    has_map_filter = true;
                }
            }

            // Item Rarity → map_iir
            if sf.item_rarity_bonus.enabled {
                let min_val = sf.item_rarity_bonus.min.or(item.and_then(|i| i.item_rarity_bonus).map(|v| v as f64));
                if min_val.is_some() || sf.item_rarity_bonus.max.is_some() {
                    map_opts.map_iir = Some(MinMax { min: min_val, max: sf.item_rarity_bonus.max, option: None });
                    has_map_filter = true;
                }
            }

            // Item Quantity → map_iiq (PoE1 maps only; PoE2 has no map_iiq)
            if !is_poe2 && sf.item_quantity_bonus.enabled {
                let min_val = sf.item_quantity_bonus.min.or(item.and_then(|i| i.item_quantity_bonus).map(|v| v as f64));
                if min_val.is_some() || sf.item_quantity_bonus.max.is_some() {
                    map_opts.map_iiq = Some(MinMax { min: min_val, max: sf.item_quantity_bonus.max, option: None });
                    has_map_filter = true;
                }
            }

            // Drop Chance → map_bonus (PoE2 waystones)
            if sf.waystone_drop_chance.enabled {
                let min_val = sf.waystone_drop_chance.min.or(item.and_then(|i| i.waystone_drop_chance).map(|v| v as f64));
                if min_val.is_some() || sf.waystone_drop_chance.max.is_some() {
                    map_opts.map_bonus = Some(MinMax { min: min_val, max: sf.waystone_drop_chance.max, option: None });
                    has_map_filter = true;
                }
            }

            // Magic Monsters → map_magic_monsters (PoE2 waystones only)
            if is_poe2 && sf.magic_monsters.enabled {
                let min_val = sf.magic_monsters.min.or(item.and_then(|i| i.magic_monsters).map(|v| v as f64));
                if min_val.is_some() || sf.magic_monsters.max.is_some() {
                    map_opts.map_magic_monsters = Some(MinMax { min: min_val, max: sf.magic_monsters.max, option: None });
                    has_map_filter = true;
                }
            }

            // Rare Monsters → map_rare_monsters (PoE2 waystones only)
            if is_poe2 && sf.rare_monsters.enabled {
                let min_val = sf.rare_monsters.min.or(item.and_then(|i| i.rare_monsters).map(|v| v as f64));
                if min_val.is_some() || sf.rare_monsters.max.is_some() {
                    map_opts.map_rare_monsters = Some(MinMax { min: min_val, max: sf.rare_monsters.max, option: None });
                    has_map_filter = true;
                }
            }

            // More Maps / More Scarabs (Nightmare Maps): neither game's trade API has a
            // map_filters id for these (map_more_maps/map_more_scarabs were silently
            // ignored), so they are not sent. The UI no longer offers them.
        }

        if has_map_filter {
            request.query.filters.map_filters = Some(MapFilterGroup {
                disabled: Some(false),
                filters: map_opts,
            });
        }
    }

    // Misc filters - area_level + PoE1 ilvl/quality + tri-state filters
    {
        let mut misc_opts = MiscFilterOptions::default();
        let mut has_misc_filter = false;

        // Helper: apply tri-state filter value ("any" = skip, "true"/"false" = set)
        fn apply_tristate(
            target: &mut Option<OptionTxt>,
            value: &str,
            has_filter: &mut bool,
        ) {
            match value {
                "true" => { *target = Some(OptionTxt::new("true")); *has_filter = true; }
                "false" => { *target = Some(OptionTxt::new("false")); *has_filter = true; }
                _ => {} // "any" = don't send
            }
        }

        // PoE1: ilvl and quality go in misc_filters (set earlier in the function)
        if misc_ilvl.is_some() {
            misc_opts.ilvl = misc_ilvl;
            has_misc_filter = true;
        }
        if misc_quality.is_some() {
            misc_opts.quality = misc_quality;
            has_misc_filter = true;
        }

        if let Some(sf) = stat_filters {
            // Area level (PoE2 only — PoE1 sends it in map_filters above)
            if is_poe2 && sf.area_level.enabled {
                let item_area = item.and_then(|i| i.area_level).map(|v| v as f64);
                let min_val = sf.area_level.min.or(item_area);
                if min_val.is_some() || sf.area_level.max.is_some() {
                    misc_opts.area_level = Some(MinMax { min: min_val, max: sf.area_level.max, option: None });
                    has_misc_filter = true;
                }
            }
            // Gem level filter
            if sf.gem_level.enabled {
                let item_gem = item.and_then(|i| i.gem_level).map(|v| v as f64);
                let min_val = sf.gem_level.min.or(item_gem);
                if min_val.is_some() || sf.gem_level.max.is_some() {
                    misc_opts.gem_level = Some(MinMax { min: min_val, max: sf.gem_level.max, option: None });
                    has_misc_filter = true;
                }
            }
            // Memory strands filter (PoE1 only)
            if !is_poe2 && sf.memory_strands.enabled {
                let item_mem = item.and_then(|i| i.memory_strands).map(|v| v as f64);
                let min_val = sf.memory_strands.min.or(item_mem);
                if min_val.is_some() || sf.memory_strands.max.is_some() {
                    misc_opts.memory_level = Some(MinMax { min: min_val, max: sf.memory_strands.max, option: None });
                    has_misc_filter = true;
                }
            }
        }

        // Tri-state misc filters (both PoE1 and PoE2)
        apply_tristate(&mut misc_opts.corrupted, &toggles.corrupted, &mut has_misc_filter);
        apply_tristate(&mut misc_opts.mirrored, &toggles.mirrored, &mut has_misc_filter);
        apply_tristate(&mut misc_opts.identified, &toggles.identified, &mut has_misc_filter);
        if !is_poe2 {
            apply_tristate(&mut misc_opts.alternate_art, &toggles.alternate_art, &mut has_misc_filter);
        }

        // Synthesised: use new tri-state field, fall back to old boolean for backward compat
        let synth_value = if toggles.synthesised != "any" {
            toggles.synthesised.as_str()
        } else if toggles.include_synthesised == Some(true) && item.map(|i| i.flag.synthesised).unwrap_or(false) {
            "true"
        } else {
            "any"
        };
        if !is_poe2 {
            apply_tristate(&mut misc_opts.synthesised_item, synth_value, &mut has_misc_filter);
        }

        // PoE1-only tri-state filters
        if !is_poe2 {
            apply_tristate(&mut misc_opts.fractured_item, &toggles.fractured, &mut has_misc_filter);
            apply_tristate(&mut misc_opts.split, &toggles.split, &mut has_misc_filter);
            apply_tristate(&mut misc_opts.crafted, &toggles.crafted, &mut has_misc_filter);
            apply_tristate(&mut misc_opts.veiled, &toggles.veiled, &mut has_misc_filter);
            apply_tristate(&mut misc_opts.foulborn_item, &toggles.foulborn, &mut has_misc_filter);
            apply_tristate(&mut misc_opts.foreseeing, &toggles.foreseeing, &mut has_misc_filter);
            // foil_variation has no "any foil" option: only "No" maps to a value
            if toggles.foil == "false" {
                misc_opts.foil = Some(OptionTxt::new("none"));
                has_misc_filter = true;
            }
            // Skip transfigured filter for gems — the type discriminator handles variant identification.
            // The trade API does not support "transfigured" as a misc filter.
            let is_transfig_gem = item.map(|i| i.flag.gem && i.flag.transfigured).unwrap_or(false);
            if !is_transfig_gem {
                apply_tristate(&mut misc_opts.transfigured, &toggles.transfigured, &mut has_misc_filter);
            }
            apply_tristate(&mut misc_opts.gem_soulcore, &toggles.vaal_gem, &mut has_misc_filter);
            apply_tristate(&mut misc_opts.crucible_item, &toggles.crucible, &mut has_misc_filter);
            apply_tristate(&mut misc_opts.searing_item, &toggles.searing, &mut has_misc_filter);
            apply_tristate(&mut misc_opts.tangled_item, &toggles.tangled, &mut has_misc_filter);

            // Built-in support for imbued gems (PoE1 3.28+)
            if toggles.built_in_support != "any" && !toggles.built_in_support.is_empty() {
                misc_opts.built_in_support = Some(OptionTxt::new("true"));
                has_misc_filter = true;
            }

            // Scourge tier (MinMax, PoE1 only)
            if item.map(|i| i.flag.scourged).unwrap_or(false) {
                if let Some(tier) = item.and_then(|i| i.scourge_tier) {
                    misc_opts.scourge_tier = Some(MinMax { min: Some(tier as f64), max: None, option: None });
                    has_misc_filter = true;
                }
            }

            // Talisman tier (MinMax, PoE1 only)
            if let Some(tier) = item.and_then(|i| i.talisman_tier) {
                misc_opts.talisman_tier = Some(MinMax { min: Some(tier as f64), max: None, option: None });
                has_misc_filter = true;
            }

        }

        if has_misc_filter {
            request.query.filters.misc_filters = Some(MiscFilterGroup {
                disabled: Some(false),
                filters: misc_opts,
            });
        }
    }

    // ===== Socket Filters (PoE1 only) =====
    if !is_poe2 {
        if let Some(ref sf) = stat_filters {
            let mut has_socket_filter = false;
            let mut socket_opts = SocketFilterOptions::default();

            if sf.sockets.enabled {
                if let Some(min) = sf.sockets.min {
                    socket_opts.sockets = Some(MinMaxInt {
                        min: Some(min as i32),
                        max: sf.sockets.max.map(|v| v as i32),
                    });
                    has_socket_filter = true;
                }
            }

            if sf.links.enabled {
                if let Some(min) = sf.links.min {
                    socket_opts.links = Some(MinMaxInt {
                        min: Some(min as i32),
                        max: sf.links.max.map(|v| v as i32),
                    });
                    has_socket_filter = true;
                }
            }

            if has_socket_filter {
                request.query.filters.socket_filters = Some(SocketFilterGroup {
                    disabled: Some(false),
                    filters: socket_opts,
                });
            }
        }
    }

    // ===== Requirement Filters =====
    if let Some(sf) = stat_filters {
        let mut req_opts = ReqFilterOptions::default();
        let mut has_req_filter = false;

        if sf.req_level.enabled {
            let item_req = item.and_then(|i| i.required_level).map(|v| v as f64);
            let min_val = sf.req_level.min.or(item_req);
            if min_val.is_some() || sf.req_level.max.is_some() {
                req_opts.lvl = Some(MinMax { min: min_val, max: sf.req_level.max, option: None });
                has_req_filter = true;
            }
        }
        if sf.req_str.enabled {
            let item_req = item.and_then(|i| i.req_str).map(|v| v as f64);
            let min_val = sf.req_str.min.or(item_req);
            if min_val.is_some() || sf.req_str.max.is_some() {
                req_opts.str = Some(MinMax { min: min_val, max: sf.req_str.max, option: None });
                has_req_filter = true;
            }
        }
        if sf.req_dex.enabled {
            let item_req = item.and_then(|i| i.req_dex).map(|v| v as f64);
            let min_val = sf.req_dex.min.or(item_req);
            if min_val.is_some() || sf.req_dex.max.is_some() {
                req_opts.dex = Some(MinMax { min: min_val, max: sf.req_dex.max, option: None });
                has_req_filter = true;
            }
        }
        if sf.req_int.enabled {
            let item_req = item.and_then(|i| i.req_int).map(|v| v as f64);
            let min_val = sf.req_int.min.or(item_req);
            if min_val.is_some() || sf.req_int.max.is_some() {
                req_opts.int = Some(MinMax { min: min_val, max: sf.req_int.max, option: None });
                has_req_filter = true;
            }
        }

        if has_req_filter {
            request.query.filters.req_filters = Some(ReqFilterGroup {
                disabled: Some(false),
                filters: req_opts,
            });
        }
    }

    request
}

/// Build a stat filter for PoE1 map influence implicit mods.
/// These use option-based filters where "#" represents an entity name, not a number.
/// The normal normalize→lookup pipeline can't match these because it only replaces
/// digit sequences with "#", but influence mods have text wildcards (entity names).
/// Returns None if the mod is not an influence mod.
fn build_influence_stat_filter(parsed_text: &str, is_poe2: bool) -> Option<StatFilter> {
    let text_lower = parsed_text.to_lowercase();

    // Try each influence pattern
    let (pattern_key, entity) = if let Some(entity) = text_lower.strip_prefix("area is influenced by ") {
        ("area is influenced by #", entity.trim())
    } else if let Some(entity) = text_lower.strip_prefix("map is occupied by ") {
        ("map is occupied by #", entity.trim())
    } else if let Some(rest) = text_lower.strip_prefix("map contains ") {
        // "map contains al-hezmin's citadel" → entity = "al-hezmin"
        if let Some(name) = rest.strip_suffix("'s citadel") {
            ("map contains #'s citadel", name.trim())
        } else {
            return None;
        }
    } else {
        return None;
    };

    // Look up the pattern in the filter DB (key is the pattern with # wildcard)
    let candidates = crate::services::filter_service::lookup_by_normalized_text(pattern_key, is_poe2);
    let entry = candidates.iter().find(|c| c.category_label.eq_ignore_ascii_case("Implicit"))?;

    // Find the option ID that matches the entity name
    let option = entry.entry.option.as_ref()?;
    let opt = option.options.iter().find(|o| o.text.to_lowercase() == entity)?;

    log_to_file(&format!("         INFLUENCE MATCH: id='{}', option={} ('{}')",
        entry.entry.id, opt.id, opt.text));

    Some(StatFilter {
        id: entry.entry.id.clone(),
        value: Some(MinMax {
            min: None,
            max: None,
            option: Some(opt.id.to_string()),
        }),
        disabled: None,
    })
}

/// Normalize option text for comparison: replace digit sequences (with optional %) to "#"
fn normalize_option_text(text: &str) -> String {
    OPTION_TEXT_DIGITS.replace_all(text, "#").to_string()
}

/// Build a stat filter for cluster jewel enchant mods that use option dropdowns.
/// E.g., "Added Small Passive Skills grant: Minions deal 10% increased Damage"
/// → filter id "enchant.stat_3948993189" with option=17
fn build_cluster_enchant_stat_filter(parsed_text: &str, is_poe2: bool) -> Option<StatFilter> {
    let text_lower = parsed_text.to_lowercase();

    // Extract variant text after "added small passive skills grant: "
    let variant = text_lower.strip_prefix("added small passive skills grant: ")?;
    let variant = variant.trim();

    // Look up the base pattern in the filter DB
    let candidates = crate::services::filter_service::lookup_by_normalized_text(
        "added small passive skills grant: #", is_poe2,
    );
    let entry = candidates.iter().find(|c| c.category_label.eq_ignore_ascii_case("Enchant"))?;

    // Find the matching option — normalize numbers to # on both sides for robust comparison
    let variant_normalized = normalize_option_text(variant);
    let option = entry.entry.option.as_ref()?;
    let opt = option.options.iter().find(|o| {
        // Options can be multi-line (\n separated); match against any line
        o.text.split('\n').any(|line| normalize_option_text(&line.to_lowercase()) == variant_normalized)
    })?;

    log_to_file(&format!("         CLUSTER ENCHANT MATCH: id='{}', option={} ('{}')",
        entry.entry.id, opt.id, opt.text));

    Some(StatFilter {
        id: entry.entry.id.clone(),
        value: Some(MinMax { min: None, max: None, option: Some(opt.id.to_string()) }),
        disabled: None,
    })
}

/// Build a stat filter for anointment enchant mods ("Allocates X").
/// PoE1 uses a single "Allocates #" entry with option dropdowns (like cluster jewels).
/// PoE2 uses individual entries per passive — this function returns None so normal matching applies.
fn build_anoint_stat_filter(parsed_text: &str, is_poe2: bool) -> Option<StatFilter> {
    let text_lower = parsed_text.to_lowercase();

    // Extract passive name after "allocates "
    let passive_name = text_lower.strip_prefix("allocates ")?;
    let passive_name = passive_name.trim();

    // Look up "allocates #" base pattern in filter DB
    let candidates = crate::services::filter_service::lookup_by_normalized_text(
        "allocates #", is_poe2,
    );
    let entry = candidates.iter().find(|c| c.category_label.eq_ignore_ascii_case("Enchant"))?;

    // Find matching option by passive name
    let option = entry.entry.option.as_ref()?;
    let opt = option.options.iter().find(|o| {
        o.text.to_lowercase().trim() == passive_name
    })?;

    log_to_file(&format!("         ANOINT MATCH: id='{}', option={} ('{}')",
        entry.entry.id, opt.id, opt.text));

    Some(StatFilter {
        id: entry.entry.id.clone(),
        value: Some(MinMax { min: None, max: None, option: Some(opt.id.to_string()) }),
        disabled: None,
    })
}

/// Build stat filters from item mods
/// Matches mods against filter database and extracts min/max values
/// enabled_mod_indices: Optional list of mod indices to include (None = all mods)
/// mod_adjustments: Optional user-provided min/max overrides for specific mods
/// A mod the user can search either in its own category or as Explicit (the
/// "fractured_as_explicit_indices"): fractured, revealed desecrated (PoE2) and
/// crafted incl. essences (PoE2). An Explicit filter matches the stat from any of
/// these sources, so Explicit is the wider search. Verified live, Dec 3 2026, by
/// searching the category alone and together with the explicit stat (an item
/// can't roll the stat twice): desecrated fire res ≥ 36, rare body armours,
/// 7,473 both ways; crafted fire res ≥ 1, rare body armours, 9,335 both ways.
/// PoE1 crafted mods are not verified, so they stay Crafted. Unrevealed mods
/// have no stat to search.
fn has_explicit_alternative(m: &ItemModifier, is_poe2: bool) -> bool {
    m.affix_flag.fractured
        || (m.affix_flag.desecrated && !m.affix_flag.veiled)
        || (is_poe2 && m.affix_flag.crafted)
}

/// fractured_as_explicit_indices: Optional list of fractured, desecrated or (PoE2) crafted mod indices to search as Explicit instead
fn build_stat_filters(
    item: &ItemData,
    filter_data: &FilterData,
    enabled_mod_indices: Option<&[usize]>,
    mod_adjustments: Option<&[ModAdjustment]>,
    fractured_as_explicit_indices: Option<&[usize]>,
) -> Vec<StatFilter> {
    let mut filters = Vec::new();

    log_to_file("--- Building Stat Filters ---");
    log_to_file(&format!("Filter database loaded: {} categories", filter_data.result.len()));
    for cat in &filter_data.result {
        log_to_file(&format!("  Category '{}': {} entries", cat.label, cat.entries.len()));
    }

    // Log enabled mod indices
    match enabled_mod_indices {
        Some(indices) => log_to_file(&format!("Enabled mod indices: {:?}", indices)),
        None => log_to_file("Enabled mod indices: ALL"),
    }

    // Pre-pass: handle multi-line continuation groups.
    // Filter DB stores some mods as "Line1\nLine2" entries. The parser creates separate
    // ItemModifiers per line. We combine them here and match as a group.
    let groups = build_mod_groups(&item.all_mods);
    let mut combined_indices: std::collections::HashSet<usize> = std::collections::HashSet::new();

    for (primary_idx, continuation_indices) in &groups {
        if continuation_indices.is_empty() {
            continue; // Single-line mods handled in the per-mod loop below
        }

        let group_indices: Vec<usize> = std::iter::once(*primary_idx)
            .chain(continuation_indices.iter().copied())
            .collect();

        // Check if any mod in the group is enabled
        let any_enabled = if let Some(indices) = enabled_mod_indices {
            group_indices.iter().any(|i| indices.contains(i))
        } else {
            true
        };

        if !any_enabled {
            continue;
        }

        let primary_mod = &item.all_mods[*primary_idx];
        let affix_type = if has_explicit_alternative(primary_mod, item.is_poe2) {
            if let Some(indices) = fractured_as_explicit_indices {
                if indices.contains(primary_idx) { "Explicit" } else { primary_mod.affix_flag.get_type_name() }
            } else {
                primary_mod.affix_flag.get_type_name()
            }
        } else if primary_mod.mod_kind == ModKind::Unique {
            "Unique"
        } else if primary_mod.mod_kind == ModKind::Implicit {
            "Implicit"
        } else {
            primary_mod.affix_flag.get_type_name()
        };

        let group_mods: Vec<&ItemModifier> = group_indices.iter()
            .map(|&i| &item.all_mods[i])
            .collect();

        log_to_file(&format!("[Mod Group {}-{}] Attempting multi-line match ({} lines)",
            primary_idx, group_indices.last().unwrap(), group_mods.len()));

        if let Some(result) = try_combined_multiline_match(&group_mods, affix_type, item) {
            if result.is_fetched {
                // The user's min/max: the first line of the group that has one. The
                // number can be on a later line (PoE2 tablets: "Adds Irradiated to
                // a Map" + "7 uses remaining"), whose row reports its own index.
                let adj = mod_adjustments.and_then(|adjs| {
                    group_indices.iter().find_map(|gi| adjs.iter().find(|a| a.mod_index == *gi))
                });
                let (final_min, final_max) = resolve_search_bounds(&result, adj);

                // For exact-value mods (e.g., timeless jewel seeds), force max = min
                let (final_min, final_max) = if primary_mod.use_exact_value {
                    log_to_file(&format!("         EXACT VALUE: setting max=min={:?}", final_min));
                    (final_min, final_min)
                } else {
                    (final_min, final_max)
                };

                log_to_file(&format!("         MULTI-LINE MATCHED: id='{}', min={:?}, max={:?}",
                    result.id, final_min, final_max));

                filters.push(StatFilter {
                    id: result.id,
                    value: Some(MinMax {
                        min: final_min,
                        max: final_max,
                        option: None,
                    }),
                    disabled: None,
                });

                // Mark all indices as handled so the per-mod loop skips them
                combined_indices.extend(group_indices);
            }
        }
    }

    for (i, item_mod) in item.all_mods.iter().enumerate() {
        // Skip mods already handled by combined multi-line matching
        if combined_indices.contains(&i) {
            log_to_file(&format!("[Mod {}] SKIPPED (part of combined multi-line group)", i));
            continue;
        }
        // Skip mods that are not enabled
        if let Some(indices) = enabled_mod_indices {
            if !indices.contains(&i) {
                log_to_file(&format!("[Mod {}] SKIPPED (disabled by user)", i));
                continue;
            }
        }

        // Special handling for veiled mods (PoE1 only)
        // "Veiled Prefix" → veiled.mod_65000, "Veiled Suffix" → veiled.mod_63099
        // These don't match the normal text lookup pipeline.
        if item_mod.affix_flag.veiled && !item.is_poe2 {
            let veiled_id = if item_mod.parsed_text.to_lowercase().contains("prefix") {
                "veiled.mod_65000"
            } else {
                "veiled.mod_63099"
            };
            log_to_file(&format!("[Mod {}] VEILED: '{}' -> id='{}'", i, item_mod.parsed_text, veiled_id));
            filters.push(StatFilter {
                id: veiled_id.to_string(),
                value: Some(MinMax { min: None, max: None, option: None }),
                disabled: None,
            });
            continue;
        }

        // Special handling for PoE1 map influence implicit mods.
        // The filter DB uses "#" as a text wildcard (entity name), not a number placeholder,
        // so the normal normalize→lookup pipeline can't match these.
        if item.flag.map && !item.is_poe2 && item_mod.affix_flag.implicit {
            if let Some(influence_filter) = build_influence_stat_filter(&item_mod.parsed_text, item.is_poe2) {
                filters.push(influence_filter);
                continue; // Skip normal filter matching
            }
        }

        // Special handling for cluster jewel enchant mods with option dropdowns.
        // The filter DB uses "#" as a text wildcard (option text), not a number placeholder.
        if item.flag.cluster_jewel && item_mod.affix_flag.enchant {
            if let Some(enchant_filter) = build_cluster_enchant_stat_filter(&item_mod.parsed_text, item.is_poe2) {
                filters.push(enchant_filter);
                continue;
            }
        }

        // Special handling for anointment enchant mods ("Allocates X").
        // PoE1: filter DB has "Allocates #" with option dropdowns (like cluster jewels).
        // PoE2: filter DB has individual entries — fall through to normal matching.
        if item_mod.affix_flag.enchant {
            let text_lower = item_mod.parsed_text.to_lowercase();
            if text_lower.starts_with("allocates ") {
                if let Some(anoint_filter) = build_anoint_stat_filter(&item_mod.parsed_text, item.is_poe2) {
                    filters.push(anoint_filter);
                    continue;
                }
                // Fall through to normal matching (works for PoE2 individual entries)
            }
        }

        // Determine affix type from affix_flag
        // For fractured and desecrated mods, allow override to search as Explicit instead
        // For unique mods (ModKind::Unique), use "Unique" which maps to empty label
        // via get_affix_label → searches ALL categories without preference
        let affix_type = if has_explicit_alternative(item_mod, item.is_poe2) {
            if let Some(indices) = fractured_as_explicit_indices {
                if indices.contains(&i) {
                    "Explicit"
                } else {
                    item_mod.affix_flag.get_type_name()
                }
            } else {
                item_mod.affix_flag.get_type_name()
            }
        } else if item_mod.mod_kind == ModKind::Unique {
            "Unique" // Maps to "" in get_affix_label → category-agnostic matching
        } else if item_mod.mod_kind == ModKind::Implicit {
            "Implicit" // Descriptor-identified implicits may not have affix_flag.implicit set
        } else {
            item_mod.affix_flag.get_type_name()
        };

        log_to_file(&format!("[Mod {}] Attempting to match: '{}'", i, item_mod.parsed_text));
        log_to_file(&format!("         Affix type: {}", affix_type));

        if let Some(result) = match_mod_to_filter(&item_mod.parsed_text, affix_type, item, filter_data) {
            if result.is_fetched {
                // Check if user provided an adjustment for this mod
                let adj = mod_adjustments
                    .and_then(|adjs| adjs.iter().find(|a| a.mod_index == i));
                let (final_min, final_max) = resolve_search_bounds(&result, adj);

                // For exact-value mods (e.g., timeless jewel seeds), force max = min
                let (final_min, final_max) = if item_mod.use_exact_value {
                    log_to_file(&format!("         EXACT VALUE: setting max=min={:?}", final_min));
                    (final_min, final_min)
                } else {
                    (final_min, final_max)
                };

                log_to_file(&format!("         MATCHED: id='{}', min={:?}, max={:?}", result.id, final_min, final_max));
                filters.push(StatFilter {
                    id: result.id,
                    value: Some(MinMax {
                        min: final_min,
                        max: final_max,
                        option: None,
                    }),
                    disabled: None,
                });
            } else {
                log_to_file(&format!("         NO MATCH FOUND"));
            }
        } else {
            log_to_file(&format!("         NO RESULT RETURNED"));
        }
    }

    log_to_file(&format!("--- Total stat filters built: {} ---", filters.len()));
    filters
}

/// Build stat filters from pseudo-mod filter settings
/// Returns a list of StatFilter entries for enabled pseudo-mods
/// Select the best matching filter candidate considering:
/// 1. Affix category (Explicit, Implicit, etc.)
/// 2. Item context (weapon/armour) for Local qualifier preference
///
/// When multiple candidates match the same normalized text (e.g., a "(Local)" variant
/// and a global variant), uses the item's equipment flags to prefer the correct one.
pub(crate) fn select_best_candidate<'a>(
    candidates: &'a [crate::services::filter_service::FilterLookupEntry],
    label: &str,
    flag: &crate::parser::ItemFlag,
    item_class: &str,
    lookup_key: &str,
) -> Option<&'a crate::services::filter_service::FilterLookupEntry> {
    if candidates.is_empty() {
        return None;
    }

    // First, filter to candidates in the correct affix category
    let category_matches: Vec<&crate::services::filter_service::FilterLookupEntry> = if !label.is_empty() {
        candidates.iter()
            .filter(|c| category_matches_label(&c.category_label, label))
            .collect()
    } else {
        Vec::new()
    };

    let pool = if category_matches.is_empty() {
        // Category-agnostic fallback (unique mods use label "", or no entry in the
        // requested category). Never pick Pseudo — its texts often equal explicit
        // texts (e.g. "#% increased Movement Speed") but search the item total.
        // Order: Explicit > Implicit > everything else (stable within each group).
        let mut fallback: Vec<&crate::services::filter_service::FilterLookupEntry> = candidates.iter()
            .filter(|c| !c.category_label.eq_ignore_ascii_case("Pseudo"))
            .collect();
        fallback.sort_by_key(|c| fallback_category_rank(&c.category_label));
        fallback
    } else {
        category_matches
    };

    if pool.len() <= 1 {
        return pool.first().copied();
    }

    // Multiple candidates in the same category: use qualifier metadata to disambiguate
    // For weapons: always prefer (Local) — all local mods apply
    // For armour (non-weapon): only prefer (Local) for defensive mods (armour/evasion/ES)
    //   Offensive mods like attack speed or damage leech are global on armour pieces
    let wants_local = if flag.weapon {
        true
    } else if flag.armour {
        lookup_key.contains("armour")
            || lookup_key.contains("evasion")
            || lookup_key.contains("energy shield")
            || lookup_key.contains("block")
            || lookup_key.contains("stun")
    } else {
        false
    };

    if wants_local {
        // First, check for equipment-class qualifier match (e.g., (Staves), (Shields))
        // These are more specific than (Local) and should take priority
        if !item_class.is_empty() {
            let item_class_lower = item_class.to_lowercase();
            if let Some(typed) = pool.iter().find(|c| {
                c.original_qualifier.as_deref()
                    .map(|q| q.eq_ignore_ascii_case(&item_class_lower)
                          || item_class_lower.contains(&q.to_lowercase()))
                    .unwrap_or(false)
            }) {
                log_to_file(&format!("         Selected ({}) variant for {} item",
                    typed.original_qualifier.as_deref().unwrap_or("?"), item_class));
                return Some(typed);
            }
        }

        // Prefer the (Local) variant for weapons and armour
        // Note: qualifier is stored lowercase (from lowercased key), so compare case-insensitively
        if let Some(local) = pool.iter().find(|c| {
            c.original_qualifier.as_deref()
                .map(|q| q.eq_ignore_ascii_case("local"))
                .unwrap_or(false)
        }) {
            log_to_file("         Selected (Local) variant for weapon/armour item");
            return Some(local);
        }
    } else {
        // Prefer the non-Local variant (no qualifier or a different qualifier)
        if let Some(non_local) = pool.iter().find(|c| {
            c.original_qualifier.is_none()
                || !c.original_qualifier.as_deref()
                    .map(|q| q.eq_ignore_ascii_case("local"))
                    .unwrap_or(false)
        }) {
            return Some(non_local);
        }
    }

    // Default: first in pool
    pool.first().copied()
}

/// Match a mod text against the filter database using O(1) HashMap lookup.
///
/// Pipeline:
/// 1. Normalize mod text → HashMap key (strip tiers, reduced→increased, numbers→#, lowercase)
/// 2. Look up in pre-built HashMap (populated during filter cache)
/// 3. Select best match by affix category and qualifier preference
/// 4. Apply context-dependent ID switching and extract min/max values
fn match_mod_to_filter(
    mod_text: &str,
    affix_type: &str,
    item: &ItemData,
    _filter_data: &FilterData,
) -> Option<ModMatchResult> {
    // Build the lookup key: strip tiers, normalize text, replace numbers with #, lowercase
    let lookup_key = normalize_mod_to_lookup_key(mod_text);

    log_to_file(&format!("         Lookup key: '{}'", lookup_key));
    println!("[ModMatch] Input: '{}' -> Key: '{}'", mod_text, lookup_key);

    // Get the label for this affix type
    let label = get_affix_label(affix_type);
    log_to_file(&format!("         Looking in category: '{}'", if label.is_empty() { "all" } else { label }));

    // O(1) HashMap lookup instead of O(n) regex compilation scan
    let mut candidates = crate::services::filter_service::lookup_by_normalized_text(
        &lookup_key,
        item.is_poe2,
    );

    // Try antonym swap if primary lookup fails (increased ↔ reduced, more ↔ less)
    let mut antonym_swapped = false;
    if candidates.is_empty() {
        if let Some(swapped) = swap_mod_antonyms(&lookup_key) {
            log_to_file(&format!("         Trying antonym swap: '{}'", swapped));
            candidates = crate::services::filter_service::lookup_by_normalized_text(
                &swapped,
                item.is_poe2,
            );
            if !candidates.is_empty() {
                antonym_swapped = true;
            }
        }
    }

    // Try plural↔singular swap if still not found
    // e.g., "# charges" ↔ "# charge", "# seconds" ↔ "# second"
    if candidates.is_empty() {
        if let Some(swapped) = swap_plural_singular(&lookup_key) {
            log_to_file(&format!("         Trying plural/singular swap: '{}'", swapped));
            candidates = crate::services::filter_service::lookup_by_normalized_text(
                &swapped,
                item.is_poe2,
            );
        }
    }

    // Try stripping inline parenthetical annotations if still not found.
    // PoE clipboard can include variant annotations like "(Animated Weapons-Summoned Spectral Wolves)"
    // that don't appear in filter entries. Known markers (crafted, implicit, etc.) are already
    // stripped by AffixFlag::parse(), so remaining parens are safe to remove as a fallback.
    if candidates.is_empty() {
        let stripped = INLINE_PAREN_PATTERN.replace_all(&lookup_key, "").to_string();
        if stripped != lookup_key {
            log_to_file(&format!("         Trying inline paren strip: '{}'", stripped));
            candidates = crate::services::filter_service::lookup_by_normalized_text(
                &stripped,
                item.is_poe2,
            );
            // Also try antonym swap on the stripped key
            if candidates.is_empty() {
                if let Some(swapped) = swap_mod_antonyms(&stripped) {
                    candidates = crate::services::filter_service::lookup_by_normalized_text(
                        &swapped,
                        item.is_poe2,
                    );
                    if !candidates.is_empty() {
                        antonym_swapped = true;
                    }
                }
            }
            // Also try plural/singular swap on the stripped key
            if candidates.is_empty() {
                if let Some(swapped) = swap_plural_singular(&stripped) {
                    candidates = crate::services::filter_service::lookup_by_normalized_text(
                        &swapped,
                        item.is_poe2,
                    );
                }
            }
        }
    }

    // Try article-number swap: "# additional Xs" → "an additional X"
    if candidates.is_empty() {
        let article_candidates = try_article_number_fallback(&lookup_key, item.is_poe2);
        if !article_candidates.is_empty() {
            log_to_file(&format!("         Found via article swap: {} candidate(s)", article_candidates.len()));
            candidates = article_candidates;
        }
    }

    // Try chance prefix: "X on Hit" → "#% chance to X on Hit"
    if candidates.is_empty() {
        let chance_candidates = try_chance_prefix_fallback(&lookup_key, item.is_poe2);
        if !chance_candidates.is_empty() {
            log_to_file(&format!("         Found via chance prefix: {} candidate(s)", chance_candidates.len()));
            candidates = chance_candidates;
        }
    }

    // Try text alias: known clipboard→DB text mappings
    if candidates.is_empty() {
        let alias_candidates = try_text_alias_fallback(&lookup_key, item.is_poe2);
        if !alias_candidates.is_empty() {
            log_to_file(&format!("         Found via text alias: {} candidate(s)", alias_candidates.len()));
            candidates = alias_candidates;
        }
    }

    // Try flat-to-range: "# TYPE damage" → "# to # TYPE damage"
    if candidates.is_empty() {
        let range_candidates = try_flat_to_range_fallback(&lookup_key, item.is_poe2);
        if !range_candidates.is_empty() {
            log_to_file(&format!("         Found via flat-to-range: {} candidate(s)", range_candidates.len()));
            candidates = range_candidates;
        }
    }

    if candidates.is_empty() {
        log_to_file("         NOT FOUND (no HashMap match)");
        return Some(ModMatchResult::unfetched(mod_text));
    }

    log_to_file(&format!("         Found {} candidate(s) in HashMap", candidates.len()));

    // Select best match: prefer matching affix category, then use qualifier-aware selection
    let matched = select_best_candidate(&candidates, label, &item.flag, &item.item_class, &lookup_key);

    let matched = match matched {
        Some(m) => m,
        None => {
            log_to_file("         NOT FOUND (no category match)");
            return Some(ModMatchResult::unfetched(mod_text));
        }
    };

    let entry = &matched.entry;
    log_to_file(&format!("         FOUND in '{}': id='{}', text='{}', qualifier={:?}",
        matched.category_label, entry.id, entry.text, matched.original_qualifier));

    // Apply context-dependent ID switching (only to IDs that exist in the DB)
    let final_id = switch_entry_id_checked(&entry.id, item);

    Some(build_match_result(final_id, entry, mod_text, antonym_swapped))
}

/// Context-dependent ID switching, guarded against stale hard-coded IDs.
/// A switch target that is not in the loaded filter DB would make the trade API
/// reject the whole search (HTTP 400), so the matched entry's ID is kept instead.
fn switch_entry_id_checked(entry_id: &str, item: &ItemData) -> String {
    let switched = if item.is_poe2 {
        switch_poe2_entry_id(entry_id, &item.flag, &item.name)
    } else {
        switch_poe1_entry_id(entry_id, &item.flag, &item.name)
    };
    if switched == entry_id {
        return switched;
    }
    if !crate::services::filter_service::stat_id_known(&switched, item.is_poe2) {
        log_to_file(&format!(
            "         ID switch '{}' -> '{}' SKIPPED (target not in filter DB)",
            entry_id, switched
        ));
        return entry_id.to_string();
    }
    log_to_file(&format!("         ID switched: '{}' -> '{}'", entry_id, switched));
    switched
}

/// Build a fetched ModMatchResult: extract display-space values from the mod text
/// and convert them to stat-space search bounds (see SEARCH THRESHOLD RULE).
fn build_match_result(
    final_id: String,
    entry: &crate::services::filter_service::FilterResultEntrie,
    mod_text: &str,
    antonym_swapped: bool,
) -> ModMatchResult {
    // Extract values from the ORIGINAL mod text (has actual numbers)
    let (dmin, dmax) = extract_min_max(mod_text, &entry.text);
    let (min, max) = display_to_stat_bounds(dmin, dmax, antonym_swapped);
    log_to_file(&format!(
        "         Extracted values: display min={:?} max={:?} -> search min={:?} max={:?}{}",
        dmin, dmax, min, max, if antonym_swapped { " (antonym swap: negated+swapped)" } else { "" }
    ));

    ModMatchResult {
        id: final_id,
        affix_type: entry.entry_type.clone(),
        min,
        max,
        is_fetched: true,
        original_text: mod_text.to_string(),
        antonym_swapped,
        value_offset: multi_value_offset(mod_text, &entry.text),
        valued: entry.text.contains('#'),
    }
}

/// Category preference when no category-specific candidate exists.
fn fallback_category_rank(label: &str) -> u8 {
    if label.eq_ignore_ascii_case("Explicit") {
        0
    } else if label.eq_ignore_ascii_case("Implicit") {
        1
    } else {
        2
    }
}

/// Whether a filter DB category label satisfies the requested affix label.
/// PoE2 renamed the "Rune" category to "Augment" (ids still `rune.stat_*`);
/// accept both so older cached filter DBs keep working.
fn category_matches_label(category_label: &str, label: &str) -> bool {
    if category_label.eq_ignore_ascii_case(label) {
        return true;
    }
    let is_rune_label = |l: &str| l.eq_ignore_ascii_case("Augment") || l.eq_ignore_ascii_case("Rune");
    is_rune_label(label) && is_rune_label(category_label)
}

/// Get the filter label for an affix type
fn get_affix_label(affix_type: &str) -> &'static str {
    match affix_type.to_lowercase().as_str() {
        "explicit" => "Explicit",
        "implicit" => "Implicit",
        "enchant" => "Enchant",
        "crafted" => "Crafted",
        "fractured" => "Fractured",
        // PoE2 trade DB category is "Augment" (formerly "Rune"); see category_matches_label
        "rune" | "augment" => "Augment",
        "desecrated" => "Desecrated",
        "scourge" => "Scourge",
        "veiled" => "Veiled",
        _ => "",
    }
}

// ============================================================================
// MULTI-LINE MOD MATCHING
// ============================================================================
// The filter database stores some mods as multi-line entries with \n separators.
// The parser creates separate ItemModifier entries per line, with is_continuation
// marking secondary lines. These helpers combine continuation groups for matching.
// ============================================================================

/// Group mods into (primary_index, continuation_indices) pairs.
/// Mirrors the frontend's groupedMods() logic in ModList.tsx.
fn build_mod_groups(mods: &[ItemModifier]) -> Vec<(usize, Vec<usize>)> {
    let mut groups: Vec<(usize, Vec<usize>)> = Vec::new();
    for (i, m) in mods.iter().enumerate() {
        if m.is_continuation && !groups.is_empty() {
            groups.last_mut().unwrap().1.push(i);
        } else {
            groups.push((i, Vec::new()));
        }
    }
    groups
}

/// Attempt to match a group of continuation mods as a single multi-line filter entry.
///
/// Pipeline:
/// 1. Join texts with \n → normalize → lookup
/// 2. Try antonym swap, plural/singular swap
/// 3. If still no match: strip inline parens from each line, rejoin, retry
/// 4. Use select_best_candidate() for category-aware selection
/// 5. Apply context-dependent ID switching
fn try_combined_multiline_match(
    mods: &[&ItemModifier],
    affix_type: &str,
    item: &ItemData,
) -> Option<ModMatchResult> {
    // Build combined text from all mods in the group
    let combined_text: String = mods.iter()
        .map(|m| m.parsed_text.as_str())
        .collect::<Vec<_>>()
        .join("\n");

    let label = get_affix_label(affix_type);

    // Try direct combined lookup
    if let Some(result) = try_multiline_key(&combined_text, label, item) {
        return Some(result);
    }

    // Fallback: strip inline parenthetical annotations from each line and retry
    let stripped_combined: String = mods.iter()
        .map(|m| INLINE_PAREN_PATTERN.replace_all(&m.parsed_text, "").to_string())
        .collect::<Vec<_>>()
        .join("\n");

    if stripped_combined != combined_text {
        log_to_file(&format!("         Multi-line paren-stripped: '{}'",
            stripped_combined.replace('\n', "\\n")));
        if let Some(result) = try_multiline_key(&stripped_combined, label, item) {
            return Some(result);
        }
    }

    None
}

/// Helper: attempt a single key lookup for a multi-line combined mod.
/// Tries the key directly, then antonym swap, then plural/singular swap.
fn try_multiline_key(
    combined_text: &str,
    label: &str,
    item: &ItemData,
) -> Option<ModMatchResult> {
    let lookup_key = normalize_mod_to_lookup_key(combined_text);
    let mut antonym_swapped = false;

    log_to_file(&format!("         Multi-line combined key: '{}'",
        lookup_key.replace('\n', "\\n")));

    // Direct lookup
    let mut candidates = crate::services::filter_service::lookup_by_normalized_text(
        &lookup_key, item.is_poe2,
    );

    // Try antonym swap
    if candidates.is_empty() {
        if let Some(swapped) = swap_mod_antonyms(&lookup_key) {
            candidates = crate::services::filter_service::lookup_by_normalized_text(
                &swapped, item.is_poe2,
            );
            if !candidates.is_empty() {
                antonym_swapped = true;
            }
        }
    }

    // Try plural/singular swap
    if candidates.is_empty() {
        if let Some(swapped) = swap_plural_singular(&lookup_key) {
            candidates = crate::services::filter_service::lookup_by_normalized_text(
                &swapped, item.is_poe2,
            );
        }
    }

    if candidates.is_empty() {
        return None;
    }

    log_to_file(&format!("         Multi-line found {} candidate(s)", candidates.len()));

    let matched = select_best_candidate(&candidates, label, &item.flag, &item.item_class, &lookup_key)?;
    let entry = &matched.entry;

    log_to_file(&format!("         MULTI-LINE FOUND: id='{}', text='{}'",
        entry.id, entry.text.replace('\n', "\\n")));

    // Apply context-dependent ID switching (only to IDs that exist in the DB)
    let final_id = switch_entry_id_checked(&entry.id, item);

    // Extract min/max from the combined text
    Some(build_match_result(final_id, entry, combined_text, antonym_swapped))
}

/// Signed numeric values of a mod line (tier ranges stripped), as displayed.
fn mod_display_numbers(mod_text: &str) -> Vec<f64> {
    let stripped = TIER_RANGE_PATTERN.replace_all(mod_text, "$1");
    let stripped = TIER_SINGLE_PATTERN.replace_all(&stripped, "$1");
    DECIMAL_PATTERN
        .find_iter(&stripped)
        .filter_map(|m| m.as_str().parse().ok())
        .collect()
}

/// The single value the trade API compares for this mod, in display space.
/// Multi-value stats (≥2 `#` in the filter text, e.g. "Adds # to # Physical Damage")
/// are compared by the trade API against the AVERAGE of their values.
fn mod_search_value(mod_text: &str, filter_text: &str) -> Option<f64> {
    // A stat without "#" has no value to compare (yes/no): see ModMatchResult::valued
    if !filter_text.contains('#') {
        return None;
    }
    let nums = mod_display_numbers(mod_text);
    let first = *nums.first()?;
    let hash_count = HASH_PATTERN.find_iter(filter_text).count();
    if hash_count >= 2 && nums.len() >= 2 {
        let n = hash_count.min(nums.len());
        Some(nums[..n].iter().sum::<f64>() / n as f64)
    } else {
        Some(first)
    }
}

/// average − first value for multi-value mods (0.0 otherwise); see ModMatchResult::value_offset.
fn multi_value_offset(mod_text: &str, filter_text: &str) -> f64 {
    match (mod_display_numbers(mod_text).first(), mod_search_value(mod_text, filter_text)) {
        (Some(first), Some(search)) => search - first,
        _ => 0.0,
    }
}

/// Extract DISPLAY-space search bounds from mod text based on the filter pattern
/// (ports ModFilter.GetMinMaxEntrie). Signs are kept; multi-value mods use the
/// average; the bound direction follows the SEARCH THRESHOLD RULE.
/// Convert with display_to_stat_bounds() before sending.
fn extract_min_max(mod_text: &str, filter_text: &str) -> (Option<f64>, Option<f64>) {
    match mod_search_value(mod_text, filter_text) {
        Some(v) => display_threshold(v),
        None => (None, None),
    }
}

/// Context-dependent stat ID switching for PoE2
/// Ports ModFilter.SwitchPoe2EntrieId logic from C#
fn switch_poe2_entry_id(id: &str, flag: &crate::parser::ItemFlag, item_name: &str) -> String {
    use crate::services::stat_ids::poe2::*;

    let mut result = id.to_string();

    // Waystones/Tablets use different IDs
    if flag.waystones || flag.tablet {
        result = match id {
            INC_XP_GAIN1 => INC_XP_GAIN2.to_string(),
            DELI_FOG1 => DELI_FOG2.to_string(),
            _ => result,
        };
    } else {
        result = match id {
            INC_XP_GAIN2 => INC_XP_GAIN1.to_string(),
            DELI_FOG2 => DELI_FOG1.to_string(),
            _ => result,
        };
    }

    // Flask-specific duration
    if flag.flask {
        if result == INC_DURATION2 {
            result = INC_DURATION1.to_string();
        }
    } else if result == INC_DURATION1 {
        result = INC_DURATION2.to_string();
    }

    // Unique amulet - Lightning Bolt skill
    let is_amulet = flag.item_class.to_lowercase().contains("amulet");
    if flag.unique && is_amulet {
        if result == SKILL_LIGHTNING_BOLT {
            result = SKILL_LIGHTNING_BOLT_UNIQUE.to_string();
        }
    } else if result == SKILL_LIGHTNING_BOLT_UNIQUE {
        result = SKILL_LIGHTNING_BOLT.to_string();
    }

    // Jewel-specific stats
    if flag.jewel {
        result = match result.as_str() {
            RECOVER_MANA_KILL1 => RECOVER_MANA_KILL2.to_string(),
            INC_BLOCK1 => INC_BLOCK2.to_string(),
            _ => result,
        };
    } else {
        result = match result.as_str() {
            RECOVER_MANA_KILL2 => RECOVER_MANA_KILL1.to_string(),
            INC_BLOCK2 => INC_BLOCK1.to_string(),
            _ => result,
        };
    }

    // Weapon-specific IDs
    if flag.weapon {
        result = match result.as_str() {
            INC_AS2 => INC_AS1.to_string(),
            ACCURACY_RATING2 => ACCURACY_RATING1.to_string(),
            CHANCE_POISON2 => CHANCE_POISON1.to_string(),
            // AS per Dex: both variant 1 and 3 map to variant 2 on weapons
            AS_PER_DEX1 | AS_PER_DEX3 => AS_PER_DEX2.to_string(),
            _ => result,
        };
    } else {
        result = match result.as_str() {
            INC_AS1 => INC_AS2.to_string(),
            ACCURACY_RATING1 => ACCURACY_RATING2.to_string(),
            CHANCE_POISON1 => CHANCE_POISON2.to_string(),
            // AS per Dex: both variant 2 and 3 map to variant 1 on non-weapons
            AS_PER_DEX2 | AS_PER_DEX3 => AS_PER_DEX1.to_string(),
            _ => result,
        };
    }

    // Armour-specific IDs
    if flag.armour {
        result = match result.as_str() {
            INC_ARMOUR2 => INC_ARMOUR1.to_string(),
            INC_EVASION2 => INC_EVASION1.to_string(),
            EVASION_RATING1 => EVASION_RATING2.to_string(),
            ARMOUR2 => ARMOUR1.to_string(),
            ENERGY_SHIELD1 => ENERGY_SHIELD2.to_string(),
            INC_ARMOUR_ENCH2 => INC_ARMOUR_ENCH1.to_string(),
            INC_EVASION_ENCH2 => INC_EVASION_ENCH1.to_string(),
            CHARM_SLOT1 => CHARM_SLOT2.to_string(),
            _ => result,
        };
    } else {
        result = match result.as_str() {
            INC_ARMOUR1 => INC_ARMOUR2.to_string(),
            INC_EVASION1 => INC_EVASION2.to_string(),
            EVASION_RATING2 => EVASION_RATING1.to_string(),
            ARMOUR1 => ARMOUR2.to_string(),
            ENERGY_SHIELD2 => ENERGY_SHIELD1.to_string(),
            INC_EVASION_ENCH1 => INC_EVASION_ENCH2.to_string(),
            CHARM_SLOT2 => CHARM_SLOT1.to_string(),
            _ => result,
        };
    }

    // Unique-specific stat ID variants (by item name)
    let name_lower = item_name.to_lowercase();

    // Spirit: The Unborn Lich uses Spirit1, others use Spirit2
    if result == SPIRIT1 || result == SPIRIT2 {
        result = if name_lower.contains("the unborn lich") {
            SPIRIT1.to_string()
        } else {
            SPIRIT2.to_string()
        };
    }

    // Increased Spirit: Grip of Kulemak uses IncSpirit1, others use IncSpirit2
    if result == INC_SPIRIT1 || result == INC_SPIRIT2 {
        result = if name_lower.contains("grip of kulemak") {
            INC_SPIRIT1.to_string()
        } else {
            INC_SPIRIT2.to_string()
        };
    }

    // Daze: Nazir's Judgement uses Daze1, others use Daze2
    if result == DAZE1 || result == DAZE2 {
        result = if name_lower.contains("nazir's judgement") {
            DAZE1.to_string()
        } else {
            DAZE2.to_string()
        };
    }

    // Aftershocks: Hrimnor's Hymn uses Aftershocks2, others use Aftershocks1
    if result == AFTERSHOCKS1 || result == AFTERSHOCKS2 {
        result = if name_lower.contains("hrimnor's hymn") {
            AFTERSHOCKS2.to_string()
        } else {
            AFTERSHOCKS1.to_string()
        };
    }

    // Random Shrine: The Hammer of Faith uses RandomShrine2, others use RandomShrine1
    if result == RANDOM_SHRINE1 || result == RANDOM_SHRINE2 {
        result = if name_lower.contains("the hammer of faith") {
            RANDOM_SHRINE2.to_string()
        } else {
            RANDOM_SHRINE1.to_string()
        };
    }

    // "#% more Spell Damage" (PoE2 1.0): one trade stat per weapon type, all
    // worded the same, so the text match takes whichever GGG lists first.
    if let Some(switched) = more_spell_damage_for_class(&result, &flag.item_class) {
        result = switched;
    }

    result
}

/// GGG's three "#% more Spell Damage" trade stats (PoE2 1.0): the game has one
/// stat per weapon type (`staff_` / `wand_` / `foci_mod_all_spell_damage_+%_final`)
/// and the trade site words them identically, with no "(Staves)" qualifier.
/// Found from Agora's own trade log (Dec 12–13 2026): staff listings carry
/// 2886964002 (a crafted 51–57% and a hybrid 19–21% roll), a wand search on
/// 586295982 found 73 listings while every staff search on it found none, so
/// 3217704906 is the foci one. See fixed-items-and-mods.md "Identically Worded
/// "more Spell Damage" Stats Searched the Wrong Weapon Type".
/// (Item Class, trade stat number) — the class as the clipboard names it.
const MORE_SPELL_DAMAGE_BY_CLASS: [(&str, &str); 3] = [
    ("Staves", "2886964002"),
    ("Wands", "586295982"),
    ("Foci", "3217704906"),
];

/// The weapon type's own "more Spell Damage" stat for a match on any of the
/// three, keeping the category ("explicit.", "fractured.", "crafted.",
/// "desecrated."). None for other stats or other item classes.
fn more_spell_damage_for_class(id: &str, item_class: &str) -> Option<String> {
    let (category, number) = id.rsplit_once(".stat_")?;
    if !MORE_SPELL_DAMAGE_BY_CLASS.iter().any(|(_, n)| *n == number) {
        return None;
    }
    let class = item_class.trim();
    let (_, own) = MORE_SPELL_DAMAGE_BY_CLASS.iter().find(|(c, _)| c.eq_ignore_ascii_case(class))?;
    (*own != number).then(|| format!("{}.stat_{}", category, own))
}

/// The weapon type a PoE2 trade stat is for, when GGG words several stats the
/// same and only the type tells them apart ("Staves" for 2886964002): shown
/// after the text in the stat picker and on saved / live search cards, so a
/// hand-built search can pick the right one.
pub(crate) fn poe2_stat_class_label(id: &str) -> Option<&'static str> {
    let (_, number) = id.rsplit_once("stat_")?;
    MORE_SPELL_DAMAGE_BY_CLASS.iter().find(|(_, n)| *n == number).map(|(c, _)| *c)
}

/// A PoE2 stat's text as Agora shows it: GGG's wording, plus the weapon type
/// for identically worded stats ("#% more Spell Damage (Staves)").
pub(crate) fn poe2_stat_display_text(id: &str, text: &str) -> String {
    match poe2_stat_class_label(id) {
        Some(class) => format!("{} ({})", text, class),
        None => text.to_string(),
    }
}

/// Context-dependent stat ID switching for PoE1
/// Ports ModFilter.SwitchPoe1EntrieId logic from C#
/// Handles local/global, tincture, charm, unique-specific, and historical ID replacements.
fn switch_poe1_entry_id(id: &str, flag: &crate::parser::ItemFlag, item_name: &str) -> String {
    use crate::services::stat_ids::poe1::*;

    let class_lower = flag.item_class.to_lowercase();
    let is_charm = class_lower.contains("charm");
    let is_amulet = class_lower.contains("amulet");
    let name_lower = item_name.to_lowercase();

    // === Local vs Global Defense Stats ===

    // Accuracy: local on weapons, global elsewhere
    if id == ACCURACY || id == ACCURACY_LOCAL {
        // Special case: Replica Trypanon uses global accuracy even on weapon
        if flag.weapon && !name_lower.contains("replica trypanon") {
            return ACCURACY_LOCAL.to_string();
        }
        return ACCURACY.to_string();
    }

    // Armour: local on armour pieces, global elsewhere
    if id == ARMOR || id == ARMOR_LOCAL {
        return if flag.armour { ARMOR_LOCAL } else { ARMOR }.to_string();
    }

    // Energy Shield: local on armour pieces, global elsewhere
    if id == ES || id == ES_LOCAL {
        return if flag.armour { ES_LOCAL } else { ES }.to_string();
    }

    // Evasion: local on armour pieces, global elsewhere
    if id == EVA || id == EVA_LOCAL {
        return if flag.armour { EVA_LOCAL } else { EVA }.to_string();
    }

    // === Hit/Blind ===
    if id == HIT_BLIND1 || id == HIT_BLIND2 {
        return if flag.armour { HIT_BLIND2 } else { HIT_BLIND1 }.to_string();
    }

    // === Ignite Immunity ===
    if id == IMMUNITY_IGNITE1 || id == IMMUNITY_IGNITE2 {
        return if flag.unique { IMMUNITY_IGNITE2 } else { IMMUNITY_IGNITE1 }.to_string();
    }

    // === Historical ID Replacements (balance patches) ===
    if id == TRIGGER_ASSASSIN_OLD { return TRIGGER_ASSASSIN_NEW.to_string(); }
    if id == INC_MANA_RESERVE_EFF_OLD { return INC_MANA_RESERVE_EFF_NEW.to_string(); }
    if id == SUPPRESS_OLD { return SUPPRESS_NEW.to_string(); }
    if id == CRIT_FLASK_CHARGE_OLD { return CRIT_FLASK_CHARGE_NEW.to_string(); }
    if id == PRECISION_EFFICIENCY_OLD { return PRECISION_EFFICIENCY_NEW.to_string(); }

    // === Block Attack (Jewel variant) ===
    if id == BLOCK_ATTACK1 || id == BLOCK_ATTACK2 {
        return if flag.jewel && flag.unique { BLOCK_ATTACK2 } else { BLOCK_ATTACK1 }.to_string();
    }

    // === Block Spell (Jewel variant) ===
    if id == BLOCK_SPELL1 || id == BLOCK_SPELL2 {
        return if flag.jewel && flag.unique { BLOCK_SPELL2 } else { BLOCK_SPELL1 }.to_string();
    }

    // === Cooldown Recovery (Tincture) ===
    if id == COOLDOWN_RECOVERY1 || id == COOLDOWN_RECOVERY2 {
        return if flag.tincture { COOLDOWN_RECOVERY2 } else { COOLDOWN_RECOVERY1 }.to_string();
    }

    // === Critical Strike Against (Jewel + Unique) ===
    if id == INC_CRIT_AGAINST1 && flag.jewel && flag.unique {
        return INC_CRIT_AGAINST2.to_string();
    }

    // === Tincture-Specific Stat Pairs ===
    // Fire Penetration
    if id == PENE_FIRE || id == PENE_FIRE_TINCTURE {
        return if flag.tincture { PENE_FIRE_TINCTURE } else { PENE_FIRE }.to_string();
    }
    // Cold Penetration
    if id == PENE_COLD || id == PENE_COLD_TINCTURE {
        return if flag.tincture { PENE_COLD_TINCTURE } else { PENE_COLD }.to_string();
    }
    // Lightning Penetration
    if id == PENE_LIGHT || id == PENE_LIGHT_TINCTURE {
        return if flag.tincture { PENE_LIGHT_TINCTURE } else { PENE_LIGHT }.to_string();
    }
    // Mana per Kill
    if id == MANA_PER_KILL || id == MANA_PER_KILL_TINCTURE {
        return if flag.tincture { MANA_PER_KILL_TINCTURE } else { MANA_PER_KILL }.to_string();
    }
    // AoE on Kill
    if id == AOE_KILL || id == AOE_KILL_TINCTURE {
        return if flag.tincture { AOE_KILL_TINCTURE } else { AOE_KILL }.to_string();
    }
    // Crit vs Full Life
    if id == CRIT_FULL_LIFE || id == CRIT_FULL_LIFE_TINCTURE {
        return if flag.tincture { CRIT_FULL_LIFE_TINCTURE } else { CRIT_FULL_LIFE }.to_string();
    }
    // Phasing on Kill
    if id == PHASING_KILL || id == PHASING_KILL_TINCTURE {
        return if flag.tincture { PHASING_KILL_TINCTURE } else { PHASING_KILL }.to_string();
    }
    // Consecrated Ground
    if id == CONC_GROUND || id == CONC_GROUND_TINCTURE {
        return if flag.tincture { CONC_GROUND_TINCTURE } else { CONC_GROUND }.to_string();
    }
    // Strike Range (tincture only, no reverse)
    if id == STRIKE_RANGE && flag.tincture {
        return STRIKE_RANGE_TINCTURE.to_string();
    }

    // === Charm-Specific ===
    if id == STR_INT && is_charm {
        return STR_INT_CHARM.to_string();
    }

    // (Former "Block Damage (Jewel/Charm)" branch removed: its constants were
    //  identical to BLOCK_ATTACK1/2, so it was unreachable behind the Block Attack branch.)

    // === Onslaught (Multi-variant) ===
    if id == ONSLAUGHT || id == ONSLAUGHT_WEAPON_CHARM || id == ONSLAUGHT_AMULET {
        if is_charm || flag.weapon {
            return ONSLAUGHT_WEAPON_CHARM.to_string();
        }
        if is_amulet && flag.unique {
            return ONSLAUGHT_AMULET.to_string();
        }
        return ONSLAUGHT.to_string();
    }

    // === Unique-Specific Stat Variants ===

    // Gorgon's Gaze
    if id == REDUCE_ELE || id == REDUCE_ELE_GORGON {
        return if name_lower.contains("gorgon's gaze") { REDUCE_ELE_GORGON } else { REDUCE_ELE }.to_string();
    }

    // Esh's Mirror
    if id == SHOCK_SPREAD || id == SHOCK_SPREAD_ESH {
        return if name_lower.contains("esh's mirror") { SHOCK_SPREAD_ESH } else { SHOCK_SPREAD }.to_string();
    }

    // Bones of Ullr - Zombie
    if id == ZOMBIE || id == ZOMBIE_BONES {
        return if name_lower.contains("bones of ullr") { ZOMBIE_BONES } else { ZOMBIE }.to_string();
    }

    // Bones of Ullr - Spectre
    if id == SPECTRE || id == SPECTRE_BONES {
        return if name_lower.contains("bones of ullr") { SPECTRE_BONES } else { SPECTRE }.to_string();
    }

    // Flask rarity (Unique flasks: Cinderswallow Urn, Divination Distillate)
    if flag.flask && flag.unique {
        if id == FLASK_INC_RARITY1 && name_lower.contains("cinderswallow urn") {
            return FLASK_INC_RARITY2.to_string();
        }
        if id == FLASK_INC_RARITY2 && name_lower.contains("divination distillate") {
            return FLASK_INC_RARITY1.to_string();
        }
    }

    // Blue Dream jewel
    if id == THE_BLUE_NIGHTMARE && flag.jewel && flag.unique && name_lower.contains("the blue dream") {
        return THE_BLUE_DREAM.to_string();
    }

    // Armour piece uniques
    if flag.armour && flag.unique {
        // The Rat Cage - Fire Damage Taken
        if id == FIRE_TAKEN_OLD {
            return FIRE_TAKEN_NEW.to_string();
        }
        // Doryani's Delusion - Purity auras
        if id == PURITY_ICE1 { return PURITY_ICE2.to_string(); }
        if id == PURITY_FIRE1 { return PURITY_FIRE2.to_string(); }
        if id == PURITY_LIGHTNING1 { return PURITY_LIGHTNING2.to_string(); }
    }

    // Weapon uniques
    if flag.weapon && flag.unique {
        // Darkscorn - Poison more damage
        if id == POISON_MORE_DMG1 {
            return POISON_MORE_DMG2.to_string();
        }
        // Uul-Netol's Kiss - Curse Vulnerability
        if id == CURSE_VULNERABILITY && name_lower.contains("uul-netol's kiss") {
            return CURSE_VULNERABILITY_CHANCE.to_string();
        }
    }

    // Socketed support gems (Unique-specific)
    if id == SOCKETED_PIERCE2 && name_lower.contains("lioneye's vision") {
        return SOCKETED_PIERCE1.to_string();
    }
    if id == SOCKETED_INSPIRATION2 && name_lower.contains("bitterdream") {
        return SOCKETED_INSPIRATION1.to_string();
    }

    id.to_string()
}

/// Send trade search request and return SearchResult with URL and query info
/// item: Optional parsed item data (None = blank/manual search mode)
/// is_poe2: Whether this is a PoE2 search (needed when item is None)
/// enabled_mod_indices: Optional list of mod indices to include in search (None = all mods)
/// mod_adjustments: Optional user-provided min/max overrides for specific mods
/// additional_filters: Optional manually-added filters from the stat filter search UI
/// stat_filters: Optional item stat filter settings
/// search_toggles: Optional toggles for category/base type/rarity filters
/// fractured_as_explicit_indices: Optional list of fractured mod indices to search as Explicit
pub async fn search_trade(
    item: Option<&ItemData>,
    is_poe2: bool,
    league: &str,
    enabled_mod_indices: Option<&[usize]>,
    mod_adjustments: Option<&[ModAdjustment]>,
    additional_filters: Option<&[AdditionalFilter]>,
    stat_filters: Option<&ItemStatFilters>,
    search_toggles: Option<&SearchToggles>,
    fractured_as_explicit_indices: Option<&[usize]>,
    filter_selections: Option<&FilterSelections>,
    extra_stat_groups: Option<&[StatGroupInput]>,
    main_stat_group: Option<&StatGroupInput>,
    compare_mod_indices: Option<&[usize]>,
    options: SearchOptions,
) -> Result<SearchResult, String> {
    // Clear log at the start of each search
    clear_log();
    log_to_file("==================== NEW TRADE SEARCH ====================");
    if let Some(item) = item {
        log_to_file(&format!("Item Name: {}", item.name));
        log_to_file(&format!("Item Type: {}", item.type_line));
        log_to_file(&format!("Total Mods: {}", item.all_mods.len()));
    } else {
        log_to_file("Mode: Blank/Manual search (no item)");
    }
    log_to_file(&format!("League: {}", league));
    log_to_file(&format!("PoE2: {}", is_poe2));

    // Log additional filters if provided
    if let Some(additional) = additional_filters {
        if !additional.is_empty() {
            log_to_file(&format!("--- Additional Filters ({}) ---", additional.len()));
            for af in additional {
                log_to_file(&format!("  id='{}' min={:?} max={:?}", af.id, af.min, af.max));
            }
            log_to_file("--- End Additional Filters ---");
        }
    }

    // Log all mods (only when item is loaded)
    if let Some(item) = item {
        log_to_file("--- Item Mods ---");
        for (i, m) in item.all_mods.iter().enumerate() {
            let enabled = match enabled_mod_indices {
                Some(indices) => if indices.contains(&i) { "ENABLED" } else { "DISABLED" },
                None => "ENABLED",
            };
            log_to_file(&format!("  [{}] ({}) raw: '{}'", i, enabled, m.raw_text));
            if let Some(words) = &m.descriptor_unknown {
                // A descriptor word Agora doesn't know: probably a new mechanic
                // (see KNOWN_DESCRIPTOR_WORDS in parser/item_modifier.rs)
                log_to_file(&format!("       [Descriptor] unrecognised: '{}'", words));
            }
            log_to_file(&format!("       parsed: '{}'", m.parsed_text));
            log_to_file(&format!("       affix_type: {}", m.affix_flag.get_type_name()));
        }
        log_to_file("--- End Item Mods ---");
    }

    // Build the request
    let request_json = build_full_request(
        item, is_poe2, league, enabled_mod_indices, mod_adjustments, additional_filters,
        stat_filters, search_toggles, fractured_as_explicit_indices, filter_selections, extra_stat_groups,
        main_stat_group, compare_mod_indices,
    );

    send_search_json_with(request_json, is_poe2, league, options).await
}

/// The complete request JSON a search sends (typed builder + filter selections
/// + extra stat groups). Pure: also used to save a search without running it.
#[allow(clippy::too_many_arguments)]
pub fn build_full_request(
    item: Option<&ItemData>,
    is_poe2: bool,
    league: &str,
    enabled_mod_indices: Option<&[usize]>,
    mod_adjustments: Option<&[ModAdjustment]>,
    additional_filters: Option<&[AdditionalFilter]>,
    stat_filters: Option<&ItemStatFilters>,
    search_toggles: Option<&SearchToggles>,
    fractured_as_explicit_indices: Option<&[usize]>,
    filter_selections: Option<&FilterSelections>,
    extra_stat_groups: Option<&[StatGroupInput]>,
    main_stat_group: Option<&StatGroupInput>,
    compare_mod_indices: Option<&[usize]>,
) -> serde_json::Value {
    let mut request = build_trade_request(item, is_poe2, league, enabled_mod_indices, mod_adjustments, additional_filters, stat_filters, search_toggles, fractured_as_explicit_indices);
    if let Some(main) = main_stat_group {
        apply_main_group_type(&mut request, main);
    }
    request.selections = filter_selections.cloned();
    let mut groups: Vec<StatGroupInput> = Vec::new();
    if let (Some(item), Some(compare)) = (item, compare_mod_indices.filter(|c| !c.is_empty())) {
        if let Some(data) = crate::services::filter_service::get_cached_filter_data(is_poe2) {
            let searched: Vec<String> = request.query.stats.iter().flat_map(|g| g.filters.iter().map(|f| f.id.clone())).collect();
            let compared = build_stat_filters(item, &data, Some(compare), None, fractured_as_explicit_indices);
            if let Some(g) = compare_group(compared.into_iter().map(|f| f.id), &searched) {
                groups.push(g);
            }
        }
    }
    groups.extend(extra_stat_groups.map(|g| g.to_vec()).unwrap_or_default());
    request.extra_stat_groups = groups;
    request.to_json()
}

/// Types the main stat group (the item's mods, pseudo rows and Add Stat
/// Filters) can take. Weighted sums need a weight per stat, which only the
/// extra groups have.
pub const MAIN_GROUP_TYPES: &[&str] = &["and", "not", "if", "count"];

/// The influence pseudos the PoE1 toggles add: "the item has this influence",
/// so they stay required whatever the main group's type.
const INFLUENCE_PSEUDOS: &[&str] = &[
    "pseudo.pseudo_has_shaper_influence", "pseudo.pseudo_has_elder_influence",
    "pseudo.pseudo_has_crusader_influence", "pseudo.pseudo_has_redeemer_influence",
    "pseudo.pseudo_has_hunter_influence", "pseudo.pseudo_has_warlord_influence",
];

/// Give the main "and" group the type the user picked (Not / If / Count, with
/// Count's min / max). Influence pseudos move to their own "and" group, so a
/// Count doesn't count them and a Not doesn't exclude the influence asked for.
fn apply_main_group_type(request: &mut TradeRequest, main: &StatGroupInput) {
    let t = main.group_type.as_str();
    if t == "and" || !MAIN_GROUP_TYPES.contains(&t) {
        return;
    }
    let Some(group) = request.query.stats.iter_mut().find(|g| g.group_type == "and") else { return };
    let (influence, rest): (Vec<StatFilter>, Vec<StatFilter>) =
        std::mem::take(&mut group.filters).into_iter().partition(|f| INFLUENCE_PSEUDOS.contains(&f.id.as_str()));
    group.filters = rest;
    group.group_type = t.to_string();
    if t == "count" {
        let min = main.min.filter(|x| x.is_finite());
        let max = main.max.filter(|x| x.is_finite());
        group.value = (min.is_some() || max.is_some()).then(|| MinMax { min, max, option: None });
    }
    if group.filters.is_empty() {
        request.query.stats.retain(|g| !g.filters.is_empty());
    }
    if !influence.is_empty() {
        request.query.stats.push(StatGroup { group_type: "and".into(), filters: influence, value: None });
    }
}

/// "Compare only" mods (Dec 3 2026): searched in a `count` group with
/// `min: 0`, which every item matches (verified live Dec 3 2026, PoE2 Hardcore,
/// Ingenuity: 1,127 listings with the five rolling mods in it, 1,127 by name
/// alone; range-bottom minimums instead gave 608), so they narrow nothing, yet they're searched stats: the result list
/// shows them as columns (sortable) and matches them on each listing. Without
/// values. A stat already searched (an enabled mod) is left out; an empty
/// group is not sent. Pure.
pub fn compare_group(ids: impl IntoIterator<Item = String>, searched: &[String]) -> Option<StatGroupInput> {
    let mut seen = std::collections::HashSet::new();
    let filters: Vec<StatGroupFilterInput> = ids
        .into_iter()
        .filter(|id| !searched.contains(id) && seen.insert(id.clone()))
        .map(|id| StatGroupFilterInput { id, ..Default::default() })
        .collect();
    (!filters.is_empty()).then(|| StatGroupInput {
        group_type: "count".into(),
        min: Some(0.0),
        max: None,
        disabled: false,
        filters,
    })
}

/// POST a complete search request JSON (`{"query": ..., "sort": ...}`) through
/// the rate limiter. Used by normal searches and by saved / imported queries,
/// which are sent exactly as stored. Caches the request for the purchase flow.
pub async fn send_search_json(
    request_json: serde_json::Value,
    is_poe2: bool,
    league: &str,
) -> Result<SearchResult, String> {
    send_search_json_with(request_json, is_poe2, league, SearchOptions::default()).await
}

/// `send_search_json` with a ticket (gives up when superseded) and optional
/// reuse of an identical recent search (quick price check).
pub async fn send_search_json_with(
    request_json: serde_json::Value,
    is_poe2: bool,
    league: &str,
    options: SearchOptions,
) -> Result<SearchResult, String> {
    let key = recent_search_key(&request_json, is_poe2, league);

    // The same search sent too often: answer with the last one (see repeat_wait)
    let wait = SEARCH_SENDS
        .lock()
        .ok()
        .and_then(|sends| sends.get(&key).and_then(|t| repeat_wait(t, Instant::now(), options.accidental)));
    if let Some(wait) = wait {
        let hit = RECENT_SEARCHES
            .lock()
            .ok()
            .and_then(|entries| find_recent(&entries, &key, Instant::now(), REPEAT_WINDOW));
        if let Some(mut result) = hit {
            log_to_file(&format!(
                "Same search sent again too soon: reusing the one from {}s ago (no request; GGG blocks repeated requests). Fresh in {}s",
                unix_now().saturating_sub(result.searched_at),
                wait.as_secs()
            ));
            result.fresh_after = Some(unix_now() + wait.as_secs().max(1));
            set_last_request(request_json, is_poe2);
            return Ok(result);
        }
    }

    if let Some(within) = options.reuse_within {
        let hit = RECENT_SEARCHES
            .lock()
            .ok()
            .and_then(|entries| find_recent(&entries, &key, Instant::now(), within));
        if let Some(result) = hit {
            log_to_file(&format!(
                "Reusing an identical search from {}s ago (quick price check): {} results",
                unix_now().saturating_sub(result.searched_at),
                result.total
            ));
            set_last_request(request_json, is_poe2);
            return Ok(result);
        }
    }

    let record_send = || {
        if let Ok(mut sends) = SEARCH_SENDS.lock() {
            let now = Instant::now();
            sends.retain(|_, t| {
                t.retain(|at| now.saturating_duration_since(*at) < REPEAT_WINDOW);
                !t.is_empty()
            });
            sends.entry(key.clone()).or_default().push(now);
        }
    };
    let result = match options.ticket {
        Some(ticket) => {
            supersede_searches(ticket);
            if is_superseded(ticket) {
                return Err(SEARCH_SUPERSEDED.to_string());
            }
            let cancel = move || is_superseded(ticket);
            let answer = post_search_inner(request_json.clone(), is_poe2, league, None, Some(&cancel)).await;
            // Sent (answered or refused by GGG); not a search that gave up unsent
            if !matches!(&answer, Err(e) if e == SEARCH_SUPERSEDED) {
                record_send();
            }
            answer?
        }
        None => {
            let answer = post_search_inner(request_json.clone(), is_poe2, league, None, None).await;
            record_send();
            answer?
        }
    };

    // The shown search, for the purchase flow, re-sorting and result matching.
    // Set once answered, so a search that failed or gave up never replaces it.
    set_last_request(request_json, is_poe2);
    if let Ok(mut entries) = RECENT_SEARCHES.lock() {
        remember_recent(&mut entries, RecentSearch { key, at: Instant::now(), result: result.clone() }, RECENT_SEARCH_LIMIT);
    }
    Ok(result)
}

fn set_last_request(request_json: serde_json::Value, is_poe2: bool) {
    if let Ok(mut cache) = LAST_TRADE_REQUEST.lock() {
        *cache = Some((request_json, is_poe2));
    }
}

/// A trade sort key (verified against the PoE2 API Dec 1 2026): "price", a stat
/// as "stat.<filter id>" ("stat.explicit.stat_3372524247": GGG sums the
/// listing's lines of that category; "stat.pseudo.pseudo_total_life"), or a
/// numeric item filter id ("es", "dps", "ilvl").
pub fn valid_sort_key(key: &str) -> bool {
    static SORT_KEY: Lazy<Regex> = Lazy::new(|| Regex::new(r"^(price|stat\.[a-z0-9_]+\.[a-z0-9_]+|[a-z0-9_]{1,40})$").unwrap());
    SORT_KEY.is_match(key)
}

/// Re-run the last search (the one whose results are shown) with another sort.
pub async fn resort_last_search(sort_key: &str, direction: &str, is_poe2: bool, league: &str, compare_ids: Option<&[String]>) -> Result<SearchResult, String> {
    if !valid_sort_key(sort_key) || !matches!(direction, "asc" | "desc") {
        return Err(format!("Invalid sort: {} {}", sort_key, direction));
    }
    let mut request = LAST_TRADE_REQUEST
        .lock()
        .map_err(|_| "Failed to access the last search".to_string())?
        .as_ref()
        .filter(|(_, p2)| *p2 == is_poe2)
        .map(|(r, _)| r.clone())
        .ok_or("No search to sort: search first")?;
    if let Some(ids) = compare_ids {
        add_compare_group(&mut request, ids);
    }
    request["sort"] = serde_json::json!({ sort_key: direction });
    send_search_json(request, is_poe2, league).await
}

/// Stats the result list shows without having searched them (a unique's rolls
/// found on its listings) go into the request as a `count` group with min 0:
/// every listing still matches, but the trade site can sort by them and the
/// list gets them as columns (result_columns). Stats already searched and
/// ids that aren't stat ids are left out; nothing to add, nothing changes.
fn add_compare_group(request: &mut serde_json::Value, ids: &[String]) {
    // A unique has a handful of rolls; the cap keeps a list of mixed items
    // (or anything unexpected) from sending an oversized query
    const MAX_COMPARE: usize = 30;
    let ids: Vec<String> = ids.iter().filter(|id| is_stat_id(id)).take(MAX_COMPARE).cloned().collect();
    let searched: Vec<String> = request["query"]["stats"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|g| g["filters"].as_array().into_iter().flatten())
        .filter_map(|f| f["id"].as_str().map(str::to_string))
        .collect();
    let Some(group) = compare_group(ids, &searched).and_then(|g| g.to_json()) else { return };
    if !request["query"]["stats"].is_array() {
        request["query"]["stats"] = serde_json::json!([]);
    }
    if let Some(stats) = request["query"]["stats"].as_array_mut() {
        stats.push(group);
    }
}

/// One trade API response (from either transport)
struct TradeHttp {
    status: u16,
    body: String,
}

/// Send one trade API request through the rate limiter: directly, or through
/// the cleared browser view while Cloudflare is checking Agora's requests
/// (`browser_bridge`). Records the rate-limit headers, and turns a Cloudflare
/// check or a 429 into an error. Any other status is returned to the caller.
async fn trade_request(
    endpoint: rate_limit_service::EndpointType,
    url: &str,
    json_body: Option<&serde_json::Value>,
    session: Option<&str>,
    background: Option<&rate_limit_service::BackgroundOptions<'_>>,
) -> Result<TradeHttp, String> {
    trade_request_inner(endpoint, url, json_body, session, background, None, false).await
}

/// One line per trade request in `%APPDATA%\Agora\request_log.txt` (no search
/// contents): when, by which route, the answer and GGG's counters. Weeks of
/// history, to see which route gets blocked and after how many requests.
fn log_trade_request(
    endpoint: rate_limit_service::EndpointType,
    route: &str,
    status: u16,
    headers: &reqwest::header::HeaderMap,
) {
    let Some(dir) = dirs::config_dir() else { return };
    let header = |name: &str| headers.get(name).and_then(|v| v.to_str().ok());
    let counters = header("x-rate-limit-ip-state").unwrap_or("no GGG headers");
    // "Account" among the rules = GGG answered a signed-in request
    let rules = header("x-rate-limit-rules").unwrap_or("-");
    crate::services::fs_util::append_capped_log(
        &dir.join("Agora").join("request_log.txt"),
        &format!("{} {} [{}] {} {} rules={}", chrono::Local::now().format("%Y-%m-%d %H:%M:%S%.3f"), endpoint.as_str(), route, status, counters, rules),
    );
}

/// How long a request waits for the browser view to be (re)cleared before
/// giving up with "check needed"
const CHECK_WAIT: std::time::Duration = std::time::Duration::from_secs(5);

async fn trade_request_inner(
    endpoint: rate_limit_service::EndpointType,
    url: &str,
    json_body: Option<&serde_json::Value>,
    session: Option<&str>,
    background: Option<&rate_limit_service::BackgroundOptions<'_>>,
    cancel: rate_limit_service::CancelCheck<'_>,
    resent: bool,
) -> Result<TradeHttp, String> {
    use crate::services::{browser_bridge, search_view};
    // Logged-out requests go through the verified search view when it's ready
    let anonymous = session.map_or(true, |s| s.is_empty());
    let via_view = anonymous && search_view::ready().await;
    // Waiting for the user to pass the check: send nothing directly (it would
    // only be checked again, which can prolong the check). The browser view may
    // get through on its own within seconds (no-click checks, or still cleared).
    if !via_view && browser_bridge::is_needed() && !browser_bridge::wait_until_active(CHECK_WAIT).await {
        return Err(browser_bridge::needed_message());
    }
    // Outside it, stay under Cloudflare's unposted limit (a search needs room
    // for its fetch too)
    let direct = anonymous && !via_view && !browser_bridge::is_active();
    if direct {
        let needed = if endpoint == rate_limit_service::EndpointType::TradeSearch { 2 } else { 1 };
        if let Err(wait_secs) = rate_limit_service::direct_room(needed).await {
            return Err(search_view::pause(wait_secs));
        }
        search_view::resumed();
    }
    match background {
        Some(opts) => rate_limit_service::acquire_background(endpoint, opts).await,
        None => rate_limit_service::acquire_slot_cancellable(endpoint, cancel).await,
    }
    .map_err(|e| {
        if e == rate_limit_service::CANCELLED && cancel.is_some() {
            SEARCH_SUPERSEDED.to_string()
        } else {
            format!("Rate limited: {}", e)
        }
    })?;

    if direct {
        rate_limit_service::record_direct().await;
    }
    let route = if via_view {
        "search view"
    } else if browser_bridge::is_active() {
        "browser view"
    } else if anonymous {
        "direct"
    } else {
        "direct, logged in"
    };

    let (status, headers, body) = if via_view || browser_bridge::is_active() {
        let body = json_body.map(|b| b.to_string());
        let method = if body.is_some() { "POST" } else { "GET" };
        let answer = if via_view {
            search_view::send(method, url, body.as_deref()).await
        } else {
            browser_bridge::send(method, url, body.as_deref()).await
        };
        match answer {
            Ok(r) => (r.status, r.headers, r.body),
            Err(e) => {
                rate_limit_service::clear_in_flight(endpoint).await;
                return Err(format!("Request through the browser view failed: {}", e));
            }
        }
    } else {
        let client = rate_limit_service::get_http_client();
        let mut builder = match json_body {
            Some(b) => client.post(url).header("Content-Type", "application/json").json(b),
            None => client.get(url),
        };
        if let Some(sid) = session.filter(|s| !s.is_empty()) {
            builder = builder.header("Cookie", format!("POESESSID={}", sid));
        }
        match builder.send().await {
            Ok(r) => {
                let status = r.status().as_u16();
                let headers = r.headers().clone();
                let body = r.text().await.unwrap_or_default();
                (status, headers, body)
            }
            Err(e) => {
                rate_limit_service::clear_in_flight(endpoint).await;
                return Err(format!("Failed to send request: {}", e));
            }
        }
    };

    // Record response and update adaptive limits from API headers
    rate_limit_service::record_response_headers(endpoint, &headers).await;
    log_trade_request(endpoint, route, status, &headers);
    if via_view {
        search_view::note_account(&headers);
    }

    // Cloudflare browser check, not a GGG limit (see is_cloudflare_challenge)
    let path = url.strip_prefix("https://www.pathofexile.com").unwrap_or(url);
    if rate_limit_service::is_cloudflare_challenge(&headers) {
        rate_limit_service::log_429_parts(endpoint, path, &headers, &body);
        if via_view {
            // The pass ran out: this one goes directly (inside the budget)
            search_view::on_challenge();
            if resent {
                return Err(browser_bridge::needed_message());
            }
            return Box::pin(trade_request_inner(endpoint, url, json_body, session, background, cancel, true)).await;
        }
        browser_bridge::on_challenge();
        // Resend once through the browser view if it gets through right away
        if !resent && browser_bridge::wait_until_active(CHECK_WAIT).await {
            return Box::pin(trade_request_inner(endpoint, url, json_body, session, background, cancel, true)).await;
        }
        return Err(browser_bridge::needed_message());
    }
    if status == 429 {
        let retry_after = headers
            .get("Retry-After")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.trim().parse::<u64>().ok())
            .unwrap_or(60);
        rate_limit_service::handle_rate_limited(endpoint, retry_after).await;
        // Full headers + body to rate_limit_log.txt (which limit fired)
        rate_limit_service::log_429_parts(endpoint, path, &headers, &body);
        // Without GGG's rate-limit headers it's Cloudflare's own block
        return Err(if headers.contains_key("x-rate-limit-rules") {
            format!("Rate limited (429) by the trade site. Please wait {}s before trying again.", retry_after)
        } else {
            format!("Rate limited (429): Cloudflare paused Agora's requests for {}s. This isn't one of GGG's posted limits.", retry_after)
        });
    }
    Ok(TradeHttp { status, body })
}

/// POST a search request through the rate limiter WITHOUT making it "the last
/// search" (live searches use this: the Trade tab's pagination and purchase
/// fallback keep their own search), optionally as the logged-in account
/// (`session` = POESESSID). Live searches create their search logged in, as
/// the trade site does.
pub async fn post_search_as(
    request_json: serde_json::Value,
    is_poe2: bool,
    league: &str,
    session: Option<&str>,
) -> Result<SearchResult, String> {
    post_search_inner(request_json, is_poe2, league, session, None).await
}

/// `post_search_as`; `cancel` lets it give up while it waits in the rate limiter
async fn post_search_inner(
    request_json: serde_json::Value,
    is_poe2: bool,
    league: &str,
    session: Option<&str>,
    cancel: rate_limit_service::CancelCheck<'_>,
) -> Result<SearchResult, String> {
    // A real search wants current listings: forget the fetched pages. GGG's
    // search id is the query itself (gzip + base64), so the same search gets
    // the same id and, with the same listings on top, would otherwise be
    // answered with the old details (see FETCH_REUSE).
    forget_recent_fetches();
    // Serialize for debugging
    let json = serde_json::to_string_pretty(&request_json)
        .map_err(|e| format!("Failed to serialize request: {}", e))?;
    log_to_file("--- Trade Request JSON ---");
    log_to_file(&json);
    log_to_file("--- End Trade Request JSON ---");
    println!("[TradeAPI] Request JSON:\n{}", json);

    // Send to API (with rate limiting)
    let api_base = if is_poe2 { "trade2" } else { "trade" };
    let url = format!("https://www.pathofexile.com/api/{}/search/{}", api_base, league);

    let resp = trade_request_inner(rate_limit_service::EndpointType::TradeSearch, &url, Some(&request_json), session, None, cancel, false).await?;
    if !(200..300).contains(&resp.status) {
        return Err(format!("API error {}: {}", resp.status, resp.body));
    }
    let result: TradeResponse = serde_json::from_str(&resp.body)
        .map_err(|e| format!("Failed to parse response: {}", e))?;

    // Build trade URL
    let trade_base = if is_poe2 { "trade2" } else { "trade" };
    let trade_url = format!(
        "https://www.pathofexile.com/{}/search/{}/{}",
        trade_base, league, result.id
    );

    println!("[TradeAPI] Trade URL: {}", trade_url);
    println!("[TradeAPI] Total results: {}, returned IDs: {}", result.total, result.result.len());
    log_to_file(&format!("--- Trade API Response ---"));
    log_to_file(&format!("Trade URL: {}", trade_url));
    log_to_file(&format!("Query ID: {}", result.id));
    log_to_file(&format!("Total results: {}", result.total));
    log_to_file(&format!("Result IDs returned: {}", result.result.len()));
    if !result.result.is_empty() {
        log_to_file(&format!("First 5 IDs: {:?}", result.result.iter().take(5).collect::<Vec<_>>()));
    }
    log_to_file(&format!("--- End Trade API Response ---"));

    Ok(SearchResult {
        trade_url,
        query_id: result.id,
        result_ids: result.result,
        total: result.total,
        columns: result_columns(&request_json, is_poe2),
        query: request_json.get("query").cloned().unwrap_or(serde_json::Value::Null),
        searched_at: unix_now(),
        fresh_after: None,
    })
}

// ============================================================================
// Purchase-specific search (targeted by seller account)
// ============================================================================

/// Narrow a search to one seller for the purchase flow: status "any" (the seller
/// may show offline while the listing is valid) and the seller account filter,
/// overriding whatever the user's search had for both. "One listing per seller"
/// (trade_filters.collapse) is removed: it would keep only one of this seller's
/// listings, maybe not the one being bought.
fn set_purchase_target(request_json: &mut serde_json::Value, seller_account: &str) {
    use serde_json::json;
    let q = &mut request_json["query"];
    q["status"] = json!({ "option": "any" });
    if !q["filters"].is_object() {
        q["filters"] = json!({}); // GGG's compact queries use [] for "no filters"
    }
    let tf = &mut q["filters"]["trade_filters"];
    if !tf.is_object() {
        *tf = json!({});
    }
    tf["disabled"] = json!(false);
    if !tf["filters"].is_object() {
        tf["filters"] = json!({});
    }
    tf["filters"]["account"] = json!({ "input": seller_account });
    if let Some(f) = tf["filters"].as_object_mut() {
        f.remove("collapse");
    }
}

/// Make a targeted trade search reusing the last search's filters + seller account filter.
/// Used exclusively by the purchase flow to ensure the listing appears on the trade site page.
/// Clones the cached TradeRequest from the last search_trade call, adds the seller account
/// filter, and changes status to "any". This includes all stat/mod/pseudo filters, item
/// name/type, and toggles from the original search — guaranteeing very few results.
pub async fn search_for_purchase(
    seller_account: &str,
    league: &str,
    is_poe2: bool,
    base_request: Option<serde_json::Value>,
) -> Result<SearchResult, String> {
    // The listing's own search (a live search), else the last request as sent
    // (includes all filters, item name/type, stats)
    let mut request_json = match base_request {
        Some(r) => r,
        None => LAST_TRADE_REQUEST.lock()
            .map_err(|_| "Failed to access cached request".to_string())?
            .as_ref()
            .ok_or("No previous search to base purchase on")?
            .0
            .clone(),
    };
    set_purchase_target(&mut request_json, seller_account);

    // Serialize for debug logging
    let json = serde_json::to_string_pretty(&request_json).unwrap_or_default();
    println!("[Purchase] Targeted search for seller '{}': {}", seller_account, json);

    // Make API call
    let api_base = if is_poe2 { "trade2" } else { "trade" };
    // PoE2 leagues are "poe2/<name>" in API paths; callers may pass the bare name
    let league = if is_poe2 && !league.starts_with("poe2/") { format!("poe2/{}", league) } else { league.to_string() };
    let url = format!("https://www.pathofexile.com/api/{}/search/{}", api_base, league);

    let resp = trade_request(rate_limit_service::EndpointType::TradeSearch, &url, Some(&request_json), None, None).await?;
    if !(200..300).contains(&resp.status) {
        return Err(format!("Purchase search returned {}: {}", resp.status, resp.body));
    }
    let result: TradeResponse = serde_json::from_str(&resp.body)
        .map_err(|e| format!("Failed to parse purchase search response: {}", e))?;

    let trade_base = if is_poe2 { "trade2" } else { "trade" };
    let trade_url = format!(
        "https://www.pathofexile.com/{}/search/{}/{}",
        trade_base, league, result.id
    );

    println!("[Purchase] Targeted search URL: {} ({} results)", trade_url, result.total);

    Ok(SearchResult {
        trade_url,
        query_id: result.id,
        result_ids: result.result,
        total: result.total,
        columns: Vec::new(),
        query: serde_json::Value::Null,
        searched_at: unix_now(),
        fresh_after: None,
    })
}

/// Parsed tier data: aggregate counts + per-mod tier labels by category.
struct TierData {
    t1: u32,
    t2: u32,
    t3plus: u32,
    explicit_tiers: Vec<String>,
    fractured_tiers: Vec<String>,
    implicit_tiers: Vec<String>,
}

/// One displayed mod line from a fetch result's `<category>Mods` array.
#[derive(Debug, Clone, PartialEq)]
struct ModLine {
    text: String,
    /// Trade-site style tier label: "P1", "S3", "P4 + P2" (hybrid); "" if unknown
    tier: String,
    /// Underlying affixes feeding this line: (affix name, tier label)
    sources: Vec<(Option<String>, String)>,
    /// The entry's domain in the object format ("explicit", "desecrated",
    /// "fractured", ...); "" for plain strings. PoE2 sends desecrated mods
    /// inside explicitMods, marked only by this.
    domain: String,
    /// Trade stat id ("explicit.stat_123"): the object's `hash`, or for plain
    /// strings `extended.hashes.<category>[i][0]` (same display order). "" if unknown.
    stat_id: String,
    /// Plain-string format (PoE1): the affixes feeding this line from
    /// `extended.mods` (name, tier). Kept apart from `sources`, which decides
    /// the inline (PoE2) tier counting path.
    ext_sources: Vec<(Option<String>, String)>,
    /// `flags.mutated`: a corruption-mutated mod (PoE2) / Foulborn mod (PoE1).
    /// GGG keeps it in the explicit list (domain "explicit"); verified Dec 1 2026.
    mutated: bool,
    /// Roll range of each number in the line for its tier(s), summed over the
    /// affixes feeding it: `magnitudes` of the object's mods / `extended.mods`.
    /// Only for an entry that renders as one line; unchecked (see `checked_ranges`).
    ranges: Vec<[f64; 2]>,
}

/// A magnitude bound: GGG sends strings ("30") in the object format, numbers elsewhere.
fn magnitude_num(v: Option<&serde_json::Value>) -> Option<f64> {
    let v = v?;
    v.as_f64().or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
}

/// Sum `magnitudes` (index-wise) over the affixes feeding a line. Entries
/// carrying a `hash` for another stat are skipped. None if any is unreadable.
fn sum_magnitudes<'a>(mods: impl Iterator<Item = &'a serde_json::Value>, stat_id: &str) -> Option<Vec<[f64; 2]>> {
    let mut out: Vec<[f64; 2]> = Vec::new();
    let mut any = false;
    for m in mods {
        let mut i = 0;
        for mag in m.get("magnitudes").and_then(|v| v.as_array()).into_iter().flatten() {
            if let (Some(h), false) = (mag.get("hash").and_then(|h| h.as_str()), stat_id.is_empty()) {
                if stat_key(h.strip_prefix("stat.").unwrap_or(h)) != stat_key(stat_id) {
                    continue;
                }
            }
            let (lo, hi) = (magnitude_num(mag.get("min"))?, magnitude_num(mag.get("max"))?);
            if out.len() <= i {
                out.push([0.0, 0.0]);
            }
            out[i][0] += lo;
            out[i][1] += hi;
            i += 1;
            any = true;
        }
    }
    any.then_some(out)
}

/// Numbers shown in a mod line, in order ("Adds 2 to 63 …" → [2, 63]).
fn line_numbers(text: &str) -> Vec<f64> {
    static NUM: Lazy<Regex> = Lazy::new(|| Regex::new(r"[-+]?\d+(?:\.\d+)?").unwrap());
    NUM.find_iter(text).filter_map(|m| m.as_str().trim_start_matches('+').parse().ok()).collect()
}

/// The trade-site template of a stat ("#% chance for Spell Skills to fire 2
/// additional Projectiles"): the filter text of its id, else of the explicit
/// id with the same key (desecrated / fractured rolls share it). The trailing
/// qualifier ("(Local)") is dropped.
fn stat_template(stat_id: &str, is_poe2: bool) -> Option<String> {
    use crate::services::filter_service::find_entry_by_id;
    if stat_id.is_empty() {
        return None;
    }
    static QUALIFIER: Lazy<Regex> = Lazy::new(|| Regex::new(r"\s*\([A-Za-z ]+\)\s*$").unwrap());
    let entry = find_entry_by_id(stat_id, is_poe2)
        .or_else(|| find_entry_by_id(&format!("explicit.{}", stat_key(stat_id)), is_poe2))?;
    let text = entry.text.lines().next().unwrap_or("").to_string();
    Some(QUALIFIER.replace(&text, "").to_string()).filter(|t| t.contains('#'))
}

/// The line's values: the numbers at the template's "#" positions, so fixed
/// numbers in the wording aren't read as values ("16% chance ... fire 2
/// additional Projectiles" → [16], not [16, 2]). Some(template) only when the
/// line matches it; otherwise every number in the line (and no template).
fn template_values(text: &str, template: Option<&str>) -> (Vec<f64>, Option<String>) {
    if let Some(t) = template {
        let pattern = t
            .split('#')
            .map(regex::escape)
            .collect::<Vec<_>>()
            .join(r"([-+]?\d+(?:\.\d+)?)")
            // "+#" in the template: the sign is part of the captured number
            .replace(r"\+(", "(");
        if let Ok(re) = Regex::new(&format!("(?i)^{}$", pattern)) {
            if let Some(c) = re.captures(text.trim()) {
                let values: Vec<f64> = (1..c.len())
                    .filter_map(|i| c.get(i)?.as_str().trim_start_matches('+').parse().ok())
                    .collect();
                if !values.is_empty() {
                    return (values, Some(t.to_string()));
                }
            }
        }
    }
    (line_numbers(text), None)
}

/// The ranges, if they describe the line: one range per number, each number
/// inside its range (ranges are ordered low..high). Some stats are stored in
/// other units (per minute, ×100) or negated ("reduced"); those are dropped or
/// shown as magnitudes rather than showing a range that contradicts the text.
fn checked_ranges(text: &str, ranges: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let values = line_numbers(text);
    if ranges.is_empty() || values.len() != ranges.len() {
        return Vec::new();
    }
    let ordered: Vec<[f64; 2]> = ranges.iter().map(|r| [r[0].min(r[1]), r[0].max(r[1])]).collect();
    let fits = |rs: &[[f64; 2]], sign: f64| values.iter().zip(rs).all(|(v, r)| (sign * v) >= r[0] - 1e-6 && (sign * v) <= r[1] + 1e-6);
    if fits(&ordered, 1.0) {
        return ordered;
    }
    // "20% reduced X" is stat −20: show the range as the line reads it
    if fits(&ordered, -1.0) {
        return ordered.iter().map(|r| [-r[1], -r[0]]).collect();
    }
    Vec::new()
}

/// Parse a `<category>Mods` array in either format:
/// - strings: `"+25 to [Strength|Strength]"`
/// - objects (PoE2 fetch since late 2026): `{"description": "...", "domain": "desecrated",
///   "hash": "stat.desecrated.stat_1", "mods": [{"name": "Dazzling", "tier": "P4", ...}, ...]}`
/// GGG markup is stripped; a multi-line description gives one line per row,
/// each with the entry's tier label.
/// One socket of a listing (GGG's ItemSocket + the item in it, if any)
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct SocketSlot {
    /// Link group: sockets of one group are linked (PoE1)
    pub group: i64,
    /// PoE1 colour: R, G, B, W, A (abyss), DV (delve)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub colour: Option<String>,
    /// PoE2: gem, jewel or rune
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub filled: Option<SocketedItem>,
}

/// What sits in a socket: a gem, rune, soul core, talisman, jewel
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct SocketedItem {
    pub name: String,
    /// GGG's art (https://web.poecdn.com only, like the item's own)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// Its effect / mod lines, for the socket's tooltip
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<String>,
}

/// An item's sockets in order with their socketed items (`socketedItems[]`,
/// placed by their `socket` index; one without an index takes the first free
/// socket of its kind, so nothing is lost if GGG ever leaves it out)
pub(crate) fn socket_slots(item: &serde_json::Value) -> Vec<SocketSlot> {
    let Some(sockets) = item.get("sockets").and_then(|s| s.as_array()) else { return Vec::new() };
    let text = |v: &serde_json::Value, k: &str| v.get(k).and_then(|x| x.as_str()).filter(|x| !x.is_empty()).map(str::to_string);
    let mut slots: Vec<SocketSlot> = sockets.iter().map(|s| SocketSlot {
        group: s.get("group").and_then(|g| g.as_i64()).unwrap_or(0),
        colour: text(s, "sColour"),
        kind: text(s, "type"),
        filled: None,
    }).collect();
    for si in item.get("socketedItems").and_then(|v| v.as_array()).into_iter().flatten() {
        let name = text(si, "typeLine").or_else(|| text(si, "baseType")).or_else(|| text(si, "name")).unwrap_or_default();
        let mut lines: Vec<String> = Vec::new();
        for key in ["implicitMods", "explicitMods", "enchantMods"] {
            lines.extend(parse_mod_array(si, key).into_iter().map(|l| l.text));
        }
        let filled = SocketedItem { name, icon: text(si, "icon").filter(|u| is_item_art_url(u)), lines };
        let index = si.get("socket").and_then(|x| x.as_u64()).map(|x| x as usize);
        let target = match index {
            Some(i) if i < slots.len() && slots[i].filled.is_none() => Some(i),
            _ => slots.iter().position(|s| s.filled.is_none()),
        };
        if let Some(i) = target {
            slots[i].filled = Some(filled);
        }
    }
    slots
}

/// An item's sockets written like the game. PoE1: colours by link group
/// ("R-G-B B", "A" abyss, "DV" delve, "W" white); PoE2 sockets have no colour
/// or links (augment sockets), so the count ("3"). None without sockets.
pub(crate) fn format_sockets(item: &serde_json::Value) -> Option<String> {
    let sockets = item.get("sockets")?.as_array()?;
    if sockets.is_empty() {
        return None;
    }
    let colour = |s: &serde_json::Value| s.get("sColour").and_then(|c| c.as_str()).filter(|c| !c.is_empty()).map(str::to_string);
    if sockets.iter().any(|s| colour(s).is_none()) {
        return Some(sockets.len().to_string());
    }
    let mut groups: Vec<(i64, Vec<String>)> = Vec::new();
    for s in sockets {
        let g = s.get("group").and_then(|g| g.as_i64()).unwrap_or(0);
        match groups.last_mut() {
            Some((last, list)) if *last == g => list.push(colour(s).unwrap_or_default()),
            _ => groups.push((g, vec![colour(s).unwrap_or_default()])),
        }
    }
    Some(groups.into_iter().map(|(_, l)| l.join("-")).collect::<Vec<_>>().join(" "))
}

fn parse_mod_array(item: &serde_json::Value, key: &str) -> Vec<ModLine> {
    use crate::services::poe2_listings_service::strip_markup;
    let Some(arr) = item.get(key).and_then(|v| v.as_array()) else { return Vec::new() };
    let category = key.strip_suffix("Mods").unwrap_or(key);
    let hashes = item.get("extended").and_then(|e| e.get("hashes")).and_then(|h| h.get(category)).and_then(|h| h.as_array());
    // Plain strings: extended.mods.<category>[i] = {name, tier, magnitudes: [{hash, min, max}]},
    // and extended.hashes.<category>[line] = [stat hash, [indices into that list]]
    let ext_mods = item.get("extended").and_then(|e| e.get("mods")).and_then(|m| m.get(category)).and_then(|m| m.as_array());
    let mut out = Vec::new();
    for (idx, entry) in arr.iter().enumerate() {
        let mut domain = String::new();
        let mut stat_id = hashes
            .and_then(|h| h.get(idx))
            .and_then(|e| e.get(0))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let mut ext_sources: Vec<(Option<String>, String)> = Vec::new();
        let mut ranges: Vec<[f64; 2]> = Vec::new();
        let mut mutated = false;
        let (desc, sources): (Option<&str>, Vec<(Option<String>, String)>) = match entry {
            serde_json::Value::String(s) => {
                let feeding: Vec<&serde_json::Value> = hashes
                    .and_then(|h| h.get(idx))
                    .and_then(|e| e.get(1))
                    .and_then(|v| v.as_array())
                    .into_iter()
                    .flatten()
                    .filter_map(|i| i.as_u64())
                    .filter_map(|i| ext_mods.and_then(|m| m.get(i as usize)))
                    .collect();
                ext_sources = feeding
                    .iter()
                    .filter_map(|m| {
                        let tier = m.get("tier").and_then(|t| t.as_str()).filter(|t| !t.is_empty())?;
                        let name = m.get("name").and_then(|n| n.as_str()).filter(|n| !n.is_empty()).map(str::to_string);
                        Some((name, tier.to_string()))
                    })
                    .collect();
                ranges = sum_magnitudes(feeding.into_iter(), &stat_id).unwrap_or_default();
                (Some(s.as_str()), Vec::new())
            }
            serde_json::Value::Object(o) => {
                if let Some(mods) = o.get("mods").and_then(|m| m.as_array()) {
                    let hash = o.get("hash").and_then(|h| h.as_str()).unwrap_or("");
                    ranges = sum_magnitudes(mods.iter(), hash.strip_prefix("stat.").unwrap_or(hash)).unwrap_or_default();
                }
                domain = o.get("domain").and_then(|d| d.as_str()).unwrap_or("").to_string();
                if let Some(h) = o.get("hash").and_then(|h| h.as_str()) {
                    stat_id = h.strip_prefix("stat.").unwrap_or(h).to_string();
                }
                let flag = |k: &str| o.get("flags").and_then(|f| f.get(k)).and_then(|v| v.as_bool()).unwrap_or(false);
                mutated = flag("mutated");
                if flag("desecrated") {
                    domain = "desecrated".to_string();
                } else if flag("fractured") && domain.is_empty() {
                    domain = "fractured".to_string();
                }
                let sources = o
                    .get("mods")
                    .and_then(|m| m.as_array())
                    .map(|mods| {
                        mods.iter()
                            .filter_map(|m| {
                                let tier = m.get("tier").and_then(|t| t.as_str()).filter(|t| !t.is_empty())?;
                                let name = m.get("name").and_then(|n| n.as_str()).filter(|n| !n.is_empty()).map(str::to_string);
                                Some((name, tier.to_string()))
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                (o.get("description").or_else(|| o.get("text")).and_then(|d| d.as_str()), sources)
            }
            _ => (None, Vec::new()),
        };
        let Some(desc) = desc else { continue };
        let tier = sources.iter().map(|(_, t)| t.as_str()).collect::<Vec<_>>().join(" + ");
        let stripped = strip_markup(desc);
        let lines: Vec<&str> = stripped.split('\n').map(str::trim).filter(|l| !l.is_empty()).collect();
        // A multi-line entry's magnitudes can't be assigned to its lines
        if lines.len() != 1 {
            ranges.clear();
        }
        for line in lines {
            out.push(ModLine {
                text: line.to_string(),
                tier: tier.clone(),
                sources: sources.clone(),
                domain: domain.clone(),
                stat_id: stat_id.clone(),
                ext_sources: ext_sources.clone(),
                ranges: ranges.clone(),
                mutated,
            });
        }
    }
    out
}

/// "explicit.stat_123" / "desecrated.stat_123" → "stat_123": a searched explicit
/// stat also matches its desecrated / fractured / crafted roll.
fn stat_key(id: &str) -> &str {
    id.split_once('.').map(|(_, rest)| rest).unwrap_or(id)
}

/// Stat keys the cached (last) search filtered on: enabled stats of enabled,
/// non-"not" groups (a "not" stat is one the listing must NOT have).
pub fn searched_stat_keys(request_json: &serde_json::Value) -> std::collections::HashSet<String> {
    let mut keys = std::collections::HashSet::new();
    let mut shown_only = std::collections::HashSet::new();
    for g in request_json["query"]["stats"].as_array().into_iter().flatten() {
        if g["disabled"] == true || g["type"] == "not" {
            continue;
        }
        let compare = is_compare_only_group(g);
        for f in g["filters"].as_array().into_iter().flatten() {
            if f["disabled"] == true {
                continue;
            }
            if let Some(id) = f["id"].as_str() {
                if compare { shown_only.insert(stat_key(id).to_string()); } else { keys.insert(stat_key(id).to_string()); }
            }
        }
    }
    // Stats only shown (a unique's rolls in the compare group): kept with a
    // SHOWN_ONLY prefix, so they're matched for the columns but a listing's
    // line isn't marked "a stat your search filtered on" (it filtered nothing;
    // user, Dec 5 2026: the expanded view said so while the Filters tab had
    // the mod off)
    for k in shown_only {
        if !keys.contains(&k) {
            keys.insert(format!("{SHOWN_ONLY}{k}"));
        }
    }
    keys
}

/// Prefix of a searched stat that only shows (see `searched_stat_keys`)
pub const SHOWN_ONLY: &str = "~";

/// The compare group (`compare_group`): `count` with min 0 and no max, which
/// every item matches, so its stats filter nothing
fn is_compare_only_group(g: &serde_json::Value) -> bool {
    g["type"] == "count"
        && g["value"]["min"].as_f64().map_or(false, |m| m <= 0.0)
        && g["value"]["max"].is_null()
}

/// The stat is searched: filtered on, or only shown (a result column)
fn is_searched(keys: &std::collections::HashSet<String>, stat: &str) -> bool {
    keys.contains(stat) || keys.contains(&format!("{SHOWN_ONLY}{stat}"))
}

/// A listing's mod line that matches one of the searched stats.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct MatchedMod {
    pub text: String,
    /// Tier label ("P1", "P4 + P2"), "" if unknown
    pub tier: String,
    /// "explicit", "desecrated", "rune", "pseudo", ...
    pub kind: String,
    /// The line's stat id ("explicit.stat_123", "pseudo.pseudo_total_life")
    pub id: String,
    /// The stat key without its category: what `ResultColumn.key` matches
    pub stat: String,
    /// Numbers shown in the line ("Adds 2 to 63" → [2, 63])
    pub values: Vec<f64>,
    /// A corruption-mutated (PoE2) / Foulborn (PoE1) mod
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub mutated: bool,
}

/// The item's lines (all mod categories, incl. pseudo) whose stat is searched.
fn matched_mods(item: &serde_json::Value, keys: &std::collections::HashSet<String>, is_poe2: bool) -> Vec<MatchedMod> {
    if keys.is_empty() {
        return Vec::new();
    }
    const CATEGORIES: &[&str] = &[
        "pseudoMods", "explicitMods", "implicitMods", "fracturedMods", "desecratedMods",
        "craftedMods", "enchantMods", "runeMods", "scourgeMods", "utilityMods",
    ];
    let mut out: Vec<MatchedMod> = Vec::new();
    for key in CATEGORIES {
        for l in parse_mod_array(item, key) {
            if l.stat_id.is_empty() || !is_searched(keys, stat_key(&l.stat_id)) {
                continue;
            }
            let kind = if !l.domain.is_empty() { l.domain.clone() } else { key.trim_end_matches("Mods").to_string() };
            // The same line can be listed twice (PoE2: a desecrated mod in
            // explicitMods with its domain); an implicit and an explicit that
            // read alike ("+7 to all Attributes") are two lines
            if !out.iter().any(|m| m.text == l.text && m.id == l.stat_id) {
                let (values, _) = template_values(&l.text, stat_template(&l.stat_id, is_poe2).as_deref());
                out.push(MatchedMod {
                    mutated: l.mutated,
                    values,
                    stat: stat_key(&l.stat_id).to_string(),
                    id: l.stat_id,
                    text: l.text,
                    tier: l.tier,
                    kind,
                });
            }
        }
    }
    out
}

/// One mod line of a listing, for the expanded result view (grouped there into
/// implicit / augment / prefixes / suffixes ...).
#[derive(Debug, Clone, Serialize, PartialEq, Default)]
pub struct ModDetail {
    /// enchant, implicit, rune, explicit, fractured, crafted, desecrated, scourge, utility
    pub section: String,
    pub text: String,
    /// "P1", "S3", "P4 + P2"; "" if unknown
    pub tier: String,
    /// "prefix" | "suffix" | "" (no tier: unique, implicit, crafted ...)
    pub affix: String,
    /// Every affix feeding the line ("" when unnamed). A line can come from
    /// two affixes (Dazzling P4 + Archon's P2) and one hybrid affix can feed two
    /// lines (Cerberus'), so affixes are counted over these names, not lines.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub affix_names: Vec<String>,
    /// The tier of each of those affixes ("P4", "S2"): a line can be fed by a
    /// prefix AND a suffix (PoE1 flat accuracy: prefix + "of Shining" suffix),
    /// so each affix is counted on its own side
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub affix_tiers: Vec<String>,
    /// The line's domain where it differs from the section (PoE2 desecrated
    /// mods inside the explicit list)
    #[serde(skip_serializing_if = "String::is_empty")]
    pub domain: String,
    /// Roll range of each number in the line, for its tier: [low, high]
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub ranges: Vec<[f64; 2]>,
    /// The line's stat is one the search filtered on
    pub searched: bool,
    /// The stat key without its category ("stat_123"), "" if unknown: lines
    /// of different listings with the same stat line up in the comparison
    #[serde(skip_serializing_if = "String::is_empty")]
    pub stat: String,
    /// The full trade stat id ("fractured.stat_123"), "" if unknown: a listing's
    /// mods can be added to the stat filters as they are (result "Add mods")
    #[serde(skip_serializing_if = "String::is_empty")]
    pub stat_id: String,
    /// The line's values (numbers at the template's "#" positions; see template_values)
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub values: Vec<f64>,
    /// The trade-site template when the line matches it ("" otherwise)
    #[serde(skip_serializing_if = "String::is_empty")]
    pub template: String,
    /// A corruption-mutated (PoE2) / Foulborn (PoE1) mod
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub mutated: bool,
}

/// Every mod line of a listing with tier, affix side, roll range and whether it
/// was searched. Order: as the trade site shows the sections.
fn mod_details(item: &serde_json::Value, keys: &std::collections::HashSet<String>, tiers: &TierData, is_poe2: bool) -> Vec<ModDetail> {
    const SECTIONS: &[(&str, &str)] = &[
        ("enchantMods", "enchant"), ("implicitMods", "implicit"), ("runeMods", "rune"),
        ("fracturedMods", "fractured"), ("explicitMods", "explicit"), ("craftedMods", "crafted"),
        ("desecratedMods", "desecrated"), ("scourgeMods", "scourge"), ("utilityMods", "utility"),
        // PoE2 unrevealed desecrated mods: [{"description": "Suffix05"}] (verified Dec 1 2026)
        ("veiledMods", "veiled"),
    ];
    let mut out = Vec::new();
    for (key, section) in SECTIONS {
        // PoE1 plain strings without extended.mods: tier labels from parse_tier_data
        let fallback_tiers: &[String] = match *section {
            "explicit" => &tiers.explicit_tiers,
            "fractured" => &tiers.fractured_tiers,
            "implicit" => &tiers.implicit_tiers,
            _ => &[],
        };
        for (i, l) in parse_mod_array(item, key).into_iter().enumerate() {
            if *section == "veiled" {
                // A hidden mod: only its side is known ("Suffix05"). It fills a slot.
                let side = if l.text.to_lowercase().starts_with("prefix") { "prefix" } else { "suffix" };
                out.push(ModDetail {
                    section: "veiled".into(),
                    text: format!("Unrevealed desecrated {}", side),
                    affix: side.into(),
                    affix_names: vec![format!("unrevealed:{}", l.text)],
                    affix_tiers: vec![if side == "prefix" { "P".into() } else { "S".into() }],
                    domain: "desecrated".into(),
                    ..Default::default()
                });
                continue;
            }
            let sources = if l.sources.is_empty() { &l.ext_sources } else { &l.sources };
            let tier = if !l.tier.is_empty() {
                l.tier.clone()
            } else if !sources.is_empty() {
                sources.iter().map(|(_, t)| t.as_str()).collect::<Vec<_>>().join(" + ")
            } else {
                fallback_tiers.get(i).cloned().unwrap_or_default()
            };
            let affix = match tier.chars().next() {
                Some('P') => "prefix",
                Some('S') => "suffix",
                _ => "",
            };
            let domain = if l.domain.is_empty() || l.domain == *section || (*section == "explicit" && l.domain == "explicit") {
                String::new()
            } else {
                l.domain.clone()
            };
            let (values, template) = template_values(&l.text, stat_template(&l.stat_id, is_poe2).as_deref());
            out.push(ModDetail {
                section: section.to_string(),
                ranges: checked_ranges(&l.text, &l.ranges),
                searched: !l.stat_id.is_empty() && keys.contains(stat_key(&l.stat_id)),
                stat: stat_key(&l.stat_id).to_string(),
                stat_id: l.stat_id.clone(),
                values,
                template: template.unwrap_or_default(),
                mutated: l.mutated,
                affix_names: sources.iter().map(|(n, _)| n.clone().unwrap_or_default()).collect(),
                affix_tiers: sources.iter().map(|(_, t)| t.clone()).collect(),
                affix: affix.to_string(),
                tier,
                domain,
                text: l.text,
            });
        }
    }
    out
}

/// A column of the result list: one value the search filtered on.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct ResultColumn {
    /// "stat": a stat filter (values from the listing's mod lines);
    /// "prop": a numeric item filter (values from the listing's properties / item level)
    pub kind: String,
    /// stat: the stat key without its category ("stat_123", "pseudo_total_life"),
    /// matched against `MatchedMod.stat`; prop: the filter id ("ilvl", "es", "dps")
    pub key: String,
    /// The filter id as sent ("explicit.stat_123"); prop: same as key
    pub id: String,
    /// Trade-site wording ("#% increased Critical Hit Chance"); prop: a label ("Energy Shield")
    pub text: String,
    pub min: Option<f64>,
    pub max: Option<f64>,
    /// stat: line families (`line_family`) of OTHER columns for the same stat
    /// key ("implicit" on the explicit column of a unique with both an implicit
    /// and an explicit "+# to all Attributes"). A cell never takes those lines:
    /// they have their own column.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub others: Vec<String>,
}

/// Numeric item filters shown as result columns (ids as in both games'
/// `/data/filters`), in display order.
const PROP_COLUMNS: &[(&str, &str)] = &[
    ("dps", "DPS"), ("pdps", "Physical DPS"), ("edps", "Elemental DPS"),
    ("aps", "Attacks per Second"), ("crit", "Critical Hit Chance"),
    ("ar", "Armour"), ("ev", "Evasion"), ("es", "Energy Shield"), ("ward", "Ward"),
    ("block", "Block"), ("spirit", "Spirit"),
    ("gem_level", "Gem Level"), ("quality", "Quality"), ("ilvl", "Item Level"),
];

/// Which mod slot a stat category's lines sit in. Explicit, desecrated,
/// fractured and crafted are sources of the same explicit affix (an item has
/// a stat from one of them, and an Explicit filter matches them all), so they
/// share a column; an implicit, enchant, augment or pseudo line is a separate
/// line of the item and gets its own.
pub fn line_family(category: &str) -> &str {
    match category {
        "explicit" | "desecrated" | "fractured" | "crafted" => "explicit",
        other => other,
    }
}

/// The columns of a search's result list: every enabled stat filter (enabled,
/// non-"not" groups; each stat once per line family, `line_family`) with its
/// trade wording, then the numeric item filters that have a min or max.
pub fn result_columns(request: &serde_json::Value, is_poe2: bool) -> Vec<ResultColumn> {
    let query = &request["query"];
    let mut cols: Vec<ResultColumn> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for g in query["stats"].as_array().into_iter().flatten() {
        if g["disabled"] == true || g["type"] == "not" {
            continue;
        }
        for f in g["filters"].as_array().into_iter().flatten() {
            if f["disabled"] == true {
                continue;
            }
            let Some(id) = f["id"].as_str() else { continue };
            let key = stat_key(id).to_string();
            // One column per line family + stat, not per stat: Astramentis
            // (PoE2) has "+# to all Attributes" as its implicit (+7) and as an
            // explicit (+97); keyed by the stat alone, the explicit roll (the
            // price driver) had no column (user report, Dec 4 2026). An explicit
            // and a desecrated filter of one stat (alternatives) stay one column.
            let family = line_family(id.split('.').next().unwrap_or(""));
            if !seen.insert(format!("{}:{}", family, key)) {
                continue;
            }
            let text = crate::services::filter_service::find_entry_by_id(id, is_poe2)
                .map(|e| e.text)
                .unwrap_or_else(|| id.to_string());
            cols.push(ResultColumn {
                kind: "stat".into(),
                key,
                id: id.to_string(),
                text,
                min: f["value"]["min"].as_f64(),
                max: f["value"]["max"].as_f64(),
                others: Vec::new(),
            });
        }
    }
    // Line families of the other columns sharing each stat key
    let fams: Vec<(String, String)> = cols.iter()
        .map(|c| (c.key.clone(), line_family(c.id.split('.').next().unwrap_or("")).to_string()))
        .collect();
    for (i, c) in cols.iter_mut().enumerate() {
        c.others = fams.iter().enumerate()
            .filter(|(j, (k, fam))| *j != i && *k == c.key && *fam != fams[i].1)
            .map(|(_, (_, fam))| fam.clone())
            .collect();
    }
    // Searched item properties (ES, armour, DPS ...) come FIRST, before the
    // mods (user, Dec 5 2026: the item's own numbers are read first, as in
    // the game's tooltip). Filter groups are an object (GGG's compact queries
    // use [] for none).
    let mut props: Vec<ResultColumn> = Vec::new();
    if let Some(groups) = query["filters"].as_object() {
        for (pid, label) in PROP_COLUMNS {
            let found = groups.values().find_map(|g| {
                if g["disabled"] == true {
                    return None;
                }
                let f = &g["filters"][*pid];
                let (min, max) = (f["min"].as_f64(), f["max"].as_f64());
                (min.is_some() || max.is_some()).then_some((min, max))
            });
            if let Some((min, max)) = found {
                props.push(ResultColumn { kind: "prop".into(), key: pid.to_string(), id: pid.to_string(), text: label.to_string(), min, max, others: Vec::new() });
            }
        }
    }
    props.extend(cols);
    props
}

/// Tier number of a label like "P2" / "S10"
/// Tier number of a label like "P2" / "S10"; None for "P0" (essence / crafted
/// mods carry tier 0 = no tier: not a T3+ mod)
fn tier_number(label: &str) -> Option<u32> {
    label.get(1..).and_then(|n| n.parse().ok()).filter(|n| *n > 0)
}

/// Tier data from inline mod objects (PoE2 format), or None when the item's
/// mods carry no inline tiers (then `extended` is used: parse_tier_data).
/// Counts AFFIXES, not lines: a hybrid affix feeding two lines (e.g. Cerberus'
/// = Armour/Evasion + Mana) counts once (deduped by name, unique per item).
fn inline_tier_data(item: &serde_json::Value) -> Option<TierData> {
    let explicit = parse_mod_array(item, "explicitMods");
    let fractured = parse_mod_array(item, "fracturedMods");
    let implicit = parse_mod_array(item, "implicitMods");
    let desecrated = parse_mod_array(item, "desecratedMods");
    let all = || explicit.iter().chain(&fractured).chain(&implicit).chain(&desecrated);
    if !all().any(|l| !l.sources.is_empty()) {
        return None;
    }
    let mut data = TierData {
        t1: 0, t2: 0, t3plus: 0,
        explicit_tiers: explicit.iter().map(|l| l.tier.clone()).collect(),
        fractured_tiers: fractured.iter().map(|l| l.tier.clone()).collect(),
        implicit_tiers: implicit.iter().map(|l| l.tier.clone()).collect(),
    };
    let mut seen = std::collections::HashSet::new();
    for line in all() {
        for (name, tier) in &line.sources {
            if let Some(n) = name {
                if !seen.insert(n.clone()) {
                    continue;
                }
            }
            match tier_number(tier) {
                Some(1) => data.t1 += 1,
                Some(2) => data.t2 += 1,
                Some(_) => data.t3plus += 1,
                None => {}
            }
        }
    }
    Some(data)
}

/// Parse tier data from the extended.mods and extended.hashes fields of a fetch result
/// (plain-string format, PoE1).
/// - Counts (T1/T2/T3+) are per AFFIX: each `extended.mods.<category>` entry is
///   one affix. A hybrid affix feeds two display lines and a line can come from
///   two affixes, so counting display lines (and only a line's first affix) was
///   wrong both ways (fixed Dec 1 2026).
/// - Per-line tier labels list every affix feeding the line ("P4 + P2"), in
///   display order via `extended.hashes` (["stat id", [mod indices]]).
fn parse_tier_data(item: &serde_json::Value) -> TierData {
    let mut data = TierData {
        t1: 0, t2: 0, t3plus: 0,
        explicit_tiers: Vec::new(),
        fractured_tiers: Vec::new(),
        implicit_tiers: Vec::new(),
    };
    let Some(ext) = item.get("extended") else { return data };
    let Some(mods_obj) = ext.get("mods").and_then(|m| m.as_object()) else { return data };
    let hashes = ext.get("hashes");
    let tier_of = |entry: &serde_json::Value| entry.get("tier").and_then(|v| v.as_str()).unwrap_or("").to_string();

    // Counts: every affix once
    for mod_list in mods_obj.values() {
        for entry in mod_list.as_array().into_iter().flatten() {
            match tier_number(&tier_of(entry)) {
                Some(1) => data.t1 += 1,
                Some(2) => data.t2 += 1,
                Some(_) => data.t3plus += 1,
                None => {}
            }
        }
    }

    // Labels per display line
    for category in ["explicit", "implicit", "fractured"] {
        let Some(mod_arr) = mods_obj.get(category).and_then(|v| v.as_array()) else { continue };
        let display_tiers: Vec<String> = match hashes.and_then(|h| h.get(category)).and_then(|v| v.as_array()) {
            Some(hash_arr) => hash_arr
                .iter()
                .map(|entry| {
                    entry.get(1)
                        .and_then(|v| v.as_array())
                        .into_iter()
                        .flatten()
                        .filter_map(|i| i.as_u64())
                        .filter_map(|i| mod_arr.get(i as usize))
                        .map(|m| tier_of(m))
                        .filter(|t| !t.is_empty())
                        .collect::<Vec<_>>()
                        .join(" + ")
                })
                .collect(),
            // Fallback: internal order if hashes are not available
            None => mod_arr.iter().map(|m| tier_of(m)).collect(),
        };
        match category {
            "explicit" => data.explicit_tiers = display_tiers,
            "fractured" => data.fractured_tiers = display_tiers,
            _ => data.implicit_tiers = display_tiers,
        }
    }
    data
}

/// Fetch item details for a list of result IDs
pub async fn fetch_trade_results(
    query_id: &str,
    result_ids: &[String],
    _league: &str,
    is_poe2: bool,
) -> Result<Vec<TradeResultItem>, String> {
    // Stats the search filtered on → each result's matching lines (result cards).
    // Pagination belongs to the last search, which is the cached request.
    let searched_keys = LAST_TRADE_REQUEST
        .lock()
        .ok()
        .and_then(|c| c.as_ref().filter(|(_, p2)| *p2 == is_poe2).map(|(r, _)| searched_stat_keys(r)))
        .unwrap_or_default();
    let key = fetch_key(query_id, result_ids, is_poe2, &searched_keys);
    let now = Instant::now();
    if let Some(items) = RECENT_FETCHES.lock().ok().and_then(|f| recent_fetch(&f, &key, now, FETCH_REUSE)) {
        log_to_file(&format!("Reusing the same {} listings fetched under {}s ago (no request)", items.len(), FETCH_REUSE.as_secs()));
        return Ok(items);
    }
    let items = fetch_items(query_id, result_ids, is_poe2, &searched_keys).await?;
    if let Ok(mut f) = RECENT_FETCHES.lock() {
        f.retain(|(k, at, _)| *k != key && now.duration_since(*at) < FETCH_REUSE);
        f.push((key, now, items.clone()));
        let excess = f.len().saturating_sub(RECENT_FETCH_LIMIT);
        f.drain(..excess);
    }
    Ok(items)
}

/// How long a fetched page is answered from memory when the very same page
/// (same search id, same listings) is asked for again. A repeated quick check
/// of one item reuses its search (QUICK_CHECK_REUSE) and so asked for the same
/// 10 listings each time: 13 fetches in ~14 s, then GGG's unpublished fetch
/// limit (429, 600 s; Dec 5 2026). **Every real search clears it**
/// (`post_search_inner`): GGG's search id is the query itself, so a fresh
/// search of the same filters has the SAME id; only a reused search (no
/// request) is answered from memory.
const FETCH_REUSE: std::time::Duration = std::time::Duration::from_secs(60);
const RECENT_FETCH_LIMIT: usize = 10;

static RECENT_FETCHES: Lazy<Mutex<Vec<(String, Instant, Vec<TradeResultItem>)>>> = Lazy::new(|| Mutex::new(Vec::new()));

/// What makes two fetches the same: the search id, the listings in order, the
/// game, and the searched stats (they decide each listing's matched lines)
fn fetch_key(query_id: &str, result_ids: &[String], is_poe2: bool, searched_keys: &std::collections::HashSet<String>) -> String {
    let mut keys: Vec<&String> = searched_keys.iter().collect();
    keys.sort();
    format!("{}|{}|{}|{}", is_poe2, query_id, result_ids.join(","), keys.iter().map(|k| k.as_str()).collect::<Vec<_>>().join(","))
}

/// Forget every remembered page (a real search was sent)
fn forget_recent_fetches() {
    if let Ok(mut f) = RECENT_FETCHES.lock() {
        f.clear();
    }
}

fn recent_fetch(entries: &[(String, Instant, Vec<TradeResultItem>)], key: &str, now: Instant, within: std::time::Duration) -> Option<Vec<TradeResultItem>> {
    entries.iter().rev()
        .find(|(k, at, _)| k == key && now.duration_since(*at) < within)
        .map(|(_, _, items)| items.clone())
}

/// Item states that are `?bool, always true if present` on GGG's Item object
/// (developer docs, `reference/`). Shown as chips on the result cards.
pub const ITEM_STATES: &[&str] = &[
    "corrupted", "duplicated", "split", "sanctified", "unmodifiable", "unmodifiableExceptChaos",
    "mutated", "fractured", "synthesised", "searing", "tangled",
];

/// `&pseudos[]=pseudo.<key>` for every searched pseudo stat. A fetch returns
/// `pseudoMods` ONLY for the pseudo stats named this way (verified Dec 1 2026:
/// without it the field is absent), so pseudo values never reached the cards.
fn pseudos_param(searched_keys: &std::collections::HashSet<String>) -> String {
    let mut keys: Vec<&str> = searched_keys.iter().map(|k| k.trim_start_matches(SHOWN_ONLY)).filter(|k| k.starts_with("pseudo_")).collect();
    keys.sort();
    keys.iter()
        .map(|k| format!("&pseudos[]={}", urlencoding::encode(&format!("pseudo.{}", k))))
        .collect()
}

/// Fetch up to 10 listings of a search (`query_id`), marking the lines of the
/// stats in `searched_keys` (see `searched_stat_keys`).
pub async fn fetch_items(
    query_id: &str,
    result_ids: &[String],
    is_poe2: bool,
    searched_keys: &std::collections::HashSet<String>,
) -> Result<Vec<TradeResultItem>, String> {
    fetch_items_as(query_id, result_ids, is_poe2, searched_keys, None, None).await
}

/// `fetch_items`, optionally as the logged-in account (`session` = POESESSID).
/// `query_id` is the `query=` parameter (a search id, or a live search token).
pub async fn fetch_items_as(
    query_id: &str,
    result_ids: &[String],
    is_poe2: bool,
    searched_keys: &std::collections::HashSet<String>,
    session: Option<&str>,
    // Background priority (live searches): leaves room for price checks and
    // the user's browser; None = normal (foreground) priority
    background: Option<&rate_limit_service::BackgroundOptions<'_>>,
) -> Result<Vec<TradeResultItem>, String> {
    fetch_items_checked(query_id, result_ids, is_poe2, searched_keys, session, background)
        .await
        .map(|r| r.items)
}

/// A fetch's listings, plus the requested ids that came back empty
#[derive(Debug, Clone, Serialize)]
pub struct ListingRefresh {
    pub items: Vec<TradeResultItem>,
    /// Requested listing ids the API answered with `null`: sold or delisted
    pub gone: Vec<String>,
}

/// Requested ids the fetch answered with `null`. GGG keeps the request order
/// and puts `null` in the slot of a listing that no longer exists (verified
/// Dec 1 2026, PoE2: `fetch/<unknown>,<real>` → `[null, {...}]`, HTTP 200).
/// If the lengths ever differ, ids missing from the returned ones count instead.
fn gone_ids(requested: &[&String], result: &[Option<FetchResultItem>]) -> Vec<String> {
    if requested.len() == result.len() {
        return requested.iter().zip(result).filter(|(_, r)| r.is_none()).map(|(id, _)| id.to_string()).collect();
    }
    let returned: std::collections::HashSet<&str> = result.iter().flatten().map(|r| r.id.as_str()).collect();
    requested.iter().filter(|id| !returned.contains(id.as_str())).map(|id| id.to_string()).collect()
}

/// `fetch_items_as`, also reporting which requested listings are gone (the
/// listing re-check: Refresh on a card, the Live feed's background check)
/// One fetched listing (GGG's fetch format) as Agora's `TradeResultItem`.
/// Kept apart from the request so fixtures can go through the same code.
pub(crate) fn result_item_from_fetch(
    result: FetchResultItem,
    searched_keys: &std::collections::HashSet<String>,
    is_poe2: bool,
) -> TradeResultItem {
    let item = &result.item;

    // Helper to extract string from JSON
    let get_str = |key: &str| item.get(key).and_then(|v| v.as_str()).map(|s| s.to_string());
    let get_str_or_default = |key: &str| get_str(key).unwrap_or_default();

    // Helper to extract i32 from JSON
    let get_i32 = |key: &str| item.get(key).and_then(|v| v.as_i64()).map(|n| n as i32);

    // Helper to extract bool from JSON
    let get_bool = |key: &str| item.get(key).and_then(|v| v.as_bool());

    // Helper to extract string array from JSON
    // Mod arrays: plain strings (PoE1, older PoE2) or objects with a
    // description + inline tiers (PoE2 since late 2026) — see parse_mod_array.
    let get_str_array = |key: &str| -> Option<Vec<String>> {
        item.get(key).map(|_| parse_mod_array(item, key).into_iter().map(|l| l.text).collect())
    };

    // Extract properties / requirements arrays (one shape)
    let property_list = |key: &str| -> Option<Vec<ItemProperty>> { item.get(key)
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter().filter_map(|p| {
                let name = p.get("name")?.as_str()?.to_string();
                let values: Vec<(String, i32)> = p.get("values")
                    .and_then(|v| v.as_array())
                    .map(|vals| {
                        vals.iter().filter_map(|val| {
                            let arr = val.as_array()?;
                            let s = arr.get(0)?.as_str()?.to_string();
                            let n = arr.get(1)?.as_i64().unwrap_or(0) as i32;
                            Some((s, n))
                        }).collect()
                    })
                    .unwrap_or_default();
                let display_mode = p.get("displayMode").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
                let property_type = p.get("type").and_then(|v| v.as_i64()).map(|n| n as i32);
                Some(ItemProperty { name, values, display_mode, property_type })
            }).collect()
        }) };
    let properties = property_list("properties");

    // Extract influences
    let influences: Option<ItemInfluences> = item.get("influences")
        .and_then(|v| v.as_object())
        .map(|obj| ItemInfluences {
            shaper: obj.get("shaper").and_then(|v| v.as_bool()),
            elder: obj.get("elder").and_then(|v| v.as_bool()),
            crusader: obj.get("crusader").and_then(|v| v.as_bool()),
            hunter: obj.get("hunter").and_then(|v| v.as_bool()),
            redeemer: obj.get("redeemer").and_then(|v| v.as_bool()),
            warlord: obj.get("warlord").and_then(|v| v.as_bool()),
        });

    // Tier data: inline mod objects (PoE2) or item.extended.mods (strings)
    // Diagnostic: explicit lines with their tier labels
    if item.get("explicitMods").is_some() {
        let lines: Vec<String> = parse_mod_array(item, "explicitMods")
            .into_iter()
            .map(|l| if l.tier.is_empty() { l.text } else { format!("{} [{}]", l.text, l.tier) })
            .collect();
        log_to_file(&format!("  [TierDiag] explicitMods: {:?}", lines));
    }
    let tier_data = inline_tier_data(&result.item).unwrap_or_else(|| parse_tier_data(&result.item));
    let details = mod_details(item, searched_keys, &tier_data, is_poe2);

    TradeResultItem {
        id: result.id,
        name: get_str_or_default("name"),
        type_line: get_str_or_default("typeLine"),
        icon: get_str("icon").filter(|u| is_item_art_url(u)),
        base_type: get_str("baseType").filter(|b| !b.is_empty()),
        price_amount: result.listing.price.as_ref().map(|p| p.amount),
        price_currency: result.listing.price.as_ref().map(|p| p.currency.clone()),
        seller: result.listing.account.name,
        listed_time: result.listing.indexed,
        hideout_token: result.listing.hideout_token.filter(|t| !t.is_empty()),
        explicit_mod_domains: {
            let d: Vec<String> = parse_mod_array(item, "explicitMods").into_iter().map(|l| l.domain).collect();
            d.iter().any(|x| !x.is_empty() && x != "explicit").then_some(d)
        },
        is_poe2,
        matched_mods: matched_mods(item, searched_keys, is_poe2),
        mod_details: details,
        frame_type: get_i32("frameType").unwrap_or(0),
        rarity: get_str("rarity").filter(|r| !r.is_empty()),
        // Enhanced item fields
        ilvl: get_i32("ilvl"),
        corrupted: get_bool("corrupted"),
        // GGG's field is "duplicated" (there is no "mirrored"): Mirrored was never shown before Dec 1 2026
        mirrored: get_bool("duplicated").or_else(|| get_bool("mirrored")),
        states: ITEM_STATES.iter().filter(|k| get_bool(k) == Some(true)).map(|k| k.to_string()).collect(),
        identified: get_bool("identified"),
        synthesised: get_bool("synthesised"),
        // Mod arrays
        implicit_mods: get_str_array("implicitMods"),
        explicit_mods: get_str_array("explicitMods"),
        crafted_mods: get_str_array("craftedMods"),
        enchant_mods: get_str_array("enchantMods"),
        fractured_mods: get_str_array("fracturedMods"),
        rune_mods: get_str_array("runeMods"),
        utility_mods: get_str_array("utilityMods"),
        desecrated_mods: get_str_array("desecrated"),
        scourge_mods: get_str_array("scourgeMods"),
        // Properties and influences
        properties,
        influences,
        // Tier counts
        tier_t1_count: tier_data.t1,
        tier_t2_count: tier_data.t2,
        tier_t3plus_count: tier_data.t3plus,
        // Per-mod tier labels
        explicit_mod_tiers: if tier_data.explicit_tiers.is_empty() { None } else { Some(tier_data.explicit_tiers) },
        fractured_mod_tiers: if tier_data.fractured_tiers.is_empty() { None } else { Some(tier_data.fractured_tiers) },
        implicit_mod_tiers: if tier_data.implicit_tiers.is_empty() { None } else { Some(tier_data.implicit_tiers) },
        requirements: property_list("requirements").filter(|r| !r.is_empty()),
        sockets: format_sockets(item),
        note: get_str("note").filter(|n| !n.trim().is_empty()),
        w: get_i32("w"),
        h: get_i32("h"),
        socket_slots: socket_slots(item),
    }
}

pub async fn fetch_items_checked(
    query_id: &str,
    result_ids: &[String],
    is_poe2: bool,
    searched_keys: &std::collections::HashSet<String>,
    session: Option<&str>,
    background: Option<&rate_limit_service::BackgroundOptions<'_>>,
) -> Result<ListingRefresh, String> {
    log_to_file(&format!("--- fetch_trade_results called ---"));
    log_to_file(&format!("Query ID: {}", query_id));
    log_to_file(&format!("Result IDs count: {}", result_ids.len()));

    if result_ids.is_empty() {
        log_to_file("No result IDs provided, returning empty");
        return Ok(ListingRefresh { items: Vec::new(), gone: Vec::new() });
    }

    // Fetch up to 10 items at a time (API limit)
    let ids_to_fetch: Vec<&String> = result_ids.iter().take(10).collect();
    let ids_param = ids_to_fetch.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(",");

    let fetch_base = if is_poe2 { "trade2" } else { "trade" };
    let url = format!(
        "https://www.pathofexile.com/api/{}/fetch/{}?query={}{}",
        fetch_base, ids_param, urlencoding::encode(query_id), pseudos_param(searched_keys)
    );

    log_to_file(&format!("--- Fetching item details ---"));
    log_to_file(&format!("URL: {}", url));

    let resp = trade_request(rate_limit_service::EndpointType::TradeFetch, &url, None, session, background).await?;
    if !(200..300).contains(&resp.status) {
        return Err(format!("Fetch API error {}: {}", resp.status, resp.body));
    }
    let response_text = resp.body;
    log_to_file(&format!("--- Fetch API Response (total length: {} chars) ---", response_text.len()));
    log_to_file(&response_text.chars().take(2000).collect::<String>());
    // Log around various error positions
    for pos in [5700, 9600, 12800] {
        if response_text.len() > pos {
            log_to_file(&format!("--- Response around column {} ({}-{}) ---", pos, pos - 100, pos + 200));
            log_to_file(&response_text.chars().skip(pos - 100).take(300).collect::<String>());
        }
    }
    log_to_file(&format!("--- End Fetch API Response ---"));

    let fetch_data: FetchResponse = serde_json::from_str(&response_text)
        .map_err(|e| format!("Parse failed: {} - Response: {}", e, &response_text.chars().take(500).collect::<String>()))?;

    let gone = gone_ids(&ids_to_fetch, &fetch_data.result);
    if !gone.is_empty() {
        log_to_file(&format!("{} of {} listing(s) gone (null)", gone.len(), ids_to_fetch.len()));
    }

    // Convert to enhanced format with full item details
    // Using manual JSON extraction for resilience against API changes
    let results: Vec<TradeResultItem> = fetch_data.result.into_iter().flatten()
        .map(|result| result_item_from_fetch(result, searched_keys, is_poe2))
        .collect();

    log_to_file(&format!("Fetched {} items", results.len()));
    for (i, r) in results.iter().take(3).enumerate() {
        log_to_file(&format!("  [{}] {} - {:?} {:?}", i, r.type_line, r.price_amount, r.price_currency));
    }
    log_to_file(&format!("--- End fetch_trade_results ---"));

    Ok(ListingRefresh { items: results, gone })
}

/// Re-check listings of the Trade tab's search (Refresh on a card): still
/// listed (with their current price) or gone. Anonymous, like the tab's own
/// fetches; foreground priority (the user clicked).
pub async fn refresh_trade_listings(query_id: &str, ids: &[String], is_poe2: bool) -> Result<ListingRefresh, String> {
    let searched_keys = LAST_TRADE_REQUEST
        .lock()
        .ok()
        .and_then(|c| c.as_ref().filter(|(_, p2)| *p2 == is_poe2).map(|(r, _)| searched_stat_keys(r)))
        .unwrap_or_default();
    fetch_items_checked(query_id, ids, is_poe2, &searched_keys, None, None).await
}

/// Listing ids a re-check may put into a fetch URL: hex ids, at most 10
pub fn valid_listing_ids(ids: &[String]) -> Result<(), String> {
    if ids.is_empty() || ids.len() > 10 {
        return Err("Between 1 and 10 listings can be checked at once".into());
    }
    if ids.iter().any(|id| id.is_empty() || id.len() > 128 || !id.chars().all(|c| c.is_ascii_alphanumeric())) {
        return Err("Not a listing id".into());
    }
    Ok(())
}

/// Check which mods in an item are searchable (exist in the trade API filter database).
/// Returns a Vec<bool> where each element corresponds to a mod in item.all_mods.
/// true = mod found in filter DB (searchable), false = not found (will be skipped in search).
///
/// Group-aware: for multi-line mods (continuation groups), tries combined matching first
/// before falling back to individual lookups. This allows matching filter entries stored
/// with \n separators (e.g., "Line1\nLine2" as one entry).
/// A mod is searchable only if some candidate is not Pseudo: the search never
/// picks Pseudo entries for a mod (see select_best_candidate), so a Pseudo-only
/// match would be silently skipped while the UI showed the mod as searchable.
/// Per mod: false when the trade stat it matches has no "#" in its wording (a
/// yes/no stat: the Filters tab offers no Min / Max or Compare for it). True
/// when unknown or unmatched (never hides a control wrongly). Same lookups as
/// `check_mod_searchability`'s first steps.
pub fn mod_value_kinds(item: &ItemData) -> Vec<bool> {
    use crate::services::filter_service::lookup_by_normalized_text;
    item.all_mods
        .iter()
        .map(|m| {
            let key = normalize_mod_to_lookup_key(&m.parsed_text);
            let mut keys = vec![key.clone()];
            keys.extend(swap_mod_antonyms(&key));
            keys.extend(swap_plural_singular(&key));
            let candidates: Vec<_> = keys
                .iter()
                .flat_map(|k| lookup_by_normalized_text(k, item.is_poe2))
                .filter(|c| !c.category_label.eq_ignore_ascii_case("Pseudo"))
                .collect();
            candidates.is_empty() || candidates.iter().any(|c| c.entry.text.contains('#'))
        })
        .collect()
}

fn has_searchable_candidate(candidates: &[crate::services::filter_service::FilterLookupEntry]) -> bool {
    candidates.iter().any(|c| !c.category_label.eq_ignore_ascii_case("Pseudo"))
}

pub fn check_mod_searchability(item: &ItemData) -> Vec<bool> {
    log_to_file(&format!("\n=== check_mod_searchability: {} ({}) ===", item.name, item.type_line));

    let mut result = vec![false; item.all_mods.len()];
    let groups = build_mod_groups(&item.all_mods);

    // Helper: check if a single mod text is searchable via text lookup.
    // Mirrors the full fallback chain of match_mod_to_filter() for consistency.
    let check_single = |idx: usize, parsed_text: &str| -> bool {
        let lookup_key = normalize_mod_to_lookup_key(parsed_text);
        log_to_file(&format!("  [Searchability] mod[{}] parsed='{}' -> key='{}'", idx, parsed_text, lookup_key));

        // 1. Direct lookup
        if has_searchable_candidate(&crate::services::filter_service::lookup_by_normalized_text(&lookup_key, item.is_poe2)) {
            log_to_file(&format!("  [Searchability] mod[{}] FOUND (direct)", idx));
            return true;
        }
        // 2. Antonym swap (increased ↔ reduced, more ↔ less)
        if let Some(swapped) = swap_mod_antonyms(&lookup_key) {
            if has_searchable_candidate(&crate::services::filter_service::lookup_by_normalized_text(&swapped, item.is_poe2)) {
                log_to_file(&format!("  [Searchability] mod[{}] FOUND (antonym)", idx));
                return true;
            }
        }
        // 3. Plural↔singular swap
        if let Some(swapped) = swap_plural_singular(&lookup_key) {
            if has_searchable_candidate(&crate::services::filter_service::lookup_by_normalized_text(&swapped, item.is_poe2)) {
                log_to_file(&format!("  [Searchability] mod[{}] FOUND (plural)", idx));
                return true;
            }
        }
        // 4. Inline paren stripping
        let stripped = INLINE_PAREN_PATTERN.replace_all(&lookup_key, "").to_string();
        if stripped != lookup_key {
            if has_searchable_candidate(&crate::services::filter_service::lookup_by_normalized_text(&stripped, item.is_poe2)) {
                log_to_file(&format!("  [Searchability] mod[{}] FOUND (paren strip)", idx));
                return true;
            }
            // 5. Paren strip + antonym swap (matches match_mod_to_filter behavior)
            if let Some(swapped) = swap_mod_antonyms(&stripped) {
                if has_searchable_candidate(&crate::services::filter_service::lookup_by_normalized_text(&swapped, item.is_poe2)) {
                    log_to_file(&format!("  [Searchability] mod[{}] FOUND (paren+antonym)", idx));
                    return true;
                }
            }
            // 6. Paren strip + plural/singular swap
            if let Some(swapped) = swap_plural_singular(&stripped) {
                if has_searchable_candidate(&crate::services::filter_service::lookup_by_normalized_text(&swapped, item.is_poe2)) {
                    log_to_file(&format!("  [Searchability] mod[{}] FOUND (paren+plural)", idx));
                    return true;
                }
            }
        }

        // 7. Article-number swap: "# additional Xs" → "an additional X"
        let article_candidates = try_article_number_fallback(&lookup_key, item.is_poe2);
        if has_searchable_candidate(&article_candidates) {
            log_to_file(&format!("  [Searchability] mod[{}] FOUND (article swap)", idx));
            return true;
        }

        // 8. Chance prefix: "X on Hit" → "#% chance to X on Hit"
        let chance_candidates = try_chance_prefix_fallback(&lookup_key, item.is_poe2);
        if has_searchable_candidate(&chance_candidates) {
            log_to_file(&format!("  [Searchability] mod[{}] FOUND (chance prefix)", idx));
            return true;
        }

        // 9. Text alias: known clipboard→DB text mappings
        let alias_candidates = try_text_alias_fallback(&lookup_key, item.is_poe2);
        if has_searchable_candidate(&alias_candidates) {
            log_to_file(&format!("  [Searchability] mod[{}] FOUND (text alias)", idx));
            return true;
        }

        // 10. Flat-to-range: "# TYPE damage" → "# to # TYPE damage"
        let range_candidates = try_flat_to_range_fallback(&lookup_key, item.is_poe2);
        if has_searchable_candidate(&range_candidates) {
            log_to_file(&format!("  [Searchability] mod[{}] FOUND (flat-to-range)", idx));
            return true;
        }

        log_to_file(&format!("  [Searchability] mod[{}] NOT FOUND", idx));
        false
    };

    for (primary_idx, continuation_indices) in &groups {
        let primary_mod = &item.all_mods[*primary_idx];
        let all_indices: Vec<usize> = std::iter::once(*primary_idx)
            .chain(continuation_indices.iter().copied())
            .collect();

        // Veiled mods are always searchable in PoE1 (hardcoded filter IDs)
        if primary_mod.affix_flag.veiled && !item.is_poe2 {
            log_to_file(&format!("  [Searchability] mod[{}] FOUND (veiled)", *primary_idx));
            for &idx in &all_indices { result[idx] = true; }
            continue;
        }

        // PoE1 map influence implicits are searchable via special handling
        if item.flag.map && !item.is_poe2 && primary_mod.affix_flag.implicit {
            let text_lower = primary_mod.raw_text.to_lowercase();
            if text_lower.contains("area is influenced by")
                || text_lower.contains("map is occupied by")
                || text_lower.contains("map contains")
            {
                log_to_file(&format!("  [Searchability] mod[{}] FOUND (map influence)", *primary_idx));
                for &idx in &all_indices { result[idx] = true; }
                continue;
            }
        }

        // Cluster jewel enchant mods with option dropdowns are searchable
        if item.flag.cluster_jewel && primary_mod.affix_flag.enchant {
            let text_lower = primary_mod.parsed_text.to_lowercase();
            if text_lower.starts_with("added small passive skills grant:") {
                log_to_file(&format!("  [Searchability] mod[{}] FOUND (cluster enchant)", *primary_idx));
                for &idx in &all_indices { result[idx] = true; }
                continue;
            }
        }

        // Anointment enchant mods ("Allocates X") are searchable via option matching
        if primary_mod.affix_flag.enchant {
            let text_lower = primary_mod.parsed_text.to_lowercase();
            if text_lower.starts_with("allocates ") {
                if build_anoint_stat_filter(&primary_mod.parsed_text, item.is_poe2).is_some() {
                    log_to_file(&format!("  [Searchability] mod[{}] FOUND (anoint enchant)", *primary_idx));
                    for &idx in &all_indices { result[idx] = true; }
                    continue;
                }
                // Fall through to normal matching check (PoE2 individual entries)
            }
        }

        // For multi-line groups: try combined matching first
        if !continuation_indices.is_empty() {
            let group_mods: Vec<&ItemModifier> = all_indices.iter()
                .map(|&i| &item.all_mods[i])
                .collect();

            let affix_type = if primary_mod.mod_kind == ModKind::Unique {
                "Unique"
            } else {
                primary_mod.affix_flag.get_type_name()
            };

            if try_combined_multiline_match(&group_mods, affix_type, item).is_some() {
                log_to_file(&format!("  [Searchability] mod[{}-{}] FOUND (multi-line)", *primary_idx, all_indices.last().unwrap()));
                for &idx in &all_indices { result[idx] = true; }
                continue;
            }
        }

        // Fall back to individual mod matching
        result[*primary_idx] = check_single(*primary_idx, &primary_mod.parsed_text);
        for &ci in continuation_indices {
            result[ci] = check_single(ci, &item.all_mods[ci].parsed_text);
        }
    }

    log_to_file(&format!("  [Searchability] Result: {:?}", result));
    result
}

#[cfg(test)]
mod shown_only_tests {
    use super::{is_searched, searched_stat_keys, SHOWN_ONLY};
    use serde_json::json;

    #[test]
    fn compare_only_stats_are_matched_but_not_marked_filtered() {
        // A unique's quick check: one rolled mod enabled (a filter), the rest
        // in the compare group (count, min 0: matches every item)
        let request = json!({"query": {"stats": [
            {"type": "and", "filters": [{"id": "explicit.stat_1", "value": {"min": 40}}]},
            {"type": "count", "value": {"min": 0}, "filters": [{"id": "explicit.stat_2"}, {"id": "implicit.stat_3"}, {"id": "explicit.stat_1"}]},
            {"type": "count", "value": {"min": 1}, "filters": [{"id": "explicit.stat_4"}]}
        ]}});
        let keys = searched_stat_keys(&request);
        // Filtering: the enabled mod, and a real count group (min 1)
        assert!(keys.contains("stat_1") && keys.contains("stat_4"));
        // Shown only: matched for the columns, not marked as filtered
        assert!(!keys.contains("stat_2") && keys.contains(&format!("{SHOWN_ONLY}stat_2")));
        assert!(is_searched(&keys, "stat_2") && is_searched(&keys, "stat_3"));
        // A stat both filtered and in the compare group stays a filter
        assert!(!keys.contains(&format!("{SHOWN_ONLY}stat_1")));
    }
}

#[cfg(test)]
mod fetch_reuse_tests {
    use super::{fetch_key, recent_fetch};
    use std::collections::HashSet;
    use std::time::{Duration, Instant};

    #[test]
    fn only_the_very_same_page_is_reused_and_only_briefly() {
        let ids: Vec<String> = vec!["a".into(), "b".into()];
        let keys: HashSet<String> = ["stat_1".to_string()].into_iter().collect();
        let k = fetch_key("Q1", &ids, true, &keys);
        let now = Instant::now();
        let entries = vec![(k.clone(), now - Duration::from_secs(20), Vec::new())];
        let minute = Duration::from_secs(60);
        assert!(recent_fetch(&entries, &k, now, minute).is_some(), "same page within a minute: reused");
        assert!(recent_fetch(&entries, &k, now + Duration::from_secs(50), minute).is_none(), "older than a minute: fetched again");
        // A new search (new id), other listings, the other game or other searched stats: fetched
        assert_ne!(fetch_key("Q2", &ids, true, &keys), k);
        assert_ne!(fetch_key("Q1", &ids[..1], true, &keys), k);
        assert_ne!(fetch_key("Q1", &ids, false, &keys), k);
        assert_ne!(fetch_key("Q1", &ids, true, &HashSet::new()), k);
    }
}

#[cfg(test)]
mod socket_tests {
    use super::format_sockets;
    use serde_json::json;

    #[test]
    fn socketed_items_land_in_their_sockets() {
        // PoE2: two rune sockets, a rune in the second (by its index)
        let poe2 = json!({
            "sockets": [{"group": 0, "type": "rune"}, {"group": 1, "type": "rune", "item": "rune"}],
            "socketedItems": [{"socket": 1, "typeLine": "Lesser Iron Rune",
                "icon": "https://web.poecdn.com/gen/image/x/Rune.png",
                "explicitMods": ["12% increased Armour"]}]
        });
        let slots = super::socket_slots(&poe2);
        assert_eq!(slots.len(), 2);
        assert!(slots[0].filled.is_none());
        let r = slots[1].filled.as_ref().unwrap();
        assert_eq!((r.name.as_str(), r.lines.clone()), ("Lesser Iron Rune", vec!["12% increased Armour".to_string()]));
        assert_eq!(slots[1].kind.as_deref(), Some("rune"));
        // PoE1: colours and links kept; a gem without an index takes the first free socket;
        // an image from anywhere but GGG's image server is dropped
        let poe1 = json!({
            "sockets": [{"group": 0, "sColour": "R"}, {"group": 0, "sColour": "G"}],
            "socketedItems": [{"typeLine": "Fireball", "icon": "https://evil.example/x.png"}]
        });
        let slots = super::socket_slots(&poe1);
        assert_eq!(slots[0].colour.as_deref(), Some("R"));
        assert_eq!(slots[0].filled.as_ref().map(|f| f.name.as_str()), Some("Fireball"));
        assert_eq!(slots[0].filled.as_ref().and_then(|f| f.icon.clone()), None);
        assert!(super::socket_slots(&json!({})).is_empty());
    }

    #[test]
    fn sockets_are_written_like_the_game() {
        let poe1 = json!({"sockets": [
            {"group": 0, "sColour": "R"}, {"group": 0, "sColour": "G"}, {"group": 0, "sColour": "B"},
            {"group": 1, "sColour": "B"}, {"group": 2, "sColour": "A"}
        ]});
        assert_eq!(format_sockets(&poe1).as_deref(), Some("R-G-B B A"));
        let poe2 = json!({"sockets": [{"group": 0, "type": "rune"}, {"group": 1, "type": "rune"}]});
        assert_eq!(format_sockets(&poe2).as_deref(), Some("2"));
        assert_eq!(format_sockets(&json!({"sockets": []})), None);
        assert_eq!(format_sockets(&json!({})), None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::config_service::normalize_mod_text;

    /// PoE2 1.0's three identically worded "#% more Spell Damage" stats: each
    /// weapon type searches its own, in every category, whichever one the
    /// text match picked (GGG reordered them on Dec 13 2026).
    #[test]
    fn more_spell_damage_searches_the_weapon_types_own_stat() {
        let flag = |class: &str| crate::parser::ItemFlag { item_class: class.into(), weapon: true, ..Default::default() };
        for picked in ["explicit.stat_586295982", "explicit.stat_3217704906", "explicit.stat_2886964002"] {
            assert_eq!(switch_poe2_entry_id(picked, &flag("Staves"), "Golem Branch"), "explicit.stat_2886964002");
            assert_eq!(switch_poe2_entry_id(picked, &flag("Wands"), "Doom Bane"), "explicit.stat_586295982");
            assert_eq!(switch_poe2_entry_id(picked, &flag("Foci"), "Rune Song"), "explicit.stat_3217704906");
        }
        assert_eq!(switch_poe2_entry_id("crafted.stat_586295982", &flag("Staves"), "x"), "crafted.stat_2886964002");
        assert_eq!(switch_poe2_entry_id("desecrated.stat_2886964002", &flag("Wands"), "x"), "desecrated.stat_586295982");
        // Not a staff: Quarterstaves are a different class
        assert_eq!(switch_poe2_entry_id("explicit.stat_586295982", &flag("Quarterstaves"), "x"), "explicit.stat_586295982");
        // Other stats are untouched
        assert_eq!(switch_poe2_entry_id("explicit.stat_1050105434", &flag("Staves"), "x"), "explicit.stat_1050105434");

        assert_eq!(poe2_stat_display_text("explicit.stat_2886964002", "#% more Spell Damage"), "#% more Spell Damage (Staves)");
        assert_eq!(poe2_stat_display_text("fractured.stat_3217704906", "#% more Spell Damage"), "#% more Spell Damage (Foci)");
        assert_eq!(poe2_stat_display_text("explicit.stat_1050105434", "# to maximum Mana"), "# to maximum Mana");
    }

    /// The listing re-check: `null` slots are gone listings (fetch keeps the
    /// request order, verified Dec 1 2026)
    #[test]
    fn gone_listings_are_the_null_slots() {
        let listing = |id: &str| -> Option<FetchResultItem> {
            Some(serde_json::from_value(serde_json::json!({
                "id": id,
                "listing": { "price": null, "account": { "name": "Seller#1" }, "indexed": "2026-12-01T00:00:00Z" },
                "item": {}
            })).unwrap())
        };
        let (a, b, c) = ("aa".to_string(), "bb".to_string(), "cc".to_string());
        let requested = vec![&a, &b, &c];
        assert_eq!(gone_ids(&requested, &[None, listing("bb"), None]), vec!["aa", "cc"]);
        assert!(gone_ids(&requested, &[listing("aa"), listing("bb"), listing("cc")]).is_empty());
        // Lengths differ: whatever didn't come back counts as gone
        assert_eq!(gone_ids(&requested, &[listing("bb")]), vec!["aa", "cc"]);
        let parsed: FetchResponse = serde_json::from_str(r#"{"result":[null]}"#).unwrap();
        assert_eq!(gone_ids(&[&a], &parsed.result), vec!["aa"]);
    }

    #[test]
    fn listing_ids_are_validated() {
        assert!(valid_listing_ids(&["a6747884bf395647".into()]).is_ok());
        assert!(valid_listing_ids(&[]).is_err());
        assert!(valid_listing_ids(&vec!["ab".to_string(); 11]).is_err());
        assert!(valid_listing_ids(&["../x".into()]).is_err());
        assert!(valid_listing_ids(&["a,b".into()]).is_err());
    }

    #[test]
    fn test_normalize_mod_text() {
        // normalize_mod_text lowercases and replaces numbers with # (signs are kept).
        // Its output keys users' saved map-mod tiers — don't change its behaviour.
        assert_eq!(normalize_mod_text("+40 to maximum Life"), "+# to maximum life");
        assert_eq!(normalize_mod_text("Adds 10 to 20 Physical Damage"), "adds # to # physical damage");
        assert_eq!(normalize_mod_text("+15.5% increased Attack Speed"), "+#% increased attack speed");
    }

    #[test]
    fn test_normalize_with_tier_ranges() {
        // Advanced mod descriptions show tier ranges inline
        assert_eq!(
            normalize_mod_text("Adds 10(9-10) to 15(15-17) Cold damage to Attacks"),
            "adds #(#-#) to #(#-#) cold damage to attacks"
        );
        assert_eq!(
            normalize_mod_text("+33(33-41) to maximum Life"),
            "+#(#-#) to maximum life"
        );
        assert_eq!(
            normalize_mod_text("37(33-38)% increased Armour"),
            "#(#-#)% increased armour"
        );
        assert_eq!(
            normalize_mod_text("+14(13-16) to Dexterity"),
            "+#(#-#) to dexterity"
        );
    }

    #[test]
    fn test_extract_min_max_with_tier_ranges() {
        // Should extract the actual values, not the tier range values.
        // Two-value mods: the trade API compares the AVERAGE (10+15)/2, min only.
        // (Previously asserted min=10, max=15 — that encoded the A1 bug.)
        let (min, max) = extract_min_max("Adds 10(9-10) to 15(15-17) Cold damage to Attacks", "Adds # to # Cold damage to Attacks");
        assert_eq!(min, Some(12.5));
        assert_eq!(max, None);

        let (min, max) = extract_min_max("+33(33-41) to maximum Life", "+# to maximum Life");
        assert_eq!(min, Some(33.0));
        assert_eq!(max, None);
    }

    #[test]
    #[ignore] // build_match_regex not yet implemented
    fn test_build_match_regex() {
    }

    #[test]
    #[ignore] // build_match_regex not yet implemented
    fn test_build_match_regex_case_insensitive() {
    }

    #[test]
    fn test_extract_min_max_single() {
        let (min, max) = extract_min_max("+40 to maximum Life", "+# to maximum Life");
        assert_eq!(min, Some(40.0));
        assert_eq!(max, None);
    }

    #[test]
    fn test_extract_min_max_range() {
        // Average of the two values, no max (previously min=10/max=20 — the A1 bug)
        let (min, max) = extract_min_max("Adds 10 to 20 Physical Damage", "Adds # to # Physical Damage");
        assert_eq!(min, Some(15.0));
        assert_eq!(max, None);
    }

    #[test]
    fn test_get_affix_label() {
        assert_eq!(get_affix_label("explicit"), "Explicit");
        assert_eq!(get_affix_label("IMPLICIT"), "Implicit");
        // PoE2 trade DB category for rune/socketable mods is "Augment"
        assert_eq!(get_affix_label("rune"), "Augment");
        assert_eq!(get_affix_label("augment"), "Augment");
        assert_eq!(get_affix_label("unknown"), "");
    }

    #[test]
    fn test_swap_plural_singular_depluralize() {
        let result = swap_plural_singular("recharges # charges when you consume an ignited corpse");
        assert_eq!(result, Some("recharges # charge when you consume an ignited corpse".to_string()));
    }

    #[test]
    fn test_swap_plural_singular_pluralize() {
        let result = swap_plural_singular("recharges # charge when you consume an ignited corpse");
        assert_eq!(result, Some("recharges # charges when you consume an ignited corpse".to_string()));
    }

    #[test]
    fn test_swap_plural_singular_seconds() {
        let result = swap_plural_singular("you cannot be shocked for # seconds after being shocked");
        assert_eq!(result, Some("you cannot be shocked for # second after being shocked".to_string()));
    }

    #[test]
    fn test_swap_plural_singular_no_match() {
        let result = swap_plural_singular("+# to maximum life");
        assert_eq!(result, None);
    }

    #[test]
    fn test_swap_plural_singular_no_false_positive() {
        let result = swap_plural_singular("#% increased attack speed");
        assert_eq!(result, None);
    }

    // ============================================================================
    // Multi-line mod matching tests
    // ============================================================================

    #[test]
    fn test_build_mod_groups_no_continuations() {
        let make_mod = |cont: bool| -> ItemModifier {
            let mut m = ItemModifier::parse("");
            m.is_continuation = cont;
            m
        };
        let mods = vec![make_mod(false), make_mod(false), make_mod(false)];
        let groups = build_mod_groups(&mods);
        assert_eq!(groups.len(), 3);
        assert_eq!(groups[0], (0, vec![]));
        assert_eq!(groups[1], (1, vec![]));
        assert_eq!(groups[2], (2, vec![]));
    }

    #[test]
    fn test_build_mod_groups_with_continuation() {
        let make_mod = |cont: bool| -> ItemModifier {
            let mut m = ItemModifier::parse("");
            m.is_continuation = cont;
            m
        };
        let mods = vec![make_mod(false), make_mod(true), make_mod(false)];
        let groups = build_mod_groups(&mods);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0], (0, vec![1]));
        assert_eq!(groups[1], (2, vec![]));
    }

    #[test]
    fn test_build_mod_groups_multiple_continuations() {
        let make_mod = |cont: bool| -> ItemModifier {
            let mut m = ItemModifier::parse("");
            m.is_continuation = cont;
            m
        };
        let mods = vec![make_mod(false), make_mod(true), make_mod(true), make_mod(false)];
        let groups = build_mod_groups(&mods);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0], (0, vec![1, 2]));
        assert_eq!(groups[1], (3, vec![]));
    }

    #[test]
    fn test_inline_paren_stripping() {
        let text = "Maximum number of Summoned Golems (Animated Weapons-Summoned Spectral Wolves) is Doubled";
        let stripped = INLINE_PAREN_PATTERN.replace_all(text, "");
        assert_eq!(stripped, "Maximum number of Summoned Golems is Doubled");
    }

    #[test]
    fn test_inline_paren_stripping_multiple() {
        let text = "Some mod (variant A) with more text (variant B)";
        let stripped = INLINE_PAREN_PATTERN.replace_all(text, "");
        assert_eq!(stripped, "Some mod with more text");
    }

    #[test]
    fn test_inline_paren_stripping_no_parens() {
        let text = "+40 to maximum Life";
        let stripped = INLINE_PAREN_PATTERN.replace_all(text, "");
        assert_eq!(stripped, "+40 to maximum Life");
    }

    #[test]
    fn test_normalize_combined_multiline() {
        let combined = "Maximum number of Summoned Golems is Doubled\nCannot have Minions other than Summoned Golems";
        let key = normalize_mod_to_lookup_key(combined);
        assert_eq!(key, "maximum number of summoned golems is doubled\ncannot have minions other than summoned golems");
    }

    #[test]
    fn test_get_affix_label_unique() {
        // "Unique" should fall through to empty string → category-agnostic matching
        assert_eq!(get_affix_label("Unique"), "");
    }

    #[test]
    fn test_normalize_unicode() {
        // Right single quotation mark → ASCII apostrophe
        assert_eq!(normalize_unicode("can\u{2019}t"), "can't");
        // Em dash → hyphen
        assert_eq!(normalize_unicode("foo\u{2014}bar"), "foo-bar");
        // En dash → hyphen
        assert_eq!(normalize_unicode("foo\u{2013}bar"), "foo-bar");
        // Non-breaking space → regular space
        assert_eq!(normalize_unicode("foo\u{00A0}bar"), "foo bar");
        // Left/right double quotes → regular quotes
        assert_eq!(normalize_unicode("\u{201C}test\u{201D}"), "\"test\"");
        // No change for normal ASCII
        assert_eq!(normalize_unicode("normal text"), "normal text");
    }

    #[test]
    fn test_normalize_mod_lookup_key_with_unicode() {
        // Unicode apostrophe should normalize to ASCII for matching
        let key = normalize_mod_to_lookup_key("Hits can\u{2019}t be Evaded");
        assert_eq!(key, "hits can't be evaded");
    }

    #[test]
    fn test_article_number_key_transform() {
        // Verify the key transformation logic: "# additional X" → "an additional X"
        let key = "skills fire # additional projectiles";
        let base = key.replace("# additional ", "an additional ");
        assert_eq!(base, "skills fire an additional projectiles");
    }

    #[test]
    fn test_article_number_singularization_first_word() {
        // Verify singularization of 1st word after "an additional"
        let base = "skills fire an additional projectiles";
        let pos = base.find("an additional ").unwrap();
        let start = pos + "an additional ".len();
        let rest = &base[start..];
        let words: Vec<&str> = rest.split_whitespace().collect();
        assert_eq!(words[0], "projectiles");
        // Singularize: "projectiles" → "projectile"
        let singular = &words[0][..words[0].len() - 1];
        assert_eq!(singular, "projectile");
        let attempt = format!("{}{}",
            &base[..start],
            std::iter::once(singular)
                .chain(words[1..].iter().copied())
                .collect::<Vec<&str>>()
                .join(" ")
        );
        assert_eq!(attempt, "skills fire an additional projectile");
    }

    #[test]
    fn test_article_number_singularization_second_word() {
        // Verify singularization of 2nd word (multi-word nouns like "power charges")
        let key = "gain # additional power charges";
        let base = key.replace("# additional ", "an additional ");
        assert_eq!(base, "gain an additional power charges");
        let pos = base.find("an additional ").unwrap();
        let start = pos + "an additional ".len();
        let rest = &base[start..];
        let words: Vec<&str> = rest.split_whitespace().collect();
        assert_eq!(words[0], "power");
        assert_eq!(words[1], "charges");
        // Singularize 2nd word: "charges" → "charge"
        let singular = &words[1][..words[1].len() - 1];
        let attempt = format!("{}{}",
            &base[..start],
            std::iter::once(words[0])
                .chain(std::iter::once(singular))
                .collect::<Vec<&str>>()
                .join(" ")
        );
        assert_eq!(attempt, "gain an additional power charge");
    }

    #[test]
    fn test_article_number_fallback_no_match_without_additional() {
        // Should return empty when "# additional" is not present
        let result = try_article_number_fallback("# to maximum life", false);
        assert!(result.is_empty());
    }

    #[test]
    fn test_normalize_strips_signs_before_hash() {
        // Positive sign stripped
        assert_eq!(normalize_mod_to_lookup_key("+40 to maximum Life"), "# to maximum life");
        // Negative sign stripped
        assert_eq!(
            normalize_mod_to_lookup_key("-4 Physical Damage taken from Attack Hits"),
            "# physical damage taken from attack hits"
        );
        // Filter DB form (+#) also strips sign
        assert_eq!(
            normalize_mod_to_lookup_key("+# Physical Damage taken from Attack Hits"),
            "# physical damage taken from attack hits"
        );
        // No sign — unchanged
        assert_eq!(normalize_mod_to_lookup_key("40% increased Damage"), "#% increased damage");
        // Percentage with sign
        assert_eq!(normalize_mod_to_lookup_key("+15% to Fire Resistance"), "#% to fire resistance");
    }
}

/// End-to-end search-correctness tests: realistic clipboard text → ItemData::parse
/// → build_trade_request against a small in-memory filter DB.
#[cfg(test)]
mod search_correctness_tests {
    use super::*;

    // ------------------------------------------------------------------
    // Every filter key Agora can emit must exist in GGG's trade API.
    // Unknown keys are SILENTLY IGNORED by the API (no error), which is how
    // PoE2 Spirit/APS/sockets and PoE1 Area Level went unnoticed.
    // Snapshot of GET /api/trade/data/filters and /api/trade2/data/filters
    // (Nov 2026) — refresh when a league adds filters.
    // ------------------------------------------------------------------
    const POE1_API_FILTERS: &[(&str, &[&str])] = &[
        ("status_filters", &["status"]),
        ("type_filters", &["category", "rarity"]),
        ("weapon_filters", &["damage", "aps", "crit", "dps", "pdps", "edps"]),
        ("armour_filters", &["ar", "ev", "es", "ward", "block", "base_defence_percentile"]),
        ("socket_filters", &["sockets", "links"]),
        ("req_filters", &["lvl", "str", "dex", "int", "class"]),
        ("map_filters", &["map_tier", "map_packsize", "map_iiq", "map_iir", "map_bonus", "area_level", "map_blighted", "map_uberblighted", "map_completion_reward", "map_series"]),
        ("heist_filters", &["heist_wings", "heist_max_wings", "heist_escape_routes", "heist_max_escape_routes", "heist_reward_rooms", "heist_max_reward_rooms", "heist_objective_value", "heist_lockpicking", "heist_brute_force", "heist_perception", "heist_demolition", "heist_counter_thaumaturgy", "heist_trap_disarmament", "heist_agility", "heist_deception", "heist_engineering"]),
        ("sanctum_filters", &["sanctum_resolve", "sanctum_max_resolve", "sanctum_inspiration", "sanctum_gold"]),
        ("ultimatum_filters", &["ultimatum_challenge", "ultimatum_reward", "ultimatum_input", "ultimatum_output"]),
        ("misc_filters", &["quality", "ilvl", "gem_level", "gem_level_progress", "gem_transfigured", "gem_vaal", "gem_imbued", "fractured_item", "synthesised_item", "searing_item", "tangled_item", "identified", "unidentified_tier", "fated", "corrupted", "twice_corrupted", "mirrored", "split", "crafted", "veiled", "foreseeing", "vestigial", "memory_level", "intangibility", "stored_experience", "stack_size", "alternate_art", "foil_variation", "corpse_type", "scourge_tier", "crucible_item", "mutated"]),
        ("trade_filters", &["account", "collapse", "indexed", "sale_type", "fee", "price"]),
    ];
    const POE2_API_FILTERS: &[(&str, &[&str])] = &[
        ("status_filters", &["status"]),
        ("type_filters", &["category", "rarity", "ilvl", "quality"]),
        ("equipment_filters", &["damage", "aps", "crit", "dps", "pdps", "edps", "reload_time", "ar", "ev", "es", "ward", "block", "spirit", "rune_sockets", "total_augment_sockets"]),
        ("req_filters", &["lvl", "str", "dex", "int"]),
        ("map_filters", &["map_tier", "map_packsize", "map_magic_monsters", "map_iir", "map_rare_monsters", "map_revives", "map_bonus", "map_gold", "map_experience", "ultimatum_hint"]),
        ("misc_filters", &["gem_level", "gem_sockets", "area_level", "stack_size", "identified", "fractured_item", "corrupted", "sanctified", "twice_corrupted", "mutated", "veiled", "desecrated", "crafted", "foreseeing", "mirrored", "sanctum_gold", "unidentified_tier"]),
        ("trade_filters", &["account", "collapse", "indexed", "sale_type", "fee", "price"]),
    ];

    /// Enable every stat filter (min = 1) and set every tri-state toggle to "true".
    fn everything_enabled() -> (ItemStatFilters, SearchToggles) {
        let mut sf = serde_json::to_value(ItemStatFilters::default()).unwrap();
        for (_, v) in sf.as_object_mut().unwrap() {
            *v = serde_json::json!({ "enabled": true, "min": 1.0, "max": null });
        }
        let mut tg = serde_json::to_value(SearchToggles::default()).unwrap();
        for (k, v) in tg.as_object_mut().unwrap() {
            if v.is_string() {
                *v = match k.as_str() {
                    "category_value" | "base_type_value" => Value::String(String::new()),
                    "rarity_value" => Value::String("rare".into()),
                    "built_in_support" => Value::String("Some Support".into()),
                    _ => Value::String("true".into()),
                };
            }
        }
        (serde_json::from_value(sf).unwrap(), serde_json::from_value(tg).unwrap())
    }

    fn assert_all_filter_keys_exist(is_poe2: bool) {
        let api = if is_poe2 { POE2_API_FILTERS } else { POE1_API_FILTERS };
        let (sf, tg) = everything_enabled();
        let _guard = CACHE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        filter_service::install_test_filter_data(db(&[]), is_poe2);
        let req = build_trade_request(None, is_poe2, "Standard", None, None, None, Some(&sf), Some(&tg), None);
        filter_service::clear_cache(is_poe2);
        let q = serde_json::to_value(&req).unwrap()["query"].clone();
        let mut bad = Vec::new();
        for (group, body) in q["filters"].as_object().cloned().unwrap_or_default() {
            let Some(valid) = api.iter().find(|(g, _)| *g == group).map(|(_, ids)| *ids) else {
                bad.push(format!("group {group}"));
                continue;
            };
            for key in body["filters"].as_object().cloned().unwrap_or_default().keys() {
                if !valid.contains(&key.as_str()) {
                    bad.push(format!("{group}.{key}"));
                }
            }
        }
        assert!(bad.is_empty(), "{} request uses filters the trade API doesn't have: {:?}",
            if is_poe2 { "PoE2" } else { "PoE1" }, bad);
    }

    #[test]
    fn poe1_every_filter_key_exists_in_trade_api() { assert_all_filter_keys_exist(false); }

    #[test]
    fn poe2_every_filter_key_exists_in_trade_api() { assert_all_filter_keys_exist(true); }

    // ---- Data-driven filter selections (FilterSelections / to_json) ----

    fn sel(groups: &[(&str, bool, &[(&str, FilterValue)])], status: Option<&str>) -> FilterSelections {
        FilterSelections {
            status: status.map(str::to_string),
            name: None,
            groups: groups.iter().map(|(g, disabled, fs)| {
                (g.to_string(), GroupSelection {
                    disabled: *disabled,
                    filters: fs.iter().map(|(f, v)| (f.to_string(), v.clone())).collect(),
                })
            }).collect(),
        }
    }

    fn range(min: Option<f64>, max: Option<f64>) -> FilterValue {
        FilterValue { min, max, ..Default::default() }
    }

    fn blank_request(is_poe2: bool) -> TradeRequest {
        let _guard = CACHE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        filter_service::install_test_filter_data(db(&[]), is_poe2);
        let req = build_trade_request(None, is_poe2, "Standard", None, None, None, None, None, None);
        filter_service::clear_cache(is_poe2);
        req
    }

    /// Full parity: every filter GGG offers (snapshot) can be sent through selections.
    #[test]
    fn every_trade_api_filter_is_reachable_through_selections() {
        for is_poe2 in [false, true] {
            let api = if is_poe2 { POE2_API_FILTERS } else { POE1_API_FILTERS };
            let mut req = blank_request(is_poe2);
            let mut s = FilterSelections::default();
            for (group, ids) in api {
                if *group == "status_filters" { continue; } // sent as query.status
                let g = s.groups.entry(group.to_string()).or_default();
                for id in *ids {
                    g.filters.insert(id.to_string(), FilterValue { min: Some(1.0), ..Default::default() });
                }
            }
            req.selections = Some(s);
            let q = req.to_json()["query"].clone();
            for (group, ids) in api {
                if *group == "status_filters" { continue; }
                for id in *ids {
                    assert!(q["filters"][*group]["filters"][*id].is_object(), "{group}.{id} not sent (poe2={is_poe2})");
                }
            }
        }
    }

    #[test]
    fn selections_override_typed_values_and_set_status_and_disabled() {
        let mut sf = ItemStatFilters::default();
        sf.energy_shield = ItemStatFilter { enabled: true, min: Some(500.0), max: None };
        let _guard = CACHE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        filter_service::install_test_filter_data(db(&[]), true);
        let mut req = build_trade_request(None, true, "Standard", None, None, None, Some(&sf), None, None);
        filter_service::clear_cache(true);
        req.selections = Some(sel(&[
            ("equipment_filters", false, &[("es", range(Some(600.0), Some(900.0))), ("reload_time", range(None, Some(1.5)))]),
            ("trade_filters", false, &[
                ("price", FilterValue { min: Some(1.0), max: Some(5.0), option: Some("divine".into()), ..Default::default() }),
                ("account", FilterValue { input: Some("  Seller#1234 ".into()), ..Default::default() }),
                ("collapse", FilterValue { option: Some("true".into()), ..Default::default() }),
            ]),
            ("req_filters", true, &[]),
        ], Some("available")));
        let q = req.to_json()["query"].clone();
        assert_eq!(q["status"]["option"], "available");
        assert_eq!(q["filters"]["equipment_filters"]["filters"]["es"], serde_json::json!({"min": 600, "max": 900}));
        assert_eq!(q["filters"]["equipment_filters"]["filters"]["reload_time"], serde_json::json!({"max": 1.5}));
        assert_eq!(q["filters"]["trade_filters"]["filters"]["price"], serde_json::json!({"min": 1, "max": 5, "option": "divine"}));
        assert_eq!(q["filters"]["trade_filters"]["filters"]["account"], serde_json::json!({"input": "Seller#1234"}));
        assert_eq!(q["filters"]["trade_filters"]["filters"]["collapse"], serde_json::json!({"option": "true"}));
        assert_eq!(q["filters"]["req_filters"]["disabled"], true);
    }

    #[test]
    fn selected_unique_name_is_sent() {
        let mut req = blank_request(true);
        req.selections = Some(FilterSelections { name: Some(" Andvarius ".into()), ..Default::default() });
        assert_eq!(req.to_json()["query"]["name"], "Andvarius");
    }

    fn group(t: &str, min: Option<f64>, filters: &[(&str, Option<f64>, Option<f64>)]) -> StatGroupInput {
        StatGroupInput {
            group_type: t.to_string(),
            min,
            max: None,
            disabled: false,
            filters: filters.iter().map(|(id, min, w)| StatGroupFilterInput {
                id: id.to_string(), min: *min, weight: *w, ..Default::default()
            }).collect(),
        }
    }

    #[test]
    fn yes_no_stats_are_searched_without_a_value() {
        // The Searing Touch (PoE2, Dec 3 2026): the trade stat for "Ignites you
        // inflict spread ... within 1.5 metres for 1 second" has no "#"; sending
        // {min: 1.5} with it found nothing at all
        let clipboard = "Item Class: Staves
Rarity: Unique
The Searing Touch
Pyrophyte Staff
--------
Item Level: 80
--------
{ Unique Modifier \u{2014} Damage, Elemental, Fire }
95(80-120)% increased Fire Damage
{ Unique Modifier }
Ignites you inflict spread to other Enemies that stay within 1.5 metres for 1 second \u{2014} Unscalable Value";
        let item = ItemData::parse(clipboard, true);
        let data = || db(&[("Explicit", &[
            ("explicit.stat_3962278098", "#% increased Fire Damage"),
            ("explicit.stat_3314057862", "Ignites you inflict spread to other Enemies that stay within 1.5 metres for 1 second"),
        ])]);
        let spread = item.all_mods.iter().position(|m| m.parsed_text.starts_with("Ignites")).unwrap();
        // A typed minimum is ignored too
        let adj = [ModAdjustment { mod_index: spread, min: Some(1.0), max: Some(2.0) }];
        let q = query_json(&item, data(), Some(&adj), None);
        let f = stat_filters(&q);
        // No bounds (an empty "value": {} like other bound-less stats, e.g. unrevealed mods)
        let v = &find_stat(&f, "explicit.stat_3314057862")["value"];
        assert!(v.get("min").is_none() && v.get("max").is_none(), "yes/no stat sent with a value: {:?}", f);
        assert_eq!(find_stat(&f, "explicit.stat_3962278098")["value"]["min"], 95.0);
        // The Filters tab learns which mods have no value
        let _guard = CACHE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        filter_service::install_test_filter_data(data(), true);
        let kinds = mod_value_kinds(&item);
        filter_service::clear_cache(true);
        assert_eq!(kinds, vec![true, false]);
    }

    #[test]
    fn desecrated_mods_can_be_searched_as_explicit() {
        // Horror Veil (PoE2, Dec 3 2026): a revealed desecrated suffix is searched as
        // Desecrated by default; its badge switches it to Explicit (any source),
        // exactly like a fractured mod's
        let clipboard = "Item Class: Body Armours
Rarity: Rare
Horror Veil
Vile Robe
--------
Item Level: 82
--------
{ Suffix Modifier \"of the Kiln\" (Tier: 2) \u{2014} Elemental, Fire, Resistance }
+37(36-40)% to Fire Resistance
{ Desecrated Suffix Modifier \"of Haast\" (Tier: 2) \u{2014} Elemental, Cold, Resistance }
+38(36-40)% to Cold Resistance";
        let item = ItemData::parse(clipboard, true);
        let data = || db(&[
            ("Explicit", &[
                ("explicit.stat_3372524247", "#% to Fire Resistance"),
                ("explicit.stat_4220027924", "#% to Cold Resistance"),
            ]),
            ("Desecrated", &[
                ("desecrated.stat_3372524247", "#% to Fire Resistance"),
                ("desecrated.stat_4220027924", "#% to Cold Resistance"),
            ]),
        ]);
        let cold = item.all_mods.iter().position(|m| m.parsed_text.contains("Cold")).unwrap();
        assert!(item.all_mods[cold].affix_flag.desecrated);
        let build = |as_explicit: Option<&[usize]>| {
            let _guard = CACHE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
            filter_service::install_test_filter_data(data(), true);
            let req = build_trade_request(
                Some(&item), true, "Standard", None, None, None, None, None, as_explicit,
            );
            filter_service::clear_cache(true);
            stat_filters(&serde_json::to_value(&req).unwrap()["query"])
        };
        let f = build(None);
        find_stat(&f, "desecrated.stat_4220027924");
        find_stat(&f, "explicit.stat_3372524247");
        let f = build(Some(&[cold]));
        find_stat(&f, "explicit.stat_4220027924");
        assert!(f.iter().all(|s| s["id"] != "desecrated.stat_4220027924"), "{:?}", f);
    }

    #[test]
    fn poe2_crafted_mods_can_be_searched_as_explicit() {
        // An essence suffix (PoE2) is searched as Crafted by default; its badge
        // switches it to Explicit (any source). PoE1 crafted mods stay Crafted.
        let poe2 = "Item Class: Body Armours
Rarity: Rare
Horror Veil
Vile Robe
--------
Item Level: 82
--------
{ Crafted Suffix Modifier \"Essences\" \u{2014} Elemental, Fire, Resistance }
+30(26-30)% to Fire Resistance";
        let poe1 = "Item Class: Body Armours
Rarity: Rare
Horror Veil
Vaal Regalia
--------
Item Level: 82
--------
{ Master Crafted Suffix Modifier \"of Craft\" (Rank 3) \u{2014} Elemental, Fire, Resistance }
+30(26-30)% to Fire Resistance";
        let data = || db(&[
            ("Explicit", &[("explicit.stat_3372524247", "#% to Fire Resistance")]),
            ("Crafted", &[("crafted.stat_3372524247", "#% to Fire Resistance")]),
        ]);
        let build = |item: &ItemData, as_explicit: Option<&[usize]>| {
            let _guard = CACHE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
            filter_service::install_test_filter_data(data(), item.is_poe2);
            let req = build_trade_request(
                Some(item), item.is_poe2, "Standard", None, None, None, None, None, as_explicit,
            );
            filter_service::clear_cache(item.is_poe2);
            stat_filters(&serde_json::to_value(&req).unwrap()["query"])
        };
        for (clip, is_poe2) in [(poe2, true), (poe1, false)] {
            let item = ItemData::parse(clip, is_poe2);
            let i = item.all_mods.iter().position(|m| m.parsed_text.contains("Fire")).unwrap();
            assert!(item.all_mods[i].affix_flag.crafted, "{}", clip);
            find_stat(&build(&item, None), "crafted.stat_3372524247");
            let switched = build(&item, Some(&[i]));
            let want = if is_poe2 { "explicit.stat_3372524247" } else { "crafted.stat_3372524247" };
            find_stat(&switched, want);
        }
    }

    #[test]
    fn listing_rolls_go_into_the_search_before_sorting() {
        // A name-only search: no stats yet; the rolls are added as count min 0
        let mut req = serde_json::json!({"query": {"name": "Alpha's Howl", "type": "Armoured Cap"}});
        add_compare_group(&mut req, &["explicit.stat_1".to_string(), "explicit.stat_2".to_string(), "bad id!".to_string()]);
        let g = &req["query"]["stats"][0];
        assert_eq!(g["type"], "count");
        assert_eq!(g["value"]["min"], 0.0);
        let ids: Vec<&str> = g["filters"].as_array().unwrap().iter().map(|f| f["id"].as_str().unwrap()).collect();
        assert_eq!(ids, ["explicit.stat_1", "explicit.stat_2"]);
        // At most 30
        let many: Vec<String> = (0..50).map(|i| format!("explicit.stat_{i}")).collect();
        let mut req = serde_json::json!({"query": {}});
        add_compare_group(&mut req, &many);
        assert_eq!(req["query"]["stats"][0]["filters"].as_array().unwrap().len(), 30);
        // Already searched stats aren't added again; nothing left: no group
        let mut req = serde_json::json!({"query": {"stats": [{"type": "and", "filters": [{"id": "explicit.stat_1"}]}]}});
        add_compare_group(&mut req, &["explicit.stat_1".to_string()]);
        assert_eq!(req["query"]["stats"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn compare_only_stats_go_in_a_count_group_with_min_0() {
        // Already searched stats are left out; duplicates once; nothing → no group
        let g = compare_group(
            ["explicit.stat_1".to_string(), "explicit.stat_2".to_string(), "explicit.stat_1".to_string(), "implicit.stat_3".to_string()],
            &["explicit.stat_2".to_string()],
        ).expect("a group");
        let v = g.to_json().unwrap();
        assert_eq!(v["type"], "count");
        assert_eq!(v["value"]["min"], 0.0);
        assert!(v["value"].get("max").is_none());
        let ids: Vec<&str> = v["filters"].as_array().unwrap().iter().map(|f| f["id"].as_str().unwrap()).collect();
        assert_eq!(ids, ["explicit.stat_1", "implicit.stat_3"]);
        assert!(v["filters"].as_array().unwrap().iter().all(|f| f.get("value").is_none()), "no values: they must not narrow");
        assert!(compare_group(["explicit.stat_2".to_string()], &["explicit.stat_2".to_string()]).is_none());
        assert!(compare_group(Vec::<String>::new(), &[]).is_none());
    }

    #[test]
    fn the_main_group_takes_the_type_picked() {
        let sf = |id: &str| StatFilter { id: id.into(), value: None, disabled: None };
        let with_main = |ids: &[&str]| {
            let mut req = blank_request(false);
            req.query.stats = vec![StatGroup { group_type: "and".into(), filters: ids.iter().map(|i| sf(i)).collect(), value: None }];
            req
        };
        let main = |t: &str, min: Option<f64>, max: Option<f64>| StatGroupInput { group_type: t.into(), min, max, ..Default::default() };

        // Count with its range; the influence pseudo stays required in its own "and" group
        let mut req = with_main(&["explicit.stat_1", "pseudo.pseudo_has_shaper_influence", "explicit.stat_2"]);
        apply_main_group_type(&mut req, &main("count", Some(2.0), None));
        let stats = req.to_json()["query"]["stats"].clone();
        assert_eq!(stats[0]["type"], "count");
        assert_eq!(stats[0]["value"]["min"], 2.0);
        assert!(stats[0]["value"].get("max").is_none());
        assert_eq!(stats[0]["filters"].as_array().unwrap().len(), 2);
        assert_eq!(stats[1]["type"], "and");
        assert_eq!(stats[1]["filters"][0]["id"], "pseudo.pseudo_has_shaper_influence");

        // Not / If carry no range, even when one was sent
        let mut req = with_main(&["explicit.stat_1"]);
        apply_main_group_type(&mut req, &main("not", Some(1.0), Some(3.0)));
        let stats = req.to_json()["query"]["stats"].clone();
        assert_eq!(stats[0]["type"], "not");
        assert!(stats[0].get("value").is_none());

        // And, weighted sums and unknown types leave the group as it is
        for t in ["and", "weight", "weight2", "or", ""] {
            let mut req = with_main(&["explicit.stat_1"]);
            apply_main_group_type(&mut req, &main(t, Some(1.0), None));
            assert_eq!(req.query.stats[0].group_type, "and", "{t}");
            assert!(req.query.stats[0].value.is_none(), "{t}");
        }

        // Only influence pseudos: no empty group is left behind
        let mut req = with_main(&["pseudo.pseudo_has_elder_influence"]);
        apply_main_group_type(&mut req, &main("count", Some(1.0), None));
        assert_eq!(req.query.stats.len(), 1);
        assert_eq!(req.query.stats[0].group_type, "and");
    }

    #[test]
    fn extra_stat_groups_are_appended_after_the_item_group() {
        let mut req = blank_request(true);
        req.extra_stat_groups = vec![
            group("not", None, &[("explicit.stat_1", None, None)]),
            group("count", Some(2.0), &[("explicit.stat_2", Some(10.0), None), ("explicit.stat_3", None, None)]),
            group("weight2", Some(100.0), &[("pseudo.pseudo_total_life", None, Some(1.0)), ("explicit.stat_4", None, Some(2.5))]),
        ];
        let stats = req.to_json()["query"]["stats"].clone();
        let stats = stats.as_array().unwrap();
        assert_eq!(stats.len(), 3);
        assert_eq!(stats[0]["type"], "not");
        assert!(stats[0].get("value").is_none(), "only count/weight groups carry a value");
        assert_eq!(stats[1]["type"], "count");
        assert_eq!(stats[1]["value"], serde_json::json!({"min": 2.0}));
        assert_eq!(stats[1]["filters"][0]["value"], serde_json::json!({"min": 10.0}));
        assert!(stats[1]["filters"][1].get("value").is_none());
        assert_eq!(stats[2]["filters"][1]["value"], serde_json::json!({"weight": 2.5}));
    }

    #[test]
    fn invalid_or_empty_stat_groups_are_dropped() {
        let mut req = blank_request(true);
        let before = req.to_json();
        req.extra_stat_groups = vec![
            group("or", None, &[("explicit.stat_1", None, None)]),          // not a GGG type
            group("and", None, &[]),                                          // no stats
            group("not", None, &[("explicit.stat_1\"}], \"x", None, None)]), // bad id
        ];
        assert_eq!(req.to_json(), before);
        // weights are only sent for weighted groups
        req.extra_stat_groups = vec![group("and", None, &[("explicit.stat_1", None, Some(3.0))])];
        assert!(req.to_json()["query"]["stats"][0]["filters"][0].get("value").is_none());
    }

    #[test]
    fn poe1_socket_colours_are_sent_with_the_range() {
        let mut req = blank_request(false);
        req.selections = Some(sel(&[("socket_filters", false, &[
            ("links", FilterValue { min: Some(5.0), r: Some(2.0), w: Some(1.0), ..Default::default() }),
        ])], None));
        let q = req.to_json()["query"].clone();
        assert_eq!(q["filters"]["socket_filters"]["filters"]["links"], serde_json::json!({"min": 5, "r": 2, "w": 1}));
    }

    #[test]
    fn selections_merge_field_wise_over_typed_values() {
        let mut sf = ItemStatFilters::default();
        sf.energy_shield = ItemStatFilter { enabled: true, min: Some(500.0), max: None };
        let _guard = CACHE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        filter_service::install_test_filter_data(db(&[]), true);
        let mut req = build_trade_request(None, true, "Standard", None, None, None, Some(&sf), None, None);
        filter_service::clear_cache(true);
        req.selections = Some(sel(&[("equipment_filters", false, &[("es", range(None, Some(900.0)))])], None));
        let q = req.to_json()["query"].clone();
        assert_eq!(q["filters"]["equipment_filters"]["filters"]["es"], serde_json::json!({"min": 500.0, "max": 900}), "typed 500.0 kept, the selection's 900 an integer");
    }

    #[test]
    fn item_art_only_from_ggg_image_server() {
        assert!(is_item_art_url("https://web.poecdn.com/gen/image/WzI1LDE0/abc/Ring.png"));
        assert!(!is_item_art_url("http://web.poecdn.com/gen/image/x.png"), "https only");
        assert!(!is_item_art_url("https://evil.example/x.png"));
        assert!(!is_item_art_url("https://web.poecdn.com.evil.example/x.png"));
        assert!(!is_item_art_url("https://web.poecdn.com/x.png\" onerror=\"x"));
    }

    #[test]
    fn whole_filter_numbers_are_sent_as_integers() {
        // GGG: 400 "Link min must be an integer" for {"min": 6.0} (6-link quick check)
        let links = FilterValue { min: Some(6.0), b: Some(2.0), ..Default::default() };
        let j = links.to_json().unwrap();
        assert_eq!(j.to_string(), r#"{"b":2,"min":6}"#);
        let quality = FilterValue { min: Some(20.5), ..Default::default() };
        assert_eq!(quality.to_json().unwrap().to_string(), r#"{"min":20.5}"#);
    }

    #[test]
    fn purchase_target_overrides_status_and_seller_even_on_compact_queries() {
        let mut v = serde_json::json!({ "query": { "status": { "option": "securable" }, "filters": [] } });
        set_purchase_target(&mut v, "Seller#1");
        assert_eq!(v["query"]["status"]["option"], "any");
        assert_eq!(v["query"]["filters"]["trade_filters"]["filters"]["account"]["input"], "Seller#1");
        let mut v = serde_json::json!({ "query": { "filters": { "trade_filters": {
            "disabled": true, "filters": { "account": { "input": "Someone" }, "price": { "max": 5 } } } } } });
        set_purchase_target(&mut v, "Seller#2");
        let tf = &v["query"]["filters"]["trade_filters"];
        assert_eq!(tf["disabled"], false);
        assert_eq!(tf["filters"]["account"]["input"], "Seller#2");
        assert_eq!(tf["filters"]["price"]["max"], 5, "other trade filters are kept");

        // "One listing per seller" could hide the listing being bought
        let mut v = serde_json::json!({ "query": { "filters": { "trade_filters": {
            "filters": { "collapse": { "option": "true" } } } } } });
        set_purchase_target(&mut v, "Seller#3");
        let tf = &v["query"]["filters"]["trade_filters"]["filters"];
        assert!(tf.get("collapse").is_none(), "{}", tf);
        assert_eq!(tf["account"]["input"], "Seller#3");
    }

    #[test]
    fn fetch_mods_parse_both_string_and_object_formats() {
        let item = serde_json::json!({
            "explicitMods": [
                {"description": "+85 to maximum [EnergyShield|Energy Shield]", "domain": "desecrated",
                 "mods": [{"name": "Dazzling", "tier": "P4"}, {"name": "Archon's", "tier": "P2"}]},
                {"description": "108% increased [EnergyShield|Energy Shield]",
                 "mods": [{"name": "Archon's", "tier": "P2"}, {"name": "Seraphim's", "tier": "P1"}]},
                {"description": "+42% to [Resistances|Fire Resistance]", "mods": [{"name": "of the Volcano", "tier": "S1"}]}
            ],
            "runeMods": ["Bonded: +40 to maximum Life"],
            "implicitMods": [{"description": "+18% to [Resistances|Cold Resistance]", "mods": []}]
        });
        let lines = parse_mod_array(&item, "explicitMods");
        assert_eq!(lines[0].domain, "desecrated");
        assert_eq!(lines[1].domain, "");
        assert_eq!(lines[0].text, "+85 to maximum Energy Shield");
        assert_eq!(lines[0].tier, "P4 + P2");
        assert_eq!(parse_mod_array(&item, "runeMods")[0].text, "Bonded: +40 to maximum Life");
        assert_eq!(parse_mod_array(&item, "implicitMods")[0].tier, "");

        let t = inline_tier_data(&item).expect("inline tiers present");
        assert_eq!(t.explicit_tiers, vec!["P4 + P2", "P2 + P1", "S1"]);
        // Affixes: Dazzling P4, Archon's P2 (once, though on two lines), Seraphim's P1, Volcano S1
        assert_eq!((t.t1, t.t2, t.t3plus), (2, 1, 1));

        // Plain strings without inline tiers fall back to `extended`
        let old = serde_json::json!({"explicitMods": ["+25 to [Strength|Strength]"]});
        assert!(inline_tier_data(&old).is_none());
        assert_eq!(parse_mod_array(&old, "explicitMods")[0].text, "+25 to Strength");
    }

    #[test]
    fn matched_mods_follow_the_searched_stats() {
        let request = serde_json::json!({"query": {"stats": [
            {"type": "and", "filters": [
                {"id": "explicit.stat_4052037485"},
                {"id": "pseudo.pseudo_total_life"},
                {"id": "explicit.stat_9", "disabled": true}
            ]},
            {"type": "not", "filters": [{"id": "explicit.stat_1"}]}
        ]}});
        let keys = searched_stat_keys(&request);
        assert!(keys.contains("stat_4052037485") && keys.contains("pseudo_total_life"));
        assert!(!keys.contains("stat_9") && !keys.contains("stat_1"), "disabled / not stats are not 'matched'");

        // PoE2 object format: a desecrated roll matches the searched explicit stat
        let item = serde_json::json!({"explicitMods": [
            {"description": "+85 to maximum [EnergyShield|Energy Shield]", "domain": "desecrated",
             "hash": "stat.desecrated.stat_4052037485", "mods": [{"name": "Dazzling", "tier": "P4"}]},
            {"description": "+1 to Something", "hash": "stat.explicit.stat_1", "mods": []}
        ]});
        let m = matched_mods(&item, &keys, true);
        assert_eq!(m, vec![MatchedMod {
            text: "+85 to maximum Energy Shield".into(),
            tier: "P4".into(),
            kind: "desecrated".into(),
            id: "desecrated.stat_4052037485".into(),
            stat: "stat_4052037485".into(),
            values: vec![85.0],
            mutated: false,
        }]);

        // PoE1 strings: stat ids from extended.hashes (display order)
        let item = serde_json::json!({
            "explicitMods": ["+20 to Strength", "+85 to maximum Energy Shield"],
            "pseudoMods": ["+70 total maximum Life"],
            "extended": {"hashes": {
                "explicit": [["explicit.stat_4080418644", [0]], ["explicit.stat_4052037485", [1]]],
                "pseudo": [["pseudo.pseudo_total_life", null]]
            }}
        });
        let texts: Vec<String> = matched_mods(&item, &keys, false).into_iter().map(|m| m.text).collect();
        assert_eq!(texts, vec!["+70 total maximum Life", "+85 to maximum Energy Shield"]);
    }

    #[test]
    fn desecrated_hybrid_line_from_a_real_fetch() {
        // Victory Curtain (Dec 1 2026 fetch, api_trade_log.txt)
        let item = serde_json::json!({"explicitMods": [
            {"description": "+85 to maximum [EnergyShield|Energy Shield]", "flags": {"desecrated": true}, "domain": "desecrated",
             "hash": "stat.desecrated.stat_4052037485",
             "mods": [{"name": "Dazzling", "tier": "P4", "level": 60, "magnitudes": [{"min": "61", "max": "73"}]},
                      {"name": "Archon's", "tier": "P2", "level": 60, "magnitudes": [{"min": "21", "max": "25"}]}]}
        ]});
        let tiers = inline_tier_data(&item).unwrap();
        let d = mod_details(&item, &Default::default(), &tiers, true);
        assert_eq!(d[0].domain, "desecrated");
        // Both affixes feeding the line are kept (only the first was, before)
        assert_eq!(d[0].affix_names, vec!["Dazzling".to_string(), "Archon's".to_string()]);
        assert_eq!(d[0].affix_tiers, vec!["P4".to_string(), "P2".to_string()]);
    }

    /// Empyrean Turn (PoE2 live search, Dec 2 2026 fetch): fractured and desecrated
    /// mods both sit in explicitMods, told apart only by domain / flags. The
    /// expanded view tagged only Desecrated; Fractured needs the domain too.
    #[test]
    fn poe2_fractured_line_keeps_its_domain() {
        let item = serde_json::json!({
            "fractured": true, "corrupted": true, "doubleCorrupted": true, "desecrated": true,
            "enchantMods": [{"description": "+15 to [Strength|Strength]", "domain": "enchant", "hash": "stat.enchant.stat_4080418644", "mods": [{}]}],
            "explicitMods": [
                {"description": "Adds 24 to 51 [Physical|Physical] Damage to [Attack|Attacks]", "flags": {"fractured": true},
                 "domain": "fractured", "hash": "stat.fractured.stat_3032590688", "mods": [{"name": "Flaring", "tier": "P1", "level": 75}]},
                {"description": "+10 to maximum Life", "domain": "explicit", "hash": "stat.explicit.stat_3299347043", "mods": [{"name": "Hale", "tier": "P8"}]},
                {"description": "Adds 38 to 57 [Cold] damage to [Attack|Attacks]", "flags": {"desecrated": true},
                 "domain": "desecrated", "hash": "stat.desecrated.stat_4067062424", "mods": [{"name": "Entombing", "tier": "P1", "level": 75}]}
            ]
        });
        let tiers = inline_tier_data(&item).unwrap();
        let d = mod_details(&item, &Default::default(), &tiers, true);
        let line = |prefix: &str| d.iter().find(|l| l.text.starts_with(prefix)).unwrap();
        assert_eq!((line("Adds 24").section.as_str(), line("Adds 24").domain.as_str()), ("explicit", "fractured"));
        assert_eq!(line("Adds 24").affix, "prefix");
        assert_eq!(line("Adds 38").domain, "desecrated");
        // Plain lines: domain only kept where it differs from the section
        assert_eq!(line("+10").domain, "");
        // The enchant: its own section, no source given by the trade data
        assert_eq!((line("+15 to Strength").section.as_str(), line("+15 to Strength").domain.as_str()), ("enchant", ""));
    }

    #[test]
    fn poe1_tiers_count_affixes_not_lines() {
        // A hybrid (index 0: Armour + Life) feeds two lines, and the Life line is
        // also fed by a second affix (index 1); a suffix (index 2) has its own line.
        let item = serde_json::json!({
            "explicitMods": ["+50 to Armour", "+60 to maximum Life", "+40% to Fire Resistance"],
            "extended": {
                "mods": {"explicit": [
                    {"name": "Stout", "tier": "P1"},
                    {"name": "Virile", "tier": "P2"},
                    {"name": "of the Furnace", "tier": "S1"}
                ]},
                "hashes": {"explicit": [
                    ["explicit.stat_armour", [0]],
                    ["explicit.stat_life", [0, 1]],
                    ["explicit.stat_fire", [2]]
                ]}
            }
        });
        let t = parse_tier_data(&item);
        // 3 affixes: 2 at T1 (Stout, of the Furnace), 1 at T2 (Virile). Counting
        // lines with their first affix gave T1 = 3 (Stout twice) and T2 = 0.
        assert_eq!((t.t1, t.t2, t.t3plus), (2, 1, 0));
        assert_eq!(t.explicit_tiers, vec!["P1", "P1 + P2", "S1"]);
    }

    #[test]
    fn unrevealed_and_essence_mods_from_a_real_fetch() {
        // PoE2 body armours (Dec 1 2026): an essence mod and an unrevealed suffix
        let item = serde_json::json!({"desecrated": true,
            "explicitMods": [
                {"description": "10% increased maximum Life", "flags": {"crafted": true}, "domain": "crafted",
                 "hash": "stat.crafted.stat_983749596", "mods": [{"name": "Essences", "tier": "P0", "magnitudes": [{"min": "8", "max": "10"}]}]},
                {"description": "+28 to [Intelligence|Intelligence]", "domain": "explicit", "hash": "stat.explicit.stat_328541901",
                 "mods": [{"name": "of the Savant", "tier": "S2"}]}
            ],
            "veiledMods": [{"description": "Suffix05"}]});
        let tiers = inline_tier_data(&item).unwrap();
        assert_eq!((tiers.t1, tiers.t2, tiers.t3plus), (0, 1, 0), "P0 (essence) is not a T3+ mod");
        let d = mod_details(&item, &Default::default(), &tiers, true);
        let essence = d.iter().find(|l| l.text.contains("maximum Life")).unwrap();
        assert_eq!((essence.domain.as_str(), essence.affix.as_str()), ("crafted", "prefix"));
        let hidden = d.iter().find(|l| l.section == "veiled").unwrap();
        assert_eq!((hidden.text.as_str(), hidden.affix.as_str(), hidden.domain.as_str()), ("Unrevealed desecrated suffix", "suffix", "desecrated"));
        assert_eq!(hidden.affix_tiers, vec!["S".to_string()]);
    }

    #[test]
    fn mutated_mod_from_a_real_fetch() {
        // Snakepit (PoE2, Dec 1 2026): the mutated mod is in explicitMods, flagged
        let item = serde_json::json!({"mutated": true, "corrupted": true, "explicitMods": [
            {"description": "15% reduced Mana Cost [Efficiency]", "flags": {"mutated": true}, "domain": "explicit",
             "hash": "stat.explicit.stat_4101445926", "mods": [{"magnitudes": [{"min": "-30", "max": "30"}]}]},
            {"description": "12% increased Cast Speed", "domain": "explicit", "hash": "stat.explicit.stat_2891184298",
             "mods": [{"magnitudes": [{"min": "10", "max": "15"}]}]}
        ]});
        let d = mod_details(&item, &Default::default(), &parse_tier_data(&item), true);
        assert_eq!((d[0].mutated, d[1].mutated), (true, false));
        let keys: std::collections::HashSet<String> = ["stat_4101445926".to_string()].into();
        assert!(matched_mods(&item, &keys, true)[0].mutated);
    }

    #[test]
    fn template_values_skip_fixed_numbers() {
        let t = "#% chance for Spell Skills to fire 2 additional Projectiles";
        let (v, used) = template_values("16% chance for Spell Skills to fire 2 additional Projectiles", Some(t));
        assert_eq!((v, used.as_deref()), (vec![16.0], Some(t)));
        // "+#": the sign belongs to the value
        assert_eq!(template_values("+45% to Fire Resistance", Some("+#% to Fire Resistance")).0, vec![45.0]);
        assert_eq!(template_values("-10% to Fire Resistance", Some("+#% to Fire Resistance")).0, vec![-10.0]);
        assert_eq!(template_values("Adds 2 to 63 Lightning Damage", Some("Adds # to # Lightning Damage")).0, vec![2.0, 63.0]);
        // Another wording (reduced vs increased) or no template: every number, no template
        let (v, used) = template_values("12% reduced Attribute Requirements", Some("#% increased Attribute Requirements"));
        assert_eq!((v, used), (vec![12.0], None));
        assert_eq!(template_values("Gain 2 Rage per 5 hits", None).0, vec![2.0, 5.0]);
    }

    #[test]
    fn line_numbers_and_range_checks() {
        assert_eq!(line_numbers("Adds 2 to 63 Lightning damage to Attacks"), vec![2.0, 63.0]);
        assert_eq!(line_numbers("-10% to Fire Resistance"), vec![-10.0]);
        assert_eq!(line_numbers("+1.5% to Critical Hit Chance"), vec![1.5]);
        // Value inside its range: kept (ordered low..high)
        assert_eq!(checked_ranges("40% increased Armour", &[[42.0, 39.0]]), vec![[39.0, 42.0]]);
        // "reduced" is stat -20: the range is shown as the line reads it
        assert_eq!(checked_ranges("20% reduced Attribute Requirements", &[[-25.0, -15.0]]), vec![[15.0, 25.0]]);
        // Another unit (per minute) or a count mismatch: dropped, never contradicting the text
        assert!(checked_ranges("Regenerate 5 Life per second", &[[300.0, 360.0]]).is_empty());
        assert!(checked_ranges("Adds 2 to 63 Lightning damage", &[[1.0, 3.0]]).is_empty());
        assert_eq!(checked_ranges("Adds 2 to 63 Lightning damage", &[[1.0, 3.0], [55.0, 65.0]]), vec![[1.0, 3.0], [55.0, 65.0]]);
    }

    #[test]
    fn mod_details_carry_tier_side_range_and_search() {
        let keys: std::collections::HashSet<String> = ["stat_2451402625".to_string()].into();
        // PoE2 object format: a hybrid affix on two lines, a desecrated suffix, an augment
        let item = serde_json::json!({
            "runeMods": [{"description": "Bonded: 20% increased Projectile Damage", "hash": "stat.rune.stat_7"}],
            "explicitMods": [
                {"description": "40% increased [Armour|Armour] and [Evasion|Evasion]", "domain": "explicit",
                 "hash": "stat.explicit.stat_2451402625",
                 "mods": [{"name": "Cerberus'", "tier": "P1", "magnitudes": [{"min": "39", "max": "42"}]}]},
                {"description": "+35 to maximum Mana", "domain": "explicit", "hash": "stat.explicit.stat_1050105434",
                 "mods": [{"name": "Cerberus'", "tier": "P1", "magnitudes": [{"min": "33", "max": "39"}]}]},
                {"description": "+45% to Lightning Resistance", "domain": "desecrated", "hash": "stat.desecrated.stat_1671376347",
                 "mods": [{"name": "of the Thunderhead", "tier": "S1", "magnitudes": [{"min": "41", "max": "45"}]}]}
            ]
        });
        let tiers = inline_tier_data(&item).unwrap();
        let d = mod_details(&item, &keys, &tiers, true);
        assert_eq!(d.len(), 4);
        assert_eq!((d[0].section.as_str(), d[0].affix.as_str()), ("rune", ""));
        assert_eq!((d[1].tier.as_str(), d[1].affix.as_str()), ("P1", "prefix"));
        assert_eq!(d[1].ranges, vec![[39.0, 42.0]]);
        assert_eq!(d[1].stat, "stat_2451402625");
        assert!(d[1].searched && !d[2].searched);
        assert_eq!(d[1].affix_names, d[2].affix_names, "a hybrid affix is recognisable on both lines");
        assert_eq!((d[3].affix.as_str(), d[3].domain.as_str()), ("suffix", "desecrated"));
        assert!(d[1].domain.is_empty(), "plain explicit has no extra domain");

        // PoE1 strings: tier, name and range from extended.mods via extended.hashes
        let item = serde_json::json!({
            "explicitMods": ["Adds 2 to 63 Lightning Damage to Attacks", "+20 to Strength"],
            "extended": {
                "mods": {"explicit": [
                    {"name": "of Ixchel's Torment", "tier": "S2", "magnitudes": []},
                    {"name": "Electrocuting", "tier": "P3", "magnitudes": [
                        {"hash": "explicit.stat_1754445556", "min": 1, "max": 3},
                        {"hash": "explicit.stat_1754445556", "min": 55, "max": 65}]}
                ]},
                "hashes": {"explicit": [["explicit.stat_1754445556", [1]], ["explicit.stat_4080418644", [0]]]}
            }
        });
        let tiers = parse_tier_data(&item);
        let d = mod_details(&item, &Default::default(), &tiers, false);
        assert_eq!((d[0].tier.as_str(), d[0].affix.as_str()), ("P3", "prefix"));
        assert_eq!(d[0].ranges, vec![[1.0, 3.0], [55.0, 65.0]]);
        assert_eq!(d[0].affix_names, vec!["Electrocuting".to_string()]);
        assert_eq!((d[1].tier.as_str(), d[1].affix.as_str()), ("S2", "suffix"));
        assert!(d[1].ranges.is_empty());
    }

    #[test]
    fn sort_keys_and_pseudo_fetch_param() {
        for ok in ["price", "stat.explicit.stat_3372524247", "stat.pseudo.pseudo_total_life", "es", "ilvl", "gem_level"] {
            assert!(valid_sort_key(ok), "{ok}");
        }
        for bad in ["", "stat.explicit", "es; drop", "stat.explicit.stat_1\"}", "Price", "statgroup.0.x.y"] {
            assert!(!valid_sort_key(bad), "{bad}");
        }
        let keys: std::collections::HashSet<String> =
            ["stat_1".to_string(), "pseudo_total_life".to_string(), "pseudo_total_elemental_resistance".to_string()].into();
        assert_eq!(
            pseudos_param(&keys),
            "&pseudos[]=pseudo.pseudo_total_elemental_resistance&pseudos[]=pseudo.pseudo_total_life"
        );
        assert_eq!(pseudos_param(&Default::default()), "");
    }

    #[test]
    fn result_columns_follow_the_query() {
        let request = serde_json::json!({"query": {
            "stats": [
                {"type": "and", "filters": [
                    {"id": "explicit.stat_587431675", "value": {"min": 17}},
                    {"id": "pseudo.pseudo_total_life"},
                    {"id": "explicit.stat_9", "disabled": true}
                ]},
                {"type": "count", "value": {"min": 1}, "filters": [{"id": "desecrated.stat_587431675"}, {"id": "explicit.stat_3"}]},
                {"type": "not", "filters": [{"id": "explicit.stat_1"}]},
                {"type": "and", "disabled": true, "filters": [{"id": "explicit.stat_2"}]}
            ],
            "filters": {
                "misc_filters": {"filters": {"ilvl": {"min": 80}, "corrupted": {"option": "true"}}},
                "equipment_filters": {"filters": {"es": {"min": 100, "max": 300}, "ar": {}}},
                "type_filters": {"disabled": true, "filters": {"quality": {"min": 20}}}
            }
        }});
        let cols = result_columns(&request, true);
        let keys: Vec<&str> = cols.iter().map(|c| c.key.as_str()).collect();
        // Props with a bound first, in display order, none from a disabled
        // group; then each stat once (the count group repeats one), no
        // disabled / not stats
        assert_eq!(keys, vec!["es", "ilvl", "stat_587431675", "pseudo_total_life", "stat_3"]);
        assert_eq!(cols[2].min, Some(17.0));
        assert_eq!((cols[0].kind.as_str(), cols[0].min, cols[0].max), ("prop", Some(100.0), Some(300.0)));
        // GGG's compact form: "filters": []
        let compact = serde_json::json!({"query": {"filters": [], "stats": []}});
        assert!(result_columns(&compact, false).is_empty());
    }

    #[test]
    fn implicit_and_explicit_of_one_stat_are_two_columns() {
        // Astramentis (PoE2, Dec 4 2026): "+# to all Attributes" as implicit
        // (+7) and explicit (+97). Keyed by the stat alone, the explicit roll
        // had no column. Explicit / desecrated alternatives stay one column.
        let request = serde_json::json!({"query": {"stats": [
            {"type": "and", "filters": [
                {"id": "implicit.stat_1379411836", "value": {"min": 7}},
                {"id": "explicit.stat_1379411836", "value": {"min": 97}}
            ]},
            {"type": "count", "value": {"min": 1}, "filters": [
                {"id": "explicit.stat_3372524247"}, {"id": "desecrated.stat_3372524247"}
            ]}
        ]}});
        let cols = result_columns(&request, true);
        let ids: Vec<&str> = cols.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, vec!["implicit.stat_1379411836", "explicit.stat_1379411836", "explicit.stat_3372524247"]);
        assert_eq!(cols[0].others, vec!["explicit".to_string()]);
        assert_eq!(cols[1].others, vec!["implicit".to_string()]);
        assert!(cols[2].others.is_empty());
    }

    #[test]
    fn selections_drop_empty_values_and_invalid_ids() {
        let mut req = blank_request(true);
        let before = req.to_json();
        req.selections = Some(sel(&[
            ("misc_filters", false, &[("stack_size", FilterValue::default()), ("bad id!", range(Some(1.0), None))]),
            ("Bad\"Group", false, &[("x", range(Some(1.0), None))]),
            ("trade_filters", false, &[("account", FilterValue { input: Some("   ".into()), ..Default::default() })]),
        ], Some("no spaces allowed")));
        assert_eq!(req.to_json(), before, "nothing valid was set, so nothing may change");
    }
    use crate::services::filter_service::{
        self, FilterData, FilterResult, FilterResultEntrie, CACHE_TEST_LOCK,
    };
    use crate::services::base_service::{self, BASE_TEST_LOCK};
    use serde_json::Value;

    fn db(categories: &[(&str, &[(&str, &str)])]) -> FilterData {
        FilterData {
            result: categories
                .iter()
                .map(|(label, entries)| FilterResult {
                    label: label.to_string(),
                    entries: entries
                        .iter()
                        .map(|(id, text)| FilterResultEntrie {
                            id: id.to_string(),
                            text: text.to_string(),
                            entry_type: label.to_lowercase(),
                            part: None,
                            option: None,
                        })
                        .collect(),
                })
                .collect(),
        }
    }

    /// Build the trade query JSON for a parsed item with the given DB installed.
    fn query_json(
        item: &ItemData,
        data: FilterData,
        adjustments: Option<&[ModAdjustment]>,
        toggles: Option<&SearchToggles>,
    ) -> Value {
        let _guard = CACHE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        filter_service::install_test_filter_data(data, item.is_poe2);
        let req = build_trade_request(
            Some(item), item.is_poe2, "Standard", None, adjustments, None, None, toggles, None,
        );
        filter_service::clear_cache(item.is_poe2);
        serde_json::to_value(&req).unwrap()["query"].clone()
    }

    fn stat_filters(query: &Value) -> Vec<Value> {
        query["stats"][0]["filters"].as_array().cloned().unwrap_or_default()
    }

    fn find_stat<'a>(filters: &'a [Value], id: &str) -> &'a Value {
        filters
            .iter()
            .find(|f| f["id"] == id)
            .unwrap_or_else(|| panic!("stat {} not in {:?}", id, filters))
    }

    // ------------------------------------------------------------------
    // A1 + A2: multi-value averaging, signs, antonym swap (PoE1)
    // ------------------------------------------------------------------

    const POE1_AXE: &str = r#"Item Class: Two Hand Axes
Rarity: Rare
Havoc Edge
Vaal Axe
--------
Two Handed Axe
Physical Damage: 160-260 (augmented)
Critical Strike Chance: 5.00%
Attacks per Second: 1.50
--------
Requirements:
Level: 64
Str: 158
Dex: 76
--------
Sockets: R-R-G
--------
Item Level: 84
--------
{ Prefix Modifier "Flaring" (Tier: 3) — Damage, Physical, Attack }
Adds 30(25-35) to 60(55-65) Physical Damage
{ Suffix Modifier "of the Worthy" (Tier: 1) }
20% reduced Attribute Requirements
{ Prefix Modifier "Robust" (Tier: 2) — Life }
+80(80-89) to maximum Life"#;

    fn poe1_axe_db() -> FilterData {
        db(&[
            ("Pseudo", &[("pseudo.pseudo_adds_physical_damage", "Adds # to # Physical Damage")]),
            ("Explicit", &[
                ("explicit.stat_960081730", "Adds # to # Physical Damage"),
                ("explicit.stat_1940865751", "Adds # to # Physical Damage (Local)"),
                ("explicit.stat_3639275092", "#% increased Attribute Requirements"),
                ("explicit.stat_3299347043", "+# to maximum Life"),
            ]),
        ])
    }

    #[test]
    fn poe2_charm_slots_plural_finds_the_singular_stat() {
        // Advanced copy of a PoE2 Ingenuity, Dec 1 2026
        let clipboard = "Item Class: Belts
Rarity: Unique
Ingenuity
Utility Belt
--------
Requires: Level 55
--------
Item Level: 82
--------
{ Implicit Modifier }
20% of Flask Recovery applied Instantly
{ Implicit Modifier \u{2014} Charm }
Has 2(1-3) Charm Slots
--------
{ Unique Modifier }
30(20-30)% increased bonuses gained from left Equipped Ring
{ Unique Modifier \u{2014} Charm }
7(10--10)% reduced Charm Charges used
--------
Experiments with geomancy taught
the Maji more than they ever expected.";
        let item = ItemData::parse(clipboard, true);
        let q = query_json(&item, db(&[
            ("Implicit", &[
                ("implicit.stat_1416292992", "Has # Charm Slot"),
                ("implicit.stat_2", "#% of Flask Recovery applied Instantly"),
            ]),
            ("Explicit", &[
                ("explicit.stat_3", "#% increased bonuses gained from left Equipped Ring"),
                ("explicit.stat_4", "#% increased Charm Charges used"),
            ]),
        ]), None, None);
        let f = stat_filters(&q);
        let slots = find_stat(&f, "implicit.stat_1416292992");
        assert_eq!(slots["value"]["min"], 2.0);
        // "reduced" printed with its crossing-zero range negated: (10--10) → -10..10
        let charges = item.all_mods.iter().find(|m| m.raw_text.contains("Charm Charges used")).unwrap();
        assert_eq!((charges.tier_min, charges.tier_max), (Some(-10.0), Some(10.0)));
    }

    #[test]
    fn unique_range_bottom_bounds_reach_the_api_unchanged() {
        // A unique's rolls sent with the bottom of their roll range as the minimum
        // (display space): the bounds that reach the API, including ranges crossing
        // zero and a "reduced" stat (no antonym swap). Real stat ids (PoE2
        // FiltersTwo.json, Dec 3 2026).
        // NOT a "matches every copy" guarantee. Live check (PoE2 Hardcore, Dec 3
        // 2026): 1,127 Ingenuity listings, 608 with these five filters, 653 with
        // only the three whose range excludes 0, ~690 with any one of them: old
        // versions of the unique lack the current mods, and a roll of 0 has no line.
        let clipboard = "Item Class: Belts
Rarity: Unique
Ingenuity
Utility Belt
--------
Requires: Level 55
--------
Item Level: 82
--------
{ Implicit Modifier }
20% of Flask Recovery applied Instantly
{ Implicit Modifier \u{2014} Charm }
Has 2(1-3) Charm Slots
--------
{ Unique Modifier }
30(20-30)% increased bonuses gained from left Equipped Ring
{ Unique Modifier }
26(20-30)% increased bonuses gained from right Equipped Ring
{ Unique Modifier \u{2014} Charm }
12(-20-20)% increased Charm Charges gained
{ Unique Modifier \u{2014} Charm }
7(10--10)% reduced Charm Charges used
--------
Experiments with geomancy taught
the Maji more than they ever expected.";
        let item = ItemData::parse(clipboard, true);
        // The minimum the frontend sends: the range's low end (tier_min / tier_max)
        let adjustments: Vec<ModAdjustment> = item
            .all_mods
            .iter()
            .enumerate()
            .filter_map(|(i, m)| match (m.tier_min, m.tier_max) {
                (Some(a), Some(b)) if a != b => Some(ModAdjustment { mod_index: i, min: Some(a.min(b)), max: None }),
                _ => None,
            })
            .collect();
        assert_eq!(adjustments.len(), 5, "five rolling mods: {:?}", adjustments);
        let q = query_json(&item, db(&[
            ("Implicit", &[
                ("implicit.stat_1416292992", "Has # Charm Slot"),
                ("implicit.stat_462041840", "#% of Flask Recovery applied Instantly"),
            ]),
            ("Explicit", &[
                ("explicit.stat_513747733", "#% increased bonuses gained from left Equipped Ring"),
                ("explicit.stat_3885501357", "#% increased bonuses gained from right Equipped Ring"),
                ("explicit.stat_3585532255", "#% increased Charm Charges gained"),
                ("explicit.stat_1570770415", "#% reduced Charm Charges used"),
            ]),
        ]), Some(&adjustments), None);
        let f = stat_filters(&q);
        println!("{}", serde_json::to_string_pretty(&f).unwrap());
        let bound = |id: &str| (find_stat(&f, id)["value"]["min"].as_f64(), find_stat(&f, id)["value"]["max"].as_f64());
        assert_eq!(bound("implicit.stat_1416292992"), (Some(1.0), None));
        assert_eq!(bound("explicit.stat_513747733"), (Some(20.0), None));
        assert_eq!(bound("explicit.stat_3885501357"), (Some(20.0), None));
        // Crossing zero: -20 (i.e. up to 20% reduced) and up
        assert_eq!(bound("explicit.stat_3585532255"), (Some(-20.0), None));
        // The "reduced" stat itself (no antonym swap): -10 (i.e. 10% increased) and up
        assert_eq!(bound("explicit.stat_1570770415"), (Some(-10.0), None));
    }

    #[test]
    fn poe2_tablet_uses_remaining_is_searchable() {
        // Advanced copy of a PoE2 Irradiated Tablet, Dec 2 2026. Its implicit is two
        // lines; the trade stat is "Adds Irradiated to a Map \n# use remaining" (a
        // stray space before the break, singular "use"). It matched nothing, so the
        // uses left couldn't be searched (1-use tablets sold as full ones: a scam).
        let clipboard = "Item Class: Tablet
Rarity: Rare
Legendary Judgment
Irradiated Tablet
--------
Item Level: 80
--------
{ Implicit Modifier }
Adds Irradiated to a Map
7 uses remaining
--------
{ Prefix Modifier \"Brimming\" (Tier: 1) }
Map has 25(25-35)% increased number of Rare Monsters
{ Prefix Modifier \"Breeding\" (Tier: 1) }
7(5-7)% increased Pack Size in Map
{ Suffix Modifier \"of the Cartographer\" (Tier: 1) }
31(30-40)% increased Quantity of Waystones found in Map
{ Suffix Modifier \"of the Devoted\" (Tier: 1) }
Map contains an additional Shrine
--------
Can be used in a personal Map Device to add modifiers to a Map.";
        let item = ItemData::parse(clipboard, true);
        assert!(item.flag.tablet);
        let q = query_json(&item, db(&[
            ("Pseudo", &[("pseudo.pseudo_number_of_uses_remaining", "# uses remaining (Tablets)")]),
            ("Implicit", &[
                ("implicit.stat_4041853756", "Adds Irradiated to a Map \n# use remaining"),
                ("implicit.stat_2369421690", "Adds Abysses to a Map \n# use remaining"),
            ]),
            ("Explicit", &[
                ("explicit.stat_1", "Map has #% increased number of Rare Monsters"),
                ("explicit.stat_2", "#% increased Pack Size in Map"),
                ("explicit.stat_3", "#% increased Quantity of Waystones found in Map"),
                ("explicit.stat_4", "Map contains an additional Shrine"),
            ]),
        ]), None, None);
        let f = stat_filters(&q);
        let uses = find_stat(&f, "implicit.stat_4041853756");
        assert_eq!(uses["value"]["min"], 7.0, "at least this tablet's uses: {}", uses);

        // Min / Max typed on the "uses remaining" line (the 2nd line of the
        // combined stat, reported under its own index) reach the search
        let line = item.all_mods.iter().position(|m| m.raw_text.contains("uses remaining")).unwrap();
        assert!(item.all_mods[line].is_continuation);
        // Slider range: 1 to the 10 uses every tablet starts with
        let m = &item.all_mods[line];
        assert_eq!((m.all_tier_min, m.all_tier_max), (Some(1.0), Some(10.0)));
        let adj = [ModAdjustment { mod_index: line, min: Some(9.0), max: Some(10.0) }];
        let q = query_json(&item, db(&[
            ("Implicit", &[("implicit.stat_4041853756", "Adds Irradiated to a Map \n# use remaining")]),
        ]), Some(&adj), None);
        let f = stat_filters(&q);
        let uses = find_stat(&f, "implicit.stat_4041853756");
        assert_eq!((uses["value"]["min"].as_f64(), uses["value"]["max"].as_f64()), (Some(9.0), Some(10.0)), "{}", uses);
    }

    #[test]
    fn plural_variants_toggle_the_last_word() {
        assert_eq!(plural_variants("has # charm slots"), vec!["has # charm slot".to_string()]);
        assert_eq!(plural_variants("has # abyssal socket"), vec!["has # abyssal sockets".to_string()]);
        assert!(plural_variants("#% increased life loss").is_empty(), "'loss' is not a plural");
        assert!(plural_variants("#% to fire resistance%").is_empty());
    }

    #[test]
    fn poe1_two_value_mod_searches_average_min_only() {
        let item = ItemData::parse(POE1_AXE, false);
        let q = query_json(&item, poe1_axe_db(), None, None);
        let f = stat_filters(&q);
        // Weapon → local stat; (30+60)/2 = 45, no max (was min:25/max:60)
        let phys = find_stat(&f, "explicit.stat_1940865751");
        assert_eq!(phys["value"]["min"], 45.0);
        assert!(phys["value"].get("max").map_or(true, |v| v.is_null()), "{:?}", phys);
    }

    #[test]
    fn poe1_two_value_mod_user_adjustment_translated_to_average() {
        // Slider/smart-default values are first-value based: tier floor 25 → 25 + (45-30) = 40
        let item = ItemData::parse(POE1_AXE, false);
        let phys_idx = item.all_mods.iter().position(|m| m.parsed_text.starts_with("Adds")).unwrap();
        let adj = [ModAdjustment { mod_index: phys_idx, min: Some(25.0), max: None }];
        let q = query_json(&item, poe1_axe_db(), Some(&adj), None);
        let phys = find_stat(&stat_filters(&q), "explicit.stat_1940865751").clone();
        assert_eq!(phys["value"]["min"], 40.0);
    }

    #[test]
    fn poe1_reduced_matched_as_increased_searches_max_negative() {
        let item = ItemData::parse(POE1_AXE, false);
        let q = query_json(&item, poe1_axe_db(), None, None);
        let req = find_stat(&stat_filters(&q), "explicit.stat_3639275092").clone();
        // "20% reduced" == -20 on the "increased" stat → at least 20% reduced
        assert_eq!(req["value"]["max"], -20.0);
        assert!(req["value"].get("min").map_or(true, |v| v.is_null()), "{:?}", req);
    }

    #[test]
    fn poe1_reduced_user_adjustment_is_negated_and_swapped() {
        let item = ItemData::parse(POE1_AXE, false);
        let idx = item.all_mods.iter().position(|m| m.parsed_text.contains("reduced")).unwrap();
        let adj = [ModAdjustment { mod_index: idx, min: Some(15.0), max: None }];
        let q = query_json(&item, poe1_axe_db(), Some(&adj), None);
        let req = find_stat(&stat_filters(&q), "explicit.stat_3639275092").clone();
        assert_eq!(req["value"]["max"], -15.0);
        assert!(req["value"].get("min").map_or(true, |v| v.is_null()));
    }

    #[test]
    fn poe1_positive_single_value_unchanged() {
        let item = ItemData::parse(POE1_AXE, false);
        let q = query_json(&item, poe1_axe_db(), None, None);
        let life = find_stat(&stat_filters(&q), "explicit.stat_3299347043").clone();
        assert_eq!(life["value"]["min"], 80.0);
    }

    #[test]
    fn poe1_negative_value_keeps_sign_and_sets_is_negative() {
        let clip = r#"Item Class: Rings
Rarity: Rare
Kalandra's Coil
Iron Ring
--------
Requirements:
Level: 40
--------
Item Level: 83
--------
{ Implicit Modifier }
Adds 1 to 4 Physical Damage to Attacks (implicit)
--------
{ Suffix Modifier "of the Furnace" (Tier: 3) — Elemental, Fire, Resistance }
-10% to Fire Resistance
--------
Mirrored"#;
        let item = ItemData::parse(clip, false);
        let m = item.all_mods.iter().find(|m| m.parsed_text.contains("Fire Resistance")).unwrap();
        assert!(m.is_negative);
        assert_eq!(m.values, vec![-10.0]);

        let data = db(&[("Explicit", &[("explicit.stat_3372524247", "+#% to Fire Resistance")])]);
        let q = query_json(&item, data, None, None);
        let fire = find_stat(&stat_filters(&q), "explicit.stat_3372524247").clone();
        // Sign kept (was min:10): at least 10% negative
        assert_eq!(fire["value"]["max"], -10.0);
        assert!(fire["value"].get("min").map_or(true, |v| v.is_null()));
    }

    // ------------------------------------------------------------------
    // A3: PoE2 rune/augment mods
    // ------------------------------------------------------------------

    const POE2_AUGMENT_DB: &[(&str, &[(&str, &str)])] = &[
        ("Explicit", &[("explicit.stat_3372524247", "#% to Fire Resistance")]),
        ("Implicit", &[("implicit.stat_3372524247", "#% to Fire Resistance")]),
        ("Augment", &[("rune.stat_3372524247", "#% to Fire Resistance")]),
    ];

    #[test]
    fn poe2_rune_marker_uses_augment_category() {
        let clip = r#"Item Class: Boots
Rarity: Rare
Dusk Track
Sandsworn Sandals
--------
Evasion Rating: 120
--------
Requirements:
Level: 45
Dex: 64
--------
Sockets: S
--------
Item Level: 70
--------
+12% to Fire Resistance (rune)
--------
{ Prefix Modifier "Agile" (Tier: 3) — Speed }
25% increased Movement Speed"#;
        let item = ItemData::parse(clip, true);
        let q = query_json(&item, db(POE2_AUGMENT_DB), None, None);
        let f = stat_filters(&q);
        // Was explicit.stat_3372524247 (label "Rune" matched no category → fallback)
        let rune = find_stat(&f, "rune.stat_3372524247");
        assert_eq!(rune["value"]["min"], 12.0);
        assert!(!f.iter().any(|x| x["id"] == "explicit.stat_3372524247"));
    }

    #[test]
    fn poe2_augment_marker_parsed_as_rune_mod() {
        let flag = crate::parser::affix_flag::AffixFlag::parse("+12% to Fire Resistance (augment)");
        assert!(flag.rune);
        assert_eq!(flag.parsed_data, "+12% to Fire Resistance");
        // "(augmented)" is a different marker and must not be treated as a rune mod
        let aug = crate::parser::affix_flag::AffixFlag::parse("+15% increased Movement Speed (augmented)");
        assert!(!aug.rune);
    }

    #[test]
    fn rune_label_alias_accepts_legacy_rune_category() {
        assert!(category_matches_label("Augment", "Augment"));
        assert!(category_matches_label("Rune", "Augment"));
        assert!(!category_matches_label("Explicit", "Augment"));
    }

    // ------------------------------------------------------------------
    // A4: PoE2 Foci are armour → local ES stat
    // ------------------------------------------------------------------

    #[test]
    fn poe2_foci_local_energy_shield() {
        let clip = r#"Item Class: Foci
Rarity: Rare
Gale Song
Plumed Focus
--------
Energy Shield: 62 (augmented)
--------
Requirements:
Level: 50
Int: 81
--------
Item Level: 79
--------
{ Prefix Modifier "Shining" (Tier: 3) — Defences, Energy Shield }
+35(33-38) to maximum Energy Shield
{ Suffix Modifier "of the Kaleidoscope" (Tier: 2) — Elemental, Cold, Resistance }
+20(18-21)% to Cold Resistance"#;
        let item = ItemData::parse(clip, true);
        assert!(item.flag.armour, "Foci must be detected as armour");
        let data = db(&[("Explicit", &[
            ("explicit.stat_3489782002", "# to maximum Energy Shield"),
            ("explicit.stat_4052037485", "# to maximum Energy Shield (Local)"),
            ("explicit.stat_4220027924", "#% to Cold Resistance"),
        ])]);
        let q = query_json(&item, data, None, None);
        let f = stat_filters(&q);
        assert_eq!(find_stat(&f, "explicit.stat_4052037485")["value"]["min"], 35.0);
        assert!(!f.iter().any(|x| x["id"] == "explicit.stat_3489782002"));
    }

    // ------------------------------------------------------------------
    // A5: hard-coded switch targets missing from the DB are not used
    // ------------------------------------------------------------------

    #[test]
    fn poe1_missing_switch_target_keeps_matched_id() {
        // Doryani's Delusion: PURITY_FIRE1 → PURITY_FIRE2 (stat_3970432307 no longer exists)
        let clip = r#"Item Class: Body Armours
Rarity: Unique
Doryani's Delusion
Sacrificial Garb
--------
Armour: 580
Evasion Rating: 580
Energy Shield: 112
--------
Requirements:
Level: 72
Str: 66
Dex: 66
Int: 66
--------
Item Level: 85
--------
Grants Level 22 Purity of Fire Skill
+(20-30) to all Attributes"#;
        let item = ItemData::parse(clip, false);
        let data = db(&[("Explicit", &[
            ("explicit.stat_3716281760", "Grants Level # Purity of Fire Skill"),
        ])]);
        let q = query_json(&item, data, None, None);
        let f = stat_filters(&q);
        find_stat(&f, "explicit.stat_3716281760");
        assert!(!f.iter().any(|x| x["id"] == crate::services::stat_ids::poe1::PURITY_FIRE2));
    }

    #[test]
    fn poe1_switch_target_present_in_db_is_used() {
        // Accuracy on a weapon switches to the local ID when it exists in the DB
        let clip = r#"Item Class: One Hand Swords
Rarity: Rare
Gale Edge
Jewelled Foil
--------
Item Level: 80
--------
+250 to Accuracy Rating"#;
        let item = ItemData::parse(clip, false);
        let data = db(&[("Explicit", &[
            ("explicit.stat_803737631", "+# to Accuracy Rating"),
            ("explicit.stat_691932474", "+# to Accuracy Rating (Local)"),
        ])]);
        let q = query_json(&item, data, None, None);
        find_stat(&stat_filters(&q), "explicit.stat_691932474");
    }

    #[test]
    fn poe1_cooldown_constant_is_not_cast_speed() {
        use crate::services::stat_ids::poe1::*;
        let mut flag = crate::parser::ItemFlag::default();
        flag.tincture = true;
        // Cast speed (2891184298) must no longer be treated as Cooldown Recovery
        assert_eq!(switch_poe1_entry_id("explicit.stat_2891184298", &flag, "x"), "explicit.stat_2891184298");
        assert_eq!(COOLDOWN_RECOVERY1, "explicit.stat_1004011302");
    }

    #[test]
    fn missing_constants_are_reported() {
        let _guard = CACHE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        filter_service::install_test_filter_data(
            db(&[("Explicit", &[("explicit.stat_803737631", "+# to Accuracy Rating")])]),
            false,
        );
        let missing = crate::services::stat_ids::missing_from_filter_db(false);
        filter_service::clear_cache(false);
        assert!(missing.iter().any(|(n, _)| *n == "PURITY_FIRE2"));
        assert!(!missing.iter().any(|(n, _)| *n == "ACCURACY"));
    }

    // ------------------------------------------------------------------
    // A6: category-agnostic fallback never picks Pseudo
    // ------------------------------------------------------------------

    #[test]
    fn poe1_unique_mod_prefers_explicit_over_pseudo() {
        let clip = r#"Item Class: Boots
Rarity: Unique
Seven-League Step
Rawhide Boots
--------
Evasion Rating: 30
--------
Item Level: 70
--------
50% increased Movement Speed"#;
        let item = ItemData::parse(clip, false);
        let data = db(&[
            ("Pseudo", &[("pseudo.pseudo_increased_movement_speed", "#% increased Movement Speed")]),
            ("Explicit", &[("explicit.stat_2250533757", "#% increased Movement Speed")]),
            ("Implicit", &[("implicit.stat_2250533757", "#% increased Movement Speed")]),
        ]);
        let q = query_json(&item, data, None, None);
        let f = stat_filters(&q);
        assert_eq!(find_stat(&f, "explicit.stat_2250533757")["value"]["min"], 50.0);
        assert!(!f.iter().any(|x| x["id"] == "pseudo.pseudo_increased_movement_speed"));
        assert_eq!(q["name"], "Seven-League Step");
        assert_eq!(q["type"], "Rawhide Boots");
    }

    #[test]
    fn poe1_category_miss_falls_back_to_implicit_not_pseudo() {
        // Explicit label requested but only Pseudo + Implicit entries exist
        let clip = r#"Item Class: Belts
Rarity: Rare
Plague Cord
Leather Belt
--------
Item Level: 75
--------
{ Suffix Modifier "of Haste" (Tier: 1) }
10% increased Movement Speed"#;
        let item = ItemData::parse(clip, false);
        let data = db(&[
            ("Pseudo", &[("pseudo.pseudo_increased_movement_speed", "#% increased Movement Speed")]),
            ("Implicit", &[("implicit.stat_2250533757", "#% increased Movement Speed")]),
        ]);
        let q = query_json(&item, data, None, None);
        find_stat(&stat_filters(&q), "implicit.stat_2250533757");
    }

    // ------------------------------------------------------------------
    // B1: "Superior " stripped from Normal items
    // ------------------------------------------------------------------

    #[test]
    fn poe1_superior_normal_item_type() {
        let clip = r#"Item Class: Body Armours
Rarity: Normal
Superior Vaal Regalia
--------
Quality: +20% (augmented)
Energy Shield: 260 (augmented)
--------
Requirements:
Level: 68
Int: 194
--------
Sockets: B-B-B-B-B-B
--------
Item Level: 86"#;
        let item = ItemData::parse(clip, false);
        assert_eq!(item.type_line, "Vaal Regalia");
        let toggles = SearchToggles { base_type_value: item.type_line.clone(), ..Default::default() };
        let q = query_json(&item, db(&[]), None, Some(&toggles));
        assert_eq!(q["type"], "Vaal Regalia");
    }

    #[test]
    fn poe1_superior_synthesised_either_order() {
        let clip = r#"Item Class: Rings
Rarity: Normal
Superior Synthesised Two-Stone Ring
--------
Item Level: 84
--------
Synthesised Item"#;
        let item = ItemData::parse(clip, false);
        assert_eq!(item.type_line, "Two-Stone Ring");
        let clip2 = clip.replace("Superior Synthesised", "Synthesised Superior");
        assert_eq!(ItemData::parse(&clip2, false).type_line, "Two-Stone Ring");
    }

    #[test]
    fn poe2_superior_normal_item_type() {
        let clip = r#"Item Class: Body Armours
Rarity: Normal
Superior Expert Silk Robe
--------
Quality: +10% (augmented)
Energy Shield: 200 (augmented)
--------
Item Level: 80"#;
        assert_eq!(ItemData::parse(clip, true).type_line, "Expert Silk Robe");
    }

    // ------------------------------------------------------------------
    // B2: unidentified uniques search by type + unique rarity
    // ------------------------------------------------------------------

    #[test]
    fn poe1_unidentified_unique_has_no_name() {
        let clip = r#"Item Class: Body Armours
Rarity: Unique
Vaal Regalia
--------
Energy Shield: 220
--------
Requirements:
Level: 68
Int: 194
--------
Item Level: 84
--------
Unidentified"#;
        let item = ItemData::parse(clip, false);
        assert!(item.flag.unique && !item.flag.identified);
        let q = query_json(&item, db(&[]), None, None);
        assert!(q.get("name").map_or(true, |v| v.is_null()), "name must be omitted: {}", q);
        assert_eq!(q["type"], "Vaal Regalia");
        assert_eq!(q["filters"]["type_filters"]["filters"]["rarity"]["option"], "unique");
    }

    #[test]
    fn poe2_unidentified_unique_has_no_name() {
        let clip = r#"Item Class: Rings
Rarity: Unique
Gold Ring
--------
Item Level: 60
--------
Unidentified"#;
        let item = ItemData::parse(clip, true);
        let q = query_json(&item, db(&[]), None, None);
        assert!(q.get("name").map_or(true, |v| v.is_null()));
        assert_eq!(q["type"], "Gold Ring");
        assert_eq!(q["filters"]["type_filters"]["filters"]["rarity"]["option"], "unique");
    }

    // ------------------------------------------------------------------
    // B3 + B4: magic maps/waystones, per-game base lists
    // ------------------------------------------------------------------

    const POE1_MAGIC_MAP: &str = r#"Item Class: Maps
Rarity: Magic
Fecund Strand Map of Exposure
--------
Map Tier: 6
Item Quantity: +17% (augmented)
Monster Pack Size: +25% (augmented)
--------
Item Level: 73
--------
Monster Level: 73
--------
{ Prefix Modifier "Fecund" (Tier: 1) }
+25% Monster pack size
{ Suffix Modifier "of Exposure" (Tier: 1) }
Players have -10% to all maximum Resistances"#;

    #[test]
    fn poe1_magic_map_base_extracted() {
        let _g = BASE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        base_service::install_test_base_names(false, &["Strand Map", "Map (Tier 6)"]);
        let item = ItemData::parse(POE1_MAGIC_MAP, false);
        base_service::clear_cache();
        assert_eq!(item.type_line, "Strand Map");
        assert!(!item.flag.blighted);
    }

    #[test]
    fn poe1_magic_blighted_map_stripped_and_filtered() {
        let _g = BASE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        base_service::install_test_base_names(false, &["Strand Map"]);
        let clip = POE1_MAGIC_MAP.replace("Fecund Strand Map", "Fecund Blighted Strand Map");
        let item = ItemData::parse(&clip, false);
        base_service::clear_cache();
        assert_eq!(item.type_line, "Strand Map");
        assert!(item.flag.blighted && !item.flag.blight_ravaged);
        let q = query_json(&item, db(&[]), None, None);
        assert_eq!(q["filters"]["map_filters"]["filters"]["map_blighted"]["option"], "true");
    }

    #[test]
    fn poe1_normal_blight_ravaged_map() {
        let clip = r#"Item Class: Maps
Rarity: Normal
Superior Blight-ravaged Strand Map
--------
Map Tier: 16
Quality: +20% (augmented)
--------
Item Level: 83"#;
        let item = ItemData::parse(clip, false);
        assert_eq!(item.type_line, "Strand Map");
        assert!(item.flag.blight_ravaged);
        let q = query_json(&item, db(&[]), None, None);
        assert_eq!(q["filters"]["map_filters"]["filters"]["map_uberblighted"]["option"], "true");
        assert!(q["filters"]["map_filters"]["filters"].get("map_blighted").map_or(true, |v| v.is_null()));
    }

    #[test]
    fn poe2_magic_waystone_base_without_base_list() {
        let _g = BASE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        base_service::clear_cache();
        let clip = r#"Item Class: Waystones
Rarity: Magic
Abundant Waystone (Tier 15) of Penance
--------
Waystone Tier: 15
Item Rarity: +18% (augmented)
--------
Item Level: 79
--------
{ Prefix Modifier "Abundant" }
Area contains 20% increased number of Rare Monsters"#;
        let item = ItemData::parse(clip, true);
        assert_eq!(item.type_line, "Waystone (Tier 15)");
    }

    #[test]
    fn poe2_magic_item_uses_poe2_base_list() {
        let _g = BASE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        // PoE1 list only knows a different contained name; PoE2 list knows "Prismatic Ring".
        // (Deliberately NOT a generic name like "Ring": base caches are process-global
        // and the equipment base safety net in ItemData::parse would shorten other
        // tests' rings to it while this test holds the cache.)
        base_service::install_test_base_names(false, &["Ring of the Bear"]);
        base_service::set_api_base_names(true, vec!["Prismatic Ring".to_string()]);
        let clip = r#"Item Class: Rings
Rarity: Magic
Glinting Prismatic Ring of the Bear
--------
Item Level: 60
--------
{ Suffix Modifier "of the Bear" (Tier: 4) }
+20 to Strength"#;
        let poe2 = ItemData::parse(clip, true);
        let poe1 = ItemData::parse(clip, false);
        base_service::clear_cache();
        assert_eq!(poe2.type_line, "Prismatic Ring");
        assert_eq!(poe1.type_line, "Ring of the Bear");
    }

    // PoE2 "Exceptional " prefix on Normal items (user-reported 400 Unknown item base type)
    #[test]
    fn poe2_exceptional_normal_item_type() {
        let _g = BASE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        base_service::clear_cache();
        let clip = r#"Item Class: Boots
Rarity: Normal
Exceptional Warlock Leggings
--------
Quality: +15% (augmented)
Armour: 154 (augmented)
Energy Shield: 43 (augmented)
--------
Requires: Level 75, 56 (unmet) Str, 56 Int
--------
Sockets: S S
--------
Item Level: 79"#;
        let item = ItemData::parse(clip, true);
        assert_eq!(item.type_line, "Warlock Leggings");
        let toggles = SearchToggles { base_type_value: item.type_line.clone(), ..Default::default() };
        let q = query_json(&item, db(&[]), None, Some(&toggles));
        assert_eq!(q["type"], "Warlock Leggings");
    }

    // PoE2 sockets / spirit / attack speed go in equipment_filters (were never sent)
    #[test]
    fn poe2_sockets_spirit_aps_in_equipment_filters() {
        let clip = r#"Item Class: Boots
Rarity: Normal
Warlock Leggings
--------
Armour: 154 (augmented)
Energy Shield: 43 (augmented)
--------
Sockets: S S
--------
Item Level: 79"#;
        let item = ItemData::parse(clip, true);
        assert_eq!(item.socket_count, Some(2));
        let on = ItemStatFilter { enabled: true, min: None, max: None };
        let sf = ItemStatFilters {
            sockets: on.clone(),
            spirit: ItemStatFilter { enabled: true, min: Some(30.0), max: None },
            attack_speed: ItemStatFilter { enabled: true, min: Some(1.5), max: None },
            ..Default::default()
        };
        let _guard = CACHE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        filter_service::install_test_filter_data(db(&[]), true);
        let req = build_trade_request(Some(&item), true, "Standard", None, None, None, Some(&sf), None, None);
        filter_service::clear_cache(true);
        let q = serde_json::to_value(&req).unwrap()["query"].clone();
        let ef = &q["filters"]["equipment_filters"]["filters"];
        assert_eq!(ef["total_augment_sockets"]["min"], 2, "socket count from item");
        assert_eq!(ef["spirit"]["min"], 30.0);
        assert_eq!(ef["aps"]["min"], 1.5);
        assert!(q["filters"].get("socket_filters").map_or(true, |v| v.is_null()), "no PoE1 socket_filters for PoE2");
    }

    // Safety net: an unknown future prefix on an equipment base resolves to the contained base
    #[test]
    fn unknown_prefix_on_equipment_resolves_to_known_base() {
        let _g = BASE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        base_service::set_api_base_names(true, vec!["Warlock Leggings".to_string()]);
        let clip = r#"Item Class: Boots
Rarity: Normal
Gleaming Warlock Leggings
--------
Item Level: 79"#;
        let item = ItemData::parse(clip, true);
        // Known base stays untouched
        let plain = ItemData::parse(&clip.replace("Gleaming ", ""), true);
        base_service::clear_cache();
        assert_eq!(item.type_line, "Warlock Leggings");
        assert_eq!(plain.type_line, "Warlock Leggings");
    }

    // Safety net never guesses without a base list for the game
    #[test]
    fn unknown_prefix_left_alone_without_base_data() {
        let _g = BASE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        base_service::clear_cache();
        let clip = r#"Item Class: Boots
Rarity: Normal
Gleaming Warlock Leggings
--------
Item Level: 79"#;
        assert_eq!(ItemData::parse(clip, true).type_line, "Gleaming Warlock Leggings");
    }

    #[test]
    fn poe2_magic_item_falls_back_to_poe1_list_when_no_poe2_data() {
        let _g = BASE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        base_service::clear_cache();
        base_service::install_test_base_names(false, &["Sapphire Ring"]);
        let clip = r#"Item Class: Rings
Rarity: Magic
Sapphire Ring of the Walrus
--------
Item Level: 60
--------
+20% to Cold Resistance"#;
        let item = ItemData::parse(clip, true);
        base_service::clear_cache();
        assert_eq!(item.type_line, "Sapphire Ring");
    }

    // ------------------------------------------------------------------
    // B5: PoE2 charm header section is not parsed as mods
    // ------------------------------------------------------------------

    #[test]
    fn poe2_charm_header_lines_are_not_mods() {
        let clip = r#"Item Class: Charms
Rarity: Magic
Stoic Thawing Charm of the Owl
--------
Lasts 3 Seconds
Consumes 40 of 80 Charges on use
Currently has 80 Charges
Grants Immunity to Freeze
--------
Requirements:
Level: 30
--------
Item Level: 60
--------
{ Implicit Modifier }
Used when you become Frozen (implicit)
--------
{ Prefix Modifier "Stoic" (Tier: 1) }
28(25-30)% increased Duration
--------
Used automatically when condition is met. Can only hold charges while in belt. Refill as you kill monsters."#;
        let item = ItemData::parse(clip, true);
        assert!(item.flag.charm && !item.flag.flask);
        let texts: Vec<&str> = item.all_mods.iter().map(|m| m.parsed_text.as_str()).collect();
        for bad in ["Lasts", "Consumes", "Currently has", "Grants Immunity"] {
            assert!(!texts.iter().any(|t| t.starts_with(bad)), "{} parsed as mod: {:?}", bad, texts);
        }
        assert!(texts.iter().any(|t| t.contains("Used when you become Frozen")), "{:?}", texts);

        let data = db(&[
            ("Explicit", &[
                ("explicit.stat_1256719186", "#% increased Duration (Flask)"),
                ("explicit.stat_2541588185", "#% increased Duration (Charm)"),
            ]),
            ("Implicit", &[("implicit.stat_1691862754", "Used when you become Frozen")]),
        ]);
        let q = query_json(&item, data, None, None);
        let f = stat_filters(&q);
        assert_eq!(f.len(), 2, "{:?}", f);
        find_stat(&f, "implicit.stat_1691862754");
        assert_eq!(find_stat(&f, "explicit.stat_2541588185")["value"]["min"], 28.0);
    }

    // ------------------------------------------------------------------
    // Antonym swap word boundaries
    // ------------------------------------------------------------------

    #[test]
    fn antonym_swap_respects_word_boundaries() {
        // "against" must not become "alosest", "unless" must not become "unmore"
        assert_eq!(swap_mod_antonyms("#% increased damage against bleeding enemies"),
            Some("#% reduced damage against bleeding enemies".to_string()));
        assert_eq!(swap_mod_antonyms("hits against you"), None);
        assert_eq!(swap_mod_antonyms("cannot be stunned unless you have energy shield"), None);
        assert_eq!(swap_mod_antonyms("#% less damage"), Some("#% more damage".to_string()));
        assert_eq!(swap_mod_antonyms("gain # life per enemy hit"), Some("lose # life per enemy hit".to_string()));
    }
}

#[cfg(test)]
mod quick_check_tests {
    use super::*;
    use std::time::Duration;

    fn result(total: i32) -> SearchResult {
        SearchResult {
            trade_url: String::new(),
            query_id: format!("q{}", total),
            result_ids: Vec::new(),
            total,
            columns: Vec::new(),
            query: serde_json::Value::Null,
            searched_at: 0,
            fresh_after: None,
        }
    }

    #[test]
    fn repeated_identical_searches_wait_longer_each_time() {
        let t0 = Instant::now();
        let at = |secs: u64| t0 + Duration::from_secs(secs);
        let hotkey = |sends: &[Instant], now: Instant| repeat_wait(sends, now, true);
        // Never sent: it goes
        assert_eq!(hotkey(&[], at(0)), None);
        // Sent once: 1 minute
        assert_eq!(hotkey(&[at(0)], at(4)), Some(Duration::from_secs(56)));
        assert_eq!(hotkey(&[at(0)], at(60)), None);
        // The user's Dec 5 2026 18:35 block: Kraken Curtain sent at 0 and 312 s,
        // then again at 404 s (blocked by GGG): now it waits until 432 s
        assert_eq!(hotkey(&[at(0), at(312)], at(404)), Some(Duration::from_secs(28)));
        // Hate Spell sent at 0 and 368 s, pressed again 4 s later: reused
        assert!(hotkey(&[at(0), at(368)], at(372)).is_some());
        // Three sends: 4 minutes; four or more: 5 minutes
        assert_eq!(hotkey(&[at(0), at(60), at(180)], at(300)), Some(Duration::from_secs(120)));
        assert_eq!(hotkey(&[at(0), at(60), at(180), at(420)], at(540)), Some(Duration::from_secs(180)));
        // Sends older than 10 minutes don't count
        assert_eq!(hotkey(&[at(0), at(30)], at(640)), None);
        assert_eq!(hotkey(&[at(0), at(30), at(620)], at(640)), Some(Duration::from_secs(40)));
    }

    #[test]
    fn searches_started_on_purpose_repeat_every_30_seconds() {
        let t0 = Instant::now();
        let at = |secs: u64| t0 + Duration::from_secs(secs);
        let click = |sends: &[Instant], now: Instant| repeat_wait(sends, now, false);
        // Every 30 s, however many times (a high-turnover item)
        let sends: Vec<Instant> = (0..12).map(|i| at(i * 30)).collect();
        assert_eq!(click(&sends, at(360)), None);
        assert_eq!(click(&sends, at(340)), Some(Duration::from_secs(20)));
        // A click right after a quick check of the same item waits 30 s, not a minute
        assert_eq!(click(&[at(0)], at(10)), Some(Duration::from_secs(20)));
    }


    #[test]
    fn identical_search_is_reused_only_while_recent() {
        let req = serde_json::json!({"query": {"type": "Ruby Ring"}, "sort": {"price": "asc"}});
        let key = recent_search_key(&req, true, "Standard");
        let start = Instant::now();
        let mut entries = VecDeque::new();
        remember_recent(&mut entries, RecentSearch { key: key.clone(), at: start, result: result(7) }, 20);

        let within = Duration::from_secs(180);
        assert_eq!(find_recent(&entries, &key, start + Duration::from_secs(179), within).map(|r| r.total), Some(7));
        assert!(find_recent(&entries, &key, start + Duration::from_secs(181), within).is_none());
        // Another league, game or request is another search
        assert!(find_recent(&entries, &recent_search_key(&req, true, "Hardcore"), start, within).is_none());
        assert!(find_recent(&entries, &recent_search_key(&req, false, "Standard"), start, within).is_none());
        let other = serde_json::json!({"query": {"type": "Sapphire Ring"}, "sort": {"price": "asc"}});
        assert!(find_recent(&entries, &recent_search_key(&other, true, "Standard"), start, within).is_none());
    }

    #[test]
    fn recent_searches_keep_the_newest_answer_and_a_limit() {
        let start = Instant::now();
        let mut entries = VecDeque::new();
        remember_recent(&mut entries, RecentSearch { key: "a".into(), at: start, result: result(1) }, 3);
        remember_recent(&mut entries, RecentSearch { key: "a".into(), at: start, result: result(2) }, 3);
        assert_eq!(entries.len(), 1);
        assert_eq!(find_recent(&entries, "a", start, Duration::from_secs(1)).map(|r| r.total), Some(2));
        for k in ["b", "c", "d"] {
            remember_recent(&mut entries, RecentSearch { key: k.into(), at: start, result: result(0) }, 3);
        }
        assert_eq!(entries.len(), 3);
        assert!(find_recent(&entries, "a", start, Duration::from_secs(1)).is_none(), "oldest dropped");
    }

    #[test]
    fn older_tickets_are_superseded_in_any_arrival_order() {
        // Tickets are the page's Date.now()-based counters: far above earlier tests' values
        let base = 9_000_000_000_000u64;
        supersede_searches(base + 2);
        supersede_searches(base + 1); // arrives late: must not lower the bar
        assert!(is_superseded(base + 1));
        assert!(!is_superseded(base + 2));
    }
}
