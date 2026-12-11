/**
 * Result list analytics: columns (what the search filtered on), each listing's
 * value per column, "beaten by" detection, and status chips common to every
 * loaded listing.
 *
 * Design (Dec 2026 review of the result cards):
 * - A column per searched stat / numeric filter, values aligned under one
 *   header: compare by reading down a column instead of hunting through pills.
 * - Values are plain numbers. Within one stat a higher tier always means a
 *   higher number, so colouring by tier repeated the number; tiers live in the
 *   expanded view, next to the roll range.
 * - "Beaten by": another listing costs the same or less and is at least as
 *   good on every column (strictly better somewhere). Only valid when the list
 *   is sorted by price: then a listing loaded later costs more and can't beat
 *   an earlier one, so marks never have to be taken back on Load More.
 *   It covers the searched columns only; the reason is always shown, and the
 *   listing is never hidden or faded.
 */

import type { MatchedMod, ModDetail, ResultColumn, TradeResultItem } from "../types";
import { getQuality, itemFrame, priceValueInBase, stripMarkup } from "./tradeResultUtils";

// ---------------------------------------------------------------------------
// Property values (prop columns and the card's facts)
// ---------------------------------------------------------------------------

export interface PropNumber {
  value: number;
  display: string;
  /** Lower-cased property names this value comes from (not repeated in the detail view) */
  props: string[];
}

/** First number in a property string ("+20%" → 20, "1.50" → 1.5) */
function firstNumber(s: string | undefined): number | null {
  const m = s?.match(/-?\d+(?:\.\d+)?/);
  return m ? parseFloat(m[0]) : null;
}

/** Average of every "a-b" range (or plain number) in a property value list. */
function rangeAvgSum(values: [string, number][] | undefined): number {
  let sum = 0;
  for (const [v] of values ?? []) {
    for (const part of v.split(",")) {
      const nums = part.match(/\d+(?:\.\d+)?/g)?.map(Number) ?? [];
      if (nums.length >= 2) sum += (nums[0] + nums[1]) / 2;
      else if (nums.length === 1) sum += nums[0];
    }
  }
  return sum;
}

/** Property names per prop column id (lower case, markup stripped; PoE1 and PoE2 wording) */
const PROP_NAMES: Record<string, string[]> = {
  ar: ["armour"],
  ev: ["evasion rating", "evasion"],
  es: ["energy shield"],
  ward: ["ward", "runic ward"],
  block: ["block chance", "chance to block"],
  spirit: ["spirit"],
  aps: ["attacks per second"],
  crit: ["critical hit chance", "critical strike chance"],
  gem_level: ["level"],
};

/** Every numeric value a prop column or card fact can show, keyed by filter id */
export function itemNumbers(item: TradeResultItem): Map<string, PropNumber> {
  const props = new Map<string, [string, number][]>();
  for (const p of item.properties ?? []) props.set(stripMarkup(p.name).toLowerCase(), p.values);
  const out = new Map<string, PropNumber>();

  for (const [key, names] of Object.entries(PROP_NAMES)) {
    if (key === "gem_level" && item.frame_type !== 4) continue;
    const name = names.find((n) => props.get(n)?.[0]?.[0]);
    if (!name) continue;
    const raw = props.get(name)![0][0];
    const value = firstNumber(raw);
    if (value != null) out.set(key, { value, display: raw.replace(/^\+/, ""), props: [name] });
  }

  const aps = firstNumber(props.get("attacks per second")?.[0]?.[0]);
  if (aps != null && aps > 0) {
    const phys = rangeAvgSum(props.get("physical damage"));
    const ele = ["elemental damage", "fire damage", "cold damage", "lightning damage"].reduce((s, n) => s + rangeAvgSum(props.get(n)), 0);
    const chaos = rangeAvgSum(props.get("chaos damage"));
    const dps = (phys + ele + chaos) * aps;
    const put = (key: string, v: number) => { if (v > 0) out.set(key, { value: v, display: String(Math.round(v)), props: [] }); };
    put("dps", dps);
    put("pdps", phys * aps);
    put("edps", ele * aps);
  }

  const q = getQuality(item);
  if (q) out.set("quality", { value: q, display: `${q}%`, props: ["quality"] });
  if (item.ilvl) out.set("ilvl", { value: item.ilvl, display: String(item.ilvl), props: [] });
  return out;
}

// ---------------------------------------------------------------------------
// Card facts: the properties shown on every card that aren't columns
// ---------------------------------------------------------------------------

export interface CardFact {
  key: string;
  label: string;
  display: string;
  title: string;
}

/** Card facts in display order: weapon DPS, defences / Spirit; for gems level
 *  and quality. Item level and quality of other items are in the expanded view. */
const FACTS: [string, string, string][] = [
  ["dps", "DPS", "Total damage per second"],
  ["pdps", "pDPS", "Physical damage per second"],
  ["edps", "eDPS", "Elemental damage per second"],
  ["ar", "AR", "Armour"],
  ["ev", "EV", "Evasion"],
  ["es", "ES", "Energy Shield"],
  ["ward", "Ward", "Ward"],
  ["block", "Block", "Block chance"],
  ["spirit", "Spirit", "Spirit"],
  ["gem_level", "Lv", "Gem level"],
];

