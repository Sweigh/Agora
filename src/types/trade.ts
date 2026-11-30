/**
 * Trade-related type definitions
 * Used for trade API interactions and search results
 */

/** A base type result returned by the search_bases Tauri command */
export interface BaseSearchResult {
  name: string;      // e.g., "Hubris Circlet"
  category: string;  // e.g., "armour.helmet"; empty if unknown
}

/** User adjustment for a mod's min/max search values */
export interface ModAdjustment {
  mod_index: number;
  min: number | null;
  max: number | null;
}

/** Pseudo stat rows shown under the mod list (keys of PseudoStats) */
export type PseudoKey = 'total_life' | 'total_elemental_resistance' | 'total_resistance' | 'total_energy_shield';

/** Per-row pseudo filter state; sent as a stat filter with the row's pseudo.* id */
export interface PseudoFilterState {
  enabled: boolean;
  min: number | null;
  max: number | null;
}

/** @deprecated Used only by the dead context/ files; see PseudoKey / PseudoFilterState */
/** Pseudo-mod filter settings for trade search */
export interface PseudoModFilters {
  total_life_enabled: boolean;
  total_life_min: number | null;
  total_life_max: number | null;
  total_resistance_enabled: boolean;
  total_resistance_min: number | null;
  total_resistance_max: number | null;
  total_energy_shield_enabled: boolean;
  total_energy_shield_min: number | null;
  total_energy_shield_max: number | null;
}

/** Single stat filter for trade search */
export interface StatFilter {
  enabled: boolean;
  min: number | null;
  max: number | null;
}

/** All stat filters for trade search (equipment_filters + misc_filters) */
export interface StatFilters {
  // misc_filters
  item_level: StatFilter;
  quality: StatFilter;
  // equipment_filters - defensive
  armour: StatFilter;
  energy_shield: StatFilter;
  evasion: StatFilter;
  ward: StatFilter;
  spirit: StatFilter;
  block: StatFilter;
  // equipment_filters - weapon
  physical_dps: StatFilter;
  elemental_dps: StatFilter;
  total_dps: StatFilter;    // PoE2 only
  crit_chance: StatFilter;
  attack_speed: StatFilter;
  // map/waystone filters
  map_tier: StatFilter;
  area_level: StatFilter;
  // waystone stats (map_filters)
  waystone_drop_chance: StatFilter;
  monster_pack_size: StatFilter;
  magic_monsters: StatFilter;
  rare_monsters: StatFilter;
  item_rarity_bonus: StatFilter;
  item_quantity_bonus: StatFilter;  // → map_iiq (PoE1 maps)
  more_maps: StatFilter;            // → map_more_maps (Nightmare Maps)
  more_scarabs: StatFilter;         // → map_more_scarabs (Nightmare Maps)
  // socket_filters (PoE1)
  sockets: StatFilter;
  links: StatFilter;
  // gem filters
  gem_level: StatFilter;
  // memory filters (PoE1)
  memory_strands: StatFilter;
  // requirement filters
  req_level: StatFilter;
  req_str: StatFilter;
  req_dex: StatFilter;
  req_int: StatFilter;
}

/** Search result from trade API (includes query info for fetching) */
export interface SearchResult {
  trade_url: string;
  query_id: string;
  result_ids: string[];
  total: number;
}

/** Item property from fetch API (e.g., "Armour", "Quality") */
export interface ItemProperty {
  name: string;
  values: [string, number][];
  display_mode: number;
  property_type?: number;
}

/** Item influences from fetch API */
export interface ItemInfluences {
  shaper?: boolean;
  elder?: boolean;
  crusader?: boolean;
  hunter?: boolean;
  redeemer?: boolean;
  warlord?: boolean;
}

