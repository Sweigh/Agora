// Item modifier parsing - extracts mod text and tier values
// Ports ItemModifier.cs logic

use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

use super::affix_flag::AffixFlag;

/// Modifier kind (prefix, suffix, implicit, etc.)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ModKind {
    Prefix,
    Suffix,
    Implicit,
    Rune,
    Unique,
    Crafted,
    Enchant,
    Fractured,
    Desecrated,
    Scourge,
    // Influence-specific implicits (PoE1)
    SearingExarch,
    EaterOfWorlds,
    Shaper,
    Elder,
    Crusader,
    Redeemer,
    Hunter,
    Warlord,
    #[default]
    Unknown,
}

impl ModKind {
    /// Get the prefix letter for tier labels (P, S, I, R, U, C, E, F, D)
    pub fn tier_prefix(&self) -> &'static str {
        match self {
            ModKind::Prefix => "P",
            ModKind::Suffix => "S",
            ModKind::Implicit => "I",
            ModKind::Rune => "R",
            ModKind::Unique => "U",
            ModKind::Crafted => "C",
            ModKind::Enchant => "E",
            ModKind::Fractured => "F",
            ModKind::Desecrated => "D",
            ModKind::Scourge => "S", // Scourge uses S too
            ModKind::SearingExarch => "SE",
            ModKind::EaterOfWorlds => "EW",
            ModKind::Shaper => "Sh",
            ModKind::Elder => "El",
            ModKind::Crusader => "Cr",
            ModKind::Redeemer => "Re",
            ModKind::Hunter => "Hu",
            ModKind::Warlord => "Wa",
            ModKind::Unknown => "M", // Generic mod
        }
    }

    /// Parse ModKind from descriptor text
    pub fn from_descriptor(text: &str) -> Self {
        let text_lower = text.to_lowercase();
        // Check prefix/suffix BEFORE crafted so "Master Crafted Prefix Modifier"
        // returns Prefix (crafted status tracked separately via affix_flag.crafted)
        if text_lower.contains("prefix") {
            ModKind::Prefix
        } else if text_lower.contains("suffix") {
            ModKind::Suffix
        } else if text_lower.contains("crafted") {
            ModKind::Crafted
        // Influence-specific implicits must be checked BEFORE generic "implicit"
        } else if text_lower.contains("searing exarch") {
            ModKind::SearingExarch
        } else if text_lower.contains("eater of worlds") {
            ModKind::EaterOfWorlds
        } else if text_lower.contains("shaper") {
            ModKind::Shaper
        } else if text_lower.contains("elder") {
            ModKind::Elder
        } else if text_lower.contains("crusader") {
            ModKind::Crusader
        } else if text_lower.contains("redeemer") {
            ModKind::Redeemer
        } else if text_lower.contains("hunter") {
            ModKind::Hunter
        } else if text_lower.contains("warlord") {
            ModKind::Warlord
        } else if text_lower.contains("implicit") {
            ModKind::Implicit
        } else if text_lower.contains("rune") || text_lower.contains("augment") {
            ModKind::Rune
        } else if text_lower.contains("unique") {
            ModKind::Unique
        } else if text_lower.contains("enchant") || text_lower.contains("corruption enhancement") {
            // PoE2 Vaal Orb outcome "{ Corruption Enhancement — Caster, Speed }":
            // the trade site files it under Enchant (enchantMods, verified Dec 1 2026)
            ModKind::Enchant
        } else {
            ModKind::Unknown
        }
    }
}

/// Regex patterns for tier value extraction
static TIER_REGEX: LazyLock<Regex> = LazyLock::new(|| {
    // Matches (min-max) or (value) at end of line
    Regex::new(r"\((-?\d+(?:\.\d+)?)\s*[-–—]\s*(-?\d+(?:\.\d+)?)\)$").unwrap()
});

/// Regex to parse mod descriptor lines: { Prefix Modifier "Name" (Tier: 6) — Tags }
/// Also captures optional "Fractured" qualifier: { Fractured Suffix Modifier ... }
static MOD_DESCRIPTOR_REGEX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\{\s*(?:(Fractured)\s+)?(Prefix|Suffix|Implicit|Rune|Augment|Unique|Crafted|Enchant)\s+Modifier").unwrap()
});

/// "{ Vaal Unique Modifier — Mana }": a Vaal cultivation modifier (PoE2, Fate
/// of the Vaal): a Vaal Cultivation Orb / the Temple's Altar of Sacrifice
/// replaces 1-2 mods of a corrupted Vaal unique. The trade API calls them
/// "mutated". Game data (RePoE): 204 `UniqueMutatedVaal*` mods generated as
/// unique, plus 28 `HandWrapsUniqueMutatedVaal*` generated as prefix/suffix,
/// so "Vaal Prefix/Suffix Modifier" counts too. Also any descriptor saying "Mutated".
static MUTATED_DESCRIPTOR_REGEX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^\{\s*vaal\s+(?:unique|prefix|suffix)\s+modifier\b|\bmutated\b").unwrap()
});

/// Words a descriptor may carry before "Modifier" ("{ Fractured Suffix Modifier ...",
/// "{ Searing Exarch Implicit Modifier ..."). Anything else is a mechanic Agora
/// doesn't know yet: it is kept in `descriptor_unknown` and logged with the
/// search, so a new mechanic shows up in api_trade_log.txt instead of being
/// silently read as its base kind (how "Vaal Unique Modifier" went unnoticed).
const KNOWN_DESCRIPTOR_WORDS: &[&str] = &[
    "prefix", "suffix", "implicit", "unique", "rune", "augment", "crafted", "master", "enchant",
    "fractured", "vaal", "searing", "exarch", "eater", "of", "worlds", "shaper", "elder",
    "crusader", "redeemer", "hunter", "warlord", "essence", "corruption", "enhancement",
    "desecrated",
];

/// The descriptor's kind words (before "Modifier", the tags "—", a name '"' or
/// "(") that aren't in KNOWN_DESCRIPTOR_WORDS ("" → None). Not every
/// descriptor says "Modifier" ("{ Corruption Enhancement — Caster, Speed }").
fn unknown_descriptor_words(descriptor: &str) -> Option<String> {
    let body = descriptor.trim().trim_start_matches('{').trim_end_matches('}');
    let end = ["Modifier", "\u{2014}", "\"", "("]
        .iter()
        .filter_map(|m| body.find(m))
        .min()
        .unwrap_or(body.len());
    let head = &body[..end];
    let unknown: Vec<&str> = head
        .split_whitespace()
        .filter(|w| !KNOWN_DESCRIPTOR_WORDS.contains(&w.to_lowercase().as_str()))
        .collect();
    (!unknown.is_empty()).then(|| unknown.join(" "))
}

fn is_mutated_descriptor(descriptor: &str) -> bool {
    MUTATED_DESCRIPTOR_REGEX.is_match(descriptor)
}

/// "Runic Ward: 387", "Energy Shield: 91 (augmented)": a label and only a number
static PROPERTY_VALUE_LINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[A-Z][A-Za-z' ]*:\s*[+-]?\d[\d.,]*%?(?:\s*\((?:augmented|unmet)\))?$").unwrap()
});

/// "{ Crafted Prefix Modifier "Essences" — Life }" (PoE2 essences) and PoE1
/// "{ Master Crafted Suffix Modifier ... }": a crafted mod. The trade site
/// files it under Crafted (PoE2: domain "crafted", tier "P0", verified Dec 1 2026).
static CRAFTED_DESCRIPTOR_REGEX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^\{\s*(?:master\s+)?crafted\s+(?:prefix|suffix)\s+modifier\b").unwrap()
});

/// "reduced" / "less" wording: the line shows a magnitude of a negative stat
static REDUCED_WORDING: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(?:reduced|less)\b").unwrap());

