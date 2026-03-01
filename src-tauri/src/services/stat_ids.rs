// Stat ID constants for PoE1 and PoE2 trade API filter matching.
// Ported from C# Strings.Stat and Strings.StatPoe2 in Agora.Library.
//
// These constants are used by switch_poe1_entry_id() and switch_poe2_entry_id()
// to perform context-dependent stat ID swapping (local vs global, unique-specific, etc.)

/// PoE1 stat ID constants
pub mod poe1 {
    // === Local vs Global Defense Stats ===
    pub const ACCURACY: &str = "explicit.stat_803737631";
    pub const ACCURACY_LOCAL: &str = "explicit.stat_691932474";
    pub const ARMOR: &str = "explicit.stat_809229260";
    pub const ARMOR_LOCAL: &str = "explicit.stat_3484657501";
    pub const ES: &str = "explicit.stat_3489782002";
    pub const ES_LOCAL: &str = "explicit.stat_4052037485";
    pub const EVA: &str = "explicit.stat_2144192055";
    pub const EVA_LOCAL: &str = "explicit.stat_53045048";

    // === Hit/Blind ===
    pub const HIT_BLIND1: &str = "explicit.stat_3503466234";
    pub const HIT_BLIND2: &str = "explicit.stat_3565956680";

    // === Ignite Immunity ===
    pub const IMMUNITY_IGNITE1: &str = "explicit.stat_2361218755";
    pub const IMMUNITY_IGNITE2: &str = "explicit.stat_2695527599";

    // === Historical ID Replacements ===
    pub const TRIGGER_ASSASSIN_OLD: &str = "explicit.stat_3382957283";
    pub const TRIGGER_ASSASSIN_NEW: &str = "explicit.stat_3924520095";
    pub const INC_MANA_RESERVE_EFF_OLD: &str = "explicit.stat_1269219558";
    pub const INC_MANA_RESERVE_EFF_NEW: &str = "explicit.stat_4237190083";
    pub const SUPPRESS_OLD: &str = "explicit.stat_492027537";
    pub const SUPPRESS_NEW: &str = "explicit.stat_3680664274";
    pub const CRIT_FLASK_CHARGE_OLD: &str = "explicit.stat_2858921304";
    pub const CRIT_FLASK_CHARGE_NEW: &str = "explicit.stat_3738001379";
    pub const PRECISION_EFFICIENCY_OLD: &str = "explicit.stat_1291925008";
    pub const PRECISION_EFFICIENCY_NEW: &str = "explicit.stat_3859865977";

    // === Block Attack/Spell (Jewel variants) ===
    pub const BLOCK_ATTACK1: &str = "explicit.stat_2530372417";
    pub const BLOCK_ATTACK2: &str = "explicit.stat_1702195217";
    pub const BLOCK_SPELL1: &str = "explicit.stat_561307714";
    pub const BLOCK_SPELL2: &str = "explicit.stat_19803471";

    // === Cooldown Recovery (Tincture) ===
    pub const COOLDOWN_RECOVERY1: &str = "explicit.stat_2891184298";
    pub const COOLDOWN_RECOVERY2: &str = "explicit.stat_2624526373";

    // === Critical Strike Against (Jewel) ===
    pub const INC_CRIT_AGAINST1: &str = "explicit.stat_165218607";
    pub const INC_CRIT_AGAINST2: &str = "explicit.stat_4270096386";

