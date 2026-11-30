// Stat ID constants for PoE1 and PoE2 trade API filter matching.
// Ported from C# Strings.Stat and Strings.StatPoe2 in Agora.Library.
//
// These constants are used by switch_poe1_entry_id() and switch_poe2_entry_id()
// to perform context-dependent stat ID swapping (local vs global, unique-specific, etc.)

/// Declares `pub const NAME: &str = "id";` for each entry plus an `ALL` table
/// of (name, id) pairs used to validate the constants against the filter DB.
macro_rules! stat_ids {
    ($($name:ident = $id:expr;)*) => {
        $(pub const $name: &str = $id;)*
        /// Every constant in this module as (name, id), for filter-DB validation.
        pub const ALL: &[(&str, &str)] = &[$((stringify!($name), $name)),*];
    };
}

/// Hard-coded stat IDs (for the given game) that are missing from the loaded
/// filter DB. Empty if no DB is loaded.
pub fn missing_from_filter_db(is_poe2: bool) -> Vec<(&'static str, &'static str)> {
    let all: &[(&str, &str)] = if is_poe2 { poe2::ALL } else { poe1::ALL };
    all.iter()
        .filter(|(_, id)| !crate::services::filter_service::stat_id_in_db(id, is_poe2))
        .copied()
        .collect()
}

