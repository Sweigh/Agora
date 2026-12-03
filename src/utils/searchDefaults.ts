/**
 * Settings → Search: defaults for every price check (config `search_defaults`,
 * `config_service::SearchDefaults`; the backend repairs missing / unknown values).
 */

import type { ItemData } from "../types";
import { emptyGenericValue, type FilterSelectionState } from "./tradeFilters";

/** Which items search by their base type */
export type BaseTypeMode = "always" | "normal_magic" | "never";

export interface SearchDefaults {
  include_category: boolean;
  /** LEGACY on/off; the backend keeps it in step with base_type_mode */
  include_base_type: boolean;
  base_type_mode: BaseTypeMode;
  include_rarity: boolean;
  search_fractured_as_fractured: boolean;
  /** Default Listing type (query.status) */
  listing_status: string;
  /** One listing per seller (trade_filters.collapse) */
  collapse_by_account: boolean;
}

export const DEFAULT_SEARCH_DEFAULTS: SearchDefaults = {
  include_category: true,
  include_base_type: true,
  base_type_mode: "normal_magic",
  include_rarity: true,
  search_fractured_as_fractured: true,
  listing_status: "securable",
  collapse_by_account: false,
};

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
