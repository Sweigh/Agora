/**
 * The comparison matrix of starred listings: one column per listing, rows
 * grouped by the question they answer. The best value of a row is highlighted
 * when listings differ: price lowest; searched stats by their filter (min →
 * highest, max-only → lowest); defences, tier counts and unsearched mods
 * highest, except mods that are downsides or costs (`modDirection`). Status
 * and prefix / suffix counts are not ranked.
 */

import type { ModDetail, ResultColumn, TradeResultItem } from "../types";
import {
  AFFIX_SECTIONS,
  affixCount,
  affixLines,
  categoryTag,
  cellFor,
  columnLines,
  columnTitle,
  comparablePrice,
  findBeaten,
  formatAge,
  itemNumbers,
  labelsWithin,
  listedTitle,
  lowerIsBetter,
  maxAffixes,
  mutatedLabel,
  isFracturedLine,
  statusChips,
  LOCK_STATES,
} from "./resultColumns";
import { formatAmount, formatPrice, getCurrencyAbbrev } from "./tradeResultUtils";

export interface MatrixCell {
  text: string;
  /** Comparable number (null: not ranked / not present) */
  value: number | null;
  /** Small text under the value (tier, ≈ base price) */
  sub?: string;
  title?: string;
  /** The value comes from a desecrated mod */
  desecrated?: boolean;
  /** The value comes from a fractured mod (PoE2: domain "fractured" in the explicit list) */
  fractured?: boolean;
  /** The value comes from a mutated (PoE2 corruption) / Foulborn (PoE1) mod: its label */
  mutated?: string;
}

export interface MatrixRow {
  key: string;
  label: string;
  /** Category tag of a non-explicit stat (pseudo, implicit, augment ...) */
  tag?: string | null;
  title?: string;
  cells: MatrixCell[];
  /** Which way is better; null = not ranked */
  better: "higher" | "lower" | null;
  /** Indexes of the best cells (empty unless 2+ values differ) */
  best: number[];
  /** Not every listing shows the same thing */
  differs: boolean;
  /** A state that locks the item (Corrupted, Mirrored ...): shown as a warning */
  lock?: boolean;
}

export interface MatrixGroup {
  key: string;
  title: string;
  rows: MatrixRow[];
}

type PriceInBase = (amount: number, currency: string) => { value: number; unit: string } | null;

const NONE: MatrixCell = { text: "—", value: null };

/**
 * A row, with its best cells. Ranked only when listings differ:
 * - "higher": a listing without the value counts as worse (20% quality beats
 *   no quality; a mod beats not having it);
 * - "lower": a listing without the value is not ranked (it may be a downside
 *   it simply doesn't have), so 2+ values must differ.
 */
function row(key: string, label: string, cells: MatrixCell[], better: MatrixRow["better"], extra: Partial<MatrixRow> = {}): MatrixRow {
  const differs = new Set(cells.map((c) => `${c.text}|${c.sub ?? ""}`)).size > 1;
  let best: number[] = [];
  const nums = cells.map((c) => c.value).filter((v): v is number => v != null);
  const someMissing = nums.length < cells.length;
  const ranked =
    better === "higher" ? nums.length >= 1 && cells.length >= 2 && (new Set(nums).size > 1 || someMissing)
    : better === "lower" ? nums.length >= 2 && new Set(nums).size > 1
    : false;
  if (ranked) {
    const target = better === "higher" ? Math.max(...nums) : Math.min(...nums);
    best = cells.map((c, i) => (c.value === target ? i : -1)).filter((i) => i >= 0);
  }
  return { key, label, cells, better, best, differs, ...extra };
}

/**
 * Which way a mod line is better (unsearched mods have no filter to say so):
 * - "reduced X" is good when X is a cost, requirement, reservation, damage
 *   taken, an effect on you or flask use ("reduced Attribute Requirements"),
 *   otherwise it is a downside ("reduced Movement Speed"): lower is better;
 * - "increased / more X" of those same things is a downside: lower is better;
 * - anything else: higher is better (negative values like "-10% to Fire
 *   Resistance" rank correctly as numbers).
 */
const HARMFUL_TARGET = /\b(cost|costs|requirements?|reservation(?! efficiency)|damage taken|taken|on you|used|charges used)\b/i;
export function modDirection(text: string): "higher" | "lower" {
  if (/\breduced\b|\bless\b/i.test(text)) return HARMFUL_TARGET.test(text) ? "higher" : "lower";
  if (/\bincreased\b|\bmore\b/i.test(text) && HARMFUL_TARGET.test(text)) return "lower";
  return "higher";
}

function fmtNum(v: number): string {
  return Number.isInteger(v) ? String(v) : v.toFixed(2).replace(/\.?0+$/, "");
}

