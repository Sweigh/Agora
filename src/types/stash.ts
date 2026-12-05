/**
 * Stash tab analyzer types
 * Used for fetching stash tabs, analyzing item mod tiers, and displaying results
 */

export interface StashTab {
  id: string;
  name: string;
  tab_type: string; // "NormalStash", "PremiumStash", "QuadStash", etc.
  index: number;    // 0-based tab index (required for character-window API)
  children?: StashTab[]; // For folder tabs
}

export interface StashItem {
  id: string;
  name: string;
  type_line: string;
  base_type: string;
  rarity?: string; // "Normal", "Magic", "Rare", "Unique"
  ilvl: number;
  icon: string;
  identified: boolean;
  explicit_mods: string[];
  implicit_mods: string[];
  crafted_mods: string[];
  fractured_mods: string[];
  w: number; // Width in grid squares
  h: number; // Height in grid squares
  mod_tiers: ModTierResult[];
  tier_score: number; // Count of T1+T2 mods
  tab_id: string; // Which stash tab this item belongs to
  tab_name: string; // Tab display name
  /** Equipment slot from the base ("ring", "body_armour", "sword", "jewel" …; "" unknown). PoE1 stash only. */
  slot?: string;
  /** Prefixes / suffixes used (explicit, crafted, fractured), from GGG's data; null when unknown. PoE1 stash only. */
  affixes?: { prefixes: number; suffixes: number } | null;
}

export interface ModTierResult {
  mod_text: string;
  stat_id: string | null;
  tier: number | null; // 1 = T1, 2 = T2, etc. null = unknown
  values: number[];
  mod_group: string | null;
  min: number | null;
  max: number | null;
  /** GGG's side of the mod ("P1" / "S3" in its data); null when unknown */
  affix?: "prefix" | "suffix" | null;
}

export interface StashScanStatus {
  last_scan_time: string | null;
  items_analyzed: number;
  items_flagged: number;
  is_scanning: boolean;
  next_scan_secs: number;
}

export interface StashPreferences {
  monitored_tabs: string[];
  min_score: number | null;
  view_mode: string | null;
  auto_poll: boolean | null;
  item_filter: string | null;
}

// ============================================================
// PoE2 listings (trade-search based — PoE2 has no stash API)
// ============================================================

export interface Poe2Price {
  type: string | null; // "~b/o" | "~price" | ...
  amount: number;
  currency: string;
}

/** PoE2 item in the StashItem shape plus PoE2-only mod lists. */
export interface Poe2Item extends StashItem {
  rune_mods: string[];
  enchant_mods: string[];
  desecrated_mods: string[];
  corrupted: boolean;
  /** "api" = tiers from the trade API, "text" = text-based fallback, "none" */
  tier_source: string;
}

export interface Poe2ListedItem extends Poe2Item {
  /** market = Instant Buyout (listing has a gold fee); public = public stash tab (in person) */
  kind: "market" | "public";
  price: Poe2Price | null;
  listed_at: string | null; // RFC 3339
  stash_x: number | null;
  stash_y: number | null;
  /** trade listing id (empty in caches from before Nov 30 2026) */
  listing_id?: string;
}

export interface Poe2SoldItem {
  sold_at: string; // RFC 3339
  price: Poe2Price | null;
  item: Poe2Item;
}

export interface Poe2ListingsCache {
  league: string;
  scanned_at: string; // RFC 3339
  total: number;
  truncated: boolean;
  items: Poe2ListedItem[];
  /** scan stopped while fetching: items are only those fetched so far (the next scan resumes) */
  partial?: boolean;
}

export interface Poe2SoldHistoryCache {
  league: string;
  fetched_at: string; // RFC 3339
  items: Poe2SoldItem[];
  from_cache: boolean;
}

export interface Poe2ScanProgress {
  league: string;
  phase: "search" | "fetch";
  /** search: unique listings found so far; fetch: items fetched */
  fetched: number;
  /** search: account's total listings; fetch: items to fetch */
  total: number;
  /** trade searches made so far (the scan splits searches: GGG returns max 100 ids each) */
  searches: number;
  /** seconds the scan is waiting for the rate limiter (background priority); 0 = not waiting */
  wait_secs?: number;
}