/// "{ Desecrated Prefix Modifier "Queen's" (Tier: 1) }": a revealed desecrated mod
/// (advanced copy; the plain copy marks the line "(desecrated)"). Found by the
/// unknown-descriptor log on its first real item, Dec 1 2026.
static DESECRATED_DESCRIPTOR_REGEX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^\{\s*desecrated\s+(?:prefix|suffix)\s+modifier\b").unwrap()
});

/// Regex to extract tier number from descriptor line
static DESCRIPTOR_TIER_REGEX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\(Tier:\s*(\d+)\)").unwrap()
});

/// Regex to extract quoted modifier name from descriptor line
/// e.g., { Suffix Modifier "of the Essence" — Damage } → "of the Essence"
static DESCRIPTOR_NAME_REGEX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#""([^"]+)""#).unwrap()
});

/// Regex to extract eldritch tier name from descriptor line
/// e.g., { Eater of Worlds Implicit Modifier (Grand) } → "Grand"
static ELDRITCH_TIER_REGEX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\((Lesser|Greater|Grand|Exceptional|Exquisite|Perfect)\)").unwrap()
});

static SINGLE_TIER_REGEX: LazyLock<Regex> = LazyLock::new(|| {
    // Matches (value) at end of line (single value, not a range)
    Regex::new(r"\((-?\d+(?:\.\d+)?)\)$").unwrap()
});

static NUMERIC_VALUE_REGEX: LazyLock<Regex> = LazyLock::new(|| {
    // Matches numeric values in mod text: +10, 15%, 1.5, etc.
    Regex::new(r"[+-]?\d+(?:\.\d+)?%?").unwrap()
});

/// Regex to strip ALL inline tier ranges: "10(9-10)" → "10"
/// This handles ranges like (min-max) with various dash types (-, –, —)
static INLINE_TIER_RANGE_REGEX: LazyLock<Regex> = LazyLock::new(|| {
    // Match: number followed by (number-number) where number can have decimals
    // Captures the number before the parentheses
    // Bounds may be negative: "-7(-8--6)%" → "-7%"
    Regex::new(r"(-?\d+(?:\.\d+)?)\s*\(-?[\d.]+\s*[-–—]\s*-?[\d.]+\)").unwrap()
});

/// Regex to strip single-value inline tiers: "10(10)" → "10"
static INLINE_TIER_SINGLE_REGEX: LazyLock<Regex> = LazyLock::new(|| {
    // Match: number followed by (same number) - single value, not a range
    Regex::new(r"(-?\d+(?:\.\d+)?)\s*\(-?[\d.]+\)").unwrap()
});

/// Parsed modifier from clipboard
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ItemModifier {
    /// Original raw text from clipboard
    pub raw_text: String,

    /// Cleaned mod text (markers and tier values removed)
    pub parsed_text: String,

    /// Affix type flags (crafted, enchant, implicit, etc.)
    pub affix_flag: AffixFlag,

    /// Tier minimum value (from tier range like "(8-12)")
    pub tier_min: Option<f64>,

    /// Tier maximum value (from tier range like "(8-12)")
    pub tier_max: Option<f64>,

    /// Extracted numeric values from mod text
    pub values: Vec<f64>,

    /// Whether this mod has negative effect (e.g., "-10% Fire Resistance")
    pub is_negative: bool,

    /// Whether this is an unscalable value (has em-dash separator)
    pub is_unscalable: bool,

    /// Whether this mod should use exact value matching (min=max) in trade search.
    /// Set for timeless jewel seed mods where the seed number must match exactly.
    #[serde(default)]
    pub use_exact_value: bool,

    /// Modifier kind (prefix, suffix, implicit, etc.) - parsed from descriptor line
    pub mod_kind: ModKind,

    /// Tier number (1-7) - parsed from descriptor line like "(Tier: 6)"
    pub tier: Option<u32>,

    /// Combined tier label like "P1", "S3", "I" - for display
    pub tier_label: Option<String>,

    /// Whether this is a continuation line of a multi-line mod (shares descriptor with previous line)
    #[serde(default)]
    pub is_continuation: bool,

    /// Whether this mod comes from an essence (descriptor name contains "Essence")
    #[serde(default)]
    pub is_essence: bool,

    /// Affix display name from descriptor (e.g., "Tyrannical", "of the Brute")
    /// Extracted from: { Prefix Modifier "Tyrannical" (Tier: 1) — Tags }
    #[serde(skip_serializing_if = "Option::is_none")]
    pub descriptor_name: Option<String>,

    /// Eldritch tier name (e.g., "Lesser", "Grand", "Perfect")
    /// Extracted from: { Eater of Worlds Implicit Modifier (Grand) }
    #[serde(skip_serializing_if = "Option::is_none")]
    pub eldritch_tier_name: Option<String>,

    /// Absolute minimum stat value across all tiers (from tier data file)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub all_tier_min: Option<f64>,

    /// Absolute maximum stat value across all tiers (from tier data file)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub all_tier_max: Option<f64>,

    /// All tiers for this mod family, serialized to frontend
    #[serde(skip_serializing_if = "Option::is_none")]
    pub all_tiers: Option<Vec<TierRangeInfo>>,

    /// Whether tier data lookup was attempted but validation failed.
    /// Tells the frontend "tier data was expected but couldn't be verified."
    #[serde(default, skip_serializing_if = "is_false")]
    pub tier_data_failed: bool,

    /// Whether this mod's value exceeds normal tier range due to mirrored (Kalandra) amplification.
    #[serde(default, skip_serializing_if = "is_false")]
    pub mirrored_beyond_range: bool,

    /// The value is outside its tier's range because the item is sanctified
    /// (PoE2): tier data is kept, the UI shows an "S" badge
    #[serde(default, skip_serializing_if = "is_false")]
    pub sanctified_beyond_range: bool,

    /// Descriptor words Agora doesn't recognise (a new mechanic): logged with the search
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub descriptor_unknown: Option<String>,
}

/// Helper for serde skip_serializing_if on bool fields
fn is_false(v: &bool) -> bool {
    !v
}

/// Tier range info passed to the frontend for the tier toggle feature
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TierRangeInfo {
    pub tier: u32,
    pub name: String,
    pub min: Vec<f64>,
    pub max: Vec<f64>,
}

impl ItemModifier {
    /// Parse a single mod line from clipboard
    #[allow(dead_code)]
    pub fn parse(line: &str) -> Self {
        Self::parse_with_descriptor(line, None)
    }

