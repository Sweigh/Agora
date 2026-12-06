// Item flag detection - determines item type from clipboard text
// Ports ItemFlag.cs logic

use serde::{Deserialize, Serialize};

/// Item type flags determined from clipboard text
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ItemFlag {
    // Rarity flags (mutually exclusive)
    pub normal: bool,
    pub magic: bool,
    pub rare: bool,
    pub unique: bool,
    pub currency: bool,
    pub gem: bool,
    pub divination_card: bool,

    // Item type flags
    pub identified: bool,
    pub corrupted: bool,
    /// "Twice Corrupted" (PoE2: a second corruption; the item is also `corrupted`)
    pub twice_corrupted: bool,
    /// "Sanctified" (PoE2): values rerolled, can land outside their tier ranges;
    /// the item can't be modified any more
    pub sanctified: bool,
    pub mirrored: bool,
    pub unmodifiable: bool,
    pub split: bool,
    pub synthesised: bool,

    // Misc trade filter flags
    pub foulborn: bool,          // Foulborn prefix (PoE1 unique items)
    pub foreseeing: bool,        // Foreseeing status
    pub fractured: bool,         // Item-level fractured (distinct from per-mod affix_flag.fractured)
    pub veiled: bool,            // Has veiled mods
    pub crafted_mod: bool,       // Has any crafted modifier (set post-parse in item_data.rs)
    pub foil_variant: bool,      // Foil unique variant
    pub transfigured: bool,      // Transfigured gem
    pub crucible: bool,          // Crucible passive tree
    pub scourged: bool,          // Scourge-modified item
    pub vaal_gem: bool,          // Vaal gem (set post-parse in item_data.rs)
    pub alternate_art: bool,     // Alternate art variant
    pub imbued: bool,            // Imbued gem with built-in support (PoE1 3.28+)

    // Equipment category flags
    pub weapon: bool,
    pub armour: bool,
    pub accessory: bool,
    pub jewel: bool,
    pub flask: bool,
    pub charm: bool,         // PoE2 charms (header section is flask-like properties)

    // Special item types
    pub map: bool,           // PoE1 maps
    pub blighted: bool,      // PoE1 "Blighted" map (prefix stripped from type_line)
    pub blight_ravaged: bool, // PoE1 "Blight-ravaged" map (prefix stripped from type_line)
    pub waystones: bool,     // PoE2 waystones
    pub expedition_logbook: bool,
    pub sanctum_relic: bool,
    pub tincture: bool,
    pub corpse: bool,
    pub tablet: bool,        // PoE2 tablets
    pub soul_core: bool,     // PoE2 soul cores
    pub rune: bool,          // PoE2 runes
    pub temple: bool,        // Chronicle of Atzoatl (itemized temple)

    // Influence flags (PoE1)
    pub shaper: bool,
    pub elder: bool,
    pub crusader: bool,
    pub redeemer: bool,
    pub hunter: bool,
    pub warlord: bool,
    pub searing_exarch: bool,
    pub eater_of_worlds: bool,

    // Cluster jewel flags
    pub cluster_jewel: bool,
    pub large_cluster: bool,
    pub medium_cluster: bool,
    pub small_cluster: bool,

    // Heist flags
    pub heist_gear: bool,
    pub heist_cloak: bool,
    pub heist_tool: bool,
    pub heist_brooch: bool,

    // Item class (string for flexibility)
    pub item_class: String,
}