/** The item-stat column (Relaxed / Detailed; user, Dec 5 2026): weapon DPS
 *  or the three defences, between the name and the searched stats, each
 *  value a sort button. Order: pDPS, eDPS, DPS; AR, EV, ES. */
const FACT_COLUMNS: [string, string, string][] = [
  ["pdps", "pDPS", "Physical DPS"],
  ["edps", "eDPS", "Elemental DPS"],
  ["dps", "DPS", "Total DPS"],
  ["ar", "AR", "Armour"],
  ["ev", "EV", "Evasion"],
  ["es", "ES", "Energy Shield"],
];

export interface FactColumn {
  /** A prop column (sortKeyFor = the bare filter id GGG sorts by: "es") */
  col: ResultColumn;
  short: string;
}

/** The values of FACT_COLUMNS some listing has, minus those already a column
 *  (a searched Energy Shield stays its own column) */
export function factColumns(items: TradeResultItem[], columns: ResultColumn[] | undefined): FactColumn[] {
  const asColumn = new Set((columns ?? []).filter((c) => c.kind === "prop").map((c) => c.key));
  const nums = items.map((i) => itemNumbers(i));
  return FACT_COLUMNS
    .filter(([key]) => !asColumn.has(key) && nums.some((n) => (n.get(key)?.value ?? 0) > 0))
    .map(([key, short, text]) => ({ short, col: { kind: "prop", key, id: key, text, min: null, max: null } }));
}

/** The item-stat column of a list (Trade results, Live feed): `factColumns`;
 *  Compact (one line per listing): weapons only the total DPS, the defences
 *  side by side otherwise, one sub-column each (user, Dec 5 2026: the name
 *  took the room) */
export function listFacts(items: TradeResultItem[], columns: ResultColumn[] | undefined, compact: boolean): FactColumn[] {
  const all = factColumns(items, columns);
  if (!compact) return all;
  return all.some((f) => f.col.key === "dps") ? all.filter((f) => f.col.key === "dps") : all.filter((f) => !f.col.key.endsWith("dps"));
}

export function cardFacts(item: TradeResultItem, columns: ResultColumn[] | undefined): CardFact[] {
  const nums = itemNumbers(item);
  const asColumn = new Set((columns ?? []).filter((c) => c.kind === "prop").map((c) => c.key));
  const facts: CardFact[] = [];
  const add = (key: string, label: string, title: string) => {
    const n = nums.get(key);
    if (n && !asColumn.has(key)) facts.push({ key, label, display: n.display, title });
  };
  for (const [key, label, title] of FACTS) add(key, label, title);
  if (item.frame_type === 4) add("quality", "Q", "Quality");
  return facts;
}

// ---------------------------------------------------------------------------
// Cells
// ---------------------------------------------------------------------------

export interface Cell {
  /** Comparable value (multi-value stats: the average, as the trade API compares) */
  value: number | null;
  display: string;
  /** Full explanation (stat line(s), property). May hold source badges
   *  ("⟦fractured⟧"), which the tooltip layer draws as tags */
  title: string;
  /** The value sums several lines (e.g. an augment and an explicit roll) */
  multi: boolean;
  /** The numbers as shown, one per "#" of the stat ("Adds # to #" → ["2", "63"]) */
  parts: string[];
  /** Where the value comes from, when that's a mechanic: the value is coloured
   *  and underlined, in every column (also one searched as that category: the
   *  header tag says what was searched, the colour where this value came from;
   *  Dec 3 2026). null: a plain roll or mixed sources. */
  source: ModSource | null;
  /** Every mechanic the value's lines come from (distinct, in line order),
   *  shown as letter badges beside the value (sourceShort); also when mixed */
  sources: ModSource[];
  /** The line's tier ("P1", "S2", a hybrid's "P4 + P2"), shown as a badge
   *  beside the value, coloured as in the item details; null: no tier (a sum
   *  of several lines, a pseudo stat, a property, an essence's "P0") */
  tier: string | null;
}

/** Mechanics a stat value can come from, shown on the value (Dec 3 2026: the
 *  "Every listing shown: Fractured" line above the list was easy to miss) */
export type ModSource = "fractured" | "desecrated" | "crafted" | "mutated";

/** A matched line's source: its category (fractured / desecrated / crafted, PoE2
 *  essences included), or a mutated (PoE1 Foulborn) mod. null: a plain roll. */
export function lineSource(m: Pick<MatchedMod, "kind" | "mutated">): ModSource | null {
  if (m.kind === "fractured" || m.kind === "desecrated" || m.kind === "crafted") return m.kind;
  if (m.mutated) return "mutated";
  return null;
}

/** A tooltip line with its source's badge in front ("⟦fractured⟧ +72 to …");
 *  a mutated mod is "Foulborn" in PoE1 */
export const withSourceBadge = (text: string, src: ModSource | null, isPoe2?: boolean) =>
  src ? `⟦${src === "mutated" && isPoe2 === false ? "foulborn" : src}⟧ ${text}` : text;

/** A value source's badge beside the value (Dec 5 2026, user's request: the
 *  mod's mechanic sits next to its value, not in the name column): F
 *  fractured, D desecrated, C crafted (PoE2 essences too), M mutated (PoE1 Fb
 *  Foulborn; F is Fractured) */
