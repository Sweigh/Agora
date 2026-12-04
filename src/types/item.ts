/**
 * Item-related type definitions
 * Matches Rust parser structures from tauri/src-tauri/src/parser/
 */

/** Affix flags indicating mod type */
export interface AffixFlag {
  crafted: boolean;
  enchant: boolean;
  implicit: boolean;
  fractured: boolean;
  scourged: boolean;
  augmented: boolean;
  rune: boolean;
  desecrated: boolean;
  mutated: boolean;
  veiled: boolean;
  parsed_data: string;
}

/** Modifier kind (prefix, suffix, implicit, etc.) */
export type ModKind = 'prefix' | 'suffix' | 'implicit' | 'rune' | 'unique' | 'crafted' | 'enchant' | 'fractured' | 'desecrated' | 'scourge' | 'searingexarch' | 'eaterofworlds' | 'shaper' | 'elder' | 'crusader' | 'redeemer' | 'hunter' | 'warlord' | 'unknown';

/** Tier range info for a single tier within a mod family */
export interface TierRangeInfo {
  tier: number;
  name: string;
  min: number[];
  max: number[];
}

/** Single modifier on an item */
export interface ItemModifier {
  raw_text: string;
  parsed_text: string;
  affix_flag: AffixFlag;
  tier_min: number | null;
  tier_max: number | null;
  values: number[];
  is_negative: boolean;
  is_unscalable: boolean;
  /** Whether this mod uses exact value matching (min=max) in trade search */
  use_exact_value?: boolean;
  /** Modifier kind (prefix, suffix, implicit, etc.) - from descriptor line */
  mod_kind: ModKind;
  /** Tier number (1-7) from descriptor line "(Tier: 6)" */
  tier: number | null;
  /** Combined tier label for display: "P5", "S2", "I", etc. */
  tier_label: string | null;
  /** Whether this is a continuation line of a multi-line mod (shares descriptor with previous line) */
  is_continuation: boolean;
  /** Whether this mod comes from an essence (descriptor name contains "Essence") */
  is_essence: boolean;
  /** Affix display name from descriptor (e.g., "Tyrannical") */
  descriptor_name?: string;
  /** Eldritch tier name (e.g., "Grand", "Lesser") - from eldritch descriptor */
  eldritch_tier_name?: string;
  /** Absolute minimum stat value across all tiers */
  all_tier_min?: number;
  /** Absolute maximum stat value across all tiers */
  all_tier_max?: number;
  /** All tiers for this mod family */
  all_tiers?: TierRangeInfo[];
  /** Whether tier data lookup was attempted but validation failed */
  tier_data_failed?: boolean;
  /** Whether value exceeds normal range due to Kalandra mirroring */
  mirrored_beyond_range?: boolean;
  /** Value outside its tier range because the item is sanctified (PoE2) */
  sanctified_beyond_range?: boolean;
}

/** Item type/state flags */
export interface ItemFlag {
  /** PoE1 "Blighted" / "Blight-ravaged" map (prefix stripped from type_line) */
  blighted?: boolean;
  blight_ravaged?: boolean;
  normal: boolean;
  magic: boolean;
  rare: boolean;
  unique: boolean;
  currency: boolean;
  gem: boolean;
  divination_card: boolean;
  identified: boolean;
  corrupted: boolean;
  /** "Twice Corrupted" (PoE2): also `corrupted` */
  twice_corrupted?: boolean;
  mirrored: boolean;
  unmodifiable: boolean;
  split: boolean;
  /** "Sanctified" (PoE2): rerolled values, can't be modified */
  sanctified?: boolean;
  synthesised: boolean;
  // Misc trade filter flags
  foulborn: boolean;
  foreseeing: boolean;
  fractured: boolean;
  veiled: boolean;
  crafted_mod: boolean;
  foil_variant: boolean;
  transfigured: boolean;
  crucible: boolean;
  scourged: boolean;
  vaal_gem: boolean;
  alternate_art: boolean;
  imbued: boolean;
  // Equipment/item type flags
  weapon: boolean;
  armour: boolean;
  accessory: boolean;
  jewel: boolean;
  flask: boolean;
  map: boolean;
  waystones: boolean;
  /** PoE2 Precursor Tablet */
  tablet: boolean;
  temple: boolean;
  shaper: boolean;
  elder: boolean;
  crusader: boolean;
  redeemer: boolean;
  hunter: boolean;
  warlord: boolean;
  searing_exarch: boolean;
  eater_of_worlds: boolean;
  item_class: string;
}

/** Calculated pseudo-stats from item mods */
export interface PseudoStats {
  total_life: number;                  // flat life + Strength (PoE1 ×0.5, PoE2 ×2)
  total_elemental_resistance: number;  // fire + cold + lightning
  total_resistance: number;            // elemental + chaos
  total_energy_shield: number;
  /** Indices into all_mods of the flat "+# to maximum Life" lines (not Strength) */
  life_mods?: number[];
  /** Indices into all_mods of the lines that add any resistance */
  resistance_mods?: number[];
}

/** A categorized line of item description text */
export interface DescriptionLine {
  text: string;
  /** "effect", "detail", "usage", or "flavor" */
  category: string;
}

/** Full parsed item data */
export interface ItemData {
  raw_text: string;
  is_poe2: boolean;
  item_class: string;
  rarity: string;
  name: string;
  type_line: string;
  flag: ItemFlag;
  item_level: number | null;
  quality: number | null;
  armour: number | null;
  energy_shield: number | null;
  evasion: number | null;
  ward: number | null;
  spirit: number | null;
  block: number | null;
  granted_skill: string | null;
  physical_damage: [number, number] | null;
  fire_damage: [number, number] | null;
  cold_damage: [number, number] | null;
  lightning_damage: [number, number] | null;
  crit_chance: number | null;
  attack_speed: number | null;
  weapon_range: number | null;
  reload_time: number | null;
  map_tier: number | null;
  area_level: number | null;
  // Waystone-specific stats (PoE2)
  monster_pack_size: number | null;
  magic_monsters: number | null;
  rare_monsters: number | null;
  item_rarity_bonus: number | null;
  item_quantity_bonus: number | null;
  more_maps: number | null;
  more_scarabs: number | null;
  waystone_drop_chance: number | null;
  required_level: number | null;
  req_str: number | null;
  req_dex: number | null;
  req_int: number | null;
  gem_level: number | null;
  // Misc properties
  talisman_tier: number | null;
  gem_experience: number | null;
  scourge_tier: number | null;
  memory_strands: number | null;
  stored_experience: number | null;
  sockets: string | null;
  socket_count: number | null;
  largest_link: number | null;
  /** Items in this stack (currency, cards): "Stack Size: 15/20" → 15 */
  stack_size?: number | null;
  implicits: ItemModifier[];
  explicits: ItemModifier[];
  enchants: ItemModifier[];
  crafted: ItemModifier[];
  fractured: ItemModifier[];
  all_mods: ItemModifier[];
  // Calculated pseudo-stats
  pseudo_stats: PseudoStats | null;
  // Description/flavor text lines (currency details, div card text, usage instructions)
  description: DescriptionLine[];
  // Temple room names from Chronicle of Atzoatl "Open Rooms:" section
  temple_rooms: string[];
  built_in_support: string | null;
}

/** Payload from Rust item-copied event */
export interface ItemCopiedPayload {
  clipboard_text: string;
  game_version: number; // 0 = PoE1, 1 = PoE2
  hotkey: string;
  item: ItemData | null;
}
