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
  /** What the search filtered on: the result list's columns */
  columns: ResultColumn[];
  /** The request's GGG `query` object ("Searched with" line above the results) */
  query?: unknown;
  /** When GGG answered the search (unix seconds); older than now when a quick
   *  price check reused an identical recent search */
  searched_at?: number;
  /** Set when the same search was sent too often and this earlier answer was
   *  reused instead (GGG blocks repeated requests): unix seconds from which it
   *  can be sent again */
  fresh_after?: number | null;
}

/** A column of the result list: one value the search filtered on (trade_api::ResultColumn) */
export interface ResultColumn {
  /** "stat": from the listing's mod lines; "prop": from its properties / item level */
  kind: 'stat' | 'prop';
  /** stat: stat key without category ("stat_123"), matched with MatchedMod.stat; prop: filter id ("es") */
  key: string;
  /** Filter id as sent ("explicit.stat_123") */
  id: string;
  /** Trade wording ("#% increased Critical Hit Chance") or a property label */
  text: string;
  min: number | null;
  max: number | null;
  /** stat: line families of other columns for the same stat ("implicit" on the
   *  explicit column when a unique has both): their lines are never this
   *  column's (see `lineFamily`) */
  others?: string[];
  /** A unique's roll found on the listings (`rollColumns`), not in the search:
   *  sorting by it first adds the rolls to the search (count, min 0) */
  fromListings?: boolean;
}

/** A listing's line matching a searched stat */
export interface MatchedMod {
  text: string;
  tier: string;
  /** "explicit", "desecrated", "rune", "pseudo", ... */
  kind: string;
  /** Stat id of the line ("explicit.stat_123") */
  id: string;
  /** Stat key without category: matches ResultColumn.key */
  stat: string;
  /** Numbers shown in the line */
  values: number[];
  /** A corruption-mutated (PoE2) / Foulborn (PoE1) mod */
  mutated?: boolean;
}

/** One mod line for the expanded view (trade_api::ModDetail) */
export interface ModDetail {
  /** 'veiled': a PoE2 unrevealed desecrated mod (only its side is known) */
  section: 'enchant' | 'implicit' | 'rune' | 'explicit' | 'fractured' | 'crafted' | 'desecrated' | 'scourge' | 'utility' | 'veiled';
  text: string;
  tier: string;
  affix: 'prefix' | 'suffix' | '';
  /** Every affix feeding the line ("" when unnamed): affixes are counted over these */
  affix_names?: string[];
  /** The tier of each of those affixes ("P4", "S2"): each counts on its own side */
  affix_tiers?: string[];
  /** Set where the line's domain differs from its section (desecrated inside explicit) */
  domain?: string;
  /** Roll range of each number in the line for its tier */
  ranges?: [number, number][];
  searched: boolean;
  /** Stat key without category ("stat_123"): lines up the same stat across listings */
  stat?: string;
  /** The full trade stat id ("fractured.stat_123"): "Add mods to filters" uses it as is */
  stat_id?: string;
  /** The line's values: numbers at the template's "#" positions (fixed numbers in the wording excluded) */
  values?: number[];
  /** Trade-site template when the line matches it ("#% chance ... fire 2 additional Projectiles") */
  template?: string;
  /** A corruption-mutated (PoE2) / Foulborn (PoE1) mod */
  mutated?: boolean;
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
  /** The item's art (GGG's image server; https://web.poecdn.com only) */
  icon?: string | null;
  /** GGG's base type (a magic item's type line carries its affixes) */
  base_type?: string | null;
  price_amount: number | null;
  price_currency: string | null;
  seller: string;
  listed_time: string;
  /** Token the trade site's "Travel to Hideout" button sends (instant-buyout listings) */
  hideout_token?: string;
  /** Per explicit line: domain when not plain "explicit" (PoE2 sends desecrated
   *  mods inside the explicit list, marked only by this) */
  explicit_mod_domains?: string[];
  is_poe2?: boolean;
  /** Lines matching the searched stats: text, tier label, kind ("explicit", "desecrated", "pseudo", ...) */
  matched_mods?: MatchedMod[];
  /** Every mod line with tier, affix side, roll range (expanded view) */
  mod_details?: ModDetail[];
  frame_type: number;
  /** GGG's rarity text ("Normal", "Magic", "Rare", "Unique"); prefer it via itemFrame() */
  rarity?: string;
  // Enhanced item fields
  ilvl?: number;
  corrupted?: boolean;
  mirrored?: boolean;
  identified?: boolean;
  synthesised?: boolean;
  /** Item states GGG flags (trade_api::ITEM_STATES): "corrupted", "duplicated"
   *  (mirrored), "split", "sanctified", "unmodifiable", "mutated" (Foulborn) ... */
  states?: string[];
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
  /** Requirements as GGG lists them (Level, Str ...), same shape as properties */
  requirements?: ItemProperty[];
  /** Sockets like the game: PoE1 "R-G-B B", PoE2 the count */
  sockets?: string;
  /** The listing's note ("~b/o 1 divine") */
  note?: string;
  /** Inventory size in cells (the item art's shape) */
  w?: number;
  h?: number;
  /** Every socket in order, with what sits in it */
  socket_slots?: SocketSlot[];
}