/** Individual trade result item from fetch API (includes full item details) */
export interface TradeResultItem {
  id: string;
  name: string;
  type_line: string;
  price_amount: number | null;
  price_currency: string | null;
  seller: string;
  listed_time: string;
  frame_type: number;
  // Enhanced item fields
  ilvl?: number;
  corrupted?: boolean;
  mirrored?: boolean;
  identified?: boolean;
  synthesised?: boolean;
  // Mod arrays
  implicit_mods?: string[];
  explicit_mods?: string[];
  crafted_mods?: string[];
  enchant_mods?: string[];
  fractured_mods?: string[];
  rune_mods?: string[];
  utility_mods?: string[];
  desecrated_mods?: string[];
  scourge_mods?: string[];
  // Properties and influences
  properties?: ItemProperty[];
  influences?: ItemInfluences;
  // Tier counts from extended.mods data
  tier_t1_count?: number;
  tier_t2_count?: number;
  tier_t3plus_count?: number;
  // Per-mod tier labels (parallel arrays to mod text arrays)
  explicit_mod_tiers?: string[];
  fractured_mod_tiers?: string[];
  implicit_mod_tiers?: string[];
}

/** Mod with tier information for display */
export interface ModWithTier {
  text: string;
  tier: number | null;
  tier_label: string; // "P1", "S2", "I", etc.
  is_prefix: boolean;
}

/** Position for popup placement */
export interface PopupPosition {
  x: number;
  y: number;
}

/** Pinned popup state */
export interface PinnedPopup {
  id: string;
  item: TradeResultItem;
  position: PopupPosition;
}

// =============================================================================
// Results Tab Types
// =============================================================================

// =============================================================================
// Currency Exchange & Pricing Types
// =============================================================================

/** Currency pricing snapshot from poe.ninja / Poe2Scout */
export interface PricingSnapshot {
  items: PricingItem[];
  high_tier_currency_name: string;
  categories: string[];
  error_message: string | null;
  data_timestamp: string | null;
  data_source: string | null;
  fetch_time: string;
  data_unchanged: boolean;
  /** League/game this snapshot is for. Optional: not yet sent by the backend; when
   *  present the background-refresh listener uses them to drop mismatched snapshots. */
  league?: string;
  is_poe2?: boolean;
}

/** Individual currency pricing item */
export interface PricingItem {
  id: string;
  name: string;
  icon: string | null;
  category: string;
  chaos_value: number;
  high_tier_value: number;
  change_7d: number | null;
  ninja_api_type: string | null;
  details_id: string | null;
  volume: number | null;
  /** Which denomination has the highest trading volume (e.g., "divine", "chaos") */
  max_volume_currency: string | null;
  /** Exchange rate for the highest-volume denomination */
  max_volume_rate: number | null;
  /** 7-day sparkline data points from poe.ninja (PoE1 only) */
  sparkline_data?: (number | null)[] | null;
}

/** A single data point from poe.ninja's currency history endpoint */
export interface CurrencyHistoryPoint {
  count: number;
  value: number;
  daysAgo: number;
}

/** History data for one currency pair (e.g. "chaos", "divine") */
export interface HistoryPairData {
  id: string;
  points: CurrencyHistoryPoint[];
}

/** Full history response containing all available pairs */
export interface CurrencyHistoryResponse {
  pairs: HistoryPairData[];
}

/** Timestamped price point from hourly pricing updates (session-only) */
export interface HourlyPricePoint {
  timestamp: number;      // Unix seconds (UTC)
  chaosValue: number;
  highTierValue: number;
  volume?: number | null;  // Trade volume (optional, absent in old data)
}

/** Unified chart data point using Unix timestamps */
export interface ChartDataPoint {
  time: number;           // Unix seconds for lightweight-charts UTCTimestamp
  value: number;
  volume?: number | null; // Trade volume (only present for hourly data points)
}

/** Currency entry from Currency.json/CurrencyTwo.json */
export interface CurrencyEntry {
  id: string;
  text: string;
  image: string;
  category: string;
}

/** A filter entry returned by the search_filters Tauri command */
export interface FilterSearchResult {
  id: string;
  text: string;
  category: string; // "Explicit", "Implicit", "Pseudo", etc.
}

/** A manually-added stat filter selected from the filter database search UI */
export interface AdditionalModFilter {
  id: string;
  text: string;
  category: string;
  enabled: boolean;
  min: number | null;
  max: number | null;
  option?: string;  // e.g., "1" for Open Room (temple filters)
}