    // === Tincture-Specific Stat Pairs ===
    pub const PENE_FIRE: &str = "explicit.stat_2653955271";
    pub const PENE_FIRE_TINCTURE: &str = "explicit.stat_1123291426";
    pub const PENE_COLD: &str = "explicit.stat_3417711605";
    pub const PENE_COLD_TINCTURE: &str = "explicit.stat_1211769158";
    pub const PENE_LIGHT: &str = "explicit.stat_818778753";
    pub const PENE_LIGHT_TINCTURE: &str = "explicit.stat_3301510262";
    pub const MANA_PER_KILL: &str = "explicit.stat_1368271171";
    pub const MANA_PER_KILL_TINCTURE: &str = "explicit.stat_782259898";
    pub const AOE_KILL: &str = "explicit.stat_3481736410";
    pub const AOE_KILL_TINCTURE: &str = "explicit.stat_923608573";
    pub const CRIT_FULL_LIFE: &str = "explicit.stat_2355615476";
    pub const CRIT_FULL_LIFE_TINCTURE: &str = "explicit.stat_3735443206";
    pub const PHASING_KILL: &str = "explicit.stat_2918708827";
    pub const PHASING_KILL_TINCTURE: &str = "explicit.stat_3669845133";
    pub const CONC_GROUND: &str = "explicit.stat_3135669941";
    pub const CONC_GROUND_TINCTURE: &str = "explicit.stat_4278270018";
    pub const STRIKE_RANGE: &str = "explicit.stat_350598685";
    pub const STRIKE_RANGE_TINCTURE: &str = "explicit.stat_1521819756";

    // === Charm-Specific ===
    pub const STR_INT: &str = "explicit.stat_1535626285";
    pub const STR_INT_CHARM: &str = "explicit.stat_2543977012";

    // === Block Damage (Jewel/Charm) ===
    pub const BLOCK_DMG: &str = "explicit.stat_2530372417";
    pub const BLOCK_DMG_JEW_CHARM: &str = "explicit.stat_1702195217";

    // === Onslaught (Multi-variant) ===
    pub const ONSLAUGHT: &str = "explicit.stat_3023957681";
    pub const ONSLAUGHT_WEAPON_CHARM: &str = "explicit.stat_665823128";
    pub const ONSLAUGHT_AMULET: &str = "explicit.stat_2453026567";

    // === Unique-Specific ===
    pub const REDUCE_ELE: &str = "explicit.stat_3859593448";
    pub const REDUCE_ELE_GORGON: &str = "explicit.stat_983989924";
    pub const SHOCK_SPREAD: &str = "explicit.stat_424549222";
    pub const SHOCK_SPREAD_ESH: &str = "explicit.stat_1640259660";
    pub const ZOMBIE: &str = "explicit.indexable_skill_16";
    pub const ZOMBIE_BONES: &str = "explicit.stat_2739830820";
    pub const SPECTRE: &str = "explicit.indexable_skill_29";
    pub const SPECTRE_BONES: &str = "explicit.stat_3235814433";
    pub const FLASK_INC_RARITY1: &str = "explicit.stat_1740200922";
    pub const FLASK_INC_RARITY2: &str = "explicit.stat_3251705960";
    pub const POISON_MORE_DMG1: &str = "explicit.stat_2523146878";
    pub const POISON_MORE_DMG2: &str = "explicit.stat_768124628";
    pub const FIRE_TAKEN_OLD: &str = "explicit.stat_1029319062";
    pub const FIRE_TAKEN_NEW: &str = "explicit.stat_3205239847";
    pub const PURITY_ICE1: &str = "explicit.stat_151975117";
    pub const PURITY_ICE2: &str = "explicit.stat_4193390599";
    pub const PURITY_FIRE1: &str = "explicit.stat_3716281760";
    pub const PURITY_FIRE2: &str = "explicit.stat_3970432307";
    pub const PURITY_LIGHTNING1: &str = "explicit.stat_1141249906";
    pub const PURITY_LIGHTNING2: &str = "explicit.stat_3822878124";
    pub const CURSE_VULNERABILITY: &str = "explicit.stat_3967845372";
    pub const CURSE_VULNERABILITY_CHANCE: &str = "explicit.stat_2213584313";
    pub const RAMPAGE: &str = "explicit.stat_2397408229";
    pub const THE_BLUE_DREAM: &str = "explicit.stat_926444104";
    pub const THE_BLUE_NIGHTMARE: &str = "explicit.stat_1224928411";

    // === Socketed Support (Unique-Specific) ===
    pub const SOCKETED_PIERCE1: &str = "explicit.stat_254728692";
    pub const SOCKETED_PIERCE2: &str = "explicit.indexable_support_33";
    pub const SOCKETED_INSPIRATION1: &str = "explicit.stat_749770518";
    pub const SOCKETED_INSPIRATION2: &str = "explicit.indexable_support_24";
}