/** One socket of a listing (GGG's ItemSocket + its socketed item) */
export interface SocketSlot {
  /** Link group (PoE1: same group = linked) */
  group: number;
  /** PoE1: R, G, B, W, A (abyss), DV (delve) */
  colour?: string;
  /** PoE2: gem, jewel or rune */
  kind?: string;
  filled?: { name: string; icon?: string; lines?: string[] };
}

/** Mod with tier information for display */
export interface ModWithTier {
  text: string;
  tier: number | null;
  tier_label: string; // "P1", "S2", "I", etc.
  is_prefix: boolean;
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

/** poe.ninja's price of one unique (services/unique_pricing_service.rs) */
export interface UniquePrice {
  name: string;
  base_type: string;
  /** poe.ninja's variant label (PoE1), e.g. "Armour/ES" */
  variant: string | null;
  /** 5 / 6 for linked copies (PoE1) */
  links: number | null;
  relic: boolean;
  foulborn: boolean;
  corrupted: boolean;
  chaos: number;
  divine: number;
  /** PoE2 only */
  exalted: number | null;
  listings: number;
  change_7d: number | null;
  icon: string | null;
}

/** Result of `lookup_unique_price` */
export interface UniquePriceLookup {
  /** matched: `best` is this item. ambiguous: several variants fit equally.
   *  candidates: unidentified, `alternatives` = the uniques on this base. */
  status: 'matched' | 'ambiguous' | 'candidates' | 'not_found';
  best: UniquePrice | null;
  alternatives: UniquePrice[];
  notes: string[];
  /** Unix seconds */
  fetched_at: number;
  league: string;
  is_poe2: boolean;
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
  /** Latest daily rate of each currency the item really traded in (cross-rate check) */
  latest_rates?: PairRate[];
  /** Units traded per day point, all pairs together (volume bars) */
  daily_volume?: { daysAgo: number; units: number }[];
}

/** One trading pair's latest daily rate (poe.ninja details) */
export interface PairRate {
  /** "chaos" | "divine" | "exalted" */
  id: string;
  /** Units of that currency per item */
  rate: number;
  /** That day's volume in the primary currency (PoE1 chaos, PoE2 Divine) */
  volume: number;
  daysAgo: number;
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
  /** The same price in the other denominations, for the chart tooltip */
  alt?: { label: string; value: number }[];
}

/** In-game description of a currency-type item (RePoE; item_description_service.rs) */
export interface ItemDescription {
  item_class: string;
  description: string[];
  directions: string;
  stack_size: number | null;
  /** Runes / soul cores: effect per equipment slot */
  effects: { target: string; lines: string[] }[];
  required_level: number | null;
  limit: string | null;
  /** Gem tags ("Support", "Lineage", "Attack") */
  tags: string[];
}

/** A filter entry returned by the search_filters Tauri command */
/** "Search Items" result: a unique (name + base) or a base type (name null) */
export interface ItemSearchResult {
  name: string | null;
  type: string;
  category: string;
}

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
  /** The words it was found with (Add Stat Filters), offered again when changing it */
  query?: string;
}

/** A live search (backend live_search_service::LiveSearchInfo) */
export interface LiveSearchInfo {
  id: string;
  name: string;
  is_poe2: boolean;
  /** API form: "poe2/<league>" for PoE2 */
  league: string;
  trade_url: string;
  saved_search_id: string | null;
  status: 'connecting' | 'live' | 'reconnecting' | 'error' | 'stopped';
  message: string | null;
  started_at: number;
  item_count: number;
  /** The trade query it watches (see utils/querySummary.ts) */
  query: unknown;
  /** What the query filters on: the feed's columns */
  columns?: ResultColumn[];
}

/** One listing in the live feed */
export interface LiveFeedEntry {
  /** unique per arrival (a relisted item arrives again) */
  key: string;
  searchId: string;
  /** ms since epoch */
  receivedAt: number;
  item: TradeResultItem;
}
