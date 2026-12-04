// Pseudo-stat calculation for items
// Calculates combined stats like Total Life, Total Resistance, Total ES.
//
// These values only PRE-FILL the minimum of GGG's own pseudo filters
// (pseudo.pseudo_total_life etc.) — GGG computes the real totals server-side.
// The rules below were verified against the live trade API (Nov 2026):
//   * Strength → Life: PoE1 = Str × 0.5 (fraction kept: 25 Str → 12.5 Life),
//     PoE2 = Str × 2 (25 Str → 50 Life). Strength is summed across mods first.
//   * "+X to all Attributes" and hybrid "+X to Strength and Dexterity" add X Strength.
//   * Resistances are signed (negative chaos res lowers the total).

use serde::{Deserialize, Serialize};
use super::item_modifier::ItemModifier;
use super::item_flag::ItemFlag;

/// Calculated pseudo-stats for an item
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PseudoStats {
    /// Total maximum life: flat life mods + Strength contribution (game-specific)
    pub total_life: f64,

    /// Fire + Cold + Lightning resistance (pseudo.pseudo_total_elemental_resistance)
    #[serde(default)]
    pub total_elemental_resistance: i32,

    /// Elemental + Chaos resistance (pseudo.pseudo_total_resistance)
    pub total_resistance: i32,

    /// Total flat maximum energy shield (pseudo.pseudo_total_energy_shield)
    pub total_energy_shield: i32,

    /// Indices (into `all_mods`) of the lines that add flat maximum Life.
    /// Strength lines aren't listed: they also add Life, but Strength has a
    /// value of its own. Settings → Search "Life and Resistances: totals"
    /// searches the total instead of these lines.
    #[serde(default)]
    pub life_mods: Vec<usize>,

    /// Indices of the lines that add any resistance (elemental or chaos)
    #[serde(default)]
    pub resistance_mods: Vec<usize>,
}

/// What one mod line adds to the totals
#[derive(Default, PartialEq, Debug)]
struct Contribution {
    life: bool,
    resistance: bool,
}

/// Per-mod contributions (before game-specific Strength conversion)
#[derive(Default)]
struct Totals {
    flat_life: f64,
    strength: f64,
    elemental_res: f64,
    chaos_res: f64,
    energy_shield: f64,
}

impl PseudoStats {
    /// Calculate pseudo-stats from item modifiers.
    /// Returns None for unique items, jewels and unidentified items (fixed mods / not useful),
    /// or when nothing contributes.
    pub fn calculate(flag: &ItemFlag, modifiers: &[ItemModifier], is_poe2: bool) -> Option<Self> {
        if flag.unique || flag.jewel || !flag.identified {
            return None;
        }

        let mut t = Totals::default();
        let mut life_mods = Vec::new();
        let mut resistance_mods = Vec::new();
        for (i, modifier) in modifiers.iter().enumerate() {
            let c = Self::accumulate_mod(&mut t, &modifier.parsed_text, &modifier.values);
            if c.life {
                life_mods.push(i);
            }
            if c.resistance {
                resistance_mods.push(i);
            }
        }

        let life_per_strength = if is_poe2 { 2.0 } else { 0.5 };
        let stats = PseudoStats {
            total_life: t.flat_life + t.strength * life_per_strength,
            total_elemental_resistance: t.elemental_res.round() as i32,
            total_resistance: (t.elemental_res + t.chaos_res).round() as i32,
            total_energy_shield: t.energy_shield.round() as i32,
            life_mods,
            resistance_mods,
        };

        if stats.total_life != 0.0
            || stats.total_elemental_resistance != 0
            || stats.total_resistance != 0
            || stats.total_energy_shield != 0
        {
            Some(stats)
        } else {
            None
        }
    }

