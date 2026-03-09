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
}

export interface ModTierResult {
  mod_text: string;
  stat_id: string | null;
  tier: number | null; // 1 = T1, 2 = T2, etc. null = unknown
  values: number[];
  mod_group: string | null;
  min: number | null;
  max: number | null;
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
