/**
 * Human-readable summary of a GGG trade query (what a live or saved search
 * looks for): item, category, rarity, stat filters and other filters.
 */

import { getCategoryLabel } from "./itemCategoryMap";

type Json = any; // eslint-disable-line @typescript-eslint/no-explicit-any

const RARITY: Record<string, string> = {
  normal: "Normal",
  magic: "Magic",
  rare: "Rare",
  unique: "Unique",
  uniquefoil: "Foil unique",
  nonunique: "Any non-unique",
};

const STATUS: Record<string, string> = {
  securable: "Instant buyout",
  online: "Online sellers",
  onlineleague: "Online in league",
  available: "In person",
  any: "Any listing",
};

const GROUP_LABEL: Record<string, string> = {
  not: "Not",
  if: "If",
  count: "Count",
  weight: "Weighted",
  weight2: "Weighted v2",
};

export interface QueryStat {
  id: string;
  min?: number | null;
  max?: number | null;
  /** "" for the main "and" group, else e.g. "Not", "Count ≥ 2" */
  group: string;
}

export interface QuerySummary {
  /** Short line: "Breach Ring · Rare · 3 stat filters · Instant buyout" */
  line: string;
  stats: QueryStat[];
  /** Other filters, e.g. "Item level ≥ 75" */
  others: string[];
}

const optionOf = (v: Json): string | null =>
  typeof v === "string" ? v : v && typeof v === "object" && typeof v.option === "string" ? v.option : null;

/** "≥ 60", "≤ 10", "60–80", "" */
export function formatRange(min?: number | null, max?: number | null): string {
  const hasMin = min !== undefined && min !== null;
  const hasMax = max !== undefined && max !== null;
  if (hasMin && hasMax) return min === max ? `= ${min}` : `${min}–${max}`;
  if (hasMin) return `≥ ${min}`;
  if (hasMax) return `≤ ${max}`;
  return "";
}

const pretty = (id: string) => {
  const s = id.replace(/_/g, " ").trim();
  return s.charAt(0).toUpperCase() + s.slice(1);
};

/** A short name for what the query looks for: "Breach Ring", "Ingenuity Utility
 *  Belt", "Rare Ring"; null when it names no item, category or rarity. */
export function queryTitle(query: Json, isPoe2: boolean): string | null {
  const q = query && typeof query === "object" ? query : {};
  const item = [optionOf(q.name), optionOf(q.type)].filter(Boolean).join(" ");
  if (item) return item;
  const tf = q.filters?.type_filters?.disabled ? {} : q.filters?.type_filters?.filters ?? {};
  const category = optionOf(tf.category);
  const rarity = optionOf(tf.rarity);
  const rarityLabel = rarity ? RARITY[rarity] ?? pretty(rarity) : "";
  if (category) return [rarityLabel, getCategoryLabel(category, isPoe2)].filter(Boolean).join(" ");
  return rarityLabel ? `${rarityLabel} items` : null;
}

/** The item kind a query looks for, without a unique's name: its base type
 *  ("Dueling Wand"), else rarity + category ("Rare Wand"), else a unique's
 *  name; null when it sets none of these. Shown on saved searches, whose own name is often the item's. */
export function queryBaseTitle(query: Json, isPoe2: boolean): string | null {
  const q = query && typeof query === "object" ? query : {};
  const type = optionOf(q.type);
  if (type) return type;
  // A unique searched by name alone: its name
  return queryTitle({ ...q, name: undefined, type: undefined }, isPoe2) ?? optionOf(q.name);
}

/** The item part of a query, for an item-tooltip style card: a unique's name,
 *  the base type (else the category), the rarity id ("unique", "rare", …). */
export function queryItem(query: Json, isPoe2: boolean): { name: string | null; base: string | null; rarity: string | null } {
  const q = query && typeof query === "object" ? query : {};
  const tf = q.filters?.type_filters?.disabled ? {} : q.filters?.type_filters?.filters ?? {};
  const category = optionOf(tf.category);
  return {
    name: optionOf(q.name),
    base: optionOf(q.type) ?? (category ? getCategoryLabel(category, isPoe2) : null),
    rarity: optionOf(tf.rarity),
  };
}