impl ItemFlag {
    /// Parse flags from clipboard text sections
    pub fn parse(clipboard_text: &str, is_poe2: bool) -> Self {
        let mut flag = ItemFlag::default();
        let text = clipboard_text.to_lowercase().replace("\r\n", "\n");

        // Parse header section for class and rarity
        if let Some(header) = clipboard_text.split("--------").next() {
            flag.parse_header(header);
        }

        // Rarity detection from header
        flag.parse_rarity(&text);

        // Status flags
        flag.identified = !text.contains("unidentified");
        // A PoE2 item corrupted twice says "Twice Corrupted" instead of "Corrupted";
        // it is corrupted all the same (it wasn't recognised before Dec 1 2026)
        flag.twice_corrupted = text.contains("\ntwice corrupted\n") || text.ends_with("\ntwice corrupted");
        flag.corrupted = text.contains("\ncorrupted\n") || text.ends_with("\ncorrupted") || flag.twice_corrupted;
        flag.mirrored = text.contains("\nmirrored\n") || text.ends_with("\nmirrored");
        flag.unmodifiable = text.contains("unmodifiable");
        flag.split = text.contains("\nsplit\n") || text.ends_with("\nsplit");
        flag.sanctified = text.contains("\nsanctified\n") || text.ends_with("\nsanctified");
        flag.synthesised = text.contains("synthesised");

        // Additional misc trade filter flags
        flag.foulborn = text.contains("foulborn");  // Appears in item name prefix, not on own line
        // PoE2 shows "Hinekora's Lock" on an item that foresees its next currency
        // result; the trade site calls that state "Foreseeing" (misc_filters.foreseeing)
        flag.foreseeing = text.contains("\nforeseeing\n") || text.ends_with("\nforeseeing")
            || text.contains("\nhinekora's lock\n") || text.ends_with("\nhinekora's lock");
        flag.fractured = text.contains("\nfractured\n") || text.ends_with("\nfractured")
            || text.contains("\nfractured item\n") || text.ends_with("\nfractured item");
        flag.veiled = text.contains("\nveiled ") // "Veiled Prefix" or "Veiled Suffix"
            // PoE2 unrevealed desecrated mods
            || text.contains("\ndesecrated prefix") || text.contains("\ndesecrated suffix");
        flag.foil_variant = text.contains("\nfoil unique");
        flag.transfigured = text.contains("\ntransfigured\n") || text.ends_with("\ntransfigured");
        flag.crucible = text.contains("\ncrucible\n") || text.ends_with("\ncrucible");
        flag.scourged = text.contains("\nscourged\n") || text.ends_with("\nscourged");
        flag.alternate_art = text.contains("\nfoil unique"); // Same detection as foil_variant per C#
        flag.imbued = text.contains("\nimbued\n") || text.ends_with("\nimbued");
        // Note: vaal_gem and crafted_mod are set post-parse in item_data.rs

        // Equipment category detection
        flag.detect_equipment_category(&text, is_poe2);

        // Special item types
        flag.detect_special_types(&text, is_poe2);

        // Exchange-type items (fragments, scarabs, allflames, etc.)
        // Must run AFTER parse_rarity and detect_special_types so we can override Normal -> Currency
        flag.detect_exchange_type();

        // PoE2 lineage support gems trade on the currency exchange (poe.ninja
        // "Lineage Gems"), so they go to the Currency view, not a trade search
        // that finds nothing. Their copy says "Item Class: Support Gems" (the
        // "lineage support gems" class above no longer matches); "Lineage" is
        // only in the tag line: "Support, Lineage, Spell" (user, Dec 5 2026).
        if is_poe2 && flag.gem && has_lineage_tag(&text) {
            flag.currency = true;
        }

        // Influence detection (PoE1 only)
        if !is_poe2 {
            flag.detect_influences(&text);
        }

        flag
    }

    fn parse_header(&mut self, header: &str) {
        // Extract item class from first line
        // Format: "Item Class: <class>" or just "<class>"
        for line in header.lines() {
            let line = line.trim();
            if line.starts_with("Item Class:") {
                self.item_class = line
                    .strip_prefix("Item Class:")
                    .unwrap_or("")
                    .trim()
                    .to_string();
                break;
            } else if line.starts_with("Class:") {
                // PoE2 format
                self.item_class = line
                    .strip_prefix("Class:")
                    .unwrap_or("")
                    .trim()
                    .to_string();
                break;
            }
        }
    }

    fn parse_rarity(&mut self, text: &str) {
        // Check rarity line
        if text.contains("rarity: unique") {
            self.unique = true;
        } else if text.contains("rarity: rare") {
            self.rare = true;
        } else if text.contains("rarity: magic") {
            self.magic = true;
        } else if text.contains("rarity: normal") {
            self.normal = true;
        } else if text.contains("rarity: currency") {
            self.currency = true;
        } else if text.contains("rarity: gem") {
            self.gem = true;
        } else if text.contains("rarity: divination card") {
            self.divination_card = true;
        }
    }