    /// Accumulate values from a single mod into the running totals; returns
    /// which totals it added to
    fn accumulate_mod(t: &mut Totals, mod_text: &str, values: &[f64]) -> Contribution {
        let mut c = Contribution::default();
        let m = mod_text.to_lowercase();
        if Self::is_excluded_mod(&m) {
            return c;
        }
        // Signed primary value (the parser keeps the minus sign)
        let v = values.first().copied().unwrap_or(0.0);
        if v == 0.0 {
            return c;
        }
        let is_flat = !m.contains('%') && !m.contains("increased") && !m.contains("reduced");

        // Flat life: "+X to maximum Life"
        if is_flat && m.contains("to maximum life") {
            t.flat_life += v;
            c.life = true;
        }

        // Strength: "+X to Strength", "+X to Strength and Dexterity", "+X to all Attributes"
        if is_flat
            && (m.contains("to strength") || m.contains("and strength") || m.contains("to all attributes"))
        {
            t.strength += v;
        }

        // Energy shield: "+X to maximum Energy Shield"
        if is_flat && m.contains("to maximum energy shield") {
            t.energy_shield += v;
        }

        // Resistances: "+X% to Fire Resistance", "+X% to Fire and Cold Resistances",
        // "+X% to all Elemental Resistances", "+X% to Chaos Resistance"
        if m.contains("resistance")
            && !m.contains("maximum")
            && !m.contains("increased")
            && !m.contains("reduced")
            && !m.contains("penetrat")
        {
            if m.contains("all elemental resistances") {
                t.elemental_res += 3.0 * v;
                c.resistance = true;
            } else if m.contains("all resistances") {
                t.elemental_res += 3.0 * v;
                t.chaos_res += v;
                c.resistance = true;
            } else {
                let elements = ["fire", "cold", "lightning"]
                    .iter()
                    .filter(|e| m.contains(*e))
                    .count() as f64;
                t.elemental_res += elements * v;
                if m.contains("chaos") {
                    t.chaos_res += v;
                }
                c.resistance = elements > 0.0 || m.contains("chaos");
            }
        }
        c
    }