/** The unique a query searches for by name ("Alpha's Howl"), or null. Every
 *  listing of such a search is that unique, so an unidentified one (GGG sends
 *  it without a name) can be shown under it. */
export function queryUniqueName(query: Json): string | null {
  return optionOf(query?.name);
}

/** "Instant buyout", "Online sellers", …; null when the query sets none */
export function queryStatusLabel(query: Json): string | null {
  const status = optionOf(query?.status);
  return status ? STATUS[status] ?? pretty(status) : null;
}

/** "Unique", "Rare", "Any non-unique", … */
export const rarityLabel = (id: string): string => RARITY[id] ?? pretty(id);

export function summarizeQuery(query: Json, isPoe2: boolean): QuerySummary {
  const q = query && typeof query === "object" ? query : {};
  const parts: string[] = [];

  const name = optionOf(q.name);
  const type = optionOf(q.type);
  const item = [name, type].filter(Boolean).join(" ");
  if (item) parts.push(item);

  const typeFilters = q.filters?.type_filters?.disabled ? {} : q.filters?.type_filters?.filters ?? {};
  const category = optionOf(typeFilters.category);
  if (category && !type) parts.push(getCategoryLabel(category, isPoe2));
  const rarity = optionOf(typeFilters.rarity);
  if (rarity) parts.push(RARITY[rarity] ?? pretty(rarity));
  if (!item && !category && !rarity) parts.push("Any item");

  // Stat filters (enabled ones of enabled groups). A count group with min 0
  // matches every item: a unique's rolls shown as result columns without
  // narrowing the search, counted apart as "N rolls shown".
  const stats: QueryStat[] = [];
  let compared = 0;
  for (const g of Array.isArray(q.stats) ? q.stats : []) {
    if (!g || g.disabled) continue;
    if (g.type === "count" && (g.value?.min ?? 0) <= 0 && g.value?.max == null) {
      compared += (Array.isArray(g.filters) ? g.filters : []).filter((f: Json) => f?.id && !f.disabled).length;
      continue;
    }
    let label = GROUP_LABEL[g.type] ?? "";
    const range = formatRange(g.value?.min, g.value?.max);
    if (label && range && (g.type === "count" || g.type?.startsWith("weight"))) label = `${label} ${range}`;
    for (const f of Array.isArray(g.filters) ? g.filters : []) {
      if (!f?.id || f.disabled) continue;
      stats.push({ id: f.id, min: f.value?.min, max: f.value?.max, group: label });
    }
  }
  if (stats.length > 0) parts.push(`${stats.length} stat filter${stats.length === 1 ? "" : "s"}`);
  if (compared > 0) parts.push(`${compared} roll${compared === 1 ? "" : "s"} shown`);

  // Other filters (category/rarity are already in the line)
  const others: string[] = [];
  const groups = q.filters && typeof q.filters === "object" && !Array.isArray(q.filters) ? q.filters : {};
  for (const [groupId, group] of Object.entries<Json>(groups)) {
    if (!group || group.disabled) continue;
    for (const [id, v] of Object.entries<Json>(group.filters ?? {})) {
      if (groupId === "type_filters" && (id === "category" || id === "rarity")) continue;
      if (v === null || v === undefined) continue;
      const opt = optionOf(v);
      const range = typeof v === "object" ? formatRange(v.min, v.max) : "";
      const input = typeof v === "object" && typeof v.input === "string" ? v.input : "";
      const value = [opt && opt !== "" ? pretty(String(opt)) : "", range, input].filter(Boolean).join(" ");
      others.push(value ? `${pretty(id)}: ${value}` : pretty(id));
    }
  }
  if (others.length > 0) parts.push(`${others.length} other filter${others.length === 1 ? "" : "s"}`);

  const status = optionOf(q.status);
  if (status) parts.push(STATUS[status] ?? pretty(status));

  return { line: parts.join(" · "), stats, others };
}