    /// Parse a mod line with optional descriptor info (for tier labels)
    pub fn parse_with_descriptor(line: &str, descriptor: Option<&str>) -> Self {
        // Parse tier info from descriptor if provided
        let (mod_kind, tier, is_essence, descriptor_name, eldritch_tier_name, is_fractured_descriptor) = if let Some(desc) = descriptor {
            parse_descriptor_info(desc)
        } else {
            (ModKind::Unknown, None, false, None, None, false)
        };

        // Build tier label from kind and tier number
        let tier_label = make_tier_label(mod_kind, tier);

        let mut modifier = ItemModifier {
            raw_text: line.to_string(),
            parsed_text: String::new(),
            affix_flag: AffixFlag::default(),
            tier_min: None,
            tier_max: None,
            values: Vec::new(),
            is_negative: false,
            is_unscalable: false,
            use_exact_value: false,
            mod_kind,
            tier,
            tier_label,
            is_continuation: false,
            is_essence,
            descriptor_name,
            eldritch_tier_name,
            all_tier_min: None,
            all_tier_max: None,
            all_tiers: None,
            tier_data_failed: false,
            mirrored_beyond_range: false,
            sanctified_beyond_range: false,
            descriptor_unknown: None,
        };

        // First, parse affix flags (crafted, implicit, etc.)
        modifier.affix_flag = AffixFlag::parse(line);
        // PoE2 marks a corruption-mutated mod in its descriptor, not on the value
        // line ("(mutated)" is PoE1 Foulborn): "{ Vaal Unique Modifier — Mana }"
        // (verified with an advanced copy of a corrupted Snakepit, Dec 1 2026).
        // The trade API calls it "mutated" (flags.mutated); that word also counts.
        if descriptor.is_some_and(is_mutated_descriptor) {
            modifier.affix_flag.mutated = true;
        }
        modifier.descriptor_unknown = descriptor.and_then(unknown_descriptor_words);
        if descriptor.is_some_and(|d| CRAFTED_DESCRIPTOR_REGEX.is_match(d)) {
            modifier.affix_flag.crafted = true;
        }
        if descriptor.is_some_and(|d| DESECRATED_DESCRIPTOR_REGEX.is_match(d)) {
            modifier.affix_flag.desecrated = true;
        }

        // If descriptor indicated "Fractured", propagate to affix_flag and mod_kind.
        // With Advanced Mod Descriptions, (fractured) doesn't appear on the value line —
        // it's only in the descriptor line (e.g., "{ Fractured Suffix Modifier ... }").
        if is_fractured_descriptor {
            // "{ Fractured Prefix Modifier ... }": fracturing locks an existing
            // prefix / suffix, so the side stays the kind (badge PREFIX, tier
            // data, T1/T2 counts) and "fractured" is the flag (its own clickable
            // badge, the Fractured search category). Until Dec 1 2026 the kind
            // became Fractured: two "Fractured" badges and the side was lost.
            modifier.affix_flag.fractured = true;
        }

        // Sync descriptor-derived mod_kind to affix_flag.
        // With Advanced Mod Descriptions, the descriptor line is the source of truth,
        // but the mod text may lack inline markers like (implicit).
        match modifier.mod_kind {
            ModKind::Implicit | ModKind::SearingExarch | ModKind::EaterOfWorlds
            | ModKind::Shaper | ModKind::Elder | ModKind::Crusader
            | ModKind::Redeemer | ModKind::Hunter | ModKind::Warlord => {
                modifier.affix_flag.implicit = true;
            }
            ModKind::Enchant => {
                modifier.affix_flag.enchant = true;
            }
            ModKind::Rune => {
                modifier.affix_flag.rune = true;
            }
            _ => {}
        }

        let mut text = modifier.affix_flag.parsed_data.clone();

        // If mod_kind is still Unknown, try to infer from affix_flag
        if modifier.mod_kind == ModKind::Unknown {
            modifier.mod_kind = infer_mod_kind_from_affix(&modifier.affix_flag);
            // Rebuild tier label with the inferred kind
            if modifier.mod_kind != ModKind::Unknown {
                modifier.tier_label = make_tier_label(modifier.mod_kind, modifier.tier);
            }
        }

        // Check for unscalable value (em-dash separator: U+2014)
        if let Some(idx) = text.find('—') {
            modifier.is_unscalable = true;
            text = text[..idx].trim().to_string();
        }

        // Extract tier values from parentheses at end (for backward compat)
        modifier.extract_tier_values(&mut text);

        // Extract tier values from INLINE ranges BEFORE stripping them
        // This captures (26-30) from "28(26-30)%" before it gets stripped
        if modifier.tier_min.is_none() {
            modifier.extract_inline_tier_values(&text);
        }

        // Strip ALL inline tier ranges: "10(9-10)" → "10", "15(15-17)" → "15"
        // This is critical for mod matching - the filter database expects clean text like "Adds # to # Cold damage"
        // but clipboard text with Advanced Mod Descriptions enabled shows "Adds 10(9-10) to 15(15-17) Cold damage"
        text = modifier.strip_inline_tier_values(&text);

        // Extract numeric values from the CLEANED text (after tier stripping)
        modifier.extract_numeric_values(&text);

        // Negative = the primary value is displayed with a minus sign
        // ("-10% to Fire Resistance"). Wording like "reduced"/"less" is NOT negative
        // here: those values display as positive magnitudes, and the trade query
        // handles the direction via the antonym swap (see trade_api SEARCH THRESHOLD RULE).
        modifier.is_negative = modifier.values.first().map_or(false, |v| *v < 0.0);

        modifier.parsed_text = text;
        modifier
    }

    /// Extract tier range values like (8-12) from end of text
    fn extract_tier_values(&mut self, text: &mut String) {
        // Try range format first: (min-max)
        if let Some(caps) = TIER_REGEX.captures(text) {
            if let (Some(min_match), Some(max_match)) = (caps.get(1), caps.get(2)) {
                self.tier_min = min_match.as_str().parse().ok();
                self.tier_max = max_match.as_str().parse().ok();
                self.order_copied_range(text.as_str());

                // Remove the tier range from text
                if let Some(start) = caps.get(0) {
                    *text = text[..start.start()].trim().to_string();
                }
                return;
            }
        }

        // Try single value format: (value)
        if let Some(caps) = SINGLE_TIER_REGEX.captures(text) {
            if let Some(val_match) = caps.get(1) {
                let val: Option<f64> = val_match.as_str().parse().ok();
                self.tier_min = val;
                self.tier_max = val;

                // Remove the tier value from text
                if let Some(start) = caps.get(0) {
                    *text = text[..start.start()].trim().to_string();
                }
            }
        }
    }

    /// Extract tier min/max from the FIRST inline tier range in text
    /// "28(26-30)%" → tier_min=26, tier_max=30
    fn extract_inline_tier_values(&mut self, text: &str) {
        // Look for the first inline range pattern: number(min-max)
        // Using a regex that captures the min and max values
        static EXTRACT_INLINE_TIER: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"\d+(?:\.\d+)?\s*\((-?\d+(?:\.\d+)?)\s*[-–—]\s*(-?\d+(?:\.\d+)?)\)").unwrap()
        });

        if let Some(caps) = EXTRACT_INLINE_TIER.captures(text) {
            if let (Some(min_match), Some(max_match)) = (caps.get(1), caps.get(2)) {
                self.tier_min = min_match.as_str().parse().ok();
                self.tier_max = max_match.as_str().parse().ok();
                self.order_copied_range(text);
            }
        }
    }

    /// A copied range with min > max. On a "reduced" / "less" line the game
    /// prints the stat's range negated, in the stat's own order:
    /// "50(50-5)% reduced Duration of Ailments on You" is the stat -50..-5
    /// (game data: base_all_ailment_duration_on_self_+%), and
    /// "7(10--10)% reduced Charm Charges used" is -10..10. Agora shows the
    /// line's own sense (50 reduced), so swapping gives 5..50 and -10..10.
    /// On any other line min > max is unreadable and is dropped.
    fn order_copied_range(&mut self, text: &str) {
        if let (Some(lo), Some(hi)) = (self.tier_min, self.tier_max) {
            if lo > hi {
                if REDUCED_WORDING.is_match(text) {
                    self.tier_min = Some(hi);
                    self.tier_max = Some(lo);
                } else {
                    self.tier_min = None;
                    self.tier_max = None;
                }
            }
        }
    }

    /// Strip ALL inline tier values from text
    /// Converts "Adds 10(9-10) to 15(15-17) Cold damage" → "Adds 10 to 15 Cold damage"
    /// This matches the C# ItemModifier.ParseTierValues() behavior
    fn strip_inline_tier_values(&self, text: &str) -> String {
        // First strip ranges: "10(9-10)" → "10"
        let stripped = INLINE_TIER_RANGE_REGEX.replace_all(text, "$1");
        // Then strip single values: "10(10)" → "10"
        let stripped = INLINE_TIER_SINGLE_REGEX.replace_all(&stripped, "$1");
        stripped.to_string()
    }

    /// Extract all numeric values from mod text
    fn extract_numeric_values(&mut self, text: &str) {
        for mat in NUMERIC_VALUE_REGEX.find_iter(text) {
            let val_str = mat.as_str().trim_end_matches('%');
            if let Ok(val) = val_str.parse::<f64>() {
                self.values.push(val);
            }
        }
    }

    /// Get the primary value of this mod (first extracted value)
    #[allow(dead_code)]
    pub fn primary_value(&self) -> Option<f64> {
        self.values.first().copied()
    }

    /// Get the mod value to use for trade search
    /// Returns tier_min if available, otherwise primary value
    #[allow(dead_code)]
    pub fn search_value(&self) -> Option<f64> {
        self.tier_min.or_else(|| self.primary_value())
    }

    /// Check if this mod has tier information
    #[allow(dead_code)]
    pub fn has_tier(&self) -> bool {
        self.tier_min.is_some() || self.tier_max.is_some()
    }

    /// Get display text for the mod type
    #[allow(dead_code)]
    pub fn get_type_display(&self) -> &str {
        self.affix_flag.get_type_name()
    }
}