/// PoE2 stat ID constants
pub mod poe2 {
    // === Attack/Weapon Stats ===
    pub const INC_AS1: &str = "explicit.stat_210067635";
    pub const INC_AS2: &str = "explicit.stat_681332047";
    pub const ACCURACY_RATING1: &str = "explicit.stat_691932474";
    pub const ACCURACY_RATING2: &str = "explicit.stat_803737631";
    pub const CHANCE_POISON1: &str = "explicit.stat_3885634897";
    pub const CHANCE_POISON2: &str = "explicit.stat_795138349";
    pub const AS_PER_DEX1: &str = "explicit.stat_720908147";
    pub const AS_PER_DEX2: &str = "explicit.stat_889691035";
    pub const AS_PER_DEX3: &str = "explicit.stat_2241560081";

    // === Defense Stats (Armour) ===
    pub const INC_ARMOUR1: &str = "explicit.stat_1062208444";
    pub const INC_ARMOUR2: &str = "explicit.stat_2866361420";
    pub const INC_EVASION1: &str = "explicit.stat_124859000";
    pub const INC_EVASION2: &str = "explicit.stat_2106365538";
    pub const EVASION_RATING1: &str = "explicit.stat_2144192055";
    pub const EVASION_RATING2: &str = "explicit.stat_53045048";
    pub const ARMOUR1: &str = "explicit.stat_3484657501";
    pub const ARMOUR2: &str = "explicit.stat_809229260";
    pub const ENERGY_SHIELD1: &str = "explicit.stat_3489782002";
    pub const ENERGY_SHIELD2: &str = "explicit.stat_4052037485";

    // === Defense Enchantments ===
    pub const INC_ARMOUR_ENCH1: &str = "enchant.stat_1062208444";
    pub const INC_ARMOUR_ENCH2: &str = "enchant.stat_2866361420";
    pub const INC_EVASION_ENCH1: &str = "enchant.stat_124859000";
    pub const INC_EVASION_ENCH2: &str = "enchant.stat_2106365538";

    // === Charm Slot ===
    pub const CHARM_SLOT1: &str = "explicit.stat_1416292992";
    pub const CHARM_SLOT2: &str = "explicit.stat_554899692";

    // === Jewel Stats ===
    pub const RECOVER_MANA_KILL1: &str = "explicit.stat_1030153674";
    pub const RECOVER_MANA_KILL2: &str = "explicit.stat_1604736568";
    pub const INC_BLOCK1: &str = "explicit.stat_2481353198";
    pub const INC_BLOCK2: &str = "explicit.stat_4147897060";

    // === Experience/Waystone ===
    pub const INC_XP_GAIN1: &str = "explicit.stat_3666934677";
    pub const INC_XP_GAIN2: &str = "explicit.stat_57434274";
    pub const DELI_FOG1: &str = "explicit.stat_1174954559";
    pub const DELI_FOG2: &str = "explicit.stat_3226351972";

    // === Flask Duration ===
    pub const INC_DURATION1: &str = "explicit.stat_1256719186";
    pub const INC_DURATION2: &str = "explicit.stat_2541588185";

    // === Lightning Bolt Skill (Unique Amulet) ===
    pub const SKILL_LIGHTNING_BOLT: &str = "skill.lightning_bolt";
    pub const SKILL_LIGHTNING_BOLT_UNIQUE: &str = "skill.unique_breach_lightning_bolt";

    // === Unique-Specific Stats ===
    pub const SPIRIT1: &str = "explicit.stat_2704225257";
    pub const SPIRIT2: &str = "explicit.stat_3981240776";
    pub const INC_SPIRIT1: &str = "explicit.stat_1416406066";
    pub const INC_SPIRIT2: &str = "explicit.stat_3984865854";
    pub const DAZE1: &str = "explicit.stat_2933846633";
    pub const DAZE2: &str = "explicit.stat_3146310524";
    pub const AFTERSHOCKS1: &str = "explicit.stat_1157523820";
    pub const AFTERSHOCKS2: &str = "explicit.stat_2045949233";
    pub const RANDOM_SHRINE1: &str = "explicit.stat_2625554454";
    pub const RANDOM_SHRINE2: &str = "explicit.stat_2879778895";
}
