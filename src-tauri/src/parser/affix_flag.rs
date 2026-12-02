// Affix flag detection - determines mod type from line markers
// Ports AffixFlag.cs logic

use serde::{Deserialize, Serialize};

/// Mod type indicators found in clipboard text
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AffixFlag {
    /// Crafted mod - "(crafted)" marker
    pub crafted: bool,
    /// Enchantment - "(enchant)" marker
    pub enchant: bool,
    /// Implicit mod - "(implicit)" marker
    pub implicit: bool,
    /// Fractured mod - "(fractured)" marker
    pub fractured: bool,
    /// Scourge mod - "(scourge)" marker
    pub scourged: bool,
    /// Augmented mod - "(augmented)" marker (PoE2)
    pub augmented: bool,
    /// Rune mod - "(rune)" marker (PoE2)
    pub rune: bool,
    /// Desecrated mod - "(desecrated)" marker (PoE2)
    pub desecrated: bool,
    /// Mutated mod - "(mutated)" marker (Foulborn items)
    pub mutated: bool,
    /// Veiled mod - "Veiled Prefix" / "Veiled Suffix" (PoE1)
    pub veiled: bool,
    /// The parsed mod text with markers removed
    pub parsed_data: String,
}

impl AffixFlag {
    /// Parse a mod line and extract affix type flags
    /// Returns AffixFlag with type indicators and cleaned mod text
    pub fn parse(line: &str) -> Self {
        let mut flag = AffixFlag::default();
        let mut parsed = line.to_string();

        // Check markers in cascade order (first match wins for primary type)
        // Order matters: crafted → enchant → implicit → fractured → scourged → augmented → rune → desecrated

        if line.contains("(crafted)") {
            flag.crafted = true;
            parsed = parsed.replace("(crafted)", "").trim().to_string();
        }

        if line.contains("(enchant)") {
            flag.enchant = true;
            parsed = parsed.replace("(enchant)", "").trim().to_string();
        }

        if line.contains("(implicit)") {
            flag.implicit = true;
            parsed = parsed.replace("(implicit)", "").trim().to_string();
        }

        if line.contains("(fractured)") {
            flag.fractured = true;
            parsed = parsed.replace("(fractured)", "").trim().to_string();
        }

        if line.contains("(scourge)") {
            flag.scourged = true;
            parsed = parsed.replace("(scourge)", "").trim().to_string();
        }

        // PoE2 markers (all use parentheses, same as PoE1)
        if line.contains("(augmented)") {
            flag.augmented = true;
            parsed = parsed.replace("(augmented)", "").trim().to_string();
            // Augmented also strips % and + characters
            parsed = parsed.replace('%', "").replace('+', "").trim().to_string();
        }

        // PoE2 socketable mods: older clients mark them "(rune)"; the trade site
        // category is now "Augment", so accept "(augment)" too. Note "(augmented)"
        // (handled above) does not contain "(augment)".
        if line.contains("(rune)") {
            flag.rune = true;
            parsed = parsed.replace("(rune)", "").trim().to_string();
        }
        if line.contains("(augment)") {
            flag.rune = true;
            parsed = parsed.replace("(augment)", "").trim().to_string();
        }

        if line.contains("(desecrated)") {
            flag.desecrated = true;
            parsed = parsed.replace("(desecrated)", "").trim().to_string();
        }

        if line.contains("(mutated)") {
            flag.mutated = true;
            parsed = parsed.replace("(mutated)", "").trim().to_string();
        }

        // Veiled mods don't use parenthesized markers — detect by text
        let line_lower = line.to_lowercase();
        if line_lower == "veiled prefix" || line_lower == "veiled suffix" {
            flag.veiled = true;
        }
        // PoE2 unrevealed desecrated mod: a placeholder with no stat. The trade
        // site's filter for it is "Unrevealed" (misc_filters.veiled)
        if line_lower == "desecrated prefix" || line_lower == "desecrated suffix" {
            flag.veiled = true;
            flag.desecrated = true;
        }

        flag.parsed_data = parsed;
        flag
    }

    /// Check if this is an explicit mod (no special markers)
    pub fn is_explicit(&self) -> bool {
        !self.crafted
            && !self.enchant
            && !self.implicit
            && !self.fractured
            && !self.scourged
            && !self.augmented
            && !self.rune
            && !self.desecrated
            && !self.veiled
    }

    /// Get the mod type as a string for display
    pub fn get_type_name(&self) -> &str {
        if self.crafted {
            "Crafted"
        } else if self.enchant {
            "Enchant"
        } else if self.implicit {
            "Implicit"
        } else if self.fractured {
            "Fractured"
        } else if self.scourged {
            "Scourge"
        } else if self.augmented {
            "Augmented"
        } else if self.rune {
            "Rune"
        } else if self.desecrated {
            "Desecrated"
        } else if self.veiled {
            "Veiled"
        } else {
            "Explicit"
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_explicit_mod() {
        let flag = AffixFlag::parse("+40 to maximum Life");
        assert!(flag.is_explicit());
        assert_eq!(flag.parsed_data, "+40 to maximum Life");
    }

    #[test]
    fn test_crafted_mod() {
        let flag = AffixFlag::parse("+30% to Fire Resistance (crafted)");
        assert!(flag.crafted);
        assert!(!flag.is_explicit());
        assert_eq!(flag.parsed_data, "+30% to Fire Resistance");
    }

    #[test]
    fn test_implicit_mod() {
        let flag = AffixFlag::parse("+1 to Level of Socketed Gems (implicit)");
        assert!(flag.implicit);
        assert_eq!(flag.parsed_data, "+1 to Level of Socketed Gems");
    }

    #[test]
    fn test_mutated_mod() {
        let flag = AffixFlag::parse("40% of Lightning Damage Converted to Chaos Damage (mutated)");
        assert!(flag.mutated);
        assert_eq!(flag.parsed_data, "40% of Lightning Damage Converted to Chaos Damage");
    }

    #[test]
    fn test_augmented_removes_symbols() {
        let flag = AffixFlag::parse("+15% increased Movement Speed (augmented)");
        assert!(flag.augmented);
        // Augmented strips % and +
        assert_eq!(flag.parsed_data, "15 increased Movement Speed");
    }
}