/// Parse descriptor line to extract mod kind, tier, essence status, and eldritch tier name
/// Input: "{ Prefix Modifier "Cruel" (Tier: 6) — Damage }"
/// Output: (ModKind::Prefix, Some(6), false, Some("Cruel"), None)
/// Input: "{ Eater of Worlds Implicit Modifier (Grand) }"
/// Output: (ModKind::EaterOfWorlds, None, false, None, Some("Grand"))
fn parse_descriptor_info(descriptor: &str) -> (ModKind, Option<u32>, bool, Option<String>, Option<String>, bool) {
    // Extract mod kind from descriptor
    // Standard descriptors match regex: { Prefix Modifier "Name" (Tier: 6) — Tags }
    // Fractured descriptors: { Fractured Suffix Modifier "Name" (Tier: 3) — Tags }
    // Influence descriptors don't match: { Searing Exarch Implicit Modifier (Grand) }
    // Fallback to full-text matching for influence descriptors
    let (mod_kind, is_fractured) = if let Some(caps) = MOD_DESCRIPTOR_REGEX.captures(descriptor) {
        // Group 1 = optional "Fractured" qualifier, Group 2 = mod type (Prefix/Suffix/etc.)
        let fractured = caps.get(1).is_some();
        let kind = caps.get(2)
            .map(|m| ModKind::from_descriptor(m.as_str()))
            .unwrap_or(ModKind::Unknown);
        (kind, fractured)
    } else {
        let kind = ModKind::from_descriptor(descriptor);
        // Also detect "fractured" in fallback path for robustness
        let fractured = descriptor.to_lowercase().contains("fractured")
            && (kind == ModKind::Prefix || kind == ModKind::Suffix);
        (kind, fractured)
    };

    // Extract tier number from "(Tier: X)"
    let tier = DESCRIPTOR_TIER_REGEX.captures(descriptor)
        .and_then(|c| c.get(1))
        .and_then(|m| m.as_str().parse().ok());

    // Extract quoted modifier name (e.g., "Tyrannical", "of the Brute")
    let descriptor_name = DESCRIPTOR_NAME_REGEX.captures(descriptor)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_string());

    // Extract eldritch tier name (e.g., "Grand" from "(Grand)")
    let eldritch_tier_name = if mod_kind == ModKind::SearingExarch || mod_kind == ModKind::EaterOfWorlds {
        ELDRITCH_TIER_REGEX.captures(descriptor)
            .and_then(|c| c.get(1))
            .map(|m| m.as_str().to_string())
    } else {
        None
    };

    // Check if descriptor name contains "Essence" (e.g., "of the Essence")
    let is_essence = descriptor_name.as_ref()
        .map(|n| n.contains("Essence"))
        .unwrap_or(false);

    (mod_kind, tier, is_essence, descriptor_name, eldritch_tier_name, is_fractured)
}

/// Build tier label from kind and tier number
/// Examples: (Prefix, 1) -> "P1", (Suffix, 3) -> "S3", (Implicit, None) -> "I"
fn make_tier_label(kind: ModKind, tier: Option<u32>) -> Option<String> {
    if kind == ModKind::Unknown {
        return None;
    }

    let prefix = kind.tier_prefix();
    match tier {
        Some(t) => Some(format!("{}{}", prefix, t)),
        None => Some(prefix.to_string()),
    }
}

/// Check if a line is a mod descriptor line (starts with { and ends with })
fn is_descriptor_line(line: &str) -> bool {
    line.starts_with('{') && line.ends_with('}')
}

/// Infer ModKind from AffixFlag when no descriptor line is available
fn infer_mod_kind_from_affix(affix: &AffixFlag) -> ModKind {
    if affix.implicit {
        ModKind::Implicit
    } else if affix.crafted {
        ModKind::Crafted
    } else if affix.enchant {
        ModKind::Enchant
    } else if affix.fractured {
        ModKind::Fractured
    } else if affix.rune {
        ModKind::Rune
    } else if affix.desecrated {
        ModKind::Desecrated
    } else if affix.scourged {
        ModKind::Scourge
    } else {
        ModKind::Unknown
    }
}

/// Parse multiple mod lines from a section
/// Pairs descriptor lines with following mod lines for tier info.
/// A single descriptor may apply to multiple consecutive stat lines
/// (e.g., "Seraphim's" prefix with both "increased Armour and Energy Shield"
/// and "increased Stun and Block Recovery"). The descriptor is kept active
/// until a new descriptor is encountered.
pub fn parse_mod_section(section: &str) -> Vec<ItemModifier> {
    let lines: Vec<&str> = section
        .lines()
        .map(|line| line.trim())
        .filter(|line| !line.is_empty())
        .collect();

    let mut modifiers = Vec::new();
    let mut pending_descriptor: Option<&str> = None;
    let mut first_line_consumed = false;

    for line in lines {
        if is_descriptor_line(line) {
            // Store descriptor - overwrites any previous descriptor
            pending_descriptor = Some(line);
            first_line_consumed = false;
        } else if !is_property_line(line) {
            // This is a mod line - parse it with pending descriptor.
            // Don't clear pending_descriptor: multi-line mods share the same descriptor.
            let mut modifier = ItemModifier::parse_with_descriptor(line, pending_descriptor);
            // Mark continuation lines (2nd+ stat line under same descriptor)
            if pending_descriptor.is_some() && first_line_consumed {
                modifier.is_continuation = true;
            }
            first_line_consumed = true;
            modifiers.push(modifier);
        }
    }

    modifiers
}