export function sourceShort(src: ModSource, isPoe2?: boolean): string {
  if (src === "fractured") return "F";
  if (src === "desecrated") return "D";
  if (src === "crafted") return "C";
  return isPoe2 === false ? "Fb" : "M";
}

/** The status chip a value source stands for (statusChips keys): a card drops
 *  that chip when a shown value already carries the source's badge */
export const SOURCE_CHIP: Record<ModSource, string | null> = {
  fractured: "fractured",
  desecrated: "desecrated",
  mutated: "foulborn",
  crafted: null,
};

/** A value source's name, for screen readers ("fractured", PoE1 "Foulborn") */
export const sourceLabel = (src: ModSource, isPoe2?: boolean) =>
  src === "mutated" ? mutatedLabel(isPoe2).toLowerCase() : src;

function fmtNum(v: number): string {
  if (Number.isInteger(v)) return String(v);
  return v.toFixed(2).replace(/\.?0+$/, "");
}

const EMPTY: Cell = { value: null, display: "—", title: "Not on this listing", multi: false, parts: [], source: null, sources: [], tier: null };

/** Which mod slot a stat category's lines sit in (same rule as the backend's
 *  `line_family`): explicit, desecrated, fractured and crafted are sources of
 *  one explicit affix; implicit, enchant, augment, pseudo ... are lines of
 *  their own. */
export function lineFamily(category: string): string {
  return ["explicit", "desecrated", "fractured", "crafted"].includes(category) ? "explicit" : category;
}

const categoryOf = (id: string) => id.split(".")[0];

/** A listing's lines for a stat column: the stat's lines, minus those of a
 *  family that has its own column (`col.others`: the implicit +7 of
 *  Astramentis must not land in its explicit column, Dec 4 2026), preferring
 *  the filter's own category (an explicit filter → the explicit roll); when
 *  the stat only comes from other categories (desecrated, augment ...), those. */
export function columnLines(item: TradeResultItem, col: ResultColumn): MatchedMod[] {
  if (col.kind !== "stat") return [];
  const others = col.others ?? [];
  // The searched lines (matched_mods); for a column the search didn't have (a
  // unique's roll, rollColumns) the listing's own mod lines of that stat
  const matched = (item.matched_mods ?? []).filter((m) => m.stat === col.key);
  const pool: MatchedMod[] = matched.length > 0 || !col.fromListings
    ? matched
    : (item.mod_details ?? [])
        .filter((m) => m.stat === col.key && m.stat_id && (m.values?.length ?? 0) > 0)
        .map((m) => ({ text: m.text, tier: m.tier, kind: m.domain || m.section, id: m.stat_id!, stat: m.stat!, values: m.values!, mutated: m.mutated }));
  const lines = pool.filter((m) => m.values.length > 0 && !others.includes(lineFamily(categoryOf(m.id))));
  const own = lines.filter((m) => categoryOf(m.id) === categoryOf(col.id));
  return own.length > 0 ? own : lines;
}

/**
 * A unique searched by its name alone filters on no stats, so its listings
 * weren't compared on their rolls (user, Dec 10 2026: "there's never a point
 * to searching an item by name"). When every listing is the same unique, its
 * rolls (mod lines whose roll range varies, from `mod_details.ranges`) become
 * columns, in the order the listings show them, one per line family + stat
 * (as result_columns). Their values come from each listing's own lines
 * (`columnLines`); sorting by one adds them to the search first (count, min 0:
 * it doesn't narrow), so the order covers every listing.
 */
export function rollColumns(items: TradeResultItem[]): ResultColumn[] {
  if (items.length === 0) return [];
  // frame 3: unique; 9: foil (relic) unique. An unidentified one has no name
  // (GGG sends none) and no mods: it doesn't count against "the same unique".
  const isUnique = (i: TradeResultItem) => i.frame_type === 3 || i.frame_type === 9;
  const named = items.filter((i) => i.name);
  const name = named[0]?.name;
  if (!name || items.some((i) => !isUnique(i) || (i.name && i.name !== name))) return [];
  const cols: ResultColumn[] = [];
  const seen = new Set<string>();
  for (const item of items) {
    for (const m of item.mod_details ?? []) {
      if (!m.stat || !m.stat_id || !(m.values?.length) || !m.ranges?.some(([lo, hi]) => hi > lo)) continue;
      const k = `${lineFamily(categoryOf(m.stat_id))}:${m.stat}`;
      if (seen.has(k)) continue;
      seen.add(k);
      cols.push({ kind: "stat", key: m.stat, id: m.stat_id, text: m.template || m.text, min: null, max: null, fromListings: true });
    }
  }
  // One stat in two families (an explicit roll and a corruption enchant of
  // "#% increased Evasion Rating"): each column ignores the other's lines, or
  // a listing without the enchant showed its explicit value under ENCHANT too
  // (user, Dec 10 2026). result_columns sets `others` the same way.
  for (const c of cols) {
    const others = cols
      .filter((o) => o !== c && o.key === c.key)
      .map((o) => lineFamily(categoryOf(o.id)));
    if (others.length > 0) c.others = others;
  }
  return cols;
}

/** This listing's value for a column (`columnLines`). Several lines are summed
 *  and the cell is marked. */
