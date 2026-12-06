/**
 * Settings → Search: defaults for every price check (config `search_defaults`,
 * `config_service::SearchDefaults`; the backend repairs missing / unknown values).
 */

import type { ItemData } from "../types";
import { emptyGenericValue, type FilterSelectionState } from "./tradeFilters";
import type { MinMode, SmartDefaultOptions } from "./smartDefaults";

/** Which items search by their base type */
export type BaseTypeMode = "always" | "normal_magic" | "never";

export interface SearchDefaults {
  include_category: boolean;
  /** LEGACY on/off; the backend keeps it in step with base_type_mode */
  include_base_type: boolean;
  base_type_mode: BaseTypeMode;
  include_rarity: boolean;
  search_fractured_as_fractured: boolean;
  /** PoE2: desecrated mods start as Desecrated (true) or Explicit (any source) */
  search_desecrated_as_desecrated: boolean;
  /** Default Listing type (query.status) */
  listing_status: string;
  /** One listing per seller (trade_filters.collapse) */
  collapse_by_account: boolean;
  /** Rare items: affixes up to this tier start enabled (1-3) */
  rare_max_tier: number;
  /** Rare items with none: their best-tier affixes instead */
  rare_best_mods_fallback: boolean;
  /** Where an enabled mod's minimum starts */
  min_mode: MinMode;
  /** Percent below the item's roll for min_mode "below_own" (1-50) */
  min_below_pct: number;
  /** "mods": each life / resistance line; "totals": GGG's pseudo totals */
  life_res_mode: "mods" | "totals";
  /** Uniques: an enabled roll's minimum = its roll less this % of the roll
   *  range (0-50; 0 = exact) */
  unique_roll_tolerance: number;
  /** Uniques: filter every roll, not only when there are 3 or fewer */
  unique_filter_all_rolls: boolean;
}

export const DEFAULT_SEARCH_DEFAULTS: SearchDefaults = {
  include_category: true,
  include_base_type: true,
  base_type_mode: "normal_magic",
  include_rarity: true,
  search_fractured_as_fractured: true,
  search_desecrated_as_desecrated: true,
  listing_status: "securable",
  collapse_by_account: false,
  rare_max_tier: 2,
  rare_best_mods_fallback: true,
  min_mode: "tier_floor",
  min_below_pct: 10,
  life_res_mode: "mods",
  unique_roll_tolerance: 10,
  unique_filter_all_rolls: false,
};

export const RARE_TIER_OPTIONS: { id: number; label: string }[] = [
  { id: 1, label: "T1 only" },
  { id: 2, label: "T1–T2" },
  { id: 3, label: "T1–T3" },
];

export const MIN_MODE_OPTIONS: { id: MinMode; label: string }[] = [
  { id: "tier_floor", label: "Bottom of the mod's tier" },
  { id: "own_value", label: "The item's own roll" },
  { id: "below_own", label: "A percentage below its roll" },
];

export const LIFE_RES_OPTIONS: { id: SearchDefaults["life_res_mode"]; label: string }[] = [
  { id: "mods", label: "Each mod" },
  { id: "totals", label: "Totals" },
];

/** The mod choices of a price check's defaults (smartDefaults.ts). Missing
 *  fields (an older backend) keep today's behaviour. */
export function smartOptionsFrom(d: Partial<SearchDefaults> | null | undefined): SmartDefaultOptions {
  return {
    rareMaxTier: d?.rare_max_tier ?? 2,
    rareFallback: d?.rare_best_mods_fallback ?? true,
    minMode: d?.min_mode ?? "tier_floor",
    minBelowPct: d?.min_below_pct ?? 10,
    lifeResTotals: d?.life_res_mode === "totals",
    uniqueTolerancePct: d?.unique_roll_tolerance ?? 10,
    uniqueFilterAll: d?.unique_filter_all_rolls ?? false,
  };
}

/** Listing types, in the trade site's order and wording (status_filters) */
export const LISTING_STATUS_OPTIONS: { id: string; label: string }[] = [
  { id: "securable", label: "Instant Buyout" },
  { id: "available", label: "Instant Buyout and In Person" },
  { id: "onlineleague", label: "In Person (Online in League)" },
  { id: "online", label: "In Person (Online)" },
  { id: "any", label: "Any" },
];

/**
 * The base type a price check starts with ("" = none).
 * Maps and waystones always use it (the base is the map). Otherwise:
 * "always" every item, "normal_magic" all but rares and jewels (their mods set
 * the price), "never" none. Uniques search by name in the backend either way.
 */
export function defaultBaseType(item: ItemData, mode: BaseTypeMode): string {
  const base = item.type_line ?? "";
  if (item.flag.map || item.flag.waystones) return base;
  switch (mode) {
    case "always": return base;
    case "never": return "";
    default: return item.flag.rare || item.flag.jewel ? "" : base;
  }
}

/** Apply "One listing per seller" to a set of generic selections (on or off) */
export function withCollapseDefault(s: FilterSelectionState, collapse: boolean): FilterSelectionState {
  const groups = { ...s.groups };
  const tf = groups.trade_filters ?? { disabled: false, filters: {} };
  const filters = { ...tf.filters };
  if (collapse) filters.collapse = { ...emptyGenericValue(), option: "true" };
  else delete filters.collapse;
  groups.trade_filters = { ...tf, filters };
  return { ...s, groups };
}