/// Check if a line is NOT a mod (should be filtered out)
/// Comprehensive filtering based on C# implementation in FormViewModel.cs
fn is_property_line(line: &str) -> bool {
    let line_lower = line.to_lowercase();

    // ========================================
    // Category 1: Affix Descriptor Lines
    // ========================================
    // { Prefix Modifier "Name" (Tier: X) — Tags }
    if line.starts_with('{') && line.ends_with('}') {
        return true;
    }
    if line.starts_with("{ Prefix Modifier") || line.starts_with("{ Suffix Modifier") {
        return true;
    }

    // ========================================
    // Category 2: Flavor Text / Lore
    // ========================================
    // Quoted text (starts with quotation mark)
    if line.starts_with('"') || line.starts_with('\u{201C}') || line.starts_with('\'') {
        return true;
    }
    // Attribution lines: "- Author Name" (dash + space + non-digit)
    if line.starts_with("- ") {
        if let Some(c) = line.chars().nth(2) {
            if !c.is_ascii_digit() {
                return true;
            }
        }
    }

    // ========================================
    // Category 3: Usage Instructions
    // ========================================
    if line_lower.starts_with("right click to") ||
       line_lower.starts_with("place into") ||
       line_lower.starts_with("this is a support gem") ||
       line_lower.starts_with("combine this with") ||
       line_lower.starts_with("can be used in a map device") ||
       line_lower.starts_with("used automatically when") ||
       line_lower.starts_with("can only hold charges") ||
       line_lower.starts_with("refill at") ||
       line_lower.contains("can only be used once") {
        return true;
    }

    // ========================================
    // Category 4: Status Lines (exact match)
    // ========================================
    let status_lines = [
        "corrupted",
        "mirrored",
        "split",
        "unidentified",
        "scourged",
        "fractured",
        "crucible",
        "foreseeing",
        "transfigured",
    ];
    if status_lines.contains(&line_lower.as_str()) {
        return true;
    }
    // Special status checks
    if line_lower.contains("foulborn") ||
       line_lower.starts_with("foil unique") {
        return true;
    }

    // ========================================
    // Category 5: Influence Markers
    // ========================================
    let influence_markers = [
        "shaper item",
        "elder item",
        "crusader item",
        "redeemer item",
        "hunter item",
        "warlord item",
        "searing exarch item",
        "eater of worlds item",
        "synthesised item",
    ];
    if influence_markers.iter().any(|m| line_lower.contains(m)) {
        return true;
    }

    // ========================================
    // Category 6: Bracket-Enclosed Lines
    // ========================================
    // Lines fully enclosed in parentheses (gem tags, etc.)
    if line.starts_with('(') && line.ends_with(')') {
        return true;
    }

    // ========================================
    // Category 7: Property Lines (colon-prefixed)
    // ========================================
    // Quality with type qualifier: "Quality (Attribute Modifiers): +20% (augmented)"
    if line_lower.starts_with("quality (") && line_lower.contains("):") {
        return true;
    }

    let property_prefixes = [
        // Core properties
        "quality:",
        "armour:",
        "energy shield:",
        "evasion rating:",
        "evasion:",
        "ward:",
        "runic ward:",
        "spirit:",
        "block:",
        "block chance:",
        "chance to block:",
        // Weapon properties
        "physical damage:",
        "elemental damage:",
        "chaos damage:",
        "fire damage:",
        "cold damage:",
        "lightning damage:",
        "critical strike chance:",
        "critical hit chance:",
        "attacks per second:",
        "weapon range:",
        "reload time:",
        // Granted skills (base item property)
        "grants skill:",
        // Gem/Skill properties
        "level:",
        "mana cost:",
        "cooldown time:",
        "cast time:",
        "cost:",
        "reservation:",
        "attack time:",
        // Requirements
        "requirements:",
        "requires:",
        "str:",
        "dex:",
        "int:",
        "strength:",
        "dexterity:",
        "intelligence:",
        // Item info
        "sockets:",
        "item level:",
        "map tier:",
        "waystone tier:",
        "area level:",
        "stack size:",
        "radius:",
        "talisman tier:",
        "memory strands:",
        // The seller's price note on a listed item ("Note: ~b/o 46 vaal"): not a
        // mod. It was read as an Explicit mod and recorded as a new waystone mod.
        "note:",
        // Waystone/Map properties (PoE2)
        "revives available:",
        "monster pack size:",
        "magic monsters:",
        "rare monsters:",
        "item rarity:",
        "waystone drop chance:",
        // Sanctum properties
        "resolve:",
        "inspiration:",
        "aureus:",
        // Expedition/Logbook
        "area contains:",
    ];
    if property_prefixes.iter().any(|p| line_lower.starts_with(p)) {
        return true;
    }
    // Any other "Label: <number>" line is a property too ("Runic Ward: 387" was
    // read as a mod, Dec 1 2026). A mod never ends right after "label: number"
    // ("Bonded: +40 to maximum Life" goes on after the number).
    if PROPERTY_VALUE_LINE.is_match(line) {
        return true;
    }

    // ========================================
    // Category 8: Weapon Type Lines (bare)
    // ========================================
    // These appear as standalone lines in weapon items
    let weapon_types = [
        "sceptre", "wand", "bow", "staff", "dagger", "claw",
        "one handed mace", "two handed mace",
        "one handed sword", "two handed sword",
        "one handed axe", "two handed axe",
        "thrusting one handed sword",
        "rune dagger", "fishing rod",
        // PoE2 weapon types
        "crossbow", "trap", "flail", "spear",
        "quarterstaff", "warstaff",
    ];
    if weapon_types.contains(&line_lower.as_str()) {
        return true;
    }

    // ========================================
    // Category 9: Logbook Locations/Factions
    // ========================================
    let logbook_entries = [
        // PoE2 Expedition locations
        "abandoned excavation",
        "barren atoll",
        "craggy peninsula",
        "lush isle",
        "frigid bluffs",
        // PoE2 Expedition factions
        "knights of the sun",
        "druids of the broken circle",
        "order of the chalice",
        "black scythe mercenaries",
    ];
    if logbook_entries.contains(&line_lower.as_str()) {
        return true;
    }

    false
}

#[cfg(test)]
mod tests {

    #[test]
    fn mutated_descriptor_marks_the_mod() {
        for desc in ["{ Vaal Unique Modifier — Mana }", "{ Vaal Unique Modifier }", "{ Vaal Prefix Modifier \"Hale\" (Tier: 2) }",
                     "{ Vaal Suffix Modifier }", "{ Unique Modifier — Mutated }"] {
            let m = ItemModifier::parse_with_descriptor("25(-30-30)% increased Mana Cost Efficiency", Some(desc));
            assert!(m.affix_flag.mutated, "{desc}");
        }
        let m = ItemModifier::parse_with_descriptor("14(10-15)% increased Cast Speed", Some("{ Unique Modifier — Caster, Speed }"));
        assert!(!m.affix_flag.mutated);
        // "Vaal Implicit" isn't a cultivation mod (none exist in the game data)
        let m = ItemModifier::parse_with_descriptor("+20 to Spirit", Some("{ Vaal Implicit Modifier }"));
        assert!(!m.affix_flag.mutated);
    }

    #[test]
    fn unknown_descriptor_words_are_reported() {
        assert_eq!(unknown_descriptor_words("{ Prefix Modifier \"Hale\" (Tier: 2) — Life }"), None);
        assert_eq!(unknown_descriptor_words("{ Fractured Suffix Modifier \"of the Bear\" (Tier: 3) }"), None);
        assert_eq!(unknown_descriptor_words("{ Searing Exarch Implicit Modifier (Grand) }"), None);
        assert_eq!(unknown_descriptor_words("{ Vaal Unique Modifier — Mana }"), None);
        assert_eq!(unknown_descriptor_words("{ Master Crafted Prefix Modifier }"), None);
        // A mechanic Agora doesn't know yet
        assert_eq!(unknown_descriptor_words("{ Sanctified Prefix Modifier }").as_deref(), Some("Sanctified"));
        let m = ItemModifier::parse_with_descriptor("+50 to maximum Life", Some("{ Corrupted Implicit Modifier }"));
        assert_eq!(m.descriptor_unknown.as_deref(), Some("Corrupted"));
        // No "Modifier": stop at the tags; tags are never reported
        assert_eq!(unknown_descriptor_words("{ Corruption Enhancement \u{2014} Caster, Speed }"), None);
        assert_eq!(unknown_descriptor_words("{ Strange Thing \u{2014} Caster }").as_deref(), Some("Strange Thing"));
    }

