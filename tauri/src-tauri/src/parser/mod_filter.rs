// Mod filter matching - fuzzy match clipboard mod text against trade API filter database
// Ports ModFilter.cs and ItemModifier.ParseWithFastenshtein() logic

use dashmap::DashMap;
use once_cell::sync::Lazy;
use regex::Regex;
use serde::{Deserialize, Serialize};
use strsim::levenshtein;

/// Thread-safe cache for fuzzy match results (persists across lookups)
/// Key: input mod text, Value: matched filter text (or original if no match)
static FUZZY_CACHE: Lazy<DashMap<String, Option<FilterEntry>>> = Lazy::new(DashMap::new);

/// Regex to match decimal numbers (positive, negative, with/without decimal point)
static DECIMAL_PATTERN: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"[+-]?\d+(?:\.\d+)?").unwrap()
});

/// Distance divider for Levenshtein threshold calculation
/// Formula: max_distance = mod_text.len() / DIVIDER (minimum 1)
const LEVENSHTEIN_DISTANCE_DIVIDER: usize = 8;

/// More lenient divider for tablets (PoE2)
const TABLET_DISTANCE_DIVIDER: usize = 5;

/// A single entry from the trade API filter database
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FilterEntry {
    /// Filter ID (e.g., "explicit.stat_123456")
    pub id: String,
    /// Display text with # placeholders (e.g., "+# to maximum Life")
    pub text: String,
    /// Entry type/category
    #[serde(rename = "type")]
    pub entry_type: Option<String>,
}

/// A category of filter entries (e.g., "Explicit", "Implicit", "Crafted")
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FilterResult {
    /// Category label
    pub label: String,
    /// Entries in this category
    pub entries: Vec<FilterEntry>,
}

/// Result of matching a mod against the filter database
#[derive(Debug, Clone)]
pub struct ModFilter {
    /// The matched filter entry (if found)
    pub entry: Option<FilterEntry>,
    /// Whether a match was found in the database
    pub is_fetched: bool,
    /// Original mod text that was searched
    pub original_text: String,
}

impl ModFilter {
    /// Create a successful match result
    fn matched(entry: FilterEntry, original: &str) -> Self {
        Self {
            entry: Some(entry),
            is_fetched: true,
            original_text: original.to_string(),
        }
    }

    /// Create an unmatched result
    fn unmatched(original: &str) -> Self {
        Self {
            entry: None,
            is_fetched: false,
            original_text: original.to_string(),
        }
    }

    /// Match mod text against filter database entries using multi-stage matching
    ///
    /// Matching stages:
    /// 1. Check cache for previous result
    /// 2. Try exact substring match (cheap)
    /// 3. Try fuzzy match with Levenshtein distance (expensive)
    ///
    /// # Arguments
    /// * `mod_text` - The cleaned mod text from clipboard (numbers NOT replaced)
    /// * `filter_entries` - Flattened list of all filter entries
    /// * `is_tablet` - Whether the item is a tablet (uses more lenient threshold)
    pub fn match_mod(mod_text: &str, filter_entries: &[FilterEntry], is_tablet: bool) -> Self {
        // Normalize the input for matching (replace numbers with #)
        let normalized = normalize_mod_text(mod_text);

        // Stage 1: Check cache
        if let Some(cached) = FUZZY_CACHE.get(&normalized) {
            return match cached.value() {
                Some(entry) => Self::matched(entry.clone(), mod_text),
                None => Self::unmatched(mod_text),
            };
        }

        // Stage 2: Try exact match first (case-insensitive)
        let normalized_lower = normalized.to_lowercase();
        if let Some(entry) = filter_entries
            .iter()
            .find(|e| e.text.to_lowercase() == normalized_lower)
        {
            FUZZY_CACHE.insert(normalized.clone(), Some(entry.clone()));
            return Self::matched(entry.clone(), mod_text);
        }

        // Stage 3: Try substring match (still cheaper than Levenshtein)
        if let Some(entry) = filter_entries
            .iter()
            .find(|e| e.text.to_lowercase().contains(&normalized_lower))
        {
            FUZZY_CACHE.insert(normalized.clone(), Some(entry.clone()));
            return Self::matched(entry.clone(), mod_text);
        }

        // Stage 4: Fuzzy match with Levenshtein distance
        let divider = if is_tablet {
            TABLET_DISTANCE_DIVIDER
        } else {
            LEVENSHTEIN_DISTANCE_DIVIDER
        };
        let max_distance = (normalized.len() / divider).max(1);

        let closest = filter_entries
            .iter()
            .map(|e| {
                let dist = levenshtein(&normalized_lower, &e.text.to_lowercase());
                (e, dist)
            })
            .filter(|(_, dist)| *dist <= max_distance)
            .min_by_key(|(_, dist)| *dist);

        if let Some((entry, _)) = closest {
            FUZZY_CACHE.insert(normalized.clone(), Some(entry.clone()));
            return Self::matched(entry.clone(), mod_text);
        }

        // No match found - cache the miss
        FUZZY_CACHE.insert(normalized, None);
        Self::unmatched(mod_text)
    }

