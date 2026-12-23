/**
 * Data-driven trade filters.
 *
 * The filter UI is rendered from GGG's own filter definitions
 * (GET /api/trade2/data/filters, /api/trade/data/filters; backend command
 * `get_trade_filter_defs`), so every filter the trade site offers is available
 * with the site's own labels, and filters added by future leagues appear
 * without code changes.
 *
 * Each filter is bound to one of:
 * - "stat":   Agora's typed, item-aware StatFilters (item level, defences, DPS,
 *             map stats, requirements, ...) — pre-filled from the item, sent by
 *             the backend's typed request builder;
 * - "toggle": Agora's typed tri-state SearchToggles (corrupted, mirrored, ...);
 * - "rarity": SearchToggles.rarity_value;
 * - "generic": everything else, keyed by GGG's ids and sent as FilterSelections
 *             (backend merges them into the request JSON).
 * A filter is only bound to typed state for the game whose backend path
 * actually emits it (e.g. Fractured is typed in PoE1, generic in PoE2).
 */

import type { ItemData, StatFilters } from "../types";
import { mapItemClassToCategory } from "./itemCategoryMap";

// ---------------------------------------------------------------------------
// GGG definition types
// ---------------------------------------------------------------------------

export interface FilterOptionDef {
  id: string | null;
  text: string;
}

export interface FilterDef {
  id: string;
  text?: string;
  tip?: string;
  minMax?: boolean;
  fullSpan?: boolean;
  halfSpan?: boolean;
  /** PoE1 Sockets / Link Groups: also take R/G/B/W counts */
  sockets?: boolean;
  option?: { options: FilterOptionDef[] };
  input?: { placeholder?: string };
}

export interface FilterGroupDef {
  id: string;
  title?: string;
  hidden?: boolean;
  filters: FilterDef[];
}

// ---------------------------------------------------------------------------
// Selection state (generic filters)
// ---------------------------------------------------------------------------

export interface GenericFilterValue {
  /** Range filters: the row checkbox. Option/input filters are active when set. */
  enabled: boolean;
  min: number | null;
  max: number | null;
  option: string | null;
  input: string | null;
  /** PoE1 Sockets / Link Groups: required socket colours */
  r?: number | null;
  g?: number | null;
  b?: number | null;
  w?: number | null;
}

export interface GroupSelectionState {
  /** Section on/off checkbox is OFF → GGG ignores the whole group */
  disabled: boolean;
  filters: Record<string, GenericFilterValue>;
}

export interface FilterSelectionState {
  /** Listing type (query.status.option) */
  status: string;
  /** "Search Items" picked a unique: its name (the base goes in base_type_value) */
  name: string | null;
  groups: Record<string, GroupSelectionState>;
}

/** Agora's default listing type: Instant Buyout (as in the in-game Market). */
export const DEFAULT_STATUS = "securable";

export const emptyGenericValue = (): GenericFilterValue => ({
  enabled: false, min: null, max: null, option: null, input: null,
});

export const emptySelections = (): FilterSelectionState => ({ status: DEFAULT_STATUS, name: null, groups: {} });

/** Payload for the backend's `FilterSelections` (only what is set is sent). */
export interface ApiFilterSelections {
  status: string | null;
  name: string | null;
  groups: Record<string, { disabled: boolean; filters: Record<string, ApiFilterValue> }>;
}

type ApiFilterValue = { min?: number; max?: number; option?: string; input?: string; r?: number; g?: number; b?: number; w?: number };
export const SOCKET_COLOURS = ["r", "g", "b", "w"] as const;

