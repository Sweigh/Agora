// Main item data parser - parses clipboard text into structured item data
// Ports ItemData.cs logic

use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

use super::item_flag::ItemFlag;
use super::item_modifier::{parse_mod_section, ItemModifier, ModKind};
use super::pseudo_stats::PseudoStats;
use crate::services::base_service;

/// Delimiter between sections in PoE clipboard format
const SECTION_DELIMITER: &str = "--------";

/// Uses a new PoE2 tablet starts with (every base, RePoE Dec 2 2026): the top of
/// the "uses remaining" slider
const TABLET_MAX_USES: f64 = 10.0;

/// Regex for extracting numeric property values
static PROP_VALUE_REGEX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r":\s*([+-]?\d+(?:\.\d+)?%?)").unwrap()
});

/// Regex for extracting level requirements
static LEVEL_REQ_REGEX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"Level:\s*(\d+)").unwrap()
});

/// Remove a whole word (and one adjoining space) from `text`.
/// Returns None if the word does not occur as a whole word.
fn strip_word(text: &str, word: &str) -> Option<String> {
    let words: Vec<&str> = text.split(' ').collect();
    let pos = words.iter().position(|w| *w == word)?;
    let kept: Vec<&str> = words
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != pos)
        .map(|(_, w)| *w)
        .collect();
    Some(kept.join(" "))
}

/// Check if a section is flavor text or usage instructions (should skip entirely)
/// Based on C# FormViewModel.IsFlavorOrUsageSection()
/// Key insight: Real mods almost always have numbers. Flavor text doesn't.
fn is_flavor_section(section: &str) -> bool {
    let lines: Vec<&str> = section
        .lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .collect();

    if lines.is_empty() {
        return true; // Empty section = flavor
    }

    let mut has_numbers = false;
    let mut has_mod_indicator = false;
    let mut has_influence_marker = false;

    for (i, line) in lines.iter().enumerate() {
        let line_lower = line.to_lowercase();

        // First line special checks (quick flavor detection)
        if i == 0 {
            // Starts with quote (straight or curly)
            if line.starts_with('"') || line.starts_with('\u{201C}') || line.starts_with('\'') {
                return true;
            }
            // Attribution line: "- Author Name" (dash + space + non-digit)
            if line.starts_with("- ") {
                if let Some(c) = line.chars().nth(2) {
                    if !c.is_ascii_digit() {
                        return true;
                    }
                }
            }
            // Temple room listings — descriptive content, not mods
            if line_lower.starts_with("open rooms:") || line_lower.starts_with("obstructed rooms:") {
                return true;
            }
            // Usage instructions
            if line_lower.starts_with("right click to")
                || line_lower.starts_with("place into")
                || line_lower.starts_with("this is a support gem")
                || line_lower.starts_with("combine this with")
                || line_lower.starts_with("can be used in a map device")
                || line_lower.starts_with("used automatically when")
                || line_lower.starts_with("can only hold charges")
                || line_lower.starts_with("refill at")
            {
                return true;
            }
        }

        // Check for ANY digit in the line
        if !has_numbers {
            for c in line.chars() {
                if c.is_ascii_digit() {
                    has_numbers = true;
                    break;
                }
            }
        }

        // Check for mod indicators (parenthetical suffixes)
        if !has_mod_indicator {
            if line_lower.contains("(enchant)")
                || line_lower.contains("(implicit)")
                || line_lower.contains("(explicit)")
                || line_lower.contains("(crafted)")
                || line_lower.contains("(fractured)")
                || line_lower.contains("(scourge)")
                || line_lower.contains("(rune)")
                || line_lower.contains("(augment)")
                || line_lower.contains("(desecrated)")
                || line_lower.contains("(augmented)")
            {
                has_mod_indicator = true;
            }
            // Advanced Mod Description descriptor lines (e.g., "{ Unique Modifier ... }")
            // indicate this section contains mods, even if no digits are present
            if line.starts_with('{') && line.ends_with('}') {
                has_mod_indicator = true;
            }
        }

        // Check for influence markers
        if !has_influence_marker {
            if line_lower.contains("shaper item")
                || line_lower.contains("elder item")
                || line_lower.contains("crusader item")
                || line_lower.contains("redeemer item")
                || line_lower.contains("hunter item")
                || line_lower.contains("warlord item")
                || line_lower.contains("searing exarch item")
                || line_lower.contains("eater of worlds item")
                || line_lower.contains("synthesised item")
                || line_lower.contains("fractured item")
            {
                has_influence_marker = true;
            }
        }

        // Early exit: if we have numbers OR mod indicators, this is NOT flavor
        if has_numbers || has_mod_indicator {
            return false;
        }
    }

    // No numbers AND no mod indicators = probably flavor text
    // (unless it has influence markers, which should be kept for detection)
    !has_influence_marker
}

/// Classify a single description line into a category.
/// Called for lines within sections already identified by is_flavor_section() as non-mod content.
fn classify_description_line(line: &str, section: &str) -> &'static str {
    let line_lower = line.to_lowercase();

    // Usage instructions — how to use the item
    if line_lower.starts_with("right click to")
        || line_lower.starts_with("place into")
        || line_lower.starts_with("this is a support gem")
        || line_lower.starts_with("combine this with")
        || line_lower.starts_with("can be used in a map device")
        || line_lower.starts_with("used automatically when")
        || line_lower.starts_with("can only hold charges")
        || line_lower.starts_with("refill at")
        || line_lower.starts_with("can be used with")
        || line_lower.starts_with("can be used at")
        || line_lower.starts_with("shift click to unstack")
    {
        return "usage";
    }

    // Quoted text = flavor/lore
    if line.starts_with('"') || line.starts_with('\u{201C}') || line.starts_with('\'') {
        return "flavor";
    }

    // Attribution "- Author Name"
    if line.starts_with("- ") {
        if let Some(c) = line.chars().nth(2) {
            if !c.is_ascii_digit() {
                return "flavor";
            }
        }
    }

    // Multi-line quoted text: if section starts with a quote, all lines in the
    // section are part of that flavor block
    let first_line = section.lines().find(|l| !l.trim().is_empty());
    if let Some(first) = first_line {
        let ft = first.trim();
        if ft.starts_with('"') || ft.starts_with('\u{201C}') || ft.starts_with('\'') {
            return "flavor";
        }
    }

    // Default: detail text (div card rewards, currency descriptions, etc.)
    "detail"
}

/// Classify a gem description line into a gem-specific category for styling.
/// Used instead of classify_description_line() for gem sections.
fn classify_gem_line(line: &str) -> &'static str {
    let lower = line.to_lowercase();

    // Usage instructions (reuse same detection as classify_description_line)
    if lower.starts_with("right click to")
        || lower.starts_with("place into")
        || lower.starts_with("this is a support gem")
        || lower.starts_with("combine this with")
        || lower.starts_with("can be used with")
    {
        return "usage";
    }

    // Quality header
    if lower.starts_with("additional effects") {
        return "gem-quality-header";
    }

    // Experience line
    if lower.starts_with("experience:") {
        return "gem-experience";
    }

    // Next level info
    if lower.starts_with("next-level") || lower.starts_with("next level") {
        return "gem-next-level";
    }

    // Status labels
    if lower == "transfigured" || lower == "corrupted" || lower == "vaal" {
        return "gem-label";
    }

    // Tag line: comma-separated keywords, no colon (e.g., "Spell, AoE, Physical, Arcane, Duration")
    if !line.contains(':') && line.contains(", ") && line.split(", ").count() >= 2 {
        return "gem-tag";
    }

    // Parenthetical notes
    if line.starts_with('(') {
        return "gem-stat";
    }

    // Property lines: contain ":" and are relatively short
    if line.contains(':') && line.len() < 80 {
        return "gem-property";
    }

    // Long text = skill description paragraph
    if line.len() > 80 {
        return "gem-description";
    }

    // Default: stat/effect lines
    "gem-stat"
}

/// A categorized line of item description text
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DescriptionLine {
    pub text: String,
    /// "effect", "detail", "usage", or "flavor"
    pub category: String,
}