export function cellFor(item: TradeResultItem, col: ResultColumn, nums?: Map<string, PropNumber>): Cell {
  if (col.kind === "prop") {
    const n = (nums ?? itemNumbers(item)).get(col.key);
    return n ? { value: n.value, display: n.display, title: `${col.text}: ${n.display}`, multi: false, parts: [n.display], source: null, sources: [], tier: null } : EMPTY;
  }
  const use = columnLines(item, col);
  if (use.length === 0) return EMPTY;
  const width = use[0].values.length;
  const same = use.filter((m) => m.values.length === width);
  const sums = Array.from({ length: width }, (_, i) => same.reduce((s, m) => s + m.values[i], 0));
  const pct = /\d%/.test(use[0].text) ? "%" : "";
  const display = sums.map(fmtNum).join("–") + pct;
  const value = sums.reduce((s, v) => s + v, 0) / sums.length;
  const multi = same.length > 1;
  // Coloured when every part shares a source, in any column. A column searched
  // as Desecrated used to stay plain ("its header says so"), so the one column
  // whose values were all desecrated looked like the only plain one (user,
  // Dec 3 2026). One rule: the colour is always the value's source.
  const sources = same.map(lineSource);
  const source = sources.every((x) => x === sources[0]) ? sources[0] : null;
  const title = multi
    ? `Sum of ${same.length} lines:\n${same.map((m, i) => withSourceBadge(m.text, sources[i], item.is_poe2)).join("\n")}`
    : withSourceBadge(same[0].text + (same[0].tier ? ` (${same[0].tier})` : ""), sources[0], item.is_poe2);
  const distinct = sources.filter((x, i): x is ModSource => x != null && sources.indexOf(x) === i);
  // A single line's tier (a sum of lines: their tiers are in the tooltip);
  // an essence's / crafted "P0" isn't a tier
  const tier = !multi && same[0].tier && !/^[PS]0$/.test(same[0].tier.trim()) ? same[0].tier.trim() : null;
  return { value, display, title, multi, parts: sums.map(fmtNum), source, sources: distinct, tier };
}

const isUniqueItem = (i: TradeResultItem) => itemFrame(i) === 3 || i.frame_type === 9;

/**
 * A unique's roll against its own range (0..1), drawn as a bar under the value:
 * GGG sends each line's range (`mod_details.ranges`, as in "80% increased
 * Evasion Rating [80–100]"), so 99% of 80–100 is 0.95, whatever else is listed.
 * Only for a unique: a rare's range is only its tier's; a rare's value shows its
 * tier instead (`Cell.tier`). A Score and a bar relative to the listings shown
 * were tried and dropped (user, Dec 11 2026: players read tiers and pseudo
 * values; a Score "means nothing to them" without context). null: not a
 * unique, no such line, several lines (a sum), or no range that varies.
 */
export function rollQuality(item: TradeResultItem, col: ResultColumn): number | null {
  if (col.kind !== "stat" || !isUniqueItem(item)) return null;
  const all = (item.mod_details ?? []).filter((m) => m.stat === col.key && m.stat_id && (m.values?.length ?? 0) > 0);
  const own = all.filter((m) => categoryOf(m.stat_id!) === categoryOf(col.id));
  const lines = own.length > 0 ? own : all.filter((m) => lineFamily(categoryOf(m.stat_id!)) === lineFamily(categoryOf(col.id)));
  if (lines.length !== 1) return null;
  const { values, ranges } = lines[0];
  if (!values || !ranges || ranges.length !== values.length) return null;
  const qs = ranges
    .map(([lo, hi], k) => (hi > lo ? Math.min(1, Math.max(0, (values[k] - lo) / (hi - lo))) : null))
    .filter((q): q is number => q != null);
  return qs.length > 0 ? qs.reduce((a, b) => a + b, 0) / qs.length : null;
}

/** Columns that at least one listing has a value for (a searched stat no loaded
 *  listing carries — e.g. an alternative in a count group — would be a column of dashes). */
export function visibleColumns(columns: ResultColumn[] | undefined, items: TradeResultItem[]): ResultColumn[] {
  if (!columns || columns.length === 0) return [];
  const nums = new Map(items.map((i) => [i.id, itemNumbers(i)]));
  return columns.filter((c) => items.some((i) => cellFor(i, c, nums.get(i.id)).value != null));
}

// ---------------------------------------------------------------------------
// Columns that fit vs. the rest
// ---------------------------------------------------------------------------

/** Columns wrapped onto several rows can't be read (which row is "54%" in?),
 *  so only `fit` columns are aligned; the rest are listed under the values as
 *  filled-in stat text, which needs no header. The sorted column always stays
 *  a column (its order is what the list shows). */
export function splitColumns(
  columns: ResultColumn[],
  fit: number,
  sortKey?: string,
): { main: ResultColumn[]; extra: ResultColumn[] } {
  if (columns.length <= fit) return { main: columns, extra: [] };
  const n = Math.max(1, fit);
  const sorted = sortKey ? columns.findIndex((c) => sortKeyFor(c) === sortKey) : -1;
  const mainIdx = new Set(Array.from({ length: n }, (_, i) => i));
  if (sorted >= n) {
    mainIdx.delete(n - 1);
    mainIdx.add(sorted);
  }
  return {
    main: columns.filter((_, i) => mainIdx.has(i)),
    extra: columns.filter((_, i) => !mainIdx.has(i)),
  };
}