export function toApiSelections(state: FilterSelectionState): ApiFilterSelections {
  const groups: ApiFilterSelections["groups"] = {};
  for (const [gid, g] of Object.entries(state.groups)) {
    const filters: ApiFilterSelections["groups"][string]["filters"] = {};
    for (const [fid, v] of Object.entries(g.filters)) {
      if (!isGenericActive(v)) continue;
      const out: ApiFilterValue = {};
      if (v.enabled && v.min != null && Number.isFinite(v.min)) out.min = v.min;
      if (v.enabled && v.max != null && Number.isFinite(v.max)) out.max = v.max;
      for (const c of SOCKET_COLOURS) {
        const n = v[c];
        if (v.enabled && n != null && Number.isFinite(n)) out[c] = n;
      }
      if (v.option) out.option = v.option;
      if (v.input && v.input.trim()) out.input = v.input.trim();
      filters[fid] = out;
    }
    if (g.disabled || Object.keys(filters).length > 0) groups[gid] = { disabled: g.disabled, filters };
  }
  return { status: state.status || null, name: state.name?.trim() || null, groups };
}

/** A generic filter counts as set when its range is enabled with a value,
 *  or an option / input is chosen. */
export function isGenericActive(v: GenericFilterValue | undefined): boolean {
  if (!v) return false;
  const range = v.enabled && (v.min != null || v.max != null || SOCKET_COLOURS.some((c) => v[c] != null));
  return range || !!v.option || !!(v.input && v.input.trim());
}

// ---------------------------------------------------------------------------
// Bindings to Agora's typed state
// ---------------------------------------------------------------------------

type GameScope = "both" | "poe1" | "poe2";
const inScope = (scope: GameScope, isPoe2: boolean) =>
  scope === "both" || (scope === "poe2") === isPoe2;

/** GGG filter id → typed StatFilters field (only where the backend emits it). */
const STAT_BINDINGS: Record<string, { key: keyof StatFilters; scope: GameScope }> = {
  ilvl: { key: "item_level", scope: "both" },
  quality: { key: "quality", scope: "both" },
  ar: { key: "armour", scope: "both" },
  ev: { key: "evasion", scope: "both" },
  es: { key: "energy_shield", scope: "both" },
  ward: { key: "ward", scope: "both" },
  block: { key: "block", scope: "both" },
  spirit: { key: "spirit", scope: "poe2" },
  pdps: { key: "physical_dps", scope: "both" },
  edps: { key: "elemental_dps", scope: "both" },
  dps: { key: "total_dps", scope: "poe2" },
  crit: { key: "crit_chance", scope: "both" },
  aps: { key: "attack_speed", scope: "both" },
  map_tier: { key: "map_tier", scope: "both" },
  area_level: { key: "area_level", scope: "both" },
  map_bonus: { key: "waystone_drop_chance", scope: "both" },
  map_packsize: { key: "monster_pack_size", scope: "both" },
  map_magic_monsters: { key: "magic_monsters", scope: "poe2" },
  map_rare_monsters: { key: "rare_monsters", scope: "poe2" },
  map_iir: { key: "item_rarity_bonus", scope: "both" },
  map_iiq: { key: "item_quantity_bonus", scope: "poe1" },
  // PoE1 Sockets / Link Groups are generic (they also take R/G/B/W colours):
  // see initialSelections and typedStatFiltersForSend.
  total_augment_sockets: { key: "sockets", scope: "poe2" },
  gem_level: { key: "gem_level", scope: "both" },
  memory_level: { key: "memory_strands", scope: "poe1" },
  lvl: { key: "req_level", scope: "both" },
  str: { key: "req_str", scope: "both" },
  dex: { key: "req_dex", scope: "both" },
  int: { key: "req_int", scope: "both" },
};

/** GGG filter id → typed tri-state SearchToggles field ("any" | "true" | "false"). */
const TOGGLE_BINDINGS: Record<string, { key: string; scope: GameScope }> = {
  identified: { key: "identified", scope: "both" },
  corrupted: { key: "corrupted", scope: "both" },
  mirrored: { key: "mirrored", scope: "both" },
  alternate_art: { key: "alternate_art", scope: "poe1" },
  synthesised_item: { key: "synthesised", scope: "poe1" },
  fractured_item: { key: "fractured", scope: "poe1" },
  split: { key: "split", scope: "poe1" },
  crafted: { key: "crafted", scope: "poe1" },
  veiled: { key: "veiled", scope: "poe1" },
  mutated: { key: "foulborn", scope: "poe1" },
  foreseeing: { key: "foreseeing", scope: "poe1" },
  gem_transfigured: { key: "transfigured", scope: "poe1" },
  gem_vaal: { key: "vaal_gem", scope: "poe1" },
  crucible_item: { key: "crucible", scope: "poe1" },
  searing_item: { key: "searing", scope: "poe1" },
  tangled_item: { key: "tangled", scope: "poe1" },
};