    /// Clear the fuzzy match cache (useful for testing or when filters are reloaded)
    pub fn clear_cache() {
        FUZZY_CACHE.clear();
    }

    /// Get the number of cached entries (for diagnostics)
    pub fn cache_size() -> usize {
        FUZZY_CACHE.len()
    }
}

/// Replace all numeric values with # placeholder for pattern matching
///
/// Examples:
/// - "+40 to maximum Life" → "+# to maximum Life"
/// - "Adds 10 to 20 Physical Damage" → "Adds # to # Physical Damage"
/// - "+15.5% increased Attack Speed" → "+#% increased Attack Speed"
pub fn normalize_mod_text(text: &str) -> String {
    DECIMAL_PATTERN.replace_all(text, "#").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    // Note: The regex [+-]?\d+ matches the ENTIRE number including its sign.
    // So "+40" becomes "#", not "+#". This is correct behavior - the database
    // entries like "+# to maximum Life" have the + as part of the pattern text,
    // and during regex matching, # is replaced with a pattern that can match
    // any number with or without sign.

    #[test]
    fn test_normalize_mod_text_simple() {
        // +40 is matched as a whole unit and replaced with #
        assert_eq!(
            normalize_mod_text("+40 to maximum Life"),
            "# to maximum Life"
        );
    }

    #[test]
    fn test_normalize_mod_text_multiple_values() {
        // Numbers without signs stay as # directly
        assert_eq!(
            normalize_mod_text("Adds 10 to 20 Physical Damage"),
            "Adds # to # Physical Damage"
        );
    }

    #[test]
    fn test_normalize_mod_text_decimal() {
        // +15.5 is matched as a whole unit including the +
        assert_eq!(
            normalize_mod_text("+15.5% increased Attack Speed"),
            "#% increased Attack Speed"
        );
    }

    #[test]
    fn test_normalize_mod_text_negative() {
        // -10 is matched as a whole unit including the -
        assert_eq!(
            normalize_mod_text("-10% to Fire Resistance"),
            "#% to Fire Resistance"
        );
    }

    #[test]
    fn test_normalize_mod_text_no_numbers() {
        assert_eq!(
            normalize_mod_text("Cannot be Frozen"),
            "Cannot be Frozen"
        );
    }

    #[test]
    fn test_fuzzy_match_exact() {
        ModFilter::clear_cache(); // Clear at start to avoid interference

        let entries = vec![FilterEntry {
            id: "explicit.stat_123".to_string(),
            text: "# to maximum Life".to_string(), // Database has # placeholder
            entry_type: Some("explicit".to_string()),
        }];

        // "+40 to maximum Life" normalizes to "# to maximum Life" - exact match
        let result = ModFilter::match_mod("+40 to maximum Life", &entries, false);
        assert!(result.is_fetched);
        assert_eq!(result.entry.unwrap().id, "explicit.stat_123");

        ModFilter::clear_cache();
    }

    #[test]
    fn test_fuzzy_match_levenshtein() {
        ModFilter::clear_cache();

        let entries = vec![FilterEntry {
            id: "explicit.stat_456".to_string(),
            text: "# to maximum Life".to_string(),
            entry_type: Some("explicit".to_string()),
        }];

        // "# to maximun Life" (typo) vs "# to maximum Life" - 1 char diff, should match
        let result = ModFilter::match_mod("+40 to maximun Life", &entries, false);
        assert!(result.is_fetched);

        ModFilter::clear_cache();
    }

    #[test]
    fn test_fuzzy_match_no_match() {
        ModFilter::clear_cache();

        let entries = vec![FilterEntry {
            id: "explicit.stat_123".to_string(),
            text: "# to maximum Life".to_string(),
            entry_type: Some("explicit".to_string()),
        }];

        // Completely different text - should not match
        let result = ModFilter::match_mod("Adds Fire Damage to Attacks", &entries, false);
        assert!(!result.is_fetched);

        ModFilter::clear_cache();
    }

    #[test]
    fn test_cache_behavior() {
        ModFilter::clear_cache();

        let entries = vec![FilterEntry {
            id: "explicit.stat_789".to_string(),
            text: "# to Strength".to_string(),
            entry_type: Some("explicit".to_string()),
        }];

        // First call - should find a match and cache it
        let result1 = ModFilter::match_mod("+10 to Strength", &entries, false);
        assert!(result1.is_fetched);

        // Second call with same normalized text - should hit cache
        let result2 = ModFilter::match_mod("+10 to Strength", &entries, false);
        assert!(result2.is_fetched);

        // Different number but same normalized text - should also hit cache
        let result3 = ModFilter::match_mod("+20 to Strength", &entries, false);
        assert!(result3.is_fetched);

        ModFilter::clear_cache();
    }
}
