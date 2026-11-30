// Shared fuzzy mod text matching logic.
//
// Used by both area_mod_service.rs (to match RePoE text → filter DB)
// and config_service.rs (to match clipboard text → stored tier text).
//
// All inputs must be pre-normalized: numbers replaced with #, lowercased.

/// Boolean → Percentage patterns.
/// RePoE says "monsters maim on hit" but filter DB says "monsters have #% chance to maim on hit".
static BOOLEAN_TO_PCT: &[(&str, &str)] = &[
    ("monsters maim on hit with attacks", "monsters have #% chance to maim on hit with attacks"),
    ("monsters blind on hit", "monsters have #% chance to blind on hit"),
    ("monsters hinder on hit with spells", "monsters have #% chance to hinder on hit with spells"),
    ("monsters gain a frenzy charge on hit", "monsters have #% chance to gain a frenzy charge on hit"),
    ("monsters gain a power charge on hit", "monsters have #% chance to gain a power charge on hit"),
    ("monsters gain an endurance charge on hit", "monsters have #% chance to gain an endurance charge on hit"),
    ("monsters gain an endurance charge when hit", "monsters have a #% chance to gain an endurance charge when hit"),
    ("monsters' attacks impale on hit", "monsters' attacks have #% chance to impale on hit"),
    ("monsters steal power, frenzy and endurance charges on hit", "monsters have #% chance to steal power, frenzy and endurance charges on hit"),
    ("monsters ignite, freeze and shock on hit", "monsters have a #% chance to ignite, freeze and shock on hit"),
    ("monsters inflict withered for # seconds on hit", "monsters have #% chance to inflict withered for # seconds on hit"),
    ("rare monsters have volatile cores", "rare monsters have #% chance to have a volatile core"),
    ("players are targeted by a meteor when they use a flask", "players have #% chance to be targeted by a meteor when they use a flask"),
    ("monsters' projectiles can chain when colliding with terrain", "monsters' projectiles have #% chance to be able to chain when colliding with terrain"),
];

/// Plural → singular fixes for specific words that differ between RePoE and filter DB.
static PLURAL_FIXES: &[(&str, &str)] = &[
    ("grasping vines", "grasping vine"),
    ("rogue exiles", "rogue exile"),
    ("additional modifiers", "additional modifier"),
    ("# fewer mine", "up to # fewer mines"),
    ("# fewer trap", "up to # fewer traps"),
];

/// Full text rewrites where RePoE and filter DB use entirely different wording.
static TEXT_REWRITES: &[(&str, &str)] = &[
    ("players have #% to amount of suppressed spell damage prevented", "players prevent #% of suppressed spell damage"),
];

/// Generate fuzzy matching variants for a normalized mod line.
/// Input must already be normalized (numbers→#, lowercase).
/// Returns the original text plus any variant transformations.
/// Variants are bidirectional so matching works regardless of which direction
/// the lookup goes (clipboard→stored or stored→clipboard).
pub fn generate_match_variants(normalized: &str) -> Vec<String> {
    let mut variants = vec![normalized.to_string()];

    // Boolean ↔ Percentage
    for (boolean_form, pct_form) in BOOLEAN_TO_PCT {
        if normalized == *boolean_form {
            variants.push(pct_form.to_string());
        } else if normalized == *pct_form {
            variants.push(boolean_form.to_string());
        }
    }

    // reduced ↔ increased
    if normalized.contains(" reduced ") {
        variants.push(normalized.replace(" reduced ", " increased "));
    } else if normalized.contains(" increased ") {
        variants.push(normalized.replace(" increased ", " reduced "));
    }

    // less ↔ more
    if normalized.contains(" less ") {
        variants.push(normalized.replace(" less ", " more "));
    } else if normalized.contains(" more ") {
        variants.push(normalized.replace(" more ", " less "));
    }

    // Plural ↔ singular
    for (plural, singular) in PLURAL_FIXES {
        if normalized.contains(plural) {
            variants.push(normalized.replace(plural, singular));
        } else if normalized.contains(singular) {
            variants.push(normalized.replace(singular, plural));
        }
    }

    // Full text rewrites (bidirectional)
    for (repoe_form, filter_form) in TEXT_REWRITES {
        if normalized == *repoe_form {
            variants.push(filter_form.to_string());
        } else if normalized == *filter_form {
            variants.push(repoe_form.to_string());
        }
    }

    variants
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_boolean_to_percentage() {
        let variants = generate_match_variants("monsters maim on hit with attacks");
        assert!(variants.contains(&"monsters have #% chance to maim on hit with attacks".to_string()));
    }

    #[test]
    fn test_percentage_to_boolean() {
        let variants = generate_match_variants("monsters have #% chance to maim on hit with attacks");
        assert!(variants.contains(&"monsters maim on hit with attacks".to_string()));
    }

    #[test]
    fn test_reduced_increased() {
        let variants = generate_match_variants("#% reduced attribute requirements");
        assert!(variants.contains(&"#% increased attribute requirements".to_string()));
    }

    #[test]
    fn test_increased_reduced() {
        let variants = generate_match_variants("#% increased attribute requirements");
        assert!(variants.contains(&"#% reduced attribute requirements".to_string()));
    }

    #[test]
    fn test_less_more() {
        let variants = generate_match_variants("#% less defences");
        assert!(variants.contains(&"#% more defences".to_string()));
    }

    #[test]
    fn test_plural_singular() {
        let variants = generate_match_variants("# grasping vines");
        assert!(variants.contains(&"# grasping vine".to_string()));
    }

    #[test]
    fn test_singular_plural() {
        let variants = generate_match_variants("# grasping vine");
        assert!(variants.contains(&"# grasping vines".to_string()));
    }

    #[test]
    fn test_no_variants_for_normal_text() {
        // Text with no antonyms/plurals/boolean forms produces only itself
        let variants = generate_match_variants("# to maximum life");
        assert_eq!(variants, vec!["# to maximum life".to_string()]);
    }

    #[test]
    fn test_increased_gets_reduced_variant() {
        let variants = generate_match_variants("#% increased monster damage");
        assert_eq!(variants[0], "#% increased monster damage");
        assert!(variants.contains(&"#% reduced monster damage".to_string()));
    }
}