export type FilterBinding =
  | { kind: "stat"; key: keyof StatFilters }
  | { kind: "toggle"; key: string }
  | { kind: "rarity" }
  | { kind: "category" }
  | { kind: "generic" };

export function bindingFor(groupId: string, filterId: string, isPoe2: boolean): FilterBinding {
  if (groupId === "type_filters" && filterId === "category") return { kind: "category" };
  if (groupId === "type_filters" && filterId === "rarity") return { kind: "rarity" };
  const stat = STAT_BINDINGS[filterId];
  if (stat && inScope(stat.scope, isPoe2)) return { kind: "stat", key: stat.key };
  const toggle = TOGGLE_BINDINGS[filterId];
  if (toggle && inScope(toggle.scope, isPoe2)) return { kind: "toggle", key: toggle.key };
  return { kind: "generic" };
}

/** Typed rarity values → GGG option ids ("foil" was Agora's old, invalid id). */
export const rarityToOption = (v: string): string | null =>
  !v || v === "any" ? null : v === "foil" ? "uniquefoil" : v;

// ---------------------------------------------------------------------------
// Item values (shown as the Min placeholder, used for relevance)
// ---------------------------------------------------------------------------

const avg = (r?: [number, number] | number[] | null) => (r && r.length >= 2 ? (r[0] + r[1]) / 2 : 0);

/** The loaded item's own value for a filter, if it has one. */
export function itemValueFor(filterId: string, item: ItemData | null): number | null {
  if (!item) return null;
  const aps = item.attack_speed ?? null;
  const v = (x: number | null | undefined) => (x == null || x === 0 ? null : x);
  switch (filterId) {
    case "ilvl": return v(item.item_level);
    case "quality": return v(item.quality);
    case "ar": return v(item.armour);
    case "ev": return v(item.evasion);
    case "es": return v(item.energy_shield);
    case "ward": return v(item.ward);
    case "block": return v(item.block);
    case "spirit": return v(item.spirit);
    case "crit": return v(item.crit_chance);
    case "aps": return v(aps);
    case "pdps": return aps && item.physical_damage ? Math.round(avg(item.physical_damage) * aps) : null;
    case "edps": {
      const e = avg(item.fire_damage) + avg(item.cold_damage) + avg(item.lightning_damage);
      return aps && e > 0 ? Math.round(e * aps) : null;
    }
    case "dps": {
      const t = avg(item.physical_damage) + avg(item.fire_damage) + avg(item.cold_damage) + avg(item.lightning_damage);
      return aps && t > 0 ? Math.round(t * aps) : null;
    }
    case "map_tier": return v(item.map_tier);
    case "area_level": return v(item.area_level);
    case "map_bonus": return v(item.waystone_drop_chance);
    case "map_packsize": return v(item.monster_pack_size);
    case "map_magic_monsters": return v(item.magic_monsters);
    case "map_rare_monsters": return v(item.rare_monsters);
    case "map_iir": return v(item.item_rarity_bonus);
    case "map_iiq": return v(item.item_quantity_bonus);
    case "sockets":
    case "total_augment_sockets": return v(item.socket_count);
    case "links": return v(item.largest_link);
    case "gem_level": return v(item.gem_level);
    case "memory_level": return v(item.memory_strands);
    case "lvl": return v(item.required_level);
    case "str": return v(item.req_str);
    case "dex": return v(item.req_dex);
    case "int": return v(item.req_int);
    default: return null;
  }
}

// ---------------------------------------------------------------------------
// Relevance ("show the sections and filters that matter for this item")
// ---------------------------------------------------------------------------