/** A stat's short label with this listing's numbers filled in, split so the
 *  numbers can be emphasised: "+#% Fire Res" + 40 → ["+", "40", "% Fire Res"]
 *  (odd indexes are numbers). Labels without "#" (properties) read "Spirit 56". */
export function filledLabel(label: string, cell: Cell): string[] {
  if (!label.includes("#")) return [`${label} `, cell.display, ""];
  const out: string[] = [];
  const pieces = label.split("#");
  pieces.forEach((piece, i) => {
    if (i === 0) {
      out.push(piece);
      return;
    }
    let num = cell.parts[i - 1] ?? cell.parts[0] ?? "";
    // "+#" with a negative value: "-10", not "+-10"
    if (num.startsWith("-") && out[out.length - 1].endsWith("+")) out[out.length - 1] = out[out.length - 1].slice(0, -1);
    out.push(num, piece);
  });
  return out;
}

// ---------------------------------------------------------------------------
// Column header labels
// ---------------------------------------------------------------------------

const ABBREVIATIONS: [RegExp, string][] = [
  [/\bCritical Hit Chance\b/gi, "Crit Chance"],
  [/\bCritical Strike Chance\b/gi, "Crit Chance"],
  [/\bCritical\b/gi, "Crit"],
  [/\bResistances?\b/gi, "Res"],
  [/\bDamage\b/gi, "Dmg"],
  [/\bEnergy Shield\b/gi, "ES"],
  [/\bElemental\b/gi, "Ele"],
  [/\bPhysical\b/gi, "Phys"],
  [/\bAttack Speed\b/gi, "Atk Speed"],
  [/\bMovement Speed\b/gi, "Move Speed"],
  [/\bAttributes\b/gi, "Attr"],
  [/\bRequirements\b/gi, "Req"],
  [/\bDuration\b/gi, "Dur"],
  [/\bincreased\b/gi, "inc"],
  [/\bmaximum\b/gi, "max"],
];

/** A short header for a stat in the trade site's own "#" notation, so it reads
 *  like the stat filters players already know: "#% increased Critical Hit
 *  Chance" → "#% inc Crit Chance", "+#% to Fire Resistance" → "+#% Fire Res",
 *  "+# to maximum Energy Shield" → "+# max ES", "Adds # to # Cold Damage to
 *  Attacks" → "Cold Dmg". The "#" form also keeps
 *  "% increased" and "flat" versions of a stat apart. Full wording in the tooltip. */
