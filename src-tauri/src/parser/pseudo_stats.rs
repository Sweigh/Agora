// Pseudo-stat calculation for items
// Calculates combined stats like Total Life, Total Resistance, Total ES

use serde::{Deserialize, Serialize};
use super::item_modifier::ItemModifier;
use super::item_flag::ItemFlag;

/// Calculated pseudo-stats for an item
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PseudoStats {
    /// Total maximum life from all sources (life mods + strength/2)
    pub total_life: f64,

    /// Total elemental + chaos resistance
    pub total_resistance: i32,

    /// Total maximum energy shield from flat ES mods
    pub total_energy_shield: i32,
}

impl PseudoStats {
    /// Calculate pseudo-stats from item modifiers
    /// Returns None for unique items and jewels (they have fixed mods, no point searching by pseudo)
    pub fn calculate(flag: &ItemFlag, modifiers: &[ItemModifier]) -> Option<Self> {
        // Skip for unique items, jewels, and unidentified items
        if flag.unique || flag.jewel || !flag.identified {
            return None;
        }

        let mut stats = Self::default();

        for modifier in modifiers {
            stats.accumulate_mod(&modifier.parsed_text, &modifier.values);
        }

        // Only return if we found any pseudo values
        if stats.total_life > 0.0 || stats.total_resistance > 0 || stats.total_energy_shield > 0 {
            Some(stats)
        } else {
            None
        }
    }

    /// Accumulate values from a single mod into pseudo totals
    fn accumulate_mod(&mut self, mod_text: &str, values: &[f64]) {
        let mod_lower = mod_text.to_lowercase();

        // Skip mods that shouldn't contribute to pseudo stats
        if Self::is_excluded_mod(&mod_lower) {
            return;
        }

        // Get the primary value (first numeric value in the mod)
        let primary_value = values.first().copied().unwrap_or(0.0);
        if primary_value == 0.0 {
            return;
        }

        // Life calculation
        if Self::is_life_mod(&mod_lower) {
            if mod_lower.contains("strength") {
                // Strength grants life/2
                self.total_life += (primary_value / 2.0).trunc();
            } else {
                self.total_life += primary_value;
            }
        }

        // Resistance calculation
        let resist_value = Self::calculate_resistance(&mod_lower, primary_value);
        if resist_value > 0 {
            self.total_resistance += resist_value;
        }

        // Energy Shield calculation
        if Self::is_energy_shield_mod(&mod_lower) {
            self.total_energy_shield += primary_value as i32;
        }
    }

    /// Check if mod text relates to life
    fn is_life_mod(mod_lower: &str) -> bool {
        // Must contain "life" or "strength" (for str -> life conversion)
        if !mod_lower.contains("life") && !mod_lower.contains("strength") {
            return false;
        }

        // Exclude percent-based mods (e.g., "10% increased maximum Life")
        if mod_lower.contains("%") || mod_lower.contains("increased") {
            // Exception: strength mods without % are still valid
            if mod_lower.contains("strength") && !mod_lower.contains("%") {
                return true;
            }
            return false;
        }

        // Must be a flat life grant
        // Look for patterns like "+# to maximum life", "+# to life"
        mod_lower.contains("maximum life")
            || mod_lower.contains("to life")
            || mod_lower.contains("strength")
    }

    /// Calculate resistance contribution from a mod
    fn calculate_resistance(mod_lower: &str, value: f64) -> i32 {
        // Must be a resistance mod
        if !mod_lower.contains("resistance") {
            return 0;
        }

        // Exclude percent increased resistance (e.g., "10% increased Fire Resistance")
        // Exclude maximum resistance mods (e.g., "+2% to Maximum Lightning Resistance")
        // Maximum resistance only raises the cap, it doesn't grant actual resistance
        if mod_lower.contains("increased") || mod_lower.contains("maximum") {
            return 0;
        }

        let int_value = value as i32;

        // "All resistances" or "all elemental resistances" = 3x value
        if mod_lower.contains("all resistance") || mod_lower.contains("all elemental") {
            return int_value * 3;
        }

        // Count individual resistances
        let mut total = 0;

        if mod_lower.contains("fire") {
            total += int_value;
        }
        if mod_lower.contains("cold") {
            total += int_value;
        }
        if mod_lower.contains("lightning") {
            total += int_value;
        }
        if mod_lower.contains("chaos") {
            total += int_value;
        }

        total
    }

    /// Check if mod text relates to energy shield
    fn is_energy_shield_mod(mod_lower: &str) -> bool {
        // Must contain "energy shield"
        if !mod_lower.contains("energy shield") {
            return false;
        }

        // Must be flat ES, not percent based
        // Look for patterns like "+# to maximum energy shield"
        (mod_lower.contains("maximum energy shield") || mod_lower.contains("to energy shield"))
            && !mod_lower.contains("%")
            && !mod_lower.contains("increased")
            && !mod_lower.contains("recharge")
    }