    /// Mods that never count toward the player's pseudo totals
    fn is_excluded_mod(m: &str) -> bool {
        m.contains("% of")
            || m.contains("damage taken")
            || m.contains("leech")
            || m.contains("regenerat")
            || m.contains("on kill")
            || m.contains("on hit")
            || m.contains("per ")          // "+1 to maximum Life per Level", "... per Socket filled"
            || m.contains("minion")        // minion stats aren't the player's
            || m.contains("totem")
            || m.contains("allies")
            || m.contains("companion")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_mod(text: &str, values: Vec<f64>) -> ItemModifier {
        ItemModifier {
            descriptor_unknown: None,
            sanctified_beyond_range: false,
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
        let stats = PseudoStats::calculate(&flag, &mods, false).unwrap();
        assert_eq!(stats.total_life, 80.0);
    }

    #[test]
    fn test_total_life_from_strength() {
        let mods = vec![
            make_mod("+50 to maximum Life", vec![50.0]),
            make_mod("+40 to Strength", vec![40.0]), // 40 str = 20 life
        ];
        let flag = identified_flag();
        let stats = PseudoStats::calculate(&flag, &mods, false).unwrap();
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
        let stats = PseudoStats::calculate(&flag, &mods, false).unwrap();
        assert_eq!(stats.total_resistance, 75); // 30 + 25 + 20
    }

    #[test]
    fn test_total_resistance_all_res() {
        let mods = vec![
            make_mod("+15% to all Elemental Resistances", vec![15.0]),
        ];
        let flag = identified_flag();
        let stats = PseudoStats::calculate(&flag, &mods, false).unwrap();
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
        let stats = PseudoStats::calculate(&flag, &mods, false).unwrap();
        assert_eq!(stats.total_resistance, 65); // 30 + 20 + 15
    }

    #[test]
    fn test_total_energy_shield() {
        let mods = vec![
            make_mod("+50 to maximum Energy Shield", vec![50.0]),
            make_mod("+30 to maximum Energy Shield", vec![30.0]),
        ];
        let flag = identified_flag();
        let stats = PseudoStats::calculate(&flag, &mods, false).unwrap();
        assert_eq!(stats.total_energy_shield, 80);
    }

    #[test]
    fn test_excludes_percent_mods() {
        let mods = vec![
            make_mod("10% increased maximum Life", vec![10.0]),
            make_mod("15% increased Energy Shield", vec![15.0]),
        ];
        let flag = identified_flag();
        let stats = PseudoStats::calculate(&flag, &mods, false);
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
        let stats = PseudoStats::calculate(&flag, &mods, false).unwrap();
        assert_eq!(stats.total_resistance, 30); // Only flat fire res, not maximum mods
    }

    // Strength → Life ratios verified against the live trade API (Nov 2026):
    // 25 Str rings with no life mods match pseudo_total_life == 12.5 (PoE1) / == 50 (PoE2)
    #[test]
    fn test_strength_life_ratio_per_game() {
        let mods = vec![make_mod("+25 to Strength", vec![25.0])];
        let flag = identified_flag();
        assert_eq!(PseudoStats::calculate(&flag, &mods, false).unwrap().total_life, 12.5);
        assert_eq!(PseudoStats::calculate(&flag, &mods, true).unwrap().total_life, 50.0);
    }

    #[test]
    fn test_strength_summed_before_conversion() {
        // 25 + 25 Str = 50 Str → 25 life (per-mod truncation would give 24)
        let mods = vec![
            make_mod("+25 to Strength", vec![25.0]),
            make_mod("+25 to Strength and Dexterity", vec![25.0]),
        ];
        let stats = PseudoStats::calculate(&identified_flag(), &mods, false).unwrap();
        assert_eq!(stats.total_life, 25.0);
    }

    #[test]
    fn test_all_attributes_counts_as_strength() {
        let mods = vec![
            make_mod("+40 to maximum Life", vec![40.0]),
            make_mod("+10 to all Attributes", vec![10.0]),
        ];
        assert_eq!(PseudoStats::calculate(&identified_flag(), &mods, false).unwrap().total_life, 45.0);
        assert_eq!(PseudoStats::calculate(&identified_flag(), &mods, true).unwrap().total_life, 60.0);
    }

    #[test]
    fn test_negative_resistance_subtracts() {
        let mods = vec![
            make_mod("+40% to Fire Resistance", vec![40.0]),
            make_mod("-17% to Chaos Resistance", vec![-17.0]),
        ];
        let stats = PseudoStats::calculate(&identified_flag(), &mods, false).unwrap();
        assert_eq!(stats.total_elemental_resistance, 40);
        assert_eq!(stats.total_resistance, 23);
    }

    #[test]
    fn test_elemental_vs_total_resistance() {
        let mods = vec![
            make_mod("+10% to all Elemental Resistances", vec![10.0]), // 30 ele
            make_mod("+20% to Fire and Cold Resistances", vec![20.0]), // 40 ele
            make_mod("+15% to Chaos Resistance", vec![15.0]),          // 15 chaos
        ];
        let stats = PseudoStats::calculate(&identified_flag(), &mods, false).unwrap();
        assert_eq!(stats.total_elemental_resistance, 70);
        assert_eq!(stats.total_resistance, 85);
    }

    #[test]
    fn test_minion_and_per_level_mods_excluded() {
        let mods = vec![
            make_mod("Minions have +20% to all Elemental Resistances", vec![20.0]),
            make_mod("Minions have +30 to maximum Life", vec![30.0]),
            make_mod("+1 to maximum Life per Level", vec![1.0]),
        ];
        assert!(PseudoStats::calculate(&identified_flag(), &mods, false).is_none());
    }

    #[test]
    fn test_unique_items_return_none() {
        let mods = vec![
            make_mod("+50 to maximum Life", vec![50.0]),
        ];
        let mut flag = identified_flag();
        flag.unique = true;
        let stats = PseudoStats::calculate(&flag, &mods, false);
        assert!(stats.is_none());
    }

    #[test]
    fn test_jewels_return_none() {
        let mods = vec![
            make_mod("+50 to maximum Life", vec![50.0]),
        ];
        let mut flag = identified_flag();
        flag.jewel = true;
        let stats = PseudoStats::calculate(&flag, &mods, false);
        assert!(stats.is_none());
    }

    #[test]
    fn lists_the_lines_that_feed_life_and_resistance_totals() {
        let mods = vec![
            make_mod("+80 to maximum Life", vec![80.0]),            // 0 life
            make_mod("+30 to Strength", vec![30.0]),                // 1 adds life, not listed
            make_mod("+40% to Fire Resistance", vec![40.0]),        // 2 res
            make_mod("+20% to Fire and Cold Resistances", vec![20.0]), // 3 res
            make_mod("-10% to Chaos Resistance", vec![-10.0]),      // 4 res (negative)
            make_mod("10% increased maximum Life", vec![10.0]),     // 5 not flat
            make_mod("+1% to maximum Fire Resistance", vec![1.0]),  // 6 maximum: not a total
            make_mod("+50 to maximum Energy Shield", vec![50.0]),   // 7 ES
        ];
        let stats = PseudoStats::calculate(&identified_flag(), &mods, true).unwrap();
        assert_eq!(stats.life_mods, vec![0]);
        assert_eq!(stats.resistance_mods, vec![2, 3, 4]);
        assert_eq!(stats.total_life, 80.0 + 60.0);
        assert_eq!(stats.total_elemental_resistance, 80);
        assert_eq!(stats.total_resistance, 70);
    }
}