    fn detect_equipment_category(&mut self, text: &str, is_poe2: bool) {
        let class_lower = self.item_class.to_lowercase();

        // Weapons
        let weapon_classes = [
            "bow", "wand", "sceptre", "staff", "dagger", "claw",
            "one hand mace", "two hand mace",
            "one hand sword", "two hand sword",
            "one hand axe", "two hand axe",
            "thrusting one hand sword", "rune dagger",
            "fishing rod", "warstaff",
            // PoE2 weapon types
            "crossbow", "flail", "spear", "quarterstaff", "trap",
            "staves", // Irregular plural: staff→staves, warstaff→warstaves, quarterstaff→quarterstaves
        ];
        for w in &weapon_classes {
            if class_lower.contains(w) {
                self.weapon = true;
                break;
            }
        }

        // Armour
        let armour_classes = [
            "helmet", "body armour", "gloves", "boots", "shield",
            "buckler", "focus", // PoE2 offhands
            "focii", // PoE2 irregular plural of focus
            "foci",  // PoE2 clipboard item class is "Foci" ("foci" does not contain "focus")
        ];
        for a in &armour_classes {
            if class_lower.contains(a) {
                self.armour = true;
                break;
            }
        }

        // Accessories
        let accessory_classes = ["ring", "amulet", "belt"];
        for a in &accessory_classes {
            if class_lower.contains(a) {
                self.accessory = true;
                break;
            }
        }

        // Jewels
        if class_lower.contains("jewel") {
            self.jewel = true;

            // Cluster jewel detection
            if text.contains("cluster jewel") {
                self.cluster_jewel = true;
                if text.contains("large cluster") {
                    self.large_cluster = true;
                } else if text.contains("medium cluster") {
                    self.medium_cluster = true;
                } else if text.contains("small cluster") {
                    self.small_cluster = true;
                }
            }
        }

        // Flasks
        if class_lower.contains("flask") {
            self.flask = true;
        }

        // Charms (PoE2 "Charms"; PoE1 has no Charm item class). Not a flask, but the
        // first section after the header holds flask-like properties
        // ("Lasts 4 Seconds", "Consumes 20 of 40 Charges on use").
        if class_lower.contains("charm") {
            self.charm = true;
        }

        // PoE2 specific
        if is_poe2 {
            if class_lower.contains("rune") {
                self.rune = true;
            }
            if class_lower.contains("soul core") {
                self.soul_core = true;
            }
        }
    }

    fn detect_special_types(&mut self, text: &str, is_poe2: bool) {
        let class_lower = self.item_class.to_lowercase();

        // Chronicle of Atzoatl (itemized temple) — must be before map detection
        // since "misc map items" contains "map" substring
        if class_lower == "misc map items" && self.currency {
            self.temple = true;
        }

        // Maps / Waystones
        if is_poe2 {
            // By item class only. The text fallback (no class line) looks at the
            // header block, never the mods: a Precursor Tablet's mod "#% increased
            // Quantity of Waystones found in Map" made it a waystone (Dec 2 2026),
            // and its mods were recorded as new waystone mods.
            let header = text.split("--------").next().unwrap_or("");
            if class_lower.contains("tablet") {
                self.tablet = true;
            } else if class_lower.contains("waystone") || (class_lower.is_empty() && header.contains("waystone")) {
                self.waystones = true;
            }
        } else {
            if !self.temple && (class_lower.contains("map") || text.contains("map tier:")) {
                self.map = true;
            }
        }

        // Expedition Logbook
        if class_lower.contains("logbook") || text.contains("expedition logbook") {
            self.expedition_logbook = true;
        }

        // Sanctum Relic
        if class_lower.contains("relic") && text.contains("sanctum") {
            self.sanctum_relic = true;
        }

        // Tincture (PoE1 Settlers)
        if class_lower.contains("tincture") {
            self.tincture = true;
        }

        // Corpse (Necropolis)
        if class_lower.contains("corpse") {
            self.corpse = true;
        }

        // Heist gear
        if class_lower.contains("heist") {
            self.heist_gear = true;
            if class_lower.contains("cloak") {
                self.heist_cloak = true;
            } else if class_lower.contains("tool") {
                self.heist_tool = true;
            } else if class_lower.contains("brooch") {
                self.heist_brooch = true;
            }
        }
    }