/// Parsed item data from clipboard
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ItemData {
    /// Raw clipboard text
    pub raw_text: String,

    /// Whether this is from PoE2
    pub is_poe2: bool,

    /// Item class (e.g., "Body Armours", "Waystones")
    pub item_class: String,

    /// Item rarity (Normal, Magic, Rare, Unique)
    pub rarity: String,

    /// Item name (for Rare/Unique items)
    pub name: String,

    /// Item base type (e.g., "Heavy Belt", "Leather Belt")
    pub type_line: String,

    /// Item flags (rarity, type, influences, etc.)
    pub flag: ItemFlag,

    /// Item level
    pub item_level: Option<u32>,

    /// Quality (0-30 typically)
    pub quality: Option<u32>,

    /// Armour value
    pub armour: Option<u32>,

    /// Energy Shield value
    pub energy_shield: Option<u32>,

    /// Evasion Rating value
    pub evasion: Option<u32>,

    /// Ward value (PoE1 only)
    pub ward: Option<u32>,

    /// Spirit value (PoE2 only)
    pub spirit: Option<u32>,

    /// Block chance (shields)
    pub block: Option<u32>,

    /// Granted skill (e.g., "Raise Shield" for shields)
    pub granted_skill: Option<String>,

    /// Physical damage (min-max)
    pub physical_damage: Option<(u32, u32)>,

    /// Fire damage (min-max)
    pub fire_damage: Option<(u32, u32)>,

    /// Cold damage (min-max)
    pub cold_damage: Option<(u32, u32)>,

    /// Lightning damage (min-max)
    pub lightning_damage: Option<(u32, u32)>,

    /// Critical strike chance
    pub crit_chance: Option<f64>,

    /// Attacks per second
    pub attack_speed: Option<f64>,

    /// Weapon range
    pub weapon_range: Option<f64>,

    /// Reload time (crossbows in PoE2)
    pub reload_time: Option<f64>,

    /// Map/Waystone tier
    pub map_tier: Option<u32>,

    /// Area level
    pub area_level: Option<u32>,

    // Waystone-specific stats (PoE2) - matching C# Option dictionary keys
    /// Monster pack size bonus (%) - C# General138_MonsterPackSize
    pub monster_pack_size: Option<i32>,

    /// Magic monsters bonus (%) - C# General160_MagicMonsters
    pub magic_monsters: Option<i32>,

    /// Rare monsters bonus (%) - C# General161_RareMonsters
    pub rare_monsters: Option<i32>,

    /// Item rarity bonus (%) - C# General137_ItemRarity
    pub item_rarity_bonus: Option<i32>,

    /// Item quantity bonus (%) - PoE1 maps only
    pub item_quantity_bonus: Option<i32>,

    /// More Maps bonus (%) - Nightmare Maps
    pub more_maps: Option<i32>,

    /// More Scarabs bonus (%) - Nightmare Maps
    pub more_scarabs: Option<i32>,

    /// Waystone drop chance bonus (%) - C# General162_WaystoneDropChance
    pub waystone_drop_chance: Option<i32>,

    /// Required level
    pub required_level: Option<u32>,

    /// Required Strength
    pub req_str: Option<u32>,

    /// Required Dexterity
    pub req_dex: Option<u32>,

    /// Required Intelligence
    pub req_int: Option<u32>,

    /// Gem level (for skill gems)
    pub gem_level: Option<u32>,

    /// Items in this stack ("Stack Size: 15/20" → 15), for currency/cards
    pub stack_size: Option<u32>,

    /// Talisman tier (PoE1)
    pub talisman_tier: Option<u32>,

    /// Gem experience percentage (PoE1)
    pub gem_experience: Option<f64>,

    /// Scourge tier (PoE1)
    pub scourge_tier: Option<u32>,

    /// Memory strands / memory level (PoE1)
    pub memory_strands: Option<u32>,

    /// Stored experience / facetor lens (PoE1)
    pub stored_experience: Option<u64>,

    /// Sockets (e.g., "R-G-B")
    pub sockets: Option<String>,

    /// Total number of sockets (computed from sockets string)
    pub socket_count: Option<u32>,

    /// Largest linked group size (computed from sockets string)
    pub largest_link: Option<u32>,

    /// Implicit mods
    pub implicits: Vec<ItemModifier>,

    /// Explicit mods
    pub explicits: Vec<ItemModifier>,

    /// Enchantments
    pub enchants: Vec<ItemModifier>,

    /// Crafted mods
    pub crafted: Vec<ItemModifier>,

    /// Fractured mods
    pub fractured: Vec<ItemModifier>,

    /// All mods combined (for display)
    pub all_mods: Vec<ItemModifier>,

    /// Calculated pseudo-stats (Total Life, Total Resistance, Total ES)
    /// None for unique items and jewels (they have fixed mods)
    pub pseudo_stats: Option<PseudoStats>,

    /// Description/flavor text lines (usage instructions, divination card text, etc.)
    /// Captured from sections that are filtered out as non-mod content.
    /// Each line is categorized as "effect", "detail", "usage", or "flavor".
    pub description: Vec<DescriptionLine>,

    /// Temple room names from Chronicle of Atzoatl "Open Rooms:" section
    /// e.g., ["Hall of War (Tier 3)", "Cloister", "Apex of Atzoatl"]
    pub temple_rooms: Vec<String>,

    /// Built-in support gem name for imbued gems (PoE1 3.28+)
    /// e.g., "Added Fire Damage Support"
    pub built_in_support: Option<String>,

    /// Sections of the clipboard text
    sections: Vec<String>,
}

impl Default for ItemData {
    fn default() -> Self {
        ItemData {
            raw_text: String::new(),
            is_poe2: false,
            item_class: String::new(),
            rarity: String::new(),
            name: String::new(),
            type_line: String::new(),
            flag: ItemFlag::default(),
            item_level: None,
            quality: None,
            armour: None,
            energy_shield: None,
            evasion: None,
            ward: None,
            spirit: None,
            block: None,
            granted_skill: None,
            physical_damage: None,
            fire_damage: None,
            cold_damage: None,
            lightning_damage: None,
            crit_chance: None,
            attack_speed: None,
            weapon_range: None,
            reload_time: None,
            map_tier: None,
            area_level: None,
            monster_pack_size: None,
            magic_monsters: None,
            rare_monsters: None,
            item_rarity_bonus: None,
            item_quantity_bonus: None,
            more_maps: None,
            more_scarabs: None,
            waystone_drop_chance: None,
            required_level: None,
            req_str: None,
            req_dex: None,
            req_int: None,
            gem_level: None,
            stack_size: None,
            talisman_tier: None,
            gem_experience: None,
            scourge_tier: None,
            memory_strands: None,
            stored_experience: None,
            sockets: None,
            socket_count: None,
            largest_link: None,
            implicits: Vec::new(),
            explicits: Vec::new(),
            enchants: Vec::new(),
            crafted: Vec::new(),
            fractured: Vec::new(),
            all_mods: Vec::new(),
            pseudo_stats: None,
            description: Vec::new(),
            temple_rooms: Vec::new(),
            built_in_support: None,
            sections: Vec::new(),
        }
    }
}

impl ItemData {
    /// Parse clipboard text into structured item data
    pub fn parse(clipboard_text: &str, is_poe2: bool) -> Self {
        let mut item = ItemData::default();
        item.raw_text = clipboard_text.to_string();
        item.is_poe2 = is_poe2;

        // Normalize line endings
        let normalized = clipboard_text.replace("\r\n", "\n");

        // Split into sections
        item.sections = normalized
            .split(SECTION_DELIMITER)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();

        if item.sections.is_empty() {
            return item;
        }

        // Parse header (first section)
        item.parse_header();

        // Parse item flags
        item.flag = ItemFlag::parse(clipboard_text, is_poe2);
        item.rarity = item.flag.get_rarity_name().to_string();

        // Strip "Synthesised " / "Superior " prefixes from type_line (trade API expects
        // the bare base type). Must be after ItemFlag::parse() which sets flags.
        // C# equivalent: ItemData.cs lines 401-406 (Synthesised).
        // "Superior " is how the game names a Normal item with quality
        // (e.g. "Superior Vaal Regalia"); it only ever prefixes Normal items.
        // Either order is accepted ("Superior Synthesised X" / "Synthesised Superior X").
        loop {
            if item.flag.synthesised {
                if let Some(stripped) = item.type_line.strip_prefix("Synthesised ") {
                    item.type_line = stripped.to_string();
                    continue;
                }
            }
            if item.flag.normal {
                // "Exceptional " is PoE2's prefix for some Normal bases
                // (e.g. "Exceptional Warlock Leggings") — also not a trade API type.
                if let Some(stripped) = item.type_line.strip_prefix("Superior ")
                    .or_else(|| item.type_line.strip_prefix("Exceptional "))
                {
                    item.type_line = stripped.to_string();
                    continue;
                }
            }
            break;
        }

        // PoE1 Blighted / Blight-ravaged maps: the trade API base type is the plain map
        // ("Strand Map"); blight state is searched via map_blighted/map_uberblighted
        // filters (see trade_api). On magic maps the word sits after the magic prefix
        // ("Fecund Blighted Strand Map of ..."), so strip it as a whole word anywhere.
        if item.flag.map && !item.is_poe2 {
            for (word, is_ravaged) in [("Blight-ravaged", true), ("Blighted", false)] {
                if let Some(stripped) = strip_word(&item.type_line, word) {
                    item.type_line = stripped;
                    if is_ravaged {
                        item.flag.blight_ravaged = true;
                    } else {
                        item.flag.blighted = true;
                    }
                    break;
                }
            }
        }

        // For magic items, extract the base type from the magic name
        // E.g., "Breach Ring of Archaeology" -> "Breach Ring",
        //       "Fecund Strand Map of Exposure" -> "Strand Map"
        // This ports C# ItemData.cs lines 409-424. Maps/waystones included: their magic
        // names otherwise reach the trade API as the type ("Unknown item base type").
        // Note: identified = true means item IS identified (not unidentified)
        if item.flag.magic && item.flag.identified {
            if let Some(base_type) = base_service::extract_base_type_from_magic_name(&item.type_line, is_poe2) {
                item.type_line = base_type;
            }
        }

        // Safety net for equipment: if the type line still isn't a known base but
        // contains one, use the base. Catches name prefixes not stripped above
        // (new league prefixes) instead of failing with "Unknown item base type".
        // Uniques excluded: their type line is the base already.
        if !item.flag.unique
            && (item.flag.armour || item.flag.weapon || item.flag.accessory || item.flag.jewel || item.flag.flask)
        {
            if let Some(base_type) = base_service::resolve_unknown_base_prefix(&item.type_line, is_poe2) {
                item.type_line = base_type;
            }
        }

        // Parse properties and mods from remaining sections
        item.parse_sections();

        // Categorize mods by type
        item.categorize_mods();

        // Filter redundant mods for PoE1 maps
        // Augmented property mods (IIQ, IIR, Pack Size) are already parsed as properties
        // Monster Level is a property line, not a searchable mod
        if item.flag.map && !item.is_poe2 {
            item.all_mods.retain(|m| {
                let text_lower = m.raw_text.to_lowercase();
                // Remove augmented property mods (already captured as stat properties)
                if m.affix_flag.augmented { return false; }
                // Remove "Monster Level:" (property, not a searchable mod)
                if text_lower.starts_with("monster level:") { return false; }
                true
            });

            // Strip tier data — PoE1 map mods always report (Tier: 1) which is meaningless
            for modifier in &mut item.all_mods {
                modifier.tier = None;
                modifier.tier_label = None;
            }
        }

        // PoE2 tablets: "N uses remaining" (2nd line of the implicit) gets the full
        // range of uses as its slider range. Every tablet base starts with 10 uses
        // (RePoE poe2 tower_add_*_to_X_maps = 10..10, all 8 bases, Dec 2 2026); a
        // higher value than that widens it, in case a future base starts higher.
        // Only the slider's overall range: the search still defaults to this
        // tablet's own uses as the minimum (no tier data).
        if item.flag.tablet {
            for m in &mut item.all_mods {
                let text = m.raw_text.trim().to_lowercase();
                if text.ends_with("uses remaining") || text.ends_with("use remaining") {
                    let uses = m.values.first().copied().unwrap_or(0.0);
                    m.all_tier_min = Some(1.0);
                    m.all_tier_max = Some(uses.max(TABLET_MAX_USES));
                }
            }
        }

        // For unique items, mark unmarked mods as Unique (not Explicit).
        // Unique item mods without markers (implicit, crafted, etc.) are inherent
        // to the unique item and shouldn't be treated as searchable explicits.
        if item.flag.unique {
            for modifier in &mut item.all_mods {
                if modifier.mod_kind == ModKind::Unknown && modifier.affix_flag.is_explicit() {
                    modifier.mod_kind = ModKind::Unique;
                    modifier.tier_label = Some("U".to_string());
                }
            }
        }

        // For Timeless Jewels, mark the seed mod for exact value matching.
        // The seed number determines passive tree changes — must match exactly.
        if item.type_line == "Timeless Jewel" {
            for modifier in &mut item.all_mods {
                if !modifier.values.is_empty() && modifier.tier_min.is_some() {
                    modifier.use_exact_value = true;
                    let seed = modifier.values[0];
                    modifier.tier_min = Some(seed);
                    modifier.tier_max = Some(seed);
                }
            }
        }

        // Calculate pseudo-stats from all mods
        item.pseudo_stats = PseudoStats::calculate(&item.flag, &item.all_mods, is_poe2);

        // Set post-parse flags that depend on parsed mods
        item.flag.crafted_mod = item.all_mods.iter().any(|m| m.affix_flag.crafted);
        if item.flag.gem {
            item.flag.vaal_gem = item.name.starts_with("Vaal ") || item.type_line.starts_with("Vaal ");
        }

        // Strip "Foulborn " prefix from item name for trade API (C# JsonData.cs:602-606)
        // The trade API expects the base unique name, not the Foulborn variant name
        if item.flag.foulborn {
            if let Some(stripped) = item.name.strip_prefix("Foulborn ") {
                item.name = stripped.to_string();
            }
        }

        // Extract built-in support name for imbued gems (PoE1 3.28+)
        if item.flag.imbued && item.flag.gem {
            for line in clipboard_text.lines() {
                let trimmed = line.trim();
                let lower = trimmed.to_lowercase();
                if lower.starts_with("supported by level ") {
                    // Extract support name after "Supported by Level N "
                    // Format: "Supported by Level 1 Added Fire Damage Support"
                    if let Some(after_level) = lower.find(|c: char| c.is_ascii_digit()).and_then(|start| {
                        lower[start..].find(' ').map(|end| start + end + 1)
                    }) {
                        let support_name = trimmed[after_level..].trim().to_string();
                        if !support_name.is_empty() {
                            item.built_in_support = Some(support_name);
                        }
                    }
                    break;
                }
            }
        }

        item
    }