export function shortLabel(col: ResultColumn): string {
  if (col.kind === "prop") return col.text;
  let t = stripMarkup(col.text).split("\n")[0];
  t = t.replace(/\s*\([A-Za-z ]+\)\s*$/, ""); // "(Local)", "(Staves)"
  t = t.replace(/^([+-]?#%?)\s+to\s+/i, "$1 "); // "+#% to X" → "+#% X"
  // Flat added damage: the element is what tells the columns apart, and the
  // shared "Adds # to #" pushed it past the header's width ("ADDS # TO # PHYS
  // DMG TO…"; user, Dec 11 2026). The value ("11–18") shows it's flat; the
  // "%" forms keep their "#%". "to Spells" stays apart: "Spell Fire Dmg".
  t = t.replace(/^Adds\s+#\s+to\s+#\s+(.+?)\s+to\s+Spells$/i, "Spell $1");
  t = t.replace(/^Adds\s+#\s+to\s+#\s+(.+?)(?:\s+to\s+Attacks)?$/i, "$1");
  for (const [re, rep] of ABBREVIATIONS) t = t.replace(re, rep);
  t = t.replace(/\s+/g, " ").trim();
  return t || stripMarkup(col.text);
}

/** Header labels for a list's columns: shortLabel, made unique (two columns
 *  must never read the same: then the category, else the full wording). */
export function columnLabels(columns: ResultColumn[]): string[] {
  const labels = columns.map(shortLabel);
  const cat = (c: ResultColumn) => (c.kind === "stat" ? c.id.split(".")[0] : "");
  return labels.map((l, i) => {
    // Same label in another category: the category tag tells them apart
    // ("+#% total Res" explicit vs pseudo); in the same category, full wording
    const sameCat = columns.filter((c, j) => labels[j] === l && cat(c) === cat(columns[i])).length;
    return sameCat < 2 ? l : stripMarkup(columns[i].text);
  });
}

/** The category of a stat column when it isn't a plain explicit mod, shown as a
 *  tag next to its label: "pseudo" (GGG's computed totals), "implicit",
 *  "augment" (PoE2 runes / soul cores; "rune" in PoE1), "crafted", "fractured",
 *  "desecrated", "enchant" ... null for explicit stats and item properties. */
export function categoryTag(col: ResultColumn, isPoe2?: boolean): string | null {
  if (col.kind !== "stat") return null;
  const cat = col.id.split(".")[0];
  if (!cat || cat === "explicit") return null;
  if (cat === "rune") return isPoe2 === false ? "rune" : "augment";
  return cat;
}

/** Labels of `subset`, made unique across `all` the search's columns (a
 *  column and a stat listed under the values must not read the same). */
export function labelsWithin(subset: ResultColumn[], all: ResultColumn[] | undefined): string[] {
  const universe = all && all.length > 0 ? all : subset;
  const labels = columnLabels(universe);
  return subset.map((c) => labels[universe.indexOf(c)] ?? shortLabel(c));
}

/** Tooltip for a column header: wording, category and the searched bounds */
export function columnTitle(col: ResultColumn): string {
  const cat = col.kind === "stat" ? col.id.split(".")[0] : "";
  const bounds = [col.min != null ? `min ${fmtNum(col.min)}` : "", col.max != null ? `max ${fmtNum(col.max)}` : ""].filter(Boolean).join(", ");
  const head = cat && cat !== "explicit" ? `${cat.charAt(0).toUpperCase()}${cat.slice(1)}: ` : "";
  return `${head}${stripMarkup(col.text)}${bounds ? ` (searched ${bounds})` : ""}`;
}

// ---------------------------------------------------------------------------
// Beaten by
// ---------------------------------------------------------------------------

/** A comparable price: in the base unit from live rates, else the listed amount
 *  when every listing uses the same currency; null = not comparable. */
export function comparablePrice(
  items: TradeResultItem[],
  priceInBase?: (amount: number, currency: string) => { value: number; unit: string } | null,
): (item: TradeResultItem) => number | null {
  const currencies = new Set(items.filter((i) => i.price_currency).map((i) => i.price_currency));
  return (item) => {
    if (item.price_amount == null || !item.price_currency) return null;
    const base = priceValueInBase(item, priceInBase);
    if (base != null) return base;
    return currencies.size === 1 ? item.price_amount : null;
  };
}

/** Higher is better, except for a filter with only a maximum. */
export function lowerIsBetter(col: ResultColumn): boolean {
  return col.min == null && col.max != null;
}

/** b compared with a on one column: -1 worse / not comparable, 0 equal, 1 better */
function compare(col: ResultColumn, b: number | null, a: number | null): -1 | 0 | 1 {
  if (a == null && b == null) return 0;
  if (lowerIsBetter(col)) {
    if (a == null || b == null) return -1;
    return b < a ? 1 : b === a ? 0 : -1;
  }
  // A listing without the stat is worse than one with it
  if (b == null) return -1;
  if (a == null) return 1;
  return b > a ? 1 : b === a ? 0 : -1;
}

/** The card's own outcome numbers (weapon DPS, defences, Spirit) also decide
 *  "beaten": a listing with better searched stats but far less total Energy
 *  Shield (a lower base) doesn't beat the other one, whatever its mods say. */
const FACT_KEYS = ["dps", "pdps", "edps", "ar", "ev", "es", "ward", "block", "spirit"];

/**
 * For each listing that another one beats (costs the same or less, at least as
 * good on every column and on the defences / DPS shown on the cards, and
 * cheaper or strictly better on one), the listing to look at instead: the
 * first, in list order, that nothing beats. Beating is transitive, so one
 * always exists, and the link never leads to a listing that is itself beaten.
 * `priceOf` gives a comparable price (null = unpriced: never compared).
 */
export function findBeaten(
  items: TradeResultItem[],
  searched: ResultColumn[],
  priceOf: (item: TradeResultItem) => number | null,
): Map<string, TradeResultItem> {
  const out = new Map<string, TradeResultItem>();
  if (searched.length === 0 || items.length < 2) return out;
  const allNums = new Map(items.map((i) => [i.id, itemNumbers(i)]));
  const asColumn = new Set(searched.filter((c) => c.kind === "prop").map((c) => c.key));
  const facts: ResultColumn[] = FACT_KEYS
    .filter((k) => !asColumn.has(k) && items.some((i) => allNums.get(i.id)!.has(k)))
    .map((k) => ({ kind: "prop", key: k, id: k, text: k, min: null, max: null }));
  const columns = [...searched, ...facts];
  const rows = items.map((item) => {
    const nums = allNums.get(item.id)!;
    return { item, price: priceOf(item), values: columns.map((c) => cellFor(item, c, nums).value) };
  });
  type Row = (typeof rows)[number];
  const beats = (b: Row, a: Row): boolean => {
    if (b === a || a.price == null || b.price == null || b.price > a.price + 1e-9) return false;
    let strict = b.price < a.price - 1e-9;
    for (let i = 0; i < columns.length; i++) {
      const c = compare(columns[i], b.values[i], a.values[i]);
      if (c < 0) return false;
      if (c > 0) strict = true;
    }
    return strict;
  };
  const beatenBy = rows.map((a) => rows.filter((b) => beats(b, a)));
  const isBeaten = new Set(rows.filter((_, i) => beatenBy[i].length > 0));
  rows.forEach((a, i) => {
    const best = beatenBy[i].find((b) => !isBeaten.has(b)) ?? beatenBy[i][0];
    if (best) out.set(a.item.id, best.item);
  });
  return out;
}

// ---------------------------------------------------------------------------
// Status chips
// ---------------------------------------------------------------------------

export interface StatusChip {
  key: string;
  label: string;
  cls: string;
  title?: string;
  /** Changes what can be done with the item (can't be modified / identified ...):
   *  always on the card, never folded into the line above the list */
  critical?: boolean;
  /** Compact's one-line rows: a shorter label (the tooltip has the full one) */
  short?: string;
}

/** Short labels of the critical states (Compact view) */
const SHORT_LABELS: Record<string, string> = {
  corrupted: "Corr.",
  mirrored: "Mirr.",
  sanctified: "Sanct.",
  unmodifiable: "Unmod.",
  "unmodifiable-chaos": "Unmod.",
  unidentified: "Unid.",
  // Compact: letter tags in their own colours (Dec 3 2026: whole words ran
  // off the one-line item column); influences two letters (S, E collide)
  fractured: "F",
  desecrated: "D",
  synthesised: "S",
  unrevealed: "U",
  shaper: "Sh",
  elder: "El",
  crusader: "Cr",
  hunter: "Hu",
  redeemer: "Re",
  warlord: "Wa",
  searing: "Ex",
  tangled: "Ea",
};

/** Status chips in priority order (Compact folds the tail into "+N" when the
 *  line is full): the critical states (they decide whether the item can
 *  still be crafted), then the rest, rarest first. */
export function statusChips(item: TradeResultItem): StatusChip[] {
  const chips: StatusChip[] = [];
  const has = (state: string) => item.states?.includes(state) ?? false;
  const add = (on: unknown, key: string, label: string, title?: string, critical = false) => {
    if (on) chips.push({ key, label, cls: `influence-chip--${key}`, title: title ?? label, critical, short: SHORT_LABELS[key] });
  };
  add(item.corrupted || has("corrupted"), "corrupted", "Corrupted", "Can't be modified further (except by corruption effects)", true);
  add(item.mirrored || has("duplicated"), "mirrored", "Mirrored", "Mirrored copy: can't be modified", true);
  add(has("split"), "split", "Split", "Split item: can't be split again", true);
  add(has("sanctified"), "sanctified", "Sanctified", "Sanctified: its mods can't be changed", true);
  add(has("unmodifiable"), "unmodifiable", "Unmodifiable", "Can't be modified", true);
  add(has("unmodifiableExceptChaos"), "unmodifiable-chaos", "Unmodifiable (except Chaos)", "Can only be modified with Chaos Orbs", true);
  add(item.identified === false, "unidentified", "Unidentified", "Mods unknown until identified", true);
  // Then the mechanics, then the influences (folded first when the line is full)
  // GGG's "mutated": PoE2 = a unique whose mod was mutated by corruption; PoE1 = Foulborn
  add(has("mutated"), "foulborn", mutatedLabel(item.is_poe2),
    item.is_poe2 === false ? "Foulborn unique (mutated mods)" : "A mod was mutated by corruption");
  add((item.fractured_mods?.length ?? 0) > 0 || has("fractured"), "fractured", "Fractured", "Has a fractured mod (locked: can't be changed)");
  add(
    (item.desecrated_mods?.length ?? 0) > 0 || item.explicit_mod_domains?.includes("desecrated"),
    "desecrated", "Desecrated", "Has desecrated mods",
  );
  add((item.mod_details ?? []).some((l) => l.section === "veiled"), "unrevealed", "Unrevealed", "Has an unrevealed desecrated mod");
  add(item.synthesised || has("synthesised"), "synthesised", "Synthesised");
  for (const inf of ["shaper", "elder", "crusader", "hunter", "redeemer", "warlord"] as const) {
    add(item.influences?.[inf], inf, inf.charAt(0).toUpperCase() + inf.slice(1), `${inf.charAt(0).toUpperCase() + inf.slice(1)} influence`);
  }
  add(has("searing"), "searing", "Searing Exarch", "Searing Exarch influence");
  add(has("tangled"), "tangled", "Eater of Worlds", "Eater of Worlds influence");
  // Mutated: "M" (PoE2), "Fb" (PoE1 Foulborn; "F" is Fractured)
  for (const c of chips) if (c.key === "foulborn") c.short = item.is_poe2 === false ? "Fb" : "M";
  return chips;
}

/** States that lock an item: it can't be modified (any more). Split and
 *  Unidentified are critical tags too, but such items can still be changed. */
export const LOCK_STATES = new Set(["corrupted", "mirrored", "sanctified", "unmodifiable", "unmodifiable-chaos"]);

/** The tags of the states that lock this item (Compare shows them prominently) */
export function lockChips(item: TradeResultItem): StatusChip[] {
  return statusChips(item).filter((c) => LOCK_STATES.has(c.key));
}

/** What GGG's "mutated" is called in each game */
export function mutatedLabel(isPoe2: boolean | undefined): string {
  return isPoe2 === false ? "Foulborn" : "Mutated";
}

/** A mod line from a fractured mod: PoE1 lists them apart (`fracturedMods`),
 *  PoE2 inside the explicit list with domain "fractured" (verified Dec 2 2026) */
export const isFracturedLine = (l: Pick<ModDetail, "section" | "domain">) => l.section === "fractured" || l.domain === "fractured";

/**
 * PoE2: whether an enchant line came from corrupting the item (a "Corruption
 * Enhancement" in the advanced copy). INFERRED: the trade data lists it as a
 * plain enchant (domain "enchant", no source). From the game data (RePoE,
 * Dec 2 2026), of the 1,001 PoE2 enchant stats 875 are anoints ("Allocates …"),
 * 13 are waystone / tablet lines ("… in Area / Map"), 101 are corruption
 * enhancements and 11 have no current source (likely older corruption mods).
 * So on corrupted PoE2 gear, an enchant that is neither is from corruption.
 */
export function isCorruptionEnchant(item: TradeResultItem, l: Pick<ModDetail, "section" | "text">): boolean {
  if (!item.is_poe2 || l.section !== "enchant") return false;
  const corrupted = item.corrupted === true || (item.states ?? []).includes("corrupted");
  if (!corrupted) return false;
  return !/^Allocates\b/i.test(l.text) && !/\b(Area|Map)\b/.test(l.text);
}

/** Non-critical chips every listing has (2+ listings): said once above the
 *  list instead of on every card. Critical states always stay on the card. */

// ---------------------------------------------------------------------------
// Sorting by a column (server side: every listing of the search, not just the
// loaded page). Keys verified against the PoE2 trade API, Dec 1 2026.
// ---------------------------------------------------------------------------

export interface ResultSort {
  /** "price", "stat.<filter id>", or a numeric item filter id ("es") */
  key: string;
  dir: "asc" | "desc";
}

export const PRICE_SORT: ResultSort = { key: "price", dir: "asc" };

/** The trade API sort key of a column */
export function sortKeyFor(col: ResultColumn): string {
  return col.kind === "stat" ? `stat.${col.id}` : col.key;
}

/** Sort after clicking a header (col null = Price), like any table: a new
 *  column sorts best first (highest, or lowest for a max-only filter), Price
 *  cheapest first; clicking the sorted header again reverses it. */
export function nextSort(current: ResultSort, col: ResultColumn | null): ResultSort {
  const key = col ? sortKeyFor(col) : "price";
  if (current.key === key) return { key, dir: current.dir === "asc" ? "desc" : "asc" };
  if (!col) return PRICE_SORT;
  return { key, dir: lowerIsBetter(col) ? "asc" : "desc" };
}

/** "Beaten by" marks are only valid cheapest first (see findBeaten) */
export function isCheapestFirst(sort: ResultSort | undefined): boolean {
  return !sort || (sort.key === PRICE_SORT.key && sort.dir === PRICE_SORT.dir);
}

// ---------------------------------------------------------------------------
// Affixes
// ---------------------------------------------------------------------------

/** Most prefixes (= suffixes) an item can have: magic 1, rare 3 (jewels 2); null when unknown */
export function maxAffixes(item: TradeResultItem): number | null {
  const frame = itemFrame(item);
  if (frame === 1) return 1;
  if (frame === 2) return /jewel/i.test(item.type_line) ? 2 : 3;
  return null;
}

type AffixSide = "prefix" | "suffix";

/** The affixes feeding a line: an identity (name; unnamed ones count on their
 *  own) and the side of each, from its own tier letter. A line can be fed by a
 *  prefix AND a suffix (PoE1 flat accuracy: a prefix + the "of Shining"
 *  suffix), so the line's first tier doesn't decide for all of them. */
function lineAffixes(l: ModDetail): { key: string; side: AffixSide | "" }[] {
  const names = l.affix_names ?? [];
  const sideOf = (tier: string | undefined): AffixSide | "" =>
    tier?.startsWith("P") ? "prefix" : tier?.startsWith("S") ? "suffix" : l.affix;
  if (names.length === 0) return l.affix ? [{ key: `line:${l.text}`, side: l.affix }] : [];
  return names.map((n, i) => ({ key: n || `unnamed:${l.text}:${i}`, side: sideOf(l.affix_tiers?.[i]) }));
}

/** Affixes, not lines, on one side: one hybrid affix can feed two lines (same
 *  name), one line can come from two affixes (Dazzling P4 + Archon's P2) and
 *  from both sides, so every source of every line counts once, on its side. */
export function affixCount(lines: ModDetail[], side: AffixSide): number {
  const affixes = new Set<string>();
  for (const l of lines) for (const a of lineAffixes(l)) if (a.side === side) affixes.add(a.key);
  return affixes.size;
}

/** Sections whose lines are prefixes / suffixes (when the tier says which) */
export const AFFIX_SECTIONS = new Set(["explicit", "fractured", "crafted", "desecrated", "veiled"]);

/** Lines of a listing fed by at least one affix of that side (a line fed by a
 *  prefix and a suffix is in both) */
export function affixLines(item: TradeResultItem, side: AffixSide): ModDetail[] {
  return (item.mod_details ?? []).filter((l) => AFFIX_SECTIONS.has(l.section) && lineAffixes(l).some((a) => a.side === side));
}

// ---------------------------------------------------------------------------
// Listing age
// ---------------------------------------------------------------------------

/** Compact relative age: "now", "12m", "3h", "5d", "75d", "1y+" */
export function formatAge(time: string, now = Date.now()): string {
  const t = new Date(time).getTime();
  if (!Number.isFinite(t)) return "";
  const mins = Math.floor((now - t) / 60000);
  if (mins < 1) return "now";
  if (mins < 60) return `${mins}m`;
  const hours = Math.floor(mins / 60);
  if (hours < 24) return `${hours}h`;
  const days = Math.floor(hours / 24);
  return days >= 365 ? "1y+" : `${days}d`;
}

/** Listed over 30 days ago: the seller may well be away */
export function isStaleListing(time: string, now = Date.now()): boolean {
  const t = new Date(time).getTime();
  return Number.isFinite(t) && now - t > 30 * 86400000;
}

/** "Listed 2026-09-28, 14:03:00" (locale format) */
export function listedTitle(time: string): string {
  const d = new Date(time);
  if (!Number.isFinite(d.getTime())) return `Listed ${time}`;
  return `Listed ${d.toLocaleString()}`;
}
