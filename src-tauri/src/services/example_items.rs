//! Example items for the guides (Help → Guides, Getting Started).
//!
//! A new user may not have the game open when the guide asks for a first price
//! check, so the guide offers an example item instead: an advanced copy
//! (Ctrl+Alt+C) of a plain rare ring per game, parsed exactly like a real copy.
//! Life and resistances, so a search finds plenty of listings in any league.
//! Tier names and ranges follow real copies (the PoE2 one is based on the
//! ring in `item_data.rs`' `poe2_twice_corrupted_ring` test).
//!
//! Searching with one is a real trade search (one search of the rate limit):
//! the user starts it, as with any item.

/// PoE1: a rare Two-Stone Ring
pub const POE1_RING: &str = "Item Class: Rings
Rarity: Rare
Storm Loop
Two-Stone Ring
--------
Requirements:
Level: 56
--------
Item Level: 84
--------
{ Implicit Modifier \u{2014} Elemental, Fire, Cold, Resistance }
+14(12-16)% to Fire and Cold Resistances (implicit)
--------
{ Prefix Modifier \"Stout\" (Tier: 3) \u{2014} Life }
+55(50-59) to maximum Life
{ Prefix Modifier \"Gentian\" (Tier: 4) \u{2014} Mana }
+52(50-54) to maximum Mana
{ Suffix Modifier \"of the Volcano\" (Tier: 3) \u{2014} Elemental, Fire, Resistance }
+38(36-41)% to Fire Resistance
{ Suffix Modifier \"of the Tempest\" (Tier: 4) \u{2014} Elemental, Lightning, Resistance }
+32(30-35)% to Lightning Resistance
{ Suffix Modifier \"of the Panther\" (Tier: 4) \u{2014} Attribute }
+30(28-32) to Dexterity";

/// PoE2: a rare Ruby Ring
pub const POE2_RING: &str = "Item Class: Rings
Rarity: Rare
Storm Loop
Ruby Ring
--------
Requires: Level 44
--------
Item Level: 81
--------
{ Implicit Modifier \u{2014} Elemental, Fire, Resistance }
+25(20-30)% to Fire Resistance (implicit)
--------
{ Prefix Modifier \"Sanguine\" (Tier: 6) \u{2014} Life }
+39(30-39) to maximum Life
{ Prefix Modifier \"Cerulean\" (Tier: 8) \u{2014} Mana }
+62(55-64) to maximum Mana
{ Suffix Modifier \"of the Kiln\" (Tier: 5) \u{2014} Elemental, Fire, Resistance }
+22(21-25)% to Fire Resistance
{ Suffix Modifier \"of the Seal\" (Tier: 8) \u{2014} Elemental, Cold, Resistance }
+9(6-10)% to Cold Resistance
{ Suffix Modifier \"of Euphoria\" (Tier: 2) \u{2014} Mana }
57(50-59)% increased Mana Regeneration Rate";

/// The example item's copied text for a game
pub fn clipboard(is_poe2: bool) -> &'static str {
    if is_poe2 { POE2_RING } else { POE1_RING }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::ItemData;

    #[test]
    fn example_items_parse_as_rare_rings_with_their_mods() {
        for is_poe2 in [false, true] {
            let item = ItemData::parse(clipboard(is_poe2), is_poe2);
            assert!(item.is_valid(), "poe2={is_poe2}");
            assert!(item.flag.rare, "poe2={is_poe2}");
            assert_eq!(item.item_class, "Rings");
            let texts: Vec<&str> = item.all_mods.iter().map(|m| m.raw_text.as_str()).collect();
            assert_eq!(item.all_mods.len(), 6, "poe2={is_poe2}: {texts:?}");
            let implicit = item.all_mods.iter().filter(|m| m.affix_flag.implicit).count();
            assert_eq!(implicit, 1, "poe2={is_poe2}: {texts:?}");
            assert!(texts.iter().any(|t| t.contains("to maximum Life")));
            assert!(!item.flag.corrupted);
        }
    }
}