    /// Parse the header section (Class, Rarity, Name, Type)
    fn parse_header(&mut self) {
        let header = &self.sections[0];
        let lines: Vec<&str> = header.lines().collect();

        for (i, line) in lines.iter().enumerate() {
            let line = line.trim();

            // Parse Item Class
            if line.starts_with("Item Class:") {
                self.item_class = line
                    .strip_prefix("Item Class:")
                    .unwrap_or("")
                    .trim()
                    .to_string();
            } else if line.starts_with("Class:") {
                // PoE2 format
                self.item_class = line.strip_prefix("Class:").unwrap_or("").trim().to_string();
            }

            // Parse Rarity
            if line.starts_with("Rarity:") {
                self.rarity = line
                    .strip_prefix("Rarity:")
                    .unwrap_or("")
                    .trim()
                    .to_string();
            }

            // Name is typically line 2 (index 2) for Rare/Unique
            // Type is typically line 3 (index 3) for Rare/Unique
            // For Normal/Magic, type is line 2 (index 2)
            if i == 2 && lines.len() > 3 {
                // Rare/Unique: this is the name
                self.name = line.to_string();
            } else if i == 2 && lines.len() == 3 {
                // Normal/Magic: this is the type
                self.type_line = line.to_string();
            }

            if i == 3 {
                // For Rare/Unique: this is the type
                self.type_line = line.to_string();
            }
        }

        // Fallback: if no name but we have type, display name = type
        if self.name.is_empty() && !self.type_line.is_empty() {
            self.name = self.type_line.clone();
        }
    }

    /// Parse remaining sections for properties and mods
    fn parse_sections(&mut self) {
        // Clone sections to avoid borrow checker issues
        let sections: Vec<String> = self.sections.iter().skip(1).cloned().collect();
        for (i, section) in sections.iter().enumerate() {
            // Flask header section (first after header): parse properties but skip mods.
            // This section contains "Lasts X Seconds", "Consumes X Charges", etc.
            // Matches C# flaskHeaderMods pattern: item.Flag.Flask && i == 1
            // PoE2 charms have the same flask-like header section ("Lasts 4 Seconds",
            // "Consumes 20 of 40 Charges on use") but their class has no "flask".
            let flask_like = self.flag.flask || (self.flag.charm && self.is_poe2);
            let skip_mods = (flask_like && i == 0) || self.flag.gem;
            self.parse_section_content(section, skip_mods);
        }
    }

    /// Parse a single section's content
    /// When `skip_mods` is true, only parse property values (not mod lines)
    fn parse_section_content(&mut self, section: &str, skip_mods: bool) {
        let section_lower = section.to_lowercase();

        // Check for property sections
        if section_lower.contains("item level:") {
            self.parse_item_level(section);
        }

        if section_lower.contains("stack size:") {
            self.parse_stack_size(section);
        }

        // Gem level: "Level: 20" or "Level: 20 (Max)" in properties section (not requirements)
        if self.flag.gem && section_lower.contains("level:")
            && !section_lower.contains("requirements:")
            && !section_lower.contains("item level:") {
            self.parse_gem_level(section);
        }

        if section_lower.contains("quality:") ||
           (section_lower.contains("quality (") && section_lower.contains("):")) {
            self.parse_quality(section);
        }

        if section_lower.contains("armour:") {
            self.parse_armour(section);
        }

        if section_lower.contains("energy shield:") {
            self.parse_energy_shield(section);
        }

        if section_lower.contains("evasion") {
            self.parse_evasion(section);
        }

        if section_lower.contains("ward:") {
            self.parse_ward(section);
        }

        if section_lower.contains("spirit:") {
            self.parse_spirit(section);
        }

        if section_lower.contains("block:") || section_lower.contains("block chance:") {
            self.parse_block(section);
        }

        if section_lower.contains("grants skill:") {
            self.parse_granted_skill(section);
        }

        if section_lower.contains("physical damage:") {
            self.parse_physical_damage(section);
        }

        if section_lower.contains("fire damage:") {
            self.parse_fire_damage(section);
        }

        if section_lower.contains("cold damage:") {
            self.parse_cold_damage(section);
        }

        if section_lower.contains("lightning damage:") {
            self.parse_lightning_damage(section);
        }

        if section_lower.contains("critical strike chance:") {
            self.parse_crit_chance(section);
        }

        if section_lower.contains("attacks per second:") {
            self.parse_attack_speed(section);
        }

        if section_lower.contains("reload time:") {
            self.parse_reload_time(section);
        }

        if section_lower.contains("map tier:") || section_lower.contains("waystone tier:") {
            self.parse_map_tier(section);
        }

        if section_lower.contains("area level:") {
            self.parse_area_level(section);
        }

        // Waystone properties - matching C# Option dictionary keys exactly
        if section_lower.contains("monster pack size:") {
            self.parse_monster_pack_size(section);
        }
        if section_lower.contains("magic monsters:") {
            self.parse_magic_monsters(section);
        }
        if section_lower.contains("rare monsters:") {
            self.parse_rare_monsters(section);
        }
        if section_lower.contains("item rarity:") {
            self.parse_item_rarity_bonus(section);
        }
        if section_lower.contains("item quantity:") {
            self.parse_item_quantity_bonus(section);
        }
        if section_lower.contains("more maps:") {
            self.parse_more_maps(section);
        }
        if section_lower.contains("more scarabs:") {
            self.parse_more_scarabs(section);
        }
        if section_lower.contains("waystone drop chance:") {
            self.parse_waystone_drop_chance(section);
        }

        if section_lower.contains("sockets:") {
            self.parse_sockets(section);
            // Compute socket count and largest link from parsed socket string
            if let Some(ref socket_str) = self.sockets {
                let total = socket_str.chars().filter(|c| c.is_alphabetic()).count();
                if total > 0 {
                    self.socket_count = Some(total as u32);
                }
                let max_link = socket_str
                    .split_whitespace()
                    .map(|group| group.chars().filter(|c| c.is_alphabetic()).count())
                    .max()
                    .unwrap_or(0);
                if max_link > 1 {
                    self.largest_link = Some(max_link as u32);
                }
            }
            // Already parsed as sockets data - don't let it fall through to
            // description parsing (no digits = is_flavor_section returns true)
            return;
        }

        if section_lower.contains("requirements:") {
            self.parse_requirements(section);
        }

        // Misc property parsing (PoE1 specific)
        if section_lower.contains("talisman tier:") {
            self.parse_talisman_tier(section);
        }
        if section_lower.contains("scourge tier:") {
            self.parse_scourge_tier(section);
        }
        if section_lower.contains("memory strands:") {
            self.parse_memory_strands(section);
        }

        // Skip standalone item state label sections — these are shown as header badges in the UI.
        // The flags are already captured by ItemFlag::parse(), so no need to capture as description.
        let trimmed_section = section.trim().to_lowercase();
        static ITEM_STATE_LABELS: &[&str] = &[
            "corrupted", "mirrored", "fractured", "fractured item", "scourged",
            "split", "crucible", "foreseeing",
        ];
        if ITEM_STATE_LABELS.contains(&trimmed_section.as_str()) {
            return;
        }

        // Temple room extraction — parse "Open Rooms:" section into temple_rooms
        if self.flag.temple && section_lower.starts_with("open rooms:") {
            for line in section.lines().skip(1) {
                let trimmed = line.trim();
                if !trimmed.is_empty() {
                    self.temple_rooms.push(trimmed.to_string());
                }
            }
            return;
        }

        // Parse mod lines - but skip flavor text sections entirely
        // This catches unquoted flavor text like "Kulemak sat triumphant, raising the crown."
        // which has no numbers and no mod indicators
        // Also skip mods for flask/charm header sections (properties only)
        if !skip_mods && !is_flavor_section(section) {
            let mods = parse_mod_section(section);
            self.all_mods.extend(mods);
        } else if skip_mods && self.flag.gem {
            // Gem sections: capture effect/property lines as description text
            // Gem mods are not independently searchable via the trade API
            let mut section_has_lines = false;
            for line in section.lines() {
                let trimmed = line.trim();
                if !trimmed.is_empty() {
                    // Skip lines already parsed as properties
                    let line_lower = trimmed.to_lowercase();
                    if line_lower.starts_with("quality")
                        || line_lower.starts_with("level:")
                        || line_lower.starts_with("requirements:")
                        || line_lower.starts_with("str:")
                        || line_lower.starts_with("dex:")
                        || line_lower.starts_with("int:")
                    {
                        continue;
                    }
                    let category = classify_gem_line(trimmed);
                    // Insert separator before this section (if we already have prior lines)
                    if !section_has_lines && !self.description.is_empty() {
                        self.description.push(DescriptionLine {
                            text: String::new(),
                            category: "gem-separator".to_string(),
                        });
                    }
                    section_has_lines = true;
                    self.description.push(DescriptionLine {
                        text: trimmed.to_string(),
                        category: category.to_string(),
                    });
                }
            }
        } else if !skip_mods && is_flavor_section(section) {
            // Capture flavor/description text for display, categorized by type
            for line in section.lines() {
                let trimmed = line.trim();
                if !trimmed.is_empty() {
                    let category = classify_description_line(trimmed, section);
                    self.description.push(DescriptionLine {
                        text: trimmed.to_string(),
                        category: category.to_string(),
                    });
                }
            }
        }
    }