    #[test]
    fn copied_range_order() {
        // Reduced: magnitudes in stat order → swapped
        let m = ItemModifier::parse("50(50-5)% reduced Duration of Ailments on You");
        assert_eq!((m.tier_min, m.tier_max), (Some(5.0), Some(50.0)));
        // A range crossing zero keeps its signs
        let m = ItemModifier::parse("25(-30-30)% increased Mana Cost Efficiency");
        assert_eq!((m.tier_min, m.tier_max), (Some(-30.0), Some(30.0)));
        // min > max on an "increased" line can't be read → dropped
        let m = ItemModifier::parse("40(45-35)% increased Armour");
        assert_eq!((m.tier_min, m.tier_max), (None, None));
        // Normal ranges untouched
        let m = ItemModifier::parse("15(10-20)% reduced Attribute Requirements");
        assert_eq!((m.tier_min, m.tier_max), (Some(10.0), Some(20.0)));
    }

    #[test]
    fn corruption_enhancement_is_an_enchant() {
        let m = ItemModifier::parse_with_descriptor("13(10-15)% increased Cast Speed", Some("{ Corruption Enhancement \u{2014} Caster, Speed }"));
        assert_eq!(m.mod_kind, ModKind::Enchant);
        assert!(m.affix_flag.enchant, "searched in the trade site's Enchant category");
        assert!(m.descriptor_unknown.is_none());
    }


    #[test]
    fn negative_inline_ranges_are_stripped() {
        assert_eq!(INLINE_TIER_RANGE_REGEX.replace_all("-7(-8--6)% maximum Player Resistances", "$1"), "-7% maximum Player Resistances");
        assert_eq!(INLINE_TIER_RANGE_REGEX.replace_all("Monsters have 209(200-240)% increased Critical Hit Chance", "$1"), "Monsters have 209% increased Critical Hit Chance");
        assert_eq!(INLINE_TIER_SINGLE_REGEX.replace_all("-5(-5)% to all Elemental Resistances", "$1"), "-5% to all Elemental Resistances");
    }

    use super::*;

    #[test]
    fn test_basic_mod() {
        let modifier = ItemModifier::parse("+40 to maximum Life");
        assert_eq!(modifier.parsed_text, "+40 to maximum Life");
        assert_eq!(modifier.values, vec![40.0]);
    }

    #[test]
    fn test_tier_range() {
        let modifier = ItemModifier::parse("+40 to maximum Life (35-45)");
        assert_eq!(modifier.parsed_text, "+40 to maximum Life");
        assert_eq!(modifier.tier_min, Some(35.0));
        assert_eq!(modifier.tier_max, Some(45.0));
        assert_eq!(modifier.values, vec![40.0]);
    }

    #[test]
    fn test_crafted_mod() {
        let modifier = ItemModifier::parse("+30% to Fire Resistance (crafted)");
        assert!(modifier.affix_flag.crafted);
        assert_eq!(modifier.parsed_text, "+30% to Fire Resistance");
    }

    #[test]
    fn test_implicit_mod() {
        let modifier = ItemModifier::parse("+1 to Level of Socketed Gems (implicit)");
        assert!(modifier.affix_flag.implicit);
    }

    #[test]
    fn test_unscalable_value() {
        let modifier = ItemModifier::parse("Players are cursed with Temporal Chains — Unscalable Value");
        assert!(modifier.is_unscalable);
        assert_eq!(modifier.parsed_text, "Players are cursed with Temporal Chains");
    }

    #[test]
    fn test_augmented_mod() {
        let modifier = ItemModifier::parse("+15% increased Movement Speed (augmented)");
        assert!(modifier.affix_flag.augmented);
        // Augmented strips % and +, so parsed_data in affix_flag has them removed
        assert!(modifier.affix_flag.parsed_data.contains("15"));
    }

    #[test]
    fn test_multiple_values() {
        let modifier = ItemModifier::parse("Adds 10 to 20 Physical Damage");
        assert_eq!(modifier.values, vec![10.0, 20.0]);
    }

    #[test]
    fn test_inline_tier_ranges_stripped() {
        // This is the critical test - mods with inline tier values from Advanced Mod Descriptions
        let modifier = ItemModifier::parse("Adds 10(9-10) to 15(15-17) Cold damage to Attacks");
        // Inline tier values should be stripped, leaving clean text for trade API matching
        assert_eq!(modifier.parsed_text, "Adds 10 to 15 Cold damage to Attacks");
        assert_eq!(modifier.values, vec![10.0, 15.0]);
    }

    #[test]
    fn test_inline_single_tier_stripped() {
        // Single tier value format: 33(33-41) or 33(33)
        let modifier = ItemModifier::parse("+33(33-41) to maximum Life");
        assert_eq!(modifier.parsed_text, "+33 to maximum Life");
        assert_eq!(modifier.values, vec![33.0]);
    }

    #[test]
    fn test_percentage_value() {
        let modifier = ItemModifier::parse("+25% increased Attack Speed");
        assert_eq!(modifier.values, vec![25.0]);
    }

    #[test]
    fn test_descriptor_lines_filtered() {
        // These should be filtered as property lines (not parsed as mods)
        assert!(is_property_line("{ Prefix Modifier \"Freezing\" (Tier: 5) — Damage, Elemental, Cold, Attack }"));
        assert!(is_property_line("{ Suffix Modifier \"of the Kiln\" (Tier: 5) — Elemental, Fire, Resistance }"));
        assert!(is_property_line("{ Prefix Modifier \"Tempered\" (Tier: 2) — Damage, Physical, Attack }"));

        // These should NOT be filtered (actual mods)
        assert!(!is_property_line("+14% to Lightning Resistance (rune)"));
        assert!(!is_property_line("Adds 10(9-10) to 15(15-17) Cold damage to Attacks"));
        assert!(!is_property_line("+33(33-41) to maximum Life"));
    }