/** "+45% to Lightning Resistance" → "+#% to Lightning Resistance" */
function template(text: string): string {
  return text.replace(/\d+(?:\.\d+)?/g, "#");
}

function lineNumbers(text: string): number[] {
  return (text.match(/-?\d+(?:\.\d+)?/g) ?? []).map(Number);
}

const PROPS: [string, string][] = [
  ["dps", "DPS"], ["pdps", "Physical DPS"], ["edps", "Elemental DPS"], ["aps", "Attacks per Second"],
  ["crit", "Critical Hit Chance"], ["ar", "Armour"], ["ev", "Evasion"], ["es", "Energy Shield"],
  ["ward", "Ward"], ["block", "Block"], ["spirit", "Spirit"], ["gem_level", "Gem Level"],
  ["quality", "Quality"], ["ilvl", "Item Level"],
];

/** Order of non-affix mod sections in "Other mods" */
const SECTION_ORDER = ["enchant", "implicit", "rune", "explicit", "scourge", "utility"];

export function buildMatrix(
  items: TradeResultItem[],
  columns: ResultColumn[],
  priceInBase?: PriceInBase,
): MatrixGroup[] {
  if (items.length === 0) return [];
  const isPoe2 = items[0].is_poe2;
  const nums = items.map((i) => itemNumbers(i));
  const groups: MatrixGroup[] = [];
  const add = (key: string, title: string, rows: MatrixRow[]) => {
    if (rows.length > 0) groups.push({ key, title, rows });
  };

  // ---- Verdict: the list's "beaten" rule among the compared listings ----
  const priceOf = comparablePrice(items, priceInBase);
  if (columns.length > 0 && items.length >= 2) {
    const beaten = findBeaten(items, columns, priceOf);
    if (beaten.size > 0) {
      add("verdict", "Verdict", [row("beaten", "Beaten by", items.map((i) => {
        const by = beaten.get(i.id);
        return by
          ? { text: by.name || by.type_line, value: null, title: "Costs the same or less and is at least as good on every searched stat and on defences / DPS" }
          : { text: "—", value: null };
      }), null)]);
    }
  }

  // ---- Listing ----
  const mixed = new Set(items.map((i) => i.price_currency).filter(Boolean)).size > 1;
  add("listing", "Listing", [
    row("price", "Price", items.map((i) => {
      if (i.price_amount == null || !i.price_currency) return { text: "No price", value: null };
      const base = priceInBase?.(i.price_amount, i.price_currency);
      return {
        text: `${formatPrice(i.price_amount)} ${getCurrencyAbbrev(i.price_currency)}`,
        value: priceOf(i),
        sub: mixed && base ? `≈ ${formatAmount(base.value)} ${base.unit}` : undefined,
      };
    }), "lower"),
    row("listed", "Listed", items.map((i) => ({ text: formatAge(i.listed_time) || "—", value: null, title: listedTitle(i.listed_time) })), null),
    row("seller", "Seller", items.map((i) => ({ text: i.seller, value: null })), null),
  ]);

  // ---- Searched stats (every one, also those that aren't list columns) ----
  const labels = labelsWithin(columns, columns);
  add("searched", "Searched stats", columns.map((c, ci) => row(`col:${c.id}`, labels[ci], items.map((item, ii) => {
    const cell = cellFor(item, c, nums[ii]);
    if (cell.value == null) return NONE;
    // The lines this column's value came from (an implicit and an explicit of
    // one stat are two columns: each its own line's tier and tags)
    const lines = columnLines(item, c);
    const tier = lines.length === 1 ? lines[0].tier : "";
    const desecrated = lines.some((m) => m.kind === "desecrated");
    const fractured = lines.some((m) => m.kind === "fractured");
    const mutated = lines.some((m) => m.mutated) ? mutatedLabel(item.is_poe2) : undefined;
    return { text: cell.display + (cell.multi ? " Σ" : ""), value: cell.value, sub: tier || undefined, title: cell.title, desecrated, fractured, mutated };
  }), lowerIsBetter(c) ? "lower" : "higher", { tag: categoryTag(c, isPoe2), title: columnTitle(c) })));

  // ---- Defences & properties ----
  const asColumn = new Set(columns.filter((c) => c.kind === "prop").map((c) => c.key));
  add("props", "Defences & properties", PROPS
    .filter(([key]) => !asColumn.has(key) && nums.some((n) => n.has(key)))
    .map(([key, label]) => row(`prop:${key}`, label, nums.map((n) => {
      const v = n.get(key);
      return v ? { text: v.display, value: v.value } : NONE;
    }), "higher")));

  // ---- Affixes ----
  const hasAffixInfo = items.some((i) => (i.mod_details ?? []).some((l) => l.affix));
  if (hasAffixInfo) {
    const side = (s: "prefix" | "suffix") => items.map((i) => {
      const n = affixCount(affixLines(i, s), s);
      const max = maxAffixes(i);
      return { text: max != null ? `${n} of ${max}` : String(n), value: null, title: max != null && n < max ? `${max - n} open` : undefined };
    });
    const tiers = (pick: (i: TradeResultItem) => number | undefined) =>
      items.map((i) => {
        const n = pick(i);
        return n == null ? NONE : { text: String(n), value: n };
      });
    add("affixes", "Affixes", [
      row("prefixes", "Prefixes", side("prefix"), null, { title: "Fewer than the maximum = open prefix slots" }),
      row("suffixes", "Suffixes", side("suffix"), null, { title: "Fewer than the maximum = open suffix slots" }),
      row("t1", "T1 mods", tiers((i) => i.tier_t1_count), "higher", { title: "Affixes at their best tier" }),
      row("t2", "T2 mods", tiers((i) => i.tier_t2_count), "higher", { title: "Affixes at the second-best tier" }),
    ]);
  }

  // ---- Status (only states some listing has) ----
  const chipSets = items.map((i) => statusChips(i));
  const chipOrder: { key: string; label: string; title?: string }[] = [];
  for (const chips of chipSets) for (const c of chips) if (!chipOrder.some((x) => x.key === c.key)) chipOrder.push(c);
  // A state that locks the item reads "Locked", not "Yes" (user, Dec 5 2026:
  // it must stand out that such an item can't be modified)
  add("status", "Status", chipOrder.map((c) => {
    const lock = LOCK_STATES.has(c.key);
    const r = row(`status:${c.key}`, c.label, chipSets.map((chips) => (
      chips.some((x) => x.key === c.key) ? { text: lock ? "Locked" : "Yes", value: null } : NONE
    )), null, { title: lock ? `${c.title}: the item can't be modified` : c.title });
    return lock ? { ...r, lock: true } : r;
  }));

  // ---- Other mods: every unsearched mod, aligned by stat (ranked by modDirection) ----
  const searchedStats = new Set(columns.filter((c) => c.kind === "stat").map((c) => c.key));
  type Entry = { section: string; label: string; perItem: ModDetail[][] };
  const entries = new Map<string, Entry>();
  items.forEach((item, ii) => {
    for (const l of item.mod_details ?? []) {
      if (l.searched || (l.stat && searchedStats.has(l.stat))) continue;
      const section = AFFIX_SECTIONS.has(l.section) ? "explicit" : l.section;
      const key = `${section}:${l.stat || l.template || template(l.text)}`;
      let e = entries.get(key);
      if (!e) {
        e = { section, label: l.template || template(l.text), perItem: items.map(() => []) };
        entries.set(key, e);
      }
      e.perItem[ii].push(l);
    }
  });
  const modRows = [...entries.entries()]
    .sort(([, a], [, b]) =>
      SECTION_ORDER.indexOf(a.section) - SECTION_ORDER.indexOf(b.section) ||
      b.perItem.filter((p) => p.length > 0).length - a.perItem.filter((p) => p.length > 0).length ||
      a.label.localeCompare(b.label))
    .map(([key, e]) => {
      const pct = e.label.includes("#%");
      const cells = e.perItem.map((lines): MatrixCell => {
        if (lines.length === 0) return NONE;
        const values = lines.map((l) => (l.values && l.values.length > 0 ? l.values : lineNumbers(l.text)));
        if (values[0].length === 0) return { text: "✓", value: null, title: lines.map((l) => l.text).join("\n") };
        const width = values[0].length;
        const sums = Array.from({ length: width }, (_, k) => values.reduce((s, v) => s + (v[k] ?? 0), 0));
        const tier = lines.length === 1 ? lines[0].tier : "";
        return {
          text: sums.map(fmtNum).join("–") + (pct ? "%" : "") + (lines.length > 1 ? " Σ" : ""),
          value: sums.reduce((a, b) => a + b, 0) / sums.length,
          sub: tier || undefined,
          title: lines.map((l) => l.text).join("\n"),
          desecrated: lines.some((l) => l.domain === "desecrated" || l.section === "desecrated"),
          fractured: lines.some((l) => isFracturedLine(l)),
          mutated: lines.some((l) => l.mutated) ? mutatedLabel(isPoe2) : undefined,
        };
      });
      const tag = e.section === "explicit" ? null : e.section === "rune" ? (isPoe2 === false ? "rune" : "augment") : e.section;
      const first = e.perItem.find((p) => p.length > 0)![0];
      return row(`mod:${key}`, e.label, cells, modDirection(first.text), { tag });
    });
  add("mods", "Other mods", modRows);

  return groups;
}