    /// "Stack Size: 15/20" (thousands may carry separators: "1,234/5,000")
    fn parse_stack_size(&mut self, section: &str) {
        for line in section.lines() {
            if let Some(rest) = line.trim().strip_prefix("Stack Size:") {
                let current = rest.split('/').next().unwrap_or("");
                let digits: String = current.chars().filter(|c| c.is_ascii_digit()).collect();
                if let Ok(n) = digits.parse::<u32>() {
                    if n > 0 {
                        self.stack_size = Some(n);
                    }
                }
            }
        }
    }

    fn parse_item_level(&mut self, section: &str) {
        for line in section.lines() {
            if line.contains("Item Level:") {
                if let Some(caps) = PROP_VALUE_REGEX.captures(line) {
                    if let Some(val) = caps.get(1) {
                        self.item_level = val.as_str().trim_end_matches('%').parse().ok();
                    }
                }
            }
        }
    }

    fn parse_quality(&mut self, section: &str) {
        for line in section.lines() {
            // Match both "Quality: +20%" and "Quality (Attribute Modifiers): +20%"
            let line_lower = line.to_lowercase();
            if line_lower.starts_with("quality:") ||
               (line_lower.starts_with("quality (") && line_lower.contains("):")) {
                // Quality often shown as "+20% (augmented)" - extract the number
                if let Some(caps) = Regex::new(r"\+?(\d+)%").unwrap().captures(line) {
                    if let Some(val) = caps.get(1) {
                        self.quality = val.as_str().parse().ok();
                    }
                }
            }
        }
    }

    fn parse_armour(&mut self, section: &str) {
        for line in section.lines() {
            if line.contains("Armour:") {
                if let Some(caps) = PROP_VALUE_REGEX.captures(line) {
                    if let Some(val) = caps.get(1) {
                        self.armour = val.as_str().trim_end_matches('%').parse().ok();
                    }
                }
            }
        }
    }

    fn parse_energy_shield(&mut self, section: &str) {
        for line in section.lines() {
            if line.contains("Energy Shield:") {
                if let Some(caps) = PROP_VALUE_REGEX.captures(line) {
                    if let Some(val) = caps.get(1) {
                        self.energy_shield = val.as_str().trim_end_matches('%').parse().ok();
                    }
                }
            }
        }
    }

    fn parse_evasion(&mut self, section: &str) {
        for line in section.lines() {
            if line.contains("Evasion") {
                if let Some(caps) = PROP_VALUE_REGEX.captures(line) {
                    if let Some(val) = caps.get(1) {
                        self.evasion = val.as_str().trim_end_matches('%').parse().ok();
                    }
                }
            }
        }
    }

    fn parse_ward(&mut self, section: &str) {
        for line in section.lines() {
            if line.contains("Ward:") {
                if let Some(caps) = PROP_VALUE_REGEX.captures(line) {
                    if let Some(val) = caps.get(1) {
                        self.ward = val.as_str().trim_end_matches('%').parse().ok();
                    }
                }
            }
        }
    }

    fn parse_spirit(&mut self, section: &str) {
        for line in section.lines() {
            if line.contains("Spirit:") {
                if let Some(caps) = PROP_VALUE_REGEX.captures(line) {
                    if let Some(val) = caps.get(1) {
                        self.spirit = val.as_str().trim_end_matches('%').parse().ok();
                    }
                }
            }
        }
    }

    fn parse_block(&mut self, section: &str) {
        for line in section.lines() {
            // Handle multiple formats: "Block:", "Block chance:", "Chance to Block:"
            if line.contains("Block") && (line.contains(":") || line.contains("chance")) {
                if let Some(caps) = Regex::new(r"(\d+)%").unwrap().captures(line) {
                    if let Some(val) = caps.get(1) {
                        self.block = val.as_str().parse().ok();
                    }
                }
            }
        }
    }

    fn parse_granted_skill(&mut self, section: &str) {
        for line in section.lines() {
            if line.contains("Grants Skill:") {
                // Extract skill name after "Grants Skill: "
                if let Some(skill) = line.split(':').nth(1) {
                    self.granted_skill = Some(skill.trim().to_string());
                }
            }
        }
    }

    fn parse_physical_damage(&mut self, section: &str) {
        for line in section.lines() {
            if line.contains("Physical Damage:") {
                if let Some(caps) = Regex::new(r"(\d+)-(\d+)").unwrap().captures(line) {
                    let min: Option<u32> = caps.get(1).and_then(|m| m.as_str().parse().ok());
                    let max: Option<u32> = caps.get(2).and_then(|m| m.as_str().parse().ok());
                    if let (Some(min), Some(max)) = (min, max) {
                        self.physical_damage = Some((min, max));
                    }
                }
            }
        }
    }

    fn parse_fire_damage(&mut self, section: &str) {
        for line in section.lines() {
            if line.contains("Fire Damage:") {
                if let Some(caps) = Regex::new(r"(\d+)-(\d+)").unwrap().captures(line) {
                    let min: Option<u32> = caps.get(1).and_then(|m| m.as_str().parse().ok());
                    let max: Option<u32> = caps.get(2).and_then(|m| m.as_str().parse().ok());
                    if let (Some(min), Some(max)) = (min, max) {
                        self.fire_damage = Some((min, max));
                    }
                }
            }
        }
    }

    fn parse_cold_damage(&mut self, section: &str) {
        for line in section.lines() {
            if line.contains("Cold Damage:") {
                if let Some(caps) = Regex::new(r"(\d+)-(\d+)").unwrap().captures(line) {
                    let min: Option<u32> = caps.get(1).and_then(|m| m.as_str().parse().ok());
                    let max: Option<u32> = caps.get(2).and_then(|m| m.as_str().parse().ok());
                    if let (Some(min), Some(max)) = (min, max) {
                        self.cold_damage = Some((min, max));
                    }
                }
            }
        }
    }

    fn parse_lightning_damage(&mut self, section: &str) {
        for line in section.lines() {
            if line.contains("Lightning Damage:") {
                if let Some(caps) = Regex::new(r"(\d+)-(\d+)").unwrap().captures(line) {
                    let min: Option<u32> = caps.get(1).and_then(|m| m.as_str().parse().ok());
                    let max: Option<u32> = caps.get(2).and_then(|m| m.as_str().parse().ok());
                    if let (Some(min), Some(max)) = (min, max) {
                        self.lightning_damage = Some((min, max));
                    }
                }
            }
        }
    }

    fn parse_crit_chance(&mut self, section: &str) {
        for line in section.lines() {
            if line.contains("Critical Strike Chance:") {
                if let Some(caps) = Regex::new(r"(\d+(?:\.\d+)?)%").unwrap().captures(line) {
                    if let Some(val) = caps.get(1) {
                        self.crit_chance = val.as_str().parse().ok();
                    }
                }
            }
        }
    }

    fn parse_attack_speed(&mut self, section: &str) {
        for line in section.lines() {
            if line.contains("Attacks per Second:") {
                if let Some(caps) = Regex::new(r"(\d+(?:\.\d+)?)").unwrap().captures(line) {
                    if let Some(val) = caps.get(1) {
                        self.attack_speed = val.as_str().parse().ok();
                    }
                }
            }
        }
    }

    fn parse_reload_time(&mut self, section: &str) {
        for line in section.lines() {
            if line.contains("Reload Time:") {
                // Reload Time format: "Reload Time: 0.80 sec" or just "Reload Time: 0.80"
                if let Some(caps) = Regex::new(r"(\d+(?:\.\d+)?)").unwrap().captures(line) {
                    if let Some(val) = caps.get(1) {
                        self.reload_time = val.as_str().parse().ok();
                    }
                }
            }
        }
    }

    fn parse_map_tier(&mut self, section: &str) {
        for line in section.lines() {
            if line.contains("Map Tier:") || line.contains("Waystone Tier:") {
                if let Some(caps) = PROP_VALUE_REGEX.captures(line) {
                    if let Some(val) = caps.get(1) {
                        self.map_tier = val.as_str().trim_end_matches('%').parse().ok();
                    }
                }
            }
        }
    }

    fn parse_area_level(&mut self, section: &str) {
        for line in section.lines() {
            if line.contains("Area Level:") {
                if let Some(caps) = PROP_VALUE_REGEX.captures(line) {
                    if let Some(val) = caps.get(1) {
                        self.area_level = val.as_str().trim_end_matches('%').parse().ok();
                    }
                }
            }
        }
    }

    fn parse_talisman_tier(&mut self, section: &str) {
        for line in section.lines() {
            if line.contains("Talisman Tier:") {
                if let Some(caps) = PROP_VALUE_REGEX.captures(line) {
                    if let Some(val) = caps.get(1) {
                        self.talisman_tier = val.as_str().parse().ok();
                    }
                }
            }
        }
    }