    /// Detect exchange-type items that should be routed to the bulk exchange endpoint.
    /// These items may have Rarity: Normal in the clipboard but are currency-like items
    /// (Fragments, Scarabs, Allflames, Essences, etc.) that belong on the exchange endpoint.
    fn detect_exchange_type(&mut self) {
        // Skip if already detected as currency (Rarity: Currency)
        if self.currency {
            return;
        }

        let class_lower = self.item_class.to_lowercase();

        // Known exchange-type item classes (exact match)
        let exchange_classes: &[&str] = &[
            // Core exchange types
            "map fragments",
            "scarabs",
            "allflames",
            "essences",
            "catalysts",
            "incubators",
            "oils",
            "delirium orbs",
            "scouting reports",
            "tattoos",
            "omens",
            "runegrafts",
            "captured beasts",
            // PoE2-specific
            "idols",
            "uncut gems",
            "lineage support gems",
        ];

        for ec in exchange_classes {
            if class_lower == *ec {
                self.currency = true;
                self.normal = false;
                return;
            }
        }

        // PoE2 league-specific currency classes end with " currency"
        // e.g., "Incursion Currency", "Expedition Currency", "Ritual Currency"
        // but NOT "Stackable Currency" which already has Rarity: Currency
        if class_lower.ends_with(" currency") && class_lower != "stackable currency" {
            self.currency = true;
            self.normal = false;
            return;
        }

        // Runes and Soul Cores (already have their own flags) are also exchange items
        if self.rune || self.soul_core {
            self.currency = true;
            self.normal = false;
        }
    }

    fn detect_influences(&mut self, text: &str) {
        // Influence markers appear as "Shaper Item", "Elder Item", etc.
        self.shaper = text.contains("shaper item");
        self.elder = text.contains("elder item");
        self.crusader = text.contains("crusader item");
        self.redeemer = text.contains("redeemer item");
        self.hunter = text.contains("hunter item");
        self.warlord = text.contains("warlord item");
        self.searing_exarch = text.contains("searing exarch item");
        self.eater_of_worlds = text.contains("eater of worlds item");
    }

    /// Check if item has any influence
    #[allow(dead_code)]
    pub fn has_influence(&self) -> bool {
        self.shaper
            || self.elder
            || self.crusader
            || self.redeemer
            || self.hunter
            || self.warlord
            || self.searing_exarch
            || self.eater_of_worlds
    }

    /// Get the rarity as a string for display
    pub fn get_rarity_name(&self) -> &str {
        if self.unique {
            "Unique"
        } else if self.rare {
            "Rare"
        } else if self.magic {
            "Magic"
        } else if self.normal {
            "Normal"
        } else if self.currency {
            "Currency"
        } else if self.gem {
            "Gem"
        } else if self.divination_card {
            "Divination Card"
        } else {
            "Unknown"
        }
    }

    /// Check if this is a searchable equipment item
    #[allow(dead_code)]
    pub fn is_equipment(&self) -> bool {
        self.weapon || self.armour || self.accessory || self.jewel || self.flask
    }

    /// Check if this is a map-type item (map or waystone)
    #[allow(dead_code)]
    pub fn is_map_type(&self) -> bool {
        self.map || self.waystones
    }
}

