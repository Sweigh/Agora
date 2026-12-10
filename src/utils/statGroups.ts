/**
 * Extra stat groups (in-game "Stat Filters" group types).
 *
 * The item's own mods, pseudo rows and "Add Stat Filters" list form the main
 * "And" group (built by the backend). These are additional groups the user
 * adds below it; the backend appends them to query.stats (StatGroupInput).
 */

import type { FilterSearchResult } from "../types";

export type StatGroupType = "and" | "not" | "if" | "count" | "weight" | "weight2";

/** GGG's group types, in the trade site's order, with a one-line explanation. */
export const STAT_GROUP_TYPES: { id: StatGroupType; label: string; hint: string }[] = [
  { id: "and", label: "And", hint: "Every stat in this group must match." },
  { id: "not", label: "Not", hint: "Excludes items that have any of these stats." },
  { id: "if", label: "If", hint: "Each stat is optional, but if the item has it, its value must be in range." },
  { id: "count", label: "Count", hint: "At least Min (and at most Max) of these stats must match." },
  { id: "weight", label: "Weighted Sum", hint: "The sum of each stat's value × its weight must be within Min–Max." },
  { id: "weight2", label: "Weighted Sum v2", hint: "The trade site's newer weighted sum: value × weight, summed, within Min–Max." },
];

export const isWeighted = (t: StatGroupType) => t === "weight" || t === "weight2";

/** Types the main Stat Filters list can take (the item's mods, pseudo rows and
 *  Add Stat Filters). Weighted sums need a weight on every stat: extra groups only. */
export type MainGroupType = "and" | "not" | "if" | "count";
export const MAIN_GROUP_TYPES = STAT_GROUP_TYPES.filter((t): t is { id: MainGroupType; label: string; hint: string } =>
  t.id === "and" || t.id === "not" || t.id === "if" || t.id === "count");

export interface MainGroupState {
  type: MainGroupType;
  /** Count only: how many of the stats must match */
  min: number | null;
  max: number | null;
}
export const defaultMainGroup = (): MainGroupState => ({ type: "and", min: null, max: null });

/** Payload for search_trade's `mainStatGroup`: null for And (the default) */
export function toApiMainGroup(g: MainGroupState) {
  if (g.type === "and") return null;
  return { type: g.type, min: g.type === "count" ? g.min : null, max: g.type === "count" ? g.max : null, disabled: false, filters: [] };
}
export const hasGroupRange = (t: StatGroupType) => t === "count" || isWeighted(t);

export interface StatGroupFilterState {
  id: string;
  text: string;
  category: string;
  enabled: boolean;
  min: number | null;
  max: number | null;
  /** Weighted groups only (default 1) */
  weight: number | null;
}

export interface StatGroupState {
  /** Local identity for list rendering */
  key: number;
  type: StatGroupType;
  /** Section checkbox off → group sent with disabled: true */
  enabled: boolean;
  min: number | null;
  max: number | null;
  filters: StatGroupFilterState[];
}

let nextKey = 1;
export const newStatGroup = (type: StatGroupType): StatGroupState => ({
  key: nextKey++, type, enabled: true, min: null, max: null, filters: [],
});

export const newGroupFilter = (r: FilterSearchResult): StatGroupFilterState => ({
  id: r.id, text: r.text, category: r.category, enabled: true, min: null, max: null, weight: 1,
});

/** Payload for the backend's StatGroupInput (groups without stats are skipped). */
export function toApiStatGroups(groups: StatGroupState[]) {
  return groups
    .filter((g) => g.filters.length > 0)
    .map((g) => ({
      type: g.type,
      min: hasGroupRange(g.type) ? g.min : null,
      max: hasGroupRange(g.type) ? g.max : null,
      disabled: !g.enabled,
      filters: g.filters.map((f) => ({
        id: f.id,
        min: f.min,
        max: f.max,
        weight: isWeighted(g.type) ? f.weight ?? 1 : null,
        disabled: !f.enabled,
      })),
    }));
}