    fn parse_scourge_tier(&mut self, section: &str) {
        for line in section.lines() {
            if line.contains("Scourge Tier:") {
                if let Some(caps) = PROP_VALUE_REGEX.captures(line) {
                    if let Some(val) = caps.get(1) {
                        self.scourge_tier = val.as_str().parse().ok();
                    }
                }
            }
        }
    }

    fn parse_memory_strands(&mut self, section: &str) {
        for line in section.lines() {
            if line.contains("Memory Strands:") {
                if let Some(caps) = PROP_VALUE_REGEX.captures(line) {
                    if let Some(val) = caps.get(1) {
                        self.memory_strands = val.as_str().parse().ok();
                    }
                }
            }
        }
    }

    // Waystone stat parsing - matching C# UpdateOption() logic
    // These properties appear as "Property: +X% (augmented)"
    fn parse_monster_pack_size(&mut self, section: &str) {
        for line in section.lines() {
            if line.contains("Monster Pack Size:") {
                // Extract value like "+20%" or "-10%"
                if let Some(caps) = Regex::new(r"([+-]?\d+)%").unwrap().captures(line) {
                    if let Some(val) = caps.get(1) {
                        self.monster_pack_size = val.as_str().parse().ok();
                    }
                }
            }
        }
    }

    fn parse_magic_monsters(&mut self, section: &str) {
        for line in section.lines() {
            if line.contains("Magic Monsters:") {
                if let Some(caps) = Regex::new(r"([+-]?\d+)%").unwrap().captures(line) {
                    if let Some(val) = caps.get(1) {
                        self.magic_monsters = val.as_str().parse().ok();
                    }
                }
            }
        }
    }

    fn parse_rare_monsters(&mut self, section: &str) {
        for line in section.lines() {
            if line.contains("Rare Monsters:") {
                if let Some(caps) = Regex::new(r"([+-]?\d+)%").unwrap().captures(line) {
                    if let Some(val) = caps.get(1) {
                        self.rare_monsters = val.as_str().parse().ok();
                    }
                }
            }
        }
    }

    fn parse_item_rarity_bonus(&mut self, section: &str) {
        for line in section.lines() {
            if line.contains("Item Rarity:") {
                if let Some(caps) = Regex::new(r"([+-]?\d+)%").unwrap().captures(line) {
                    if let Some(val) = caps.get(1) {
                        self.item_rarity_bonus = val.as_str().parse().ok();
                    }
                }
            }
        }
    }

    fn parse_item_quantity_bonus(&mut self, section: &str) {
        for line in section.lines() {
            if line.contains("Item Quantity:") {
                if let Some(caps) = Regex::new(r"([+-]?\d+)%").unwrap().captures(line) {
                    if let Some(val) = caps.get(1) {
                        self.item_quantity_bonus = val.as_str().parse().ok();
                    }
                }
            }
        }
    }

    fn parse_more_maps(&mut self, section: &str) {
        for line in section.lines() {
            if line.contains("More Maps:") {
                if let Some(caps) = Regex::new(r"([+-]?\d+)%").unwrap().captures(line) {
                    if let Some(val) = caps.get(1) {
                        self.more_maps = val.as_str().parse().ok();
                    }
                }
            }
        }
    }

    fn parse_more_scarabs(&mut self, section: &str) {
        for line in section.lines() {
            if line.contains("More Scarabs:") {
                if let Some(caps) = Regex::new(r"([+-]?\d+)%").unwrap().captures(line) {
                    if let Some(val) = caps.get(1) {
                        self.more_scarabs = val.as_str().parse().ok();
                    }
                }
            }
        }
    }

    fn parse_waystone_drop_chance(&mut self, section: &str) {
        for line in section.lines() {
            if line.contains("Waystone Drop Chance:") {
                if let Some(caps) = Regex::new(r"([+-]?\d+)%").unwrap().captures(line) {
                    if let Some(val) = caps.get(1) {
                        self.waystone_drop_chance = val.as_str().parse().ok();
                    }
                }
            }
        }
    }

    fn parse_sockets(&mut self, section: &str) {
        for line in section.lines() {
            if line.contains("Sockets:") {
                self.sockets = line
                    .split(':')
                    .nth(1)
                    .map(|s| s.trim().to_string());
            }
        }
    }

    fn parse_requirements(&mut self, section: &str) {
        // Regex for extracting a plain integer value after a colon (e.g., "Str: 120")
        let attr_regex = Regex::new(r":\s*(\d+)").unwrap();
        for line in section.lines() {
            let trimmed = line.trim();
            if let Some(caps) = LEVEL_REQ_REGEX.captures(trimmed) {
                if let Some(val) = caps.get(1) {
                    self.required_level = val.as_str().parse().ok();
                }
            } else if trimmed.starts_with("Str:") {
                if let Some(caps) = attr_regex.captures(trimmed) {
                    if let Some(val) = caps.get(1) {
                        self.req_str = val.as_str().parse().ok();
                    }
                }
            } else if trimmed.starts_with("Dex:") {
                if let Some(caps) = attr_regex.captures(trimmed) {
                    if let Some(val) = caps.get(1) {
                        self.req_dex = val.as_str().parse().ok();
                    }
                }
            } else if trimmed.starts_with("Int:") {
                if let Some(caps) = attr_regex.captures(trimmed) {
                    if let Some(val) = caps.get(1) {
                        self.req_int = val.as_str().parse().ok();
                    }
                }
            }
        }
    }

    fn parse_gem_level(&mut self, section: &str) {
        for line in section.lines() {
            let trimmed = line.trim();
            // Match "Level: 20" or "Level: 20 (Max)" but not "Item Level:"
            if trimmed.starts_with("Level:") {
                if let Some(caps) = LEVEL_REQ_REGEX.captures(trimmed) {
                    if let Some(val) = caps.get(1) {
                        self.gem_level = val.as_str().parse().ok();
                    }
                }
            }
        }
    }

    /// Categorize all mods by their affix type
    fn categorize_mods(&mut self) {
        for modifier in &self.all_mods {
            if modifier.affix_flag.implicit {
                self.implicits.push(modifier.clone());
            } else if modifier.affix_flag.enchant {
                self.enchants.push(modifier.clone());
            } else if modifier.affix_flag.crafted {
                self.crafted.push(modifier.clone());
            } else if modifier.affix_flag.fractured {
                self.fractured.push(modifier.clone());
            } else {
                self.explicits.push(modifier.clone());
            }
        }
    }

    /// Get display name (name for Rare/Unique, type for Normal/Magic)
    #[allow(dead_code)]
    pub fn display_name(&self) -> &str {
        if !self.name.is_empty() {
            &self.name
        } else {
            &self.type_line
        }
    }

    /// Check if this is a valid parsed item
    pub fn is_valid(&self) -> bool {
        !self.item_class.is_empty() || !self.type_line.is_empty()
    }