/// The gem's tag line ("support, lineage, spell": lowercased) names Lineage.
/// Only a comma-separated list of short words counts, so the word "lineage" in
/// a description or lore can't trigger it.
fn has_lineage_tag(text: &str) -> bool {
    text.lines().any(|line| {
        let line = line.trim();
        line.contains(',')
            && line.chars().all(|c| c.is_ascii_alphabetic() || c == ',' || c == ' ')
            && line.split(',').map(str::trim).any(|t| t == "lineage")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn poe2_lineage_support_gems_are_exchange_items() {
        // The user's copy (Dec 5 2026): a trade search found nothing
        let clipboard = r#"Item Class: Support Gems
Rarity: Gem
Oisín's Oath
--------
Support, Lineage, Spell
Category: Mana Leech
--------
Support Requirements: +5 Int
--------
Supports Skills which Hit enemies, causing their Mana Leech to recover based on Elemental damage instead of Physical damage.
--------
Mana Leech from Supported Skills recovers based on Elemental Damage Types instead of Physical Damage
--------
The first Warden of Eaves swore to patrol the border twixt the worlds forevermore, so that the tragedy of Gruthkul's stampede would never recur. In time, his vigil on the edge began to... change him.
--------
Place into a Skill's Support Gem socket in the Skills Panel to apply its effects to that Skill. You cannot have multiple Support Gems of the same Category socketed within one Skill."#;
        let flag = ItemFlag::parse(clipboard, true);
        assert!(flag.gem && flag.currency, "a lineage support gem goes to the Currency view");
        // The Currency view finds it by name (poe.ninja's "Oisín's Oath")
        let item = crate::parser::ItemData::parse(clipboard, true);
        assert_eq!(item.type_line, "Oisín's Oath");
        // A plain support gem stays a gem (not exchange-traded)
        let plain = clipboard.replace("Support, Lineage, Spell", "Support, Spell");
        assert!(!ItemFlag::parse(&plain, true).currency);
        // "lineage" in prose doesn't count
        let prose = plain.replace("In time, his vigil", "His lineage, in time, his vigil");
        assert!(!ItemFlag::parse(&prose, true).currency);
        // PoE1 has no lineage gems
        assert!(!ItemFlag::parse(clipboard, false).currency);
    }

    #[test]
    fn test_rare_item() {
        let clipboard = r#"Item Class: Body Armours
Rarity: Rare
Doom Twine
Heavy Belt
--------
+40 to maximum Life
--------
Corrupted"#;
        let flag = ItemFlag::parse(clipboard, false);
        assert!(flag.rare);
        assert!(flag.corrupted);
        // Items without "Unidentified" marker are identified by default
        assert!(flag.identified);
    }

    #[test]
    fn test_unique_item() {
        let clipboard = r#"Item Class: Belts
Rarity: Unique
Headhunter
Leather Belt
--------
Identified"#;
        let flag = ItemFlag::parse(clipboard, false);
        assert!(flag.unique);
        assert!(flag.identified);
        assert_eq!(flag.item_class, "Belts");
    }

    #[test]
    fn test_waystone_poe2() {
        let clipboard = r#"Item Class: Waystones
Rarity: Rare
Vaal Waystone
--------
Waystone Tier: 10"#;
        let flag = ItemFlag::parse(clipboard, true);
        assert!(flag.waystones);
        assert!(flag.rare);
    }

    #[test]
    fn test_influenced_item() {
        let clipboard = r#"Item Class: Boots
Rarity: Rare
Storm Stride
Sorcerer Boots
--------
Shaper Item"#;
        let flag = ItemFlag::parse(clipboard, false);
        assert!(flag.shaper);
        assert!(flag.has_influence());
    }

    #[test]
    fn test_foulborn_item() {
        let clipboard = r#"Item Class: Rings
Rarity: Unique
Foulborn Berek's Respite
Two-Stone Ring
--------
+16% to Fire and Lightning Resistances (implicit)
--------
Adds 25 to 43 Fire Damage to Spells and Attacks
--------
Corrupted"#;
        let flag = ItemFlag::parse(clipboard, false);
        assert!(flag.foulborn);
        assert!(flag.unique);
        assert!(flag.corrupted);
    }

    #[test]
    fn test_fractured_item() {
        let clipboard = r#"Item Class: Body Armours
Rarity: Rare
Doom Wrap
Astral Plate
--------
+80 to maximum Life (fractured)
--------
Fractured"#;
        let flag = ItemFlag::parse(clipboard, false);
        assert!(flag.fractured);
        assert!(flag.rare);
    }

    #[test]
    fn test_foil_variant() {
        let clipboard = r#"Item Class: Belts
Rarity: Unique
Headhunter
Leather Belt
--------
+40 to maximum Life
--------
Foil Unique"#;
        let flag = ItemFlag::parse(clipboard, false);
        assert!(flag.foil_variant);
        assert!(flag.alternate_art);
    }

    #[test]
    fn test_scourged_item() {
        let clipboard = r#"Item Class: Body Armours
Rarity: Rare
Doom Wrap
Astral Plate
--------
+80 to maximum Life
--------
Scourged"#;
        let flag = ItemFlag::parse(clipboard, false);
        assert!(flag.scourged);
    }

    #[test]
    fn test_veiled_item() {
        let clipboard = r#"Item Class: Body Armours
Rarity: Rare
Doom Wrap
Astral Plate
--------
Veiled Prefix
--------
+80 to maximum Life"#;
        let flag = ItemFlag::parse(clipboard, false);
        assert!(flag.veiled);
    }

    #[test]
    fn test_crucible_item() {
        let clipboard = r#"Item Class: One Hand Swords
Rarity: Rare
Doom Edge
Jewelled Foil
--------
+40 to maximum Life
--------
Crucible"#;
        let flag = ItemFlag::parse(clipboard, false);
        assert!(flag.crucible);
    }

    #[test]
    fn test_foreseeing_item() {
        let clipboard = r#"Item Class: Body Armours
Rarity: Rare
Doom Wrap
Astral Plate
--------
+80 to maximum Life
--------
Foreseeing"#;
        let flag = ItemFlag::parse(clipboard, false);
        assert!(flag.foreseeing);
    }

    #[test]
    fn test_transfigured_gem() {
        let clipboard = r#"Item Class: Gems
Rarity: Gem
Spark of Nova
--------
Level: 20
--------
Transfigured"#;
        let flag = ItemFlag::parse(clipboard, false);
        assert!(flag.transfigured);
        assert!(flag.gem);
    }

    // Exchange-type item detection tests

    #[test]
    fn test_fragment_detected_as_currency() {
        let clipboard = "Item Class: Map Fragments\nRarity: Normal\nSimulacrum Splinter\n--------\nStack Size: 1/300";
        let flag = ItemFlag::parse(clipboard, false);
        assert!(flag.currency, "Fragments should be detected as currency");
        assert!(!flag.normal, "Fragments should not remain Normal");
    }

    #[test]
    fn test_scarab_detected_as_currency() {
        let clipboard = "Item Class: Scarabs\nRarity: Normal\nScarab of Monstrous Lineage\n--------\nStack Size: 1/20";
        let flag = ItemFlag::parse(clipboard, false);
        assert!(flag.currency, "Scarabs should be detected as currency");
        assert!(!flag.normal, "Scarabs should not remain Normal");
    }

    #[test]
    fn test_allflame_detected_as_currency() {
        let clipboard = "Item Class: Allflames\nRarity: Normal\nAllflame Ember of Esh\n--------\nStack Size: 1/10";
        let flag = ItemFlag::parse(clipboard, false);
        assert!(flag.currency, "Allflames should be detected as currency");
        assert!(!flag.normal, "Allflames should not remain Normal");
    }

    #[test]
    fn test_essence_detected_as_currency() {
        let clipboard = "Item Class: Essences\nRarity: Normal\nDeafening Essence of Contempt\n--------\nStack Size: 1/9";
        let flag = ItemFlag::parse(clipboard, false);
        assert!(flag.currency, "Essences should be detected as currency");
    }

    #[test]
    fn test_poe2_league_currency() {
        let clipboard = "Class: Incursion Currency\nRarity: Normal\nStone of Passage\n--------\nStack Size: 1/10";
        let flag = ItemFlag::parse(clipboard, true);
        assert!(flag.currency, "PoE2 league currency should be detected as currency");
        assert!(!flag.normal);
    }

    #[test]
    fn test_poe2_rune_is_exchange_item() {
        let clipboard = "Class: Runes\nRarity: Normal\nRune of Rebirth\n--------\nStack Size: 1/10";
        let flag = ItemFlag::parse(clipboard, true);
        assert!(flag.rune, "Should be detected as rune");
        assert!(flag.currency, "Runes should also be detected as currency for exchange routing");
    }

    #[test]
    fn test_poe2_soul_core_is_exchange_item() {
        let clipboard = "Class: Soul Cores\nRarity: Normal\nSoul Core of Azmeri\n--------\nStack Size: 1/10";
        let flag = ItemFlag::parse(clipboard, true);
        assert!(flag.soul_core, "Should be detected as soul core");
        assert!(flag.currency, "Soul cores should also be detected as currency for exchange routing");
    }

    #[test]
    fn test_regular_currency_still_works() {
        let clipboard = "Item Class: Stackable Currency\nRarity: Currency\nChaos Orb\n--------\nStack Size: 1/10";
        let flag = ItemFlag::parse(clipboard, false);
        assert!(flag.currency, "Regular currency should still work");
    }

    #[test]
    fn test_equipment_not_affected() {
        let clipboard = "Item Class: Body Armours\nRarity: Rare\nDoom Wrap\nAstral Plate\n--------\n+80 to maximum Life";
        let flag = ItemFlag::parse(clipboard, false);
        assert!(!flag.currency, "Equipment should not be detected as currency");
        assert!(flag.rare);
        assert!(flag.armour);
    }

    #[test]
    fn test_gem_not_affected() {
        let clipboard = "Item Class: Gems\nRarity: Gem\nSpark\n--------\nLevel: 20";
        let flag = ItemFlag::parse(clipboard, false);
        assert!(!flag.currency, "Gems should not be detected as currency");
        assert!(flag.gem);
    }
}