const WEAPON_FILTERS = new Set(["damage", "aps", "crit", "dps", "pdps", "edps", "reload_time"]);
const DEFENCE_FILTERS = new Set(["ar", "ev", "es", "ward", "block", "base_defence_percentile"]);
const SOCKET_FILTERS = new Set(["rune_sockets", "total_augment_sockets", "sockets", "links"]);

const isEquipment = (item: ItemData) => !!(item.flag.weapon || item.flag.armour);
const isEndgame = (item: ItemData) => !!(item.flag.map || item.flag.waystones);
const classHas = (item: ItemData, ...words: string[]) =>
  words.some((w) => (item.item_class ?? "").toLowerCase().includes(w));

/** Misc filters that only make sense for some item kinds (others always show). */
const MISC_REQUIRES: Record<string, (item: ItemData) => boolean> = {
  gem_level: (i) => !!i.flag.gem,
  gem_sockets: (i) => !!i.flag.gem,
  gem_level_progress: (i) => !!i.flag.gem,
  gem_transfigured: (i) => !!i.flag.gem,
  gem_vaal: (i) => !!i.flag.gem,
  gem_imbued: (i) => !!i.flag.gem,
  area_level: isEndgame,
  stack_size: (i) => !!i.flag.currency || classHas(i, "stackable", "currency", "fragment"),
  memory_level: (i) => i.memory_strands != null && i.memory_strands > 0,
  intangibility: (i) => classHas(i, "memory"),
  stored_experience: (i) => classHas(i, "jewel"),
  corpse_type: (i) => classHas(i, "corpse"),
  sanctum_gold: (i) => classHas(i, "relic", "sanctum"),
  unidentified_tier: (i) => !i.flag.identified,
  scourge_tier: (i) => !!i.flag.scourged,
  alternate_art: (i) => !!i.flag.alternate_art,
  foil_variation: (i) => !!i.flag.unique,
  mutated: (i) => !!i.flag.unique,
  searing_item: (i) => !!i.flag.searing_exarch,
  tangled_item: (i) => !!i.flag.eater_of_worlds,
};

/** Should this section be shown for the item (without "Show all filters")? */
export function isGroupRelevant(groupId: string, item: ItemData | null): boolean {
  if (!item) return true;
  switch (groupId) {
    case "type_filters":
    case "misc_filters":
    case "trade_filters":
      return true;
    case "equipment_filters":
      return isEquipment(item) || item.spirit != null || (item.socket_count ?? 0) > 0;
    case "weapon_filters":
      return !!item.flag.weapon;
    case "armour_filters":
      return !!item.flag.armour;
    case "socket_filters":
      return isEquipment(item);
    case "req_filters":
      return isEquipment(item) || !!item.flag.gem || item.required_level != null;
    case "map_filters":
      return isEndgame(item);
    case "heist_filters":
      return classHas(item, "contract", "blueprint", "heist");
    case "sanctum_filters":
      return classHas(item, "sanctum", "relic");
    case "ultimatum_filters":
      return classHas(item, "ultimatum");
    default:
      return false; // unknown future section: only under "Show all filters"
  }
}

/** Should this filter row be shown for the item (without "Show all filters")?
 *  A filter that is set, or that the item has a value for, always shows. */
export function isFilterRelevant(groupId: string, filterId: string, item: ItemData | null, isSet: boolean): boolean {
  if (!item || isSet || itemValueFor(filterId, item) != null) return true;
  if (WEAPON_FILTERS.has(filterId)) return !!item.flag.weapon;
  if (DEFENCE_FILTERS.has(filterId)) return !!item.flag.armour;
  if (SOCKET_FILTERS.has(filterId)) return isEquipment(item);
  if (filterId === "spirit") return isEquipment(item);
  if (groupId === "misc_filters") return MISC_REQUIRES[filterId]?.(item) ?? true;
  return true;
}

/** Sections open without an active filter: only Type Filters with no item
 *  (a manual search starts from its Search Items box). With an item, a
 *  section opens when it has an active filter (TradeFilterSections `isOpen`). */
export function isGroupOpenByDefault(groupId: string, item: ItemData | null): boolean {
  return groupId === "type_filters" && !item;
}