/// PoE1 stat ID constants
pub mod poe1 {
    stat_ids! {
    // === Local vs Global Defense Stats ===
    ACCURACY = "explicit.stat_803737631";
    ACCURACY_LOCAL = "explicit.stat_691932474";
    ARMOR = "explicit.stat_809229260";
    ARMOR_LOCAL = "explicit.stat_3484657501";
    ES = "explicit.stat_3489782002";
    ES_LOCAL = "explicit.stat_4052037485";
    EVA = "explicit.stat_2144192055";
    EVA_LOCAL = "explicit.stat_53045048";

    // === Hit/Blind ===
    HIT_BLIND1 = "explicit.stat_3503466234";
    HIT_BLIND2 = "explicit.stat_3565956680";

    // === Ignite Immunity ===
    IMMUNITY_IGNITE1 = "explicit.stat_2361218755";
    IMMUNITY_IGNITE2 = "explicit.stat_2695527599";

    // === Historical ID Replacements ===
    TRIGGER_ASSASSIN_OLD = "explicit.stat_3382957283";
    TRIGGER_ASSASSIN_NEW = "explicit.stat_3924520095";
    INC_MANA_RESERVE_EFF_OLD = "explicit.stat_1269219558";
    INC_MANA_RESERVE_EFF_NEW = "explicit.stat_4237190083";
    SUPPRESS_OLD = "explicit.stat_492027537";
    SUPPRESS_NEW = "explicit.stat_3680664274";
    CRIT_FLASK_CHARGE_OLD = "explicit.stat_2858921304";
    CRIT_FLASK_CHARGE_NEW = "explicit.stat_3738001379";
    PRECISION_EFFICIENCY_OLD = "explicit.stat_1291925008";
    PRECISION_EFFICIENCY_NEW = "explicit.stat_3859865977";

    // === Block Attack/Spell (Jewel variants) ===
    BLOCK_ATTACK1 = "explicit.stat_2530372417";
    BLOCK_ATTACK2 = "explicit.stat_1702195217";
    BLOCK_SPELL1 = "explicit.stat_561307714";
    BLOCK_SPELL2 = "explicit.stat_19803471";

    // === Cooldown Recovery (Tincture) ===
    // Was "explicit.stat_2891184298", which is actually "#% increased Cast Speed".
    COOLDOWN_RECOVERY1 = "explicit.stat_1004011302"; // #% increased Cooldown Recovery Rate
    COOLDOWN_RECOVERY2 = "explicit.stat_2624526373";

    // === Critical Strike Against (Jewel) ===
    INC_CRIT_AGAINST1 = "explicit.stat_165218607";
    INC_CRIT_AGAINST2 = "explicit.stat_4270096386";

    // === Tincture-Specific Stat Pairs ===
    PENE_FIRE = "explicit.stat_2653955271";
    PENE_FIRE_TINCTURE = "explicit.stat_1123291426";
    PENE_COLD = "explicit.stat_3417711605";
    PENE_COLD_TINCTURE = "explicit.stat_1211769158";
    PENE_LIGHT = "explicit.stat_818778753";
    PENE_LIGHT_TINCTURE = "explicit.stat_3301510262";
    MANA_PER_KILL = "explicit.stat_1368271171";
    MANA_PER_KILL_TINCTURE = "explicit.stat_782259898";
    AOE_KILL = "explicit.stat_3481736410";
    AOE_KILL_TINCTURE = "explicit.stat_923608573";
    CRIT_FULL_LIFE = "explicit.stat_2355615476";
    CRIT_FULL_LIFE_TINCTURE = "explicit.stat_3735443206";
    PHASING_KILL = "explicit.stat_2918708827";
    PHASING_KILL_TINCTURE = "explicit.stat_3669845133";
    CONC_GROUND = "explicit.stat_3135669941";
    CONC_GROUND_TINCTURE = "explicit.stat_4278270018";
    STRIKE_RANGE = "explicit.stat_350598685";
    STRIKE_RANGE_TINCTURE = "explicit.stat_1521819756";

    // === Charm-Specific ===
    STR_INT = "explicit.stat_1535626285";
    STR_INT_CHARM = "explicit.stat_2543977012";

    // (BLOCK_DMG / BLOCK_DMG_JEW_CHARM removed: they duplicated BLOCK_ATTACK1/2 and
    //  their switch branch was unreachable behind the Block Attack branch.)

    // === Onslaught (Multi-variant) ===
    ONSLAUGHT = "explicit.stat_3023957681";
    ONSLAUGHT_WEAPON_CHARM = "explicit.stat_665823128";
    ONSLAUGHT_AMULET = "explicit.stat_2453026567";

    // === Unique-Specific ===
    REDUCE_ELE = "explicit.stat_3859593448";
    REDUCE_ELE_GORGON = "explicit.stat_983989924";
    SHOCK_SPREAD = "explicit.stat_424549222";
    SHOCK_SPREAD_ESH = "explicit.stat_1640259660";
    ZOMBIE = "explicit.indexable_skill_16";
    ZOMBIE_BONES = "explicit.stat_2739830820";
    SPECTRE = "explicit.indexable_skill_29";
    SPECTRE_BONES = "explicit.stat_3235814433";
    FLASK_INC_RARITY1 = "explicit.stat_1740200922";
    FLASK_INC_RARITY2 = "explicit.stat_3251705960";
    POISON_MORE_DMG1 = "explicit.stat_2523146878";
    POISON_MORE_DMG2 = "explicit.stat_768124628";
    FIRE_TAKEN_OLD = "explicit.stat_1029319062";
    FIRE_TAKEN_NEW = "explicit.stat_3205239847";
    PURITY_ICE1 = "explicit.stat_151975117";
    PURITY_ICE2 = "explicit.stat_4193390599";
    PURITY_FIRE1 = "explicit.stat_3716281760";
    PURITY_FIRE2 = "explicit.stat_3970432307";
    PURITY_LIGHTNING1 = "explicit.stat_1141249906";
    PURITY_LIGHTNING2 = "explicit.stat_3822878124";
    CURSE_VULNERABILITY = "explicit.stat_3967845372";
    CURSE_VULNERABILITY_CHANCE = "explicit.stat_2213584313";
    THE_BLUE_DREAM = "explicit.stat_926444104";
    THE_BLUE_NIGHTMARE = "explicit.stat_1224928411";

    // === Socketed Support (Unique-Specific) ===
    SOCKETED_PIERCE1 = "explicit.stat_254728692";
    SOCKETED_PIERCE2 = "explicit.indexable_support_33";
    SOCKETED_INSPIRATION1 = "explicit.stat_749770518";
    SOCKETED_INSPIRATION2 = "explicit.indexable_support_24";
    }
}