    /// Get calculated DPS for weapons
    #[allow(dead_code)]
    pub fn calculate_pdps(&self) -> Option<f64> {
        if let (Some((min, max)), Some(aps)) = (self.physical_damage, self.attack_speed) {
            Some(((min + max) as f64 / 2.0) * aps)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn poe2_tablet_with_a_waystone_mod_is_not_a_waystone() {
        // Dec 2 2026: "waystone" anywhere in the text made this a waystone, and
        // its mods were recorded as "New" waystone mods
        let clipboard = "Item Class: Tablet
Rarity: Magic
Precursor Tablet of the Sky
--------
Item Level: 79
--------
{ Prefix Modifier \"Bountiful\" }
12(10-15)% increased Quantity of Waystones found in Map
{ Suffix Modifier \"of the Spirits\" }
Map contains 1 additional Azmeri Spirit
--------
Can be used in a Map Device to add modifiers to a Map.";
        let item = ItemData::parse(clipboard, true);
        assert!(item.flag.tablet, "tablet flag");
        assert!(!item.flag.waystones, "a tablet mentioning waystones is not a waystone");
    }

    #[test]
    fn poe2_price_note_is_not_a_mod() {
        // A listed waystone copied from the seller's stash: the note line was read
        // as an Explicit mod (and recorded as a new waystone mod)
        let clipboard = "Item Class: Waystones
Rarity: Magic
Profane Waystone (Tier 10)
--------
Waystone Tier: 10
Waystone Drop Chance: +15% (augmented)
Item Rarity: +15% (augmented)
--------
Item Level: 76
--------
{ Prefix Modifier \"Profane\" (Tier: 1) }
Monsters deal 14(10-29)% of Damage as Extra Chaos
--------
Can be used in a Map Device, allowing you to enter a Map. Waystones can only be used once.
--------
Note: ~b/o 46 vaal";
        let item = ItemData::parse(clipboard, true);
        assert!(item.flag.waystones);
        assert!(!item.all_mods.iter().any(|m| m.raw_text.to_lowercase().contains("note:")), "price note read as a mod");
        assert!(item.all_mods.iter().any(|m| m.raw_text.contains("Extra Chaos")), "the real mod is still there");
    }

    #[test]
    fn poe2_unrevealed_desecrated_and_essence_mods() {
        // Advanced copy of a PoE2 body armour, Dec 1 2026
        let clipboard = "Item Class: Body Armours
Rarity: Rare
Kraken Curtain
Runeforged Vile Robe
--------
Energy Shield: 91 (augmented)
Runic Ward: 387
--------
Requires: Level 65, 121 Int
--------
Sockets: S S
--------
Item Level: 80
--------
{ Prefix Modifier \"Stalwart\" (Tier: 10) \u{2014} Life }
+56(40-59) to maximum Life
{ Prefix Modifier \"Exarch's\" (Tier: 2) \u{2014} Life, Energy Shield }
38(33-38)% increased Energy Shield
+40(33-41) to maximum Life
{ Crafted Prefix Modifier \"Essences\" \u{2014} Life }
8(8-10)% increased maximum Life
{ Suffix Modifier \"of the Savant\" (Tier: 2) \u{2014} Attribute }
+28(28-30) to Intelligence
{ Suffix Modifier \"of the Veil\" }
Desecrated Suffix";
        let item = ItemData::parse(clipboard, true);
        let find = |t: &str| item.all_mods.iter().find(|m| m.raw_text.contains(t)).unwrap_or_else(|| panic!("missing mod: {t}"));
        // "Runic Ward: 387" is a property, not a mod
        assert!(!item.all_mods.iter().any(|m| m.raw_text.contains("Runic Ward")), "Runic Ward read as a mod");
        // The essence prefix is crafted (searched in the Crafted category), still a prefix
        let essence = find("increased maximum Life");
        assert!(essence.affix_flag.crafted);
        assert_eq!(essence.mod_kind, ModKind::Prefix);
        // The unrevealed desecrated suffix: a placeholder, and the item is "Unrevealed"
        let hidden = find("Desecrated Suffix");
        assert!(hidden.affix_flag.veiled && hidden.affix_flag.desecrated);
        assert!(item.flag.veiled);
        // Hybrid prefix: two lines, second a continuation; normal mods untouched
        assert!(find("+40(33-41) to maximum Life").is_continuation);
        assert!(!find("to Intelligence").affix_flag.crafted);
        assert_eq!(item.type_line, "Runeforged Vile Robe");
        assert_eq!(item.all_mods.len(), 6);
    }

    #[test]
    fn poe2_mirrored_unique() {
        // Advanced copy of a mirrored PoE2 Loreweave, Dec 1 2026
        let clipboard = "Item Class: Body Armours
Rarity: Unique
Loreweave
Ornate Ringmail
--------
Armour: 749
Energy Shield: 220
--------
Requires: Level 43, 45 (unmet) Str, 45 Int
--------
Sockets: S S
--------
Item Level: 65
--------
{ Unique Modifier \u{2014} Damage, Physical, Attack }
Adds 1(1-4) to 12(8-12) Physical Damage to Attacks
{ Unique Modifier \u{2014} Attack }
+296(200-300) to Accuracy Rating
{ Unique Modifier \u{2014} Mana }
+30(20-30) to maximum Mana
{ Unique Modifier }
15(6-15)% increased Rarity of Items found
{ Unique Modifier \u{2014} Gem }
+4(2-5)% to Quality of all Skills
{ Unique Modifier \u{2014} Caster, Speed }
8(7-10)% increased Cast Speed
{ Unique Modifier \u{2014} Elemental, Chaos, Resistance }
Your Maximum Resistances are 76(75-80)% \u{2014} Unscalable Value
{ Unique Modifier }
You gain Onslaught for 4 seconds on Kill
{ Unique Modifier \u{2014} Elemental, Lightning }
Lightning Skills Chain +1 times
{ Unique Modifier }
Projectiles from Spells cannot Pierce \u{2014} Unscalable Value
--------
The collector need not even speak. Each ring
regaled them with tales of his conquest.
--------
Mirrored
--------
";
        let item = ItemData::parse(clipboard, true);
        assert!(item.flag.mirrored && !item.flag.corrupted && item.flag.unique);
        // 10 unique mods: the two-line flavour text and "(unmet)" requirement aren't mods
        assert_eq!(item.all_mods.len(), 10);
        assert!(!item.all_mods.iter().any(|m| m.raw_text.contains("regaled") || m.raw_text.contains("collector")));
        let adds = item.all_mods.iter().find(|m| m.raw_text.starts_with("Adds")).unwrap();
        assert_eq!(adds.values, vec![1.0, 12.0]);
        let max_res = item.all_mods.iter().find(|m| m.raw_text.contains("Maximum Resistances")).unwrap();
        assert!(max_res.is_unscalable);
    }

    #[test]
    fn poe2_fractured_quarterstaff_with_unrevealed_prefix() {
        // Advanced copy of a PoE2 quarterstaff, Dec 1 2026
        let clipboard = "Item Class: Quarterstaves
Rarity: Rare
Foe Roar
Sinister Quarterstaff
--------
Quality: +25% (augmented)
Physical Damage: 69-114 (augmented)
Cold Damage: 23-26 (cold)
Critical Hit Chance: 16.40% (augmented)
Attacks per Second: 1.40
--------
Requires: Level 67, 88 (augmented) Dex, 34 (augmented) Int
--------
Item Level: 72
--------
{ Fractured Prefix Modifier \"Frigid\" (Tier: 7) \u{2014} Damage, Elemental, Cold, Attack }
Adds 23(16-23) to 26(25-35) Cold Damage
{ Suffix Modifier \"of Ruin\" (Tier: 2) \u{2014} Attack, Critical }
+4.4(3.81-4.4)% to Critical Hit Chance
{ Suffix Modifier \"of the Worthy\" (Tier: 5) }
15% reduced Attribute Requirements
{ Prefix Modifier \"Veiled\" }
Desecrated Prefix
--------
Fractured Item
";
        let item = ItemData::parse(clipboard, true);
        let find = |t: &str| item.all_mods.iter().find(|m| m.raw_text.contains(t)).unwrap_or_else(|| panic!("missing mod: {t}"));
        assert!(item.flag.weapon && item.flag.fractured && item.flag.veiled);
        assert_eq!(item.all_mods.len(), 4, "properties and 'Fractured Item' are not mods");
        let cold = find("Cold Damage");
        assert!(cold.affix_flag.fractured);
        assert_eq!(cold.mod_kind, ModKind::Prefix, "a fractured prefix keeps its side (one Fractured badge)");
        assert_eq!((cold.values.clone(), cold.tier), (vec![23.0, 26.0], Some(7)));
        let crit = find("Critical Hit Chance");
        assert_eq!((crit.values.clone(), crit.tier_min, crit.tier_max), (vec![4.4], Some(3.81), Some(4.4)));
        assert_eq!(find("Attribute Requirements").tier, Some(5));
        assert!(find("Desecrated Prefix").affix_flag.veiled);
    }

    #[test]
    fn poe2_runes_desecrated_prefix_and_hinekoras_lock() {
        // Advanced copy of a PoE2 body armour, Dec 1 2026
        let clipboard = "Item Class: Body Armours
Rarity: Rare
Doom Shelter
Sleek Jacket
--------
Quality: +27% (augmented)
Evasion Rating: 1265 (augmented)
Energy Shield: 384 (augmented)
--------
Requires: Level 65, 67 (unmet) Dex, 67 Int
--------
Sockets: S S S
--------
Item Level: 82
--------
20% increased Armour, Evasion and Energy Shield (rune)
12% increased Rarity of Items found (rune)
Can roll Soul modifiers (rune)
--------
{ Prefix Modifier \"Banshee's\" (Tier: 1) \u{2014} Evasion, Energy Shield }
+150(142-161) to Evasion Rating
+45(43-48) to maximum Energy Shield
{ Prefix Modifier \"Incorporeal\" (Tier: 1) \u{2014} Evasion, Energy Shield }
109(101-110)% increased Evasion and Energy Shield
{ Desecrated Prefix Modifier \"Queen's\" (Tier: 1) }
+60(57-61) to Spirit
{ Fractured Suffix Modifier \"of Warping\" (Tier: 1) \u{2014} Evasion }
Gain Deflection Rating equal to 25(24-26)% of Evasion Rating
{ Suffix Modifier \"of the Soul\" (Tier: 1) \u{2014} Physical, Elemental, Fire, Cold, Lightning, Chaos, Ailment }
50(50-5)% reduced Duration of Ailments on You
{ Suffix Modifier \"of Exile\" (Tier: 2) \u{2014} Chaos, Resistance }
+22(20-23)% to Chaos Resistance
--------
Fractured Item
--------
Hinekora's Lock
--------
";
        let item = ItemData::parse(clipboard, true);
        let find = |t: &str| item.all_mods.iter().find(|m| m.raw_text.contains(t)).unwrap_or_else(|| panic!("missing mod: {t}"));
        assert_eq!(item.all_mods.len(), 10, "3 runes + 7 explicit lines; footers are not mods");
        assert!(item.flag.fractured && item.flag.foreseeing, "Fractured Item + Hinekora's Lock");
        // Runes, including "Can roll Soul modifiers"
        assert!(find("Can roll Soul modifiers").affix_flag.rune);
        assert!(find("Rarity of Items found").affix_flag.rune);
        // The revealed desecrated prefix: desecrated, still a prefix, header word known
        let spirit = find("to Spirit");
        assert!(spirit.affix_flag.desecrated);
        assert_eq!(spirit.mod_kind, ModKind::Prefix);
        assert!(spirit.descriptor_unknown.is_none());
        // Hybrid prefix and fractured suffix
        assert!(find("+45(43-48) to maximum Energy Shield").is_continuation);
        let deflect = find("Deflection Rating");
        assert!(deflect.affix_flag.fractured && deflect.mod_kind == ModKind::Suffix);
        // "50(50-5)% reduced": the stat is -50..-5 (game data), printed as magnitudes
        // in stat order → 5% to 50% reduced. Agora shows magnitudes: range 5..50.
        let ailments = find("Duration of Ailments");
        assert_eq!((ailments.values.clone(), ailments.tier_min, ailments.tier_max), (vec![50.0], Some(5.0), Some(50.0)));
    }

    #[test]
    fn poe2_sanctified_staff() {
        // Advanced copy of a sanctified PoE2 staff, Dec 1 2026
        let clipboard = "Item Class: Staves
Rarity: Rare
Glyph Spell
Pyrophyte Staff
--------
Quality: +20% (augmented)
--------
Requires: Level 62, 31 Int
--------
Sockets: S S
--------
Item Level: 82
--------
+1 to Level of all Spell Skills (rune)
Gain 5% of Damage as Extra Damage of all Elements (rune)
--------
Grants Skill: Level 18 Solar Orb
--------
{ Prefix Modifier \"Glyphic\" (Tier: 2) \u{2014} Damage, Caster }
187(189-208)% increased Spell Damage
{ Prefix Modifier \"Electrifying\" (Tier: 2) \u{2014} Damage, Elemental, Lightning }
Gain 63(49-54)% of Damage as Extra Lightning Damage
{ Desecrated Prefix Modifier \"Infernal\" (Tier: 2) \u{2014} Damage, Elemental, Fire }
Gain 64(49-54)% of Damage as Extra Fire Damage
{ Suffix Modifier \"of the Sorcerer\" (Tier: 1) \u{2014} Caster, Gem }
+5(5-6) to Level of all Spell Skills
{ Crafted Suffix Modifier \"of Calamity\" (Tier: 3) \u{2014} Caster, Critical }
68(70-79)% increased Critical Hit Chance for Spells
{ Crafted Suffix Modifier \"of the Stars\" }
46(39-47)% increased Cast Speed
Gain 15(11-16)% of Elemental Damage as Extra Cold Damage
--------
Sanctified
--------
";
        let item = ItemData::parse(clipboard, true);
        let find = |t: &str| item.all_mods.iter().find(|m| m.raw_text.contains(t)).unwrap_or_else(|| panic!("missing mod: {t}"));
        assert!(item.flag.sanctified && !item.flag.corrupted);
        assert_eq!(item.all_mods.len(), 9, "2 runes + 7 explicit lines; 'Sanctified' is not a mod");
        // Values outside their copied ranges are kept as they are
        let spell = find("increased Spell Damage");
        assert_eq!((spell.values.clone(), spell.tier_min, spell.tier_max), (vec![187.0], Some(189.0), Some(208.0)));
        assert!(find("Extra Fire Damage").affix_flag.desecrated);
        let crit = find("Critical Hit Chance for Spells");
        assert!(crit.affix_flag.crafted && crit.mod_kind == ModKind::Suffix);
        let cold = find("Extra Cold Damage");
        assert!(cold.affix_flag.crafted && cold.is_continuation, "crafted hybrid on two lines");
    }

    #[test]
    fn poe2_twice_corrupted_ring() {
        // Advanced copy of a twice-corrupted PoE2 ring, Dec 1 2026
        let clipboard = "Item Class: Rings
Rarity: Rare
Pandemonium Gyre
Gloam Ring
--------
Requires: Level 44
--------
Item Level: 81
--------
{ Corruption Enhancement \u{2014} Damage }
20(20-30)% increased Damage
{ Corruption Enhancement \u{2014} Damage, Critical }
20(15-20)% increased Critical Damage Bonus
--------
{ Implicit Modifier }
-1 Prefix Modifier allowed
+1 Suffix Modifier allowed
--------
{ Prefix Modifier \"Sanguine\" (Tier: 6) \u{2014} Life }
+39(30-39) to maximum Life
{ Prefix Modifier \"Cerulean\" (Tier: 8) \u{2014} Mana }
+62(55-64) to maximum Mana
{ Suffix Modifier \"of Osmosis\" (Tier: 5) \u{2014} Mana }
Gain 4(4-5) Mana per enemy killed
{ Suffix Modifier \"of the Kiln\" (Tier: 5) \u{2014} Elemental, Fire, Resistance }
+22(21-25)% to Fire Resistance
{ Suffix Modifier \"of the Seal\" (Tier: 8) \u{2014} Elemental, Cold, Resistance }
+6(6-10)% to Cold Resistance
{ Suffix Modifier \"of Euphoria\" (Tier: 2) \u{2014} Mana }
57(50-59)% increased Mana Regeneration Rate
--------
Twice Corrupted";
        let item = ItemData::parse(clipboard, true);
        let find = |t: &str| item.all_mods.iter().find(|m| m.raw_text.contains(t)).unwrap_or_else(|| panic!("missing mod: {t}"));
        let texts: Vec<&str> = item.all_mods.iter().map(|m| m.raw_text.as_str()).collect();
        println!("mods: {:#?}", texts);
        // Corrupted (twice): the item is corrupted, and twice
        assert!(item.flag.corrupted, "a twice-corrupted item is corrupted");
        assert!(item.flag.twice_corrupted, "twice corrupted is recognised");
        // Both corruption enhancements are enchants
        assert!(find("increased Damage").affix_flag.enchant);
        assert!(find("Critical Damage Bonus").affix_flag.enchant);
        // The implicit lines "-1 Prefix Modifier allowed" / "+1 Suffix Modifier allowed" are mods
        assert!(find("Prefix Modifier allowed").affix_flag.implicit);
        assert!(find("Suffix Modifier allowed").affix_flag.implicit);
        // Explicits are plain, and "Twice Corrupted" is not a mod
        assert!(!find("maximum Life").affix_flag.enchant);
        assert_eq!(item.all_mods.len(), 2 + 2 + 6, "{texts:?}");
    }

    #[test]
    fn poe2_corruption_enhancement_is_an_enchant() {
        // Advanced copy of a corrupted PoE2 staff, Dec 1 2026
        let clipboard = "Item Class: Staves
Rarity: Rare
Hate Spell
Paralysing Staff
--------
Requires: Level 64, 92 Int
--------
Item Level: 80
--------
{ Corruption Enhancement \u{2014} Caster, Speed }
13(10-15)% increased Cast Speed
--------
Grants Skill: Level 18 Enervating Nova
--------
{ Prefix Modifier \"Infernal\" (Tier: 2) \u{2014} Damage, Elemental, Fire }
Gain 49(49-54)% of Damage as Extra Fire Damage
{ Prefix Modifier \"Gentian\" (Tier: 4) \u{2014} Mana }
+183(179-208) to maximum Mana
{ Suffix Modifier \"of Ruin\" (Tier: 2) \u{2014} Caster, Critical }
83(80-89)% increased Critical Hit Chance for Spells
--------
Corrupted";
        let item = ItemData::parse(clipboard, true);
        let cast = item.all_mods.iter().find(|m| m.raw_text.contains("Cast Speed")).expect("cast speed");
        assert!(cast.affix_flag.enchant, "corruption enhancement → Enchant");
        assert!(item.enchants.iter().any(|m| m.raw_text.contains("Cast Speed")));
        let mana = item.all_mods.iter().find(|m| m.raw_text.contains("maximum Mana")).expect("mana");
        assert!(!mana.affix_flag.enchant && mana.descriptor_unknown.is_none());
    }

    #[test]
    fn poe2_vaal_unique_modifier_is_mutated() {
        // Advanced copy (Ctrl+Alt+C) of a corrupted Snakepit, Dec 1 2026
        let clipboard = "Item Class: Rings
Rarity: Unique
Snakepit
Pearl Ring
--------
Requires: Level 32
--------
Item Level: 79
--------
{ Implicit Modifier \u{2014} Caster, Speed }
8(7-10)% increased Cast Speed
--------
{ Vaal Unique Modifier \u{2014} Mana }
25(-30-30)% increased Mana Cost Efficiency
{ Unique Modifier \u{2014} Caster, Speed }
14(10-15)% increased Cast Speed
{ Unique Modifier }
Left ring slot: Projectiles from Spells Fork \u{2014} Unscalable Value
{ Unique Modifier }
Projectiles from Spells cannot Pierce \u{2014} Unscalable Value
--------
They wrap around you until your blood turns as cold as theirs.
--------
Corrupted";
        let item = ItemData::parse(clipboard, true);
        let find = |t: &str| item.all_mods.iter().find(|m| m.raw_text.contains(t)).unwrap_or_else(|| panic!("{t}"));
        assert!(find("Mana Cost Efficiency").affix_flag.mutated, "the Vaal Unique Modifier is mutated");
        assert!(!find("14(10-15)% increased Cast Speed").affix_flag.mutated);
        assert!(!find("8(7-10)% increased Cast Speed").affix_flag.mutated);
    }

    #[test]
    fn test_parse_rare_armour() {
        let clipboard = r#"Item Class: Body Armours
Rarity: Rare
Doom Shroud
Vaal Regalia
--------
Quality: +20% (augmented)
Energy Shield: 450 (augmented)
--------
Requirements:
Level: 68
Int: 194
--------
Item Level: 86
--------
+45 to maximum Life
+120 to maximum Energy Shield (35-45)
+42% to Fire Resistance (crafted)
--------
Corrupted"#;

        let item = ItemData::parse(clipboard, false);

        assert_eq!(item.item_class, "Body Armours");
        assert_eq!(item.rarity, "Rare");
        assert_eq!(item.name, "Doom Shroud");
        assert_eq!(item.type_line, "Vaal Regalia");
        assert_eq!(item.quality, Some(20));
        assert_eq!(item.energy_shield, Some(450));
        assert_eq!(item.item_level, Some(86));
        assert!(item.flag.corrupted);
        assert!(item.flag.rare);
        assert!(!item.all_mods.is_empty());
    }

    #[test]
    fn test_parse_unique_belt() {
        let clipboard = r#"Item Class: Belts
Rarity: Unique
Headhunter
Leather Belt
--------
Item Level: 43
--------
+40 to maximum Life (implicit)
--------
+60 to Strength
+70 to Dexterity
+50 to maximum Life"#;

        let item = ItemData::parse(clipboard, false);

        assert!(item.flag.unique);
        assert_eq!(item.name, "Headhunter");
        assert_eq!(item.type_line, "Leather Belt");
        assert_eq!(item.implicits.len(), 1);
    }

    #[test]
    fn test_parse_stack_size() {
        let clipboard = r#"Item Class: Stackable Currency
Rarity: Currency
Exalted Orb
--------
Stack Size: 1,234/5,000
--------
Augments a Rare item with a new random modifier"#;

        let item = ItemData::parse(clipboard, true);
        assert_eq!(item.stack_size, Some(1234));
        assert!(item.flag.currency);
    }

    #[test]
    fn test_parse_quality_with_type_qualifier() {
        // Quality with type qualifier (e.g., from catalysts) should be parsed as a property,
        // NOT as a mod in the mod list
        let clipboard = r#"Item Class: Belts
Rarity: Unique
Headhunter
Leather Belt
--------
Quality (Attribute Modifiers): +20% (augmented)
--------
Item Level: 43
--------
+30 to maximum Life (implicit)
--------
+60 to Strength
+70 to Dexterity
+50 to maximum Life"#;

        let item = ItemData::parse(clipboard, false);

        // Quality should be extracted as a property
        assert_eq!(item.quality, Some(20));

        // "Quality (Attribute Modifiers)" should NOT appear as a mod
        for m in &item.all_mods {
            assert!(
                !m.parsed_text.to_lowercase().contains("quality"),
                "Quality line should not appear as a mod: '{}'", m.parsed_text
            );
        }
    }

    #[test]
    fn test_parse_waystone() {
        let clipboard = r#"Item Class: Waystones
Rarity: Rare
Vaal Waystone
--------
Waystone Tier: 10
Area Level: 75
--------
Monsters deal 80% extra Physical Damage as Fire
Players are cursed with Temporal Chains — Unscalable Value"#;

        let item = ItemData::parse(clipboard, true);

        assert!(item.flag.waystones);
        assert_eq!(item.map_tier, Some(10));
        assert_eq!(item.area_level, Some(75));
    }

    #[test]
    fn test_parse_normal_item() {
        let clipboard = r#"Item Class: Helmets
Rarity: Normal
Iron Hat
--------
Armour: 15
--------
Item Level: 5"#;

        let item = ItemData::parse(clipboard, false);

        assert!(item.flag.normal);
        assert_eq!(item.name, "Iron Hat"); // Falls back to type_line
        assert_eq!(item.type_line, "Iron Hat");
        assert_eq!(item.armour, Some(15));
    }

    // Tests for is_flavor_section() - Bug 6 fix

    #[test]
    fn test_unquoted_flavor_section() {
        // Darkness Enthroned flavor text - no numbers, no mod indicators
        let flavor = "Kulemak sat triumphant, raising the crown.\n\
                      Darkness coiled the world in eternal night.\n\
                      Victory, a mere moment, came crashing down.\n\
                      No conqueror, no conquered, only searing Light.";
        assert!(is_flavor_section(flavor));
    }

    #[test]
    fn test_mod_section_with_numbers() {
        // Real mod section - has numbers
        let mods = "+40 to maximum Life\n\
                    +30% to Fire Resistance";
        assert!(!is_flavor_section(mods));
    }

    #[test]
    fn test_mod_section_with_indicators() {
        // Has (implicit) indicator
        let mods = "Flasks gain some charges per Second (implicit)";
        assert!(!is_flavor_section(mods));
    }

    #[test]
    fn test_influence_section() {
        // Influence marker should NOT be treated as flavor
        let influence = "Shaper Item";
        assert!(!is_flavor_section(influence));
    }

    #[test]
    fn test_quoted_flavor_text() {
        // Quoted flavor text - starts with quote
        let flavor = "\"A man's soul rules from a cavern of bone,\n\
                      from a throne of blood and marrow.\"";
        assert!(is_flavor_section(flavor));
    }

    #[test]
    fn test_usage_instructions() {
        // Usage instruction - should be treated as flavor
        let usage = "Right click to drink. Can only hold charges while in belt.";
        assert!(is_flavor_section(usage));
    }

    #[test]
    fn test_map_usage_instruction() {
        // Map/waystone usage instruction
        let usage = "Can be used in a Map Device, allowing you to enter a Map.";
        assert!(is_flavor_section(usage));
    }

    #[test]
    fn test_attribution_line() {
        // Attribution line "- Author Name"
        let flavor = "- Lavianga, Advisor to Kaom";
        assert!(is_flavor_section(flavor));
    }

    #[test]
    fn test_empty_section() {
        // Empty section = flavor
        let empty = "";
        assert!(is_flavor_section(empty));
    }

    #[test]
    fn test_crafted_mod_indicator() {
        // Crafted mod indicator should not be flavor
        let mods = "+42% to Fire Resistance (crafted)";
        assert!(!is_flavor_section(mods));
    }

    #[test]
    fn test_rune_mod_indicator() {
        // PoE2 rune mod indicator should not be flavor
        let mods = "Gain some effect (rune)";
        assert!(!is_flavor_section(mods));
    }

    #[test]
    fn test_darkness_enthroned_full_item() {
        // Full Darkness Enthroned unique item - flavor should NOT appear in mods
        let clipboard = r#"Item Class: Belts
Rarity: Unique
Darkness Enthroned
Stygian Vise
--------
Has 2 Abyssal Sockets
--------
75% increased Effect of Socketed Abyss Jewels
--------
Kulemak sat triumphant, raising the crown.
Darkness coiled the world in eternal night.
Victory, a mere moment, came crashing down.
No conqueror, no conquered, only searing Light."#;

        let item = ItemData::parse(clipboard, false);

        assert!(item.flag.unique);
        assert_eq!(item.name, "Darkness Enthroned");

        // The flavor text should NOT be in the mods list
        for mod_item in &item.all_mods {
            assert!(!mod_item.raw_text.contains("Kulemak"),
                "Flavor text 'Kulemak sat triumphant...' should not be in mods");
            assert!(!mod_item.raw_text.contains("Darkness coiled"),
                "Flavor text 'Darkness coiled...' should not be in mods");
        }
    }

    // ========================================
    // Flask Property Section Skipping Tests
    // ========================================

    #[test]
    fn test_unique_flask_skips_property_section() {
        // Cinderswallow Urn - unique utility flask
        // Section 1 (properties) should be skipped, only actual mods parsed
        let clipboard = r#"Item Class: Utility Flasks
Rarity: Unique
Cinderswallow Urn
Silver Flask
--------
Lasts 5.00 Seconds
Consumes 40 of 60 Charges on use
Currently has 0 Charges
20% increased Charge Recovery
--------
Grants Onslaught during effect
--------
Right click to drink. Can only hold charges while in belt."#;

        let item = ItemData::parse(clipboard, false);

        assert!(item.flag.unique);
        assert!(item.flag.flask);
        assert_eq!(item.name, "Cinderswallow Urn");

        // "Lasts 5.00 Seconds" should NOT be in mods (flask property section skipped)
        for mod_item in &item.all_mods {
            assert!(!mod_item.raw_text.contains("Lasts 5.00"),
                "Flask property 'Lasts 5.00 Seconds' should not be in mods");
            assert!(!mod_item.raw_text.contains("Consumes 40"),
                "Flask property 'Consumes 40 of 60' should not be in mods");
            assert!(!mod_item.raw_text.contains("Currently has"),
                "Flask property 'Currently has 0 Charges' should not be in mods");
            assert!(!mod_item.raw_text.contains("Charge Recovery"),
                "Flask property '20% increased Charge Recovery' should not be in mods (it's in the properties section)");
        }
    }

    #[test]
    fn test_rare_flask_skips_property_section_keeps_mods() {
        // Rare flask - properties section skipped, but actual mod section parsed
        let clipboard = r#"Item Class: Life Flasks
Rarity: Magic
Ample Hallowed Life Flask of Heat
--------
Lasts 6.50 Seconds
Consumes 7 of 42 Charges on use
Currently has 42 Charges
--------
46% increased Amount Recovered
Immunity to Freeze and Chill during Effect
--------
Right click to drink. Can only hold charges while in belt."#;

        let item = ItemData::parse(clipboard, false);

        assert!(item.flag.flask);

        // Flask properties should NOT be in mods
        for mod_item in &item.all_mods {
            assert!(!mod_item.raw_text.contains("Lasts 6.50"),
                "Flask property should not be in mods");
            assert!(!mod_item.raw_text.contains("Consumes 7"),
                "Flask property should not be in mods");
        }

        // Actual mods SHOULD be parsed
        let mod_texts: Vec<&str> = item.all_mods.iter().map(|m| m.parsed_text.as_str()).collect();
        assert!(mod_texts.iter().any(|t| t.contains("increased Amount Recovered")),
            "Flask mod '46% increased Amount Recovered' should be in mods, got: {:?}", mod_texts);
    }

    // ========================================
    // Unique Item Mod Labeling Tests
    // ========================================

    #[test]
    fn test_unique_item_mods_labeled_as_unique() {
        // Headhunter - unique belt with implicit and explicit mods
        let clipboard = r#"Item Class: Belts
Rarity: Unique
Headhunter
Leather Belt
--------
Item Level: 43
--------
+40 to maximum Life (implicit)
--------
+60 to Strength
+70 to Dexterity
+50 to maximum Life"#;

        let item = ItemData::parse(clipboard, false);

        assert!(item.flag.unique);

        // Implicit mod should stay as Implicit
        let implicit_mods: Vec<&ItemModifier> = item.all_mods.iter()
            .filter(|m| m.affix_flag.implicit)
            .collect();
        assert_eq!(implicit_mods.len(), 1);
        assert_eq!(implicit_mods[0].mod_kind, ModKind::Implicit);

        // Unmarked mods on unique items should be labeled as Unique
        let unique_mods: Vec<&ItemModifier> = item.all_mods.iter()
            .filter(|m| m.mod_kind == ModKind::Unique)
            .collect();
        assert!(unique_mods.len() >= 3,
            "Expected 3 unique mods (+Str, +Dex, +Life), got: {}", unique_mods.len());

        // Each unique mod should have tier_label "U"
        for m in &unique_mods {
            assert_eq!(m.tier_label, Some("U".to_string()),
                "Unique mod '{}' should have tier_label 'U'", m.parsed_text);
        }
    }

    #[test]
    fn test_rare_item_mods_not_labeled_as_unique() {
        // Rare item - mods should NOT be labeled as Unique
        let clipboard = r#"Item Class: Body Armours
Rarity: Rare
Doom Shroud
Vaal Regalia
--------
Item Level: 86
--------
+45 to maximum Life
+120 to maximum Energy Shield
+42% to Fire Resistance (crafted)"#;

        let item = ItemData::parse(clipboard, false);

        assert!(item.flag.rare);
        assert!(!item.flag.unique);

        // No mods should be labeled as Unique
        let unique_mods: Vec<&ItemModifier> = item.all_mods.iter()
            .filter(|m| m.mod_kind == ModKind::Unique)
            .collect();
        assert!(unique_mods.is_empty(),
            "Rare item should have no Unique mods, got: {:?}",
            unique_mods.iter().map(|m| &m.parsed_text).collect::<Vec<_>>());

        // Crafted mod should remain Crafted
        let crafted_mods: Vec<&ItemModifier> = item.all_mods.iter()
            .filter(|m| m.affix_flag.crafted)
            .collect();
        assert_eq!(crafted_mods.len(), 1);
        assert_eq!(crafted_mods[0].mod_kind, ModKind::Crafted);
    }

    #[test]
    fn test_unique_item_with_descriptor_keeps_descriptor_kind() {
        // Unique item with Advanced Mod Descriptions - descriptor should take priority
        let clipboard = r#"Item Class: Belts
Rarity: Unique
Headhunter
Leather Belt
--------
Item Level: 43
--------
+40 to maximum Life (implicit)
--------
{ Unique Modifier — Unique }
+60 to Strength"#;

        let item = ItemData::parse(clipboard, false);

        assert!(item.flag.unique);

        // Mod with { Unique Modifier } descriptor already has ModKind::Unique from parsing
        // The post-categorization step should not interfere since mod_kind != Unknown
        let str_mod = item.all_mods.iter()
            .find(|m| m.parsed_text.contains("Strength"))
            .expect("Should find +60 to Strength mod");
        assert_eq!(str_mod.mod_kind, ModKind::Unique);
    }
}