    /// Check if this mod should be excluded from pseudo calculations
    fn is_excluded_mod(mod_lower: &str) -> bool {
        // Exclude damage conversion, leech, etc.
        mod_lower.contains("% of")
            || mod_lower.contains("damage taken")
            || mod_lower.contains("leech")
            || mod_lower.contains("regenerate")
            || mod_lower.contains("on kill")
            || mod_lower.contains("on hit")
            || mod_lower.contains("penetrate")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_mod(text: &str, values: Vec<f64>) -> ItemModifier {
        ItemModifier {
            raw_text: text.to_string(),
            parsed_text: text.to_string(),
            affix_flag: super::super::affix_flag::AffixFlag::default(),
            tier_min: None,
            tier_max: None,
            values,
            is_negative: false,
            is_unscalable: false,
            use_exact_value: false,
            mod_kind: super::super::item_modifier::ModKind::Unknown,
            tier: None,
            tier_label: None,
            is_continuation: false,
            is_essence: false,
            ..Default::default()
        }
    }

    /// ItemFlag::default() is unidentified, which calculate() skips — tests need an identified item.
    fn identified_flag() -> ItemFlag {
        ItemFlag { identified: true, ..Default::default() }
    }

    #[test]
    fn test_total_life_flat() {
        let mods = vec![
            make_mod("+50 to maximum Life", vec![50.0]),
            make_mod("+30 to maximum Life", vec![30.0]),
        ];
        let flag = identified_flag();
        let stats = PseudoStats::calculate(&flag, &mods).unwrap();
        assert_eq!(stats.total_life, 80.0);
    }

    #[test]
    fn test_total_life_from_strength() {
        let mods = vec![
            make_mod("+50 to maximum Life", vec![50.0]),
            make_mod("+40 to Strength", vec![40.0]), // 40 str = 20 life
        ];
        let flag = identified_flag();
        let stats = PseudoStats::calculate(&flag, &mods).unwrap();
        assert_eq!(stats.total_life, 70.0); // 50 + 20
    }

    #[test]
    fn test_total_resistance_individual() {
        let mods = vec![
            make_mod("+30% to Fire Resistance", vec![30.0]),
            make_mod("+25% to Cold Resistance", vec![25.0]),
            make_mod("+20% to Lightning Resistance", vec![20.0]),
        ];
        let flag = identified_flag();
        let stats = PseudoStats::calculate(&flag, &mods).unwrap();
        assert_eq!(stats.total_resistance, 75); // 30 + 25 + 20
    }

    #[test]
    fn test_total_resistance_all_res() {
        let mods = vec![
            make_mod("+15% to all Elemental Resistances", vec![15.0]),
        ];
        let flag = identified_flag();
        let stats = PseudoStats::calculate(&flag, &mods).unwrap();
        assert_eq!(stats.total_resistance, 45); // 15 * 3
    }

    #[test]
    fn test_total_resistance_mixed() {
        let mods = vec![
            make_mod("+10% to all Elemental Resistances", vec![10.0]), // 30
            make_mod("+20% to Fire Resistance", vec![20.0]),           // 20
            make_mod("+15% to Chaos Resistance", vec![15.0]),          // 15
        ];
        let flag = identified_flag();
        let stats = PseudoStats::calculate(&flag, &mods).unwrap();
        assert_eq!(stats.total_resistance, 65); // 30 + 20 + 15
    }

    #[test]
    fn test_total_energy_shield() {
        let mods = vec![
            make_mod("+50 to maximum Energy Shield", vec![50.0]),
            make_mod("+30 to maximum Energy Shield", vec![30.0]),
        ];
        let flag = identified_flag();
        let stats = PseudoStats::calculate(&flag, &mods).unwrap();
        assert_eq!(stats.total_energy_shield, 80);
    }

    #[test]
    fn test_excludes_percent_mods() {
        let mods = vec![
            make_mod("10% increased maximum Life", vec![10.0]),
            make_mod("15% increased Energy Shield", vec![15.0]),
        ];
        let flag = identified_flag();
        let stats = PseudoStats::calculate(&flag, &mods);
        assert!(stats.is_none()); // No flat mods, should be None
    }

    #[test]
    fn test_total_resistance_excludes_maximum() {
        let mods = vec![
            make_mod("+30% to Fire Resistance", vec![30.0]),
            make_mod("+2% to Maximum Lightning Resistance", vec![2.0]),
            make_mod("+1% to Maximum Fire Resistance", vec![1.0]),
        ];
        let flag = identified_flag();
        let stats = PseudoStats::calculate(&flag, &mods).unwrap();
        assert_eq!(stats.total_resistance, 30); // Only flat fire res, not maximum mods
    }

    #[test]
    fn test_unique_items_return_none() {
        let mods = vec![
            make_mod("+50 to maximum Life", vec![50.0]),
        ];
        let mut flag = identified_flag();
        flag.unique = true;
        let stats = PseudoStats::calculate(&flag, &mods);
        assert!(stats.is_none());
    }

    #[test]
    fn test_jewels_return_none() {
        let mods = vec![
            make_mod("+50 to maximum Life", vec![50.0]),
        ];
        let mut flag = identified_flag();
        flag.jewel = true;
        let stats = PseudoStats::calculate(&flag, &mods);
        assert!(stats.is_none());
    }
}