/** PoE2 classes that normally hold two augment sockets; other gear holds one. */
const TWO_SOCKET_CATEGORIES = new Set([
  "armour.chest", "weapon.twosword", "weapon.twoaxe", "weapon.twomace", "weapon.warstaff",
  "weapon.talisman", "weapon.bow", "weapon.crossbow", "weapon.staff",
]);

/** What makes a PoE2 weapon or armour piece exceptional: more sockets than its
 *  class normally holds, or quality over 20%. Those filters start switched on.
 *  Read from the values, not only the "Exceptional" name, which an item loses
 *  once it's magic or rare. Jewellery is left out: catalysts take some of it
 *  past 20% quality. */
export function exceptionalFilters(item: ItemData): { sockets: boolean; quality: boolean } {
  const category = item.is_poe2 ? mapItemClassToCategory(item.item_class ?? "", true) : "";
  if (!/^(weapon|armour)\b/.test(category)) return { sockets: false, quality: false };
  const count = item.socket_count ?? 0;
  const quality = (item.quality ?? 0) > 20;
  const sockets = count > (TWO_SOCKET_CATEGORIES.has(category) ? 2 : 1);
  // Named Exceptional with neither: its sockets are the reason (a class whose
  // normal number isn't what's listed here)
  const named = !!item.flag.normal && (item.name ?? "").startsWith("Exceptional ");
  return { sockets: sockets || (named && !quality && count > 0), quality };
}

/** StatFilters as sent to the backend: fields the UI now handles generically
 *  are switched off so the typed path never sends them a second time. */
export function typedStatFiltersForSend(sf: StatFilters, isPoe2: boolean): StatFilters {
  if (isPoe2) return sf;
  return {
    ...sf,
    sockets: { ...sf.sockets, enabled: false },
    links: { ...sf.links, enabled: false },
  };
}

/** Generic selections implied by the item, so the UI shows what the backend's
 *  item-aware path sends anyway (PoE1 blighted maps, scourge tier), and states
 *  that decide what the item is worth (twice corrupted, sanctified, unrevealed). */
export function initialSelections(item: ItemData | null, isPoe2: boolean): FilterSelectionState {
  const s = emptySelections();
  if (!item) return s;
  const set = (gid: string, fid: string, v: Partial<GenericFilterValue>) => {
    const g = (s.groups[gid] ??= { disabled: false, filters: {} });
    g.filters[fid] = { ...emptyGenericValue(), ...v };
  };
  // Twice corrupted: find twice-corrupted items (Corrupted: Yes comes from the typed toggle)
  if (item.flag.twice_corrupted) set("misc_filters", "twice_corrupted", { option: "true" });
  if (isPoe2) {
    // Sanctified: its values were rerolled and it can't be modified, like corrupted
    if (item.flag.sanctified) set("misc_filters", "sanctified", { option: "true" });
    // Unrevealed desecrated mod: no stat to search; the trade site's
    // "Unrevealed" filter is misc_filters.veiled (PoE1's veiled mods are stats)
    if (item.flag.veiled) set("misc_filters", "veiled", { option: "true" });
    return s;
  }
  // PoE1 only from here (PoE2 sockets are typed: see exceptionalFilters)
  if (item.flag.map && item.flag.blight_ravaged) set("map_filters", "map_uberblighted", { option: "true" });
  else if (item.flag.map && item.flag.blighted) set("map_filters", "map_blighted", { option: "true" });
  if (item.flag.gem && item.flag.imbued) set("misc_filters", "gem_imbued", { option: "true" });
  // Sockets / Link Groups: pre-filled from the item; switched on for 5+ (as before)
  if (item.socket_count) set("socket_filters", "sockets", { enabled: item.socket_count >= 5, min: item.socket_count });
  if (item.largest_link) set("socket_filters", "links", { enabled: item.largest_link >= 5, min: item.largest_link });
  if (item.flag.scourged && item.scourge_tier != null) {
    set("misc_filters", "scourge_tier", { enabled: true, min: item.scourge_tier });
  }
  return s;
}
