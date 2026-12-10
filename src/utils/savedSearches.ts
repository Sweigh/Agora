/**
 * Saved searches: stored as GGG trade query objects (see backend
 * saved_search_service.rs). Running one sends the query as-is; "Edit" loads it
 * back into the filter UI with queryToEditorState (best effort: anything the UI
 * can't represent is reported in `unmapped` and dropped from the editor).
 */

import type { AdditionalModFilter, FilterSearchResult, StatFilters } from "../types";
import { bindingFor, emptyGenericValue, SOCKET_COLOURS } from "./tradeFilters";
import type { FilterSelectionState, GenericFilterValue } from "./tradeFilters";
import { MAIN_GROUP_TYPES, STAT_GROUP_TYPES, defaultMainGroup, newStatGroup } from "./statGroups";
import type { MainGroupState, MainGroupType, StatGroupState, StatGroupType } from "./statGroups";

export interface SavedSearch {
  id: string;
  name: string;
  is_poe2: boolean;
  /** League it was saved in (runs use the currently selected league) */
  league: string;
  /** Group (e.g. a build name); "" = ungrouped */
  group: string;
  /** GGG trade query object */
  query: Record<string, unknown>;
  created_at: number;
  updated_at: number;
}

export interface DecodedTradeUrl {
  is_poe2: boolean;
  league: string;
  query: Record<string, unknown>;
}

type Json = Record<string, unknown>;
const obj = (v: unknown): Json | null => (v && typeof v === "object" && !Array.isArray(v) ? (v as Json) : null);
const num = (v: unknown): number | null => (typeof v === "number" && Number.isFinite(v) ? v : null);
const str = (v: unknown): string | null => (typeof v === "string" ? v : typeof v === "number" ? String(v) : null);

/** Every stat id in a query (to look up their texts before mapping). */
export function queryStatIds(query: Json): string[] {
  const ids = new Set<string>();
  for (const g of Array.isArray(query.stats) ? query.stats : []) {
    for (const f of Array.isArray(obj(g)?.filters) ? (obj(g)!.filters as unknown[]) : []) {
      const id = str(obj(f)?.id);
      if (id) ids.add(id);
    }
  }
  return [...ids];
}

export interface EditorState {
  status: string | null;
  name: string | null;
  baseType: string;
  /** SearchToggles overrides (category_value, rarity_value, tri-states) */
  toggles: Record<string, string>;
  stats: Partial<Record<keyof StatFilters, { enabled: boolean; min: number | null; max: number | null }>>;
  selections: FilterSelectionState["groups"];
  additional: AdditionalModFilter[];
  /** The main list's type (And / Not / If / Count) */
  mainGroup: MainGroupState;
  groups: StatGroupState[];
  /** Parts of the query the editor can't show (they are not kept when editing) */
  unmapped: string[];
}

/** Map a GGG query to the filter editor's state. */
export function queryToEditorState(
  query: Json,
  isPoe2: boolean,
  texts: Map<string, FilterSearchResult>,
): EditorState {
  const out: EditorState = {
    status: str(obj(query.status)?.option),
    name: str(query.name),
    baseType: "",
    toggles: {},
    stats: {},
    selections: {},
    additional: [],
    mainGroup: defaultMainGroup(),
    groups: [],
    unmapped: [],
  };

  // type: "Gold Ring" or { option: "Spark", discriminator: "alt_y" }
  if (typeof query.type === "string") out.baseType = query.type;
  else if (obj(query.type)) {
    out.baseType = str(obj(query.type)!.option) ?? "";
    out.unmapped.push("gem variant (discriminator)");
  }

  // filters (GGG's compact queries use [] for "none")
  for (const [gid, gval] of Object.entries(obj(query.filters) ?? {})) {
    const g = obj(gval);
    if (!g) continue;
    if (g.disabled === true) (out.selections[gid] ??= { disabled: true, filters: {} }).disabled = true;
    for (const [fid, fval] of Object.entries(obj(g.filters) ?? {})) {
      const v = obj(fval) ?? {};
      const b = bindingFor(gid, fid, isPoe2);
      const option = str(v.option);
      switch (b.kind) {
        case "category": if (option) out.toggles.category_value = option; break;
        case "rarity": if (option) out.toggles.rarity_value = option; break;
        case "toggle": if (option === "true" || option === "false") out.toggles[b.key] = option; break;
        case "stat": out.stats[b.key] = { enabled: true, min: num(v.min), max: num(v.max) }; break;
        case "generic": {
          const gv: GenericFilterValue = { ...emptyGenericValue(), min: num(v.min), max: num(v.max), option, input: str(v.input) };
          for (const c of SOCKET_COLOURS) gv[c] = num(v[c]);
          gv.enabled = gv.min != null || gv.max != null || SOCKET_COLOURS.some((c) => gv[c] != null);
          (out.selections[gid] ??= { disabled: false, filters: {} }).filters[fid] = gv;
          break;
        }
      }
    }
  }

  // stats: the first And / Not / If / Count group → Add Stat Filters (with its
  // type); the rest → extra stat groups
  const known = new Set(STAT_GROUP_TYPES.map((t) => t.id as string));
  const mainTypes = new Set(MAIN_GROUP_TYPES.map((t) => t.id as string));
  let mainUsed = false;
  for (const gval of Array.isArray(query.stats) ? query.stats : []) {
    const g = obj(gval);
    if (!g) continue;
    const type = str(g.type) ?? "and";
    const filters = (Array.isArray(g.filters) ? g.filters : []).map((f) => obj(f)).filter((f): f is Json => !!f && !!str(f.id));
    if (!known.has(type)) { out.unmapped.push(`"${type}" stat group`); continue; }
    if (mainTypes.has(type) && !mainUsed && g.disabled !== true) {
      mainUsed = true;
      out.mainGroup = {
        type: type as MainGroupType,
        min: type === "count" ? num(obj(g.value)?.min) : null,
        max: type === "count" ? num(obj(g.value)?.max) : null,
      };
      for (const f of filters) {
        const id = str(f.id)!;
        const v = obj(f.value) ?? {};
        const t = texts.get(id);
        out.additional.push({
          id,
          text: t?.text ?? id,
          category: t?.category ?? "",
          enabled: f.disabled !== true,
          min: num(v.min),
          max: num(v.max),
          ...(str(v.option) ? { option: str(v.option)! } : {}),
        });
      }
      continue;
    }
    const sg = newStatGroup(type as StatGroupType);
    sg.enabled = g.disabled !== true;
    sg.min = num(obj(g.value)?.min);
    sg.max = num(obj(g.value)?.max);
    sg.filters = filters.map((f) => {
      const id = str(f.id)!;
      const v = obj(f.value) ?? {};
      const t = texts.get(id);
      return {
        id, text: t?.text ?? id, category: t?.category ?? "", enabled: f.disabled !== true,
        min: num(v.min), max: num(v.max), weight: num(v.weight) ?? 1,
      };
    });
    out.groups.push(sg);
  }
  return out;
}

/** "3 min ago" / "2 h ago" / "Nov 30" */
export function relativeTime(unixSecs: number): string {
  const diff = Date.now() / 1000 - unixSecs;
  if (diff < 60) return "just now";
  if (diff < 3600) return `${Math.floor(diff / 60)} min ago`;
  if (diff < 86400) return `${Math.floor(diff / 3600)} h ago`;
  if (diff < 7 * 86400) return `${Math.floor(diff / 86400)} d ago`;
  return new Date(unixSecs * 1000).toLocaleDateString(undefined, { month: "short", day: "numeric" });
}