    // ========================================
    // Category 2: Flavor Text / Lore Tests
    // ========================================
    #[test]
    fn test_flavor_text_filtered() {
        // Quoted flavor text (double quotes)
        assert!(is_property_line("\"To touch the clouds is to know true freedom.\""));
        assert!(is_property_line("\"to scrap the sky, to touch the clouds themselves, is to know true freedom.\""));

        // Smart quotes (curly quotes) - use raw string literal
        assert!(is_property_line(r#""A man's soul rules from a cavern of bone.""#));

        // Single quotes
        assert!(is_property_line("'Ancient wisdom speaks through the ages.'"));
    }

    #[test]
    fn test_attribution_lines_filtered() {
        // Attribution lines: "- Author Name" (dash + space + non-digit)
        assert!(is_property_line("- Mutewind saying"));
        assert!(is_property_line("- Lavianga, Advisor to Kaom"));
        assert!(is_property_line("- The Vaal"));

        // Should NOT filter if third char is a digit (this could be a negative mod range)
        assert!(!is_property_line("- 10% to Fire Resistance"));
    }

    // ========================================
    // Category 3: Usage Instructions Tests
    // ========================================
    #[test]
    fn test_usage_instructions_filtered() {
        // Common usage instructions
        assert!(is_property_line("Right click to drink. Can only hold charges while in belt."));
        assert!(is_property_line("Place into an item socket of the right colour to gain this skill."));
        assert!(is_property_line("This is a Support Gem."));
        assert!(is_property_line("Combine this with a rare item to apply its mods."));
        assert!(is_property_line("Can be used in a Map Device, allowing you to enter a Map."));
        assert!(is_property_line("Can be used in a Map Device, allowing you to enter a Map. Waystones can only be used once."));
        assert!(is_property_line("Used automatically when condition is met."));
        assert!(is_property_line("Can only hold charges while in belt."));
        assert!(is_property_line("Refill at Wells or by killing monsters"));

        // Contains check
        assert!(is_property_line("This item can only be used once."));
    }

    // ========================================
    // Category 4: Status Lines Tests
    // ========================================
    #[test]
    fn test_status_lines_filtered() {
        // Exact match status lines (case insensitive)
        assert!(is_property_line("Corrupted"));
        assert!(is_property_line("corrupted"));
        assert!(is_property_line("Mirrored"));
        assert!(is_property_line("Split"));
        assert!(is_property_line("Unidentified"));
        assert!(is_property_line("Scourged"));
        assert!(is_property_line("Fractured"));
        assert!(is_property_line("Crucible"));
        assert!(is_property_line("Foreseeing"));
        assert!(is_property_line("Transfigured"));

        // Contains check
        assert!(is_property_line("Foulborn Item"));

        // StartsWith checks
        assert!(!is_property_line("Veiled Prefix")); // Veiled lines are now parsed as mods
        assert!(!is_property_line("Veiled Suffix")); // Veiled lines are now parsed as mods
        assert!(is_property_line("Foil Unique"));
    }

    // ========================================
    // Category 5: Influence Markers Tests
    // ========================================
    #[test]
    fn test_influence_markers_filtered() {
        assert!(is_property_line("Shaper Item"));
        assert!(is_property_line("Elder Item"));
        assert!(is_property_line("Crusader Item"));
        assert!(is_property_line("Redeemer Item"));
        assert!(is_property_line("Hunter Item"));
        assert!(is_property_line("Warlord Item"));
        assert!(is_property_line("Searing Exarch Item"));
        assert!(is_property_line("Eater of Worlds Item"));
        assert!(is_property_line("Synthesised Item"));
    }

    // ========================================
    // Category 6: Bracket-Enclosed Lines Tests
    // ========================================
    #[test]
    fn test_bracket_enclosed_filtered() {
        // Lines fully enclosed in parentheses (gem tags, etc.)
        assert!(is_property_line("(Projectile, Attack, Physical)"));
        assert!(is_property_line("(Support)"));
        assert!(is_property_line("(Aura, Spell, AoE, Physical)"));

        // Should NOT filter partial brackets
        assert!(!is_property_line("(10-15) to maximum Life"));
        assert!(!is_property_line("+40 to maximum Life (35-45)"));
    }

    // ========================================
    // Category 7: Property Lines Tests
    // ========================================
    #[test]
    fn test_property_lines_filtered() {
        // Core properties
        assert!(is_property_line("Quality: +20%"));
        // Quality with type qualifier (catalyst/currency quality types)
        assert!(is_property_line("Quality (Attribute Modifiers): +20% (augmented)"));
        assert!(is_property_line("Quality (Defence): +20%"));
        assert!(is_property_line("Quality (Attack): +15% (augmented)"));
        assert!(is_property_line("Armour: 450"));
        assert!(is_property_line("Energy Shield: 120"));
        assert!(is_property_line("Evasion Rating: 300"));
        assert!(is_property_line("Evasion: 300"));
        assert!(is_property_line("Ward: 50"));
        assert!(is_property_line("Spirit: 100"));
        assert!(is_property_line("Block: 30%"));
        assert!(is_property_line("Block chance: 26%"));
        assert!(is_property_line("Chance to Block: 30%"));

        // Weapon properties
        assert!(is_property_line("Physical Damage: 50-100"));
        assert!(is_property_line("Elemental Damage: 10-20"));
        assert!(is_property_line("Chaos Damage: 5-10"));
        assert!(is_property_line("Fire Damage: 15-25"));
        assert!(is_property_line("Cold Damage: 10-20"));
        assert!(is_property_line("Lightning Damage: 5-30"));
        assert!(is_property_line("Critical Strike Chance: 6.50%"));
        assert!(is_property_line("Critical Hit Chance: 6.50%"));
        assert!(is_property_line("Attacks per Second: 1.50"));
        assert!(is_property_line("Weapon Range: 1.3 metres"));

        // Gem/Skill properties
        assert!(is_property_line("Level: 20"));
        assert!(is_property_line("Mana Cost: 25"));
        assert!(is_property_line("Cooldown Time: 3.00 sec"));
        assert!(is_property_line("Cast Time: 0.75 sec"));
        assert!(is_property_line("Cost: 15 Mana"));
        assert!(is_property_line("Reservation: 35% Mana"));
        assert!(is_property_line("Attack Time: 1.00 sec"));
        assert!(is_property_line("Reload Time: 0.80 sec"));
        assert!(is_property_line("Reload Time: 0.80"));

        // Granted skills
        assert!(is_property_line("Grants Skill: Raise Shield"));
        assert!(is_property_line("Grants Skill: Whirling Assault"));

        // Requirements
        assert!(is_property_line("Requirements:"));
        assert!(is_property_line("Requires: Level 70, 100 Str"));
        assert!(is_property_line("Str: 100"));
        assert!(is_property_line("Dex: 80"));
        assert!(is_property_line("Int: 60"));

        // Item info
        assert!(is_property_line("Sockets: R-R-R-R"));
        assert!(is_property_line("Item Level: 86"));
        assert!(is_property_line("Map Tier: 16"));
        assert!(is_property_line("Waystone Tier: 3"));
        assert!(is_property_line("Area Level: 83"));
        assert!(is_property_line("Stack Size: 20/40"));
        assert!(is_property_line("Radius: Medium"));
        assert!(is_property_line("Talisman Tier: 3"));

        // Waystone/Map properties (PoE2)
        assert!(is_property_line("Revives Available: 6"));
        assert!(is_property_line("Monster Pack Size: +20%"));
        assert!(is_property_line("Magic Monsters: +30%"));
        assert!(is_property_line("Rare Monsters: +40%"));
        assert!(is_property_line("Item Rarity: +50%"));
        assert!(is_property_line("Waystone Drop Chance: +180% (augmented)"));

        // Sanctum properties
        assert!(is_property_line("Resolve: 100"));
        assert!(is_property_line("Inspiration: 50"));
        assert!(is_property_line("Aureus: 1000"));

        // Expedition/Logbook
        assert!(is_property_line("Area contains: Runic Monster Markers"));
    }

    // ========================================
    // Category 8: Weapon Type Lines Tests
    // ========================================
    #[test]
    fn test_weapon_types_filtered() {
        // PoE1 weapon types
        assert!(is_property_line("Sceptre"));
        assert!(is_property_line("Wand"));
        assert!(is_property_line("Bow"));
        assert!(is_property_line("Staff"));
        assert!(is_property_line("Dagger"));
        assert!(is_property_line("Claw"));
        assert!(is_property_line("One Handed Mace"));
        assert!(is_property_line("Two Handed Mace"));
        assert!(is_property_line("One Handed Sword"));
        assert!(is_property_line("Two Handed Sword"));
        assert!(is_property_line("One Handed Axe"));
        assert!(is_property_line("Two Handed Axe"));
        assert!(is_property_line("Thrusting One Handed Sword"));
        assert!(is_property_line("Rune Dagger"));
        assert!(is_property_line("Fishing Rod"));

        // PoE2 weapon types
        assert!(is_property_line("Crossbow"));
        assert!(is_property_line("Trap"));
        assert!(is_property_line("Flail"));
        assert!(is_property_line("Spear"));
        assert!(is_property_line("Quarterstaff"));
    }

    // ========================================
    // Category 9: Logbook Locations/Factions Tests
    // ========================================
    #[test]
    fn test_logbook_entries_filtered() {
        // PoE2 Expedition locations
        assert!(is_property_line("Abandoned Excavation"));
        assert!(is_property_line("Barren Atoll"));
        assert!(is_property_line("Craggy Peninsula"));
        assert!(is_property_line("Lush Isle"));
        assert!(is_property_line("Frigid Bluffs"));

        // PoE2 Expedition factions
        assert!(is_property_line("Knights of the Sun"));
        assert!(is_property_line("Druids of the Broken Circle"));
        assert!(is_property_line("Order of the Chalice"));
        assert!(is_property_line("Black Scythe Mercenaries"));
    }

    // ========================================
    // Actual Mods Should NOT Be Filtered
    // ========================================
    #[test]
    fn test_actual_mods_not_filtered() {
        // Basic mods
        assert!(!is_property_line("+40 to maximum Life"));
        assert!(!is_property_line("+30% to Fire Resistance"));
        assert!(!is_property_line("Adds 10 to 20 Physical Damage"));

        // Waystone/Map mods
        assert!(!is_property_line("Monsters are Armoured"));
        assert!(!is_property_line("Monsters have 52% increased Ailment Threshold"));
        assert!(!is_property_line("Players are periodically Cursed with Temporal Chains"));
        assert!(!is_property_line("Monsters deal 28% of Damage as Extra Cold"));
        assert!(!is_property_line("10% increased Quantity of Items found in this Area"));
        assert!(!is_property_line("85% increased Rarity of Items found in this Area"));
        assert!(!is_property_line("51% increased number of Rare Monsters"));
        assert!(!is_property_line("Monsters have 100% increased Stun Buildup"));
        assert!(!is_property_line("Monsters have 53% increased Stun Threshold"));

        // Mods with tier values
        assert!(!is_property_line("+33(33-41) to maximum Life"));
        assert!(!is_property_line("Adds 10(9-10) to 15(15-17) Cold damage to Attacks"));

        // Mods with affix markers
        assert!(!is_property_line("+14% to Lightning Resistance (rune)"));
        assert!(!is_property_line("+25 to Strength (crafted)"));
        assert!(!is_property_line("+1 to Level of all Skill Gems (implicit)"));

        // Negative mods (starts with - but followed by number)
        assert!(!is_property_line("-10% to Fire Resistance"));
    }

    // ========================================
    // Tier Label Parsing Tests
    // ========================================
    #[test]
    fn test_tier_label_from_descriptor() {
        // Test parse_mod_section with descriptor lines
        let section = r#"{ Prefix Modifier "Freezing" (Tier: 5) — Damage, Elemental, Cold, Attack }
Adds 10 to 20 Cold Damage to Attacks
{ Suffix Modifier "of the Kiln" (Tier: 3) — Elemental, Fire, Resistance }
+30% to Fire Resistance"#;

        let mods = parse_mod_section(section);
        assert_eq!(mods.len(), 2);

        // First mod should be Prefix Tier 5
        assert_eq!(mods[0].mod_kind, ModKind::Prefix);
        assert_eq!(mods[0].tier, Some(5));
        assert_eq!(mods[0].tier_label, Some("P5".to_string()));
        assert_eq!(mods[0].parsed_text, "Adds 10 to 20 Cold Damage to Attacks");

        // Second mod should be Suffix Tier 3
        assert_eq!(mods[1].mod_kind, ModKind::Suffix);
        assert_eq!(mods[1].tier, Some(3));
        assert_eq!(mods[1].tier_label, Some("S3".to_string()));
        assert_eq!(mods[1].parsed_text, "+30% to Fire Resistance");
    }

    #[test]
    fn test_tier_label_implicit() {
        let section = r#"{ Implicit Modifier — Physical, Attack }
+10 to Accuracy Rating"#;

        let mods = parse_mod_section(section);
        assert_eq!(mods.len(), 1);

        // Implicit mods don't have tier numbers
        assert_eq!(mods[0].mod_kind, ModKind::Implicit);
        assert_eq!(mods[0].tier, None);
        assert_eq!(mods[0].tier_label, Some("I".to_string()));
    }

    #[test]
    fn test_tier_label_from_affix_flag() {
        // When no descriptor, infer from affix flag
        let modifier = ItemModifier::parse("+30% to Fire Resistance (crafted)");
        assert_eq!(modifier.mod_kind, ModKind::Crafted);
        assert_eq!(modifier.tier_label, Some("C".to_string()));

        let modifier = ItemModifier::parse("+1 to Level of Socketed Gems (implicit)");
        assert_eq!(modifier.mod_kind, ModKind::Implicit);
        assert_eq!(modifier.tier_label, Some("I".to_string()));

        let modifier = ItemModifier::parse("+14% to Lightning Resistance (rune)");
        assert_eq!(modifier.mod_kind, ModKind::Rune);
        assert_eq!(modifier.tier_label, Some("R".to_string()));
    }

    #[test]
    fn test_tier_label_unique() {
        let section = r#"{ Unique Modifier — Unique }
+100% increased Physical Damage"#;

        let mods = parse_mod_section(section);
        assert_eq!(mods.len(), 1);
        assert_eq!(mods[0].mod_kind, ModKind::Unique);
        assert_eq!(mods[0].tier_label, Some("U".to_string()));
    }

    #[test]
    fn test_tier_label_rune() {
        let section = r#"{ Rune Modifier — Rune }
+14% to Lightning Resistance"#;

        let mods = parse_mod_section(section);
        assert_eq!(mods.len(), 1);
        assert_eq!(mods[0].mod_kind, ModKind::Rune);
        assert_eq!(mods[0].tier_label, Some("R".to_string()));
    }

    #[test]
    fn test_no_tier_label_for_unknown() {
        // Plain mods without descriptors or affix flags have no tier label
        let modifier = ItemModifier::parse("+40 to maximum Life");
        assert_eq!(modifier.mod_kind, ModKind::Unknown);
        assert_eq!(modifier.tier_label, None);
    }

    // ========================================
    // Fractured Descriptor Tests
    // ========================================

    #[test]
    fn test_fractured_suffix_advanced_descriptor() {
        let modifier = ItemModifier::parse_with_descriptor(
            "Regenerate 102.9 Life per second",
            Some(r#"{ Fractured Suffix Modifier "of Recuperation" (Tier: 3) — Life }"#),
        );
        assert_eq!(modifier.mod_kind, ModKind::Suffix, "fracturing keeps the side");
        assert!(modifier.affix_flag.fractured);
        assert_eq!(modifier.tier, Some(3));
        assert_eq!(modifier.tier_label, Some("S3".to_string()));
    }

    #[test]
    fn test_fractured_prefix_advanced_descriptor() {
        let modifier = ItemModifier::parse_with_descriptor(
            "Adds 5 to 10 Fire Damage",
            Some(r#"{ Fractured Prefix Modifier "Heated" (Tier: 5) — Elemental, Damage, Fire }"#),
        );
        assert_eq!(modifier.mod_kind, ModKind::Prefix, "fracturing keeps the side");
        assert!(modifier.affix_flag.fractured);
        assert_eq!(modifier.tier, Some(5));
        assert_eq!(modifier.tier_label, Some("P5".to_string()));
    }

    #[test]
    fn test_normal_suffix_not_fractured() {
        let modifier = ItemModifier::parse_with_descriptor(
            "+40 to maximum Life",
            Some(r#"{ Suffix Modifier "of the Brute" (Tier: 3) — Life }"#),
        );
        assert_eq!(modifier.mod_kind, ModKind::Suffix);
        assert!(!modifier.affix_flag.fractured);
    }

    #[test]
    fn test_non_advanced_fractured_still_works() {
        // Without advanced descriptions, (fractured) appears on the value line
        let modifier = ItemModifier::parse("Regenerate 18 Life per second (fractured)");
        assert_eq!(modifier.mod_kind, ModKind::Fractured);
        assert!(modifier.affix_flag.fractured);
    }

    #[test]
    fn test_fractured_mod_section() {
        let section = r#"{ Fractured Suffix Modifier "of Recuperation" (Tier: 3) — Life }
Regenerate 102.9(96.1-128) Life per second"#;

        let mods = parse_mod_section(section);
        assert_eq!(mods.len(), 1);
        assert_eq!(mods[0].mod_kind, ModKind::Suffix);
        assert!(mods[0].affix_flag.fractured);
        assert_eq!(mods[0].tier, Some(3));
        assert_eq!(mods[0].tier_label, Some("S3".to_string()));
    }
}