/// PoE2 stat ID constants
pub mod poe2 {
    stat_ids! {
    // === Attack/Weapon Stats ===
    INC_AS1 = "explicit.stat_210067635";
    INC_AS2 = "explicit.stat_681332047";
    ACCURACY_RATING1 = "explicit.stat_691932474";
    ACCURACY_RATING2 = "explicit.stat_803737631";
    CHANCE_POISON1 = "explicit.stat_3885634897";
    CHANCE_POISON2 = "explicit.stat_795138349";
    AS_PER_DEX1 = "explicit.stat_720908147";
    AS_PER_DEX2 = "explicit.stat_889691035";
    AS_PER_DEX3 = "explicit.stat_2241560081";

    // === Defense Stats (Armour) ===
    INC_ARMOUR1 = "explicit.stat_1062208444";
    INC_ARMOUR2 = "explicit.stat_2866361420";
    INC_EVASION1 = "explicit.stat_124859000";
    INC_EVASION2 = "explicit.stat_2106365538";
    EVASION_RATING1 = "explicit.stat_2144192055";
    EVASION_RATING2 = "explicit.stat_53045048";
    ARMOUR1 = "explicit.stat_3484657501";
    ARMOUR2 = "explicit.stat_809229260";
    ENERGY_SHIELD1 = "explicit.stat_3489782002";
    ENERGY_SHIELD2 = "explicit.stat_4052037485";

    // === Defense Enchantments ===
    INC_ARMOUR_ENCH1 = "enchant.stat_1062208444";
    INC_ARMOUR_ENCH2 = "enchant.stat_2866361420";
    INC_EVASION_ENCH1 = "enchant.stat_124859000";
    INC_EVASION_ENCH2 = "enchant.stat_2106365538";

    // === Charm Slot ===
    CHARM_SLOT1 = "explicit.stat_1416292992";
    CHARM_SLOT2 = "explicit.stat_554899692";

    // === Jewel Stats ===
    RECOVER_MANA_KILL1 = "explicit.stat_1030153674";
    RECOVER_MANA_KILL2 = "explicit.stat_1604736568";
    INC_BLOCK1 = "explicit.stat_2481353198";
    INC_BLOCK2 = "explicit.stat_4147897060";

    // === Experience/Waystone ===
    INC_XP_GAIN1 = "explicit.stat_3666934677";
    INC_XP_GAIN2 = "explicit.stat_57434274";
    DELI_FOG1 = "explicit.stat_1174954559";
    DELI_FOG2 = "explicit.stat_3226351972";

    // === Flask Duration ===
    INC_DURATION1 = "explicit.stat_1256719186";
    INC_DURATION2 = "explicit.stat_2541588185";

    // === Lightning Bolt Skill (Unique Amulet) ===
    SKILL_LIGHTNING_BOLT = "skill.lightning_bolt";
    SKILL_LIGHTNING_BOLT_UNIQUE = "skill.unique_breach_lightning_bolt";

    // === Unique-Specific Stats ===
    SPIRIT1 = "explicit.stat_2704225257";
    SPIRIT2 = "explicit.stat_3981240776";
    INC_SPIRIT1 = "explicit.stat_1416406066";
    INC_SPIRIT2 = "explicit.stat_3984865854";
    DAZE1 = "explicit.stat_2933846633";
    DAZE2 = "explicit.stat_3146310524";
    AFTERSHOCKS1 = "explicit.stat_1157523820";
    AFTERSHOCKS2 = "explicit.stat_2045949233";
    RANDOM_SHRINE1 = "explicit.stat_2625554454";
    RANDOM_SHRINE2 = "explicit.stat_2879778895";
    }
}
