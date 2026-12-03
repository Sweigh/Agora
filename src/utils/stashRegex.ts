/**
 * Stash tab search regex for maps / waystones from the user's mod tiers.
 *
 * PoE stash search syntax:
 * - Quoted groups: "pattern"; several groups are AND'd
 * - Negation: "!pattern" excludes matching items
 * - OR inside a group: "alt1|alt2|alt3"
 * - Case-insensitive, matched against the item's tooltip text, line by line
 * - It is a real regex: . + * ? ( ) [ ] { } ^ $ | \ are special
 * - Max 250 characters
 *
 * A wrong regex here gets players killed (a dangerous waystone slips through),
 * so it is built defensively:
 * - snippets come from the GAME's tooltip lines (AreaModEntry.game_lines), not
 *   the list's / trade site's wording (they can differ: "more" vs "less");
 * - a snippet stays inside ONE tooltip line (search doesn't span lines) and uses
 *   only letters, spaces and ' , % - (no numbers, no regex specials);
 * - every game wording of a marked mod gets a snippet;
 * - nothing is dropped silently: what doesn't fit in 250 chars is reported;
 * - the finished regex is re-checked against every known line (verifyRegex).
 */

import type { AreaModEntry } from "../types";

/** Anything the regex is built from: a list text plus the game's wordings */
export interface RegexEntry {
  text: string;
  game_lines?: string[][];
}

const MAX_LENGTH = 250;
const MIN_SUBSTRING_LEN = 4;
const CROSS_WORD_MIN_LEN = 5;

/** Snippet characters that mean the same thing literally in PoE's regex search */
const SAFE_SNIPPET = /^[a-z ',%-]+$/;

/**
 * Non-mod text on map / waystone tooltips (PoE1 + PoE2). A snippet must not
 * occur in these, or it would match every map.
 */
const ITEM_METADATA_STRINGS = [
  // Header / class / rarity
  "rarity: normal", "rarity: magic", "rarity: rare", "rarity: unique",
  "item class: maps", "item class: waystones", "waystone", "map tier", "waystone tier",
  // PoE2 waystone properties
  "revives available:", "pack size:", "monster rarity:", "monster effectiveness:",
  "waystone drop chance:", "item rarity:", "item quantity:",
  // PoE1 map properties
  "area level", "item level:", "monster pack size:", "magic monsters", "rare monsters",
  "item rarity", "item quantity", "quality:", "monster level", "requires level",
  // Status lines
  "augmented", "unidentified", "corrupted", "mirrored", "unmodifiable", "delirious",
  // Flavour text
  "can be used in a map device, allowing you to enter a map. waystones can only be used once.",
  "travel to this map by using it in a map device. maps can only be used once.",
  "travel to a map by using this in a personal map device. maps can only be used once.",
  "unscalable value",
];

/** An entry's game wordings, each as its physical tooltip lines (lowercase). */
function variantsOf(m: RegexEntry): string[][] {
  const v = m.game_lines && m.game_lines.length > 0 ? m.game_lines : [[m.text]];
  return v.map(parts => parts.map(p => p.toLowerCase()));
}

/** All tooltip lines of these entries (each physical line on its own). */
function linesOf(mods: RegexEntry[]): string[] {
  return mods.flatMap(m => variantsOf(m).flat());
}

function isUsable(candidate: string): boolean {
  return SAFE_SNIPPET.test(candidate) && !candidate.startsWith(" ") && !candidate.endsWith(" ");
}

/**
 * Shortest snippet of one of `parts` (a wording's tooltip lines) that occurs in
 * none of `protectedTexts`. Prefers snippets spanning a word boundary: they are
 * specific to mod phrasing and unlikely to occur in item names.
 */
function shortestUniqueSnippet(parts: string[], protectedTexts: string[]): string | null {
  const unique = (c: string) => isUsable(c) && !protectedTexts.some(t => t.includes(c));
  const maxLen = Math.max(...parts.map(p => p.length));
  for (const crossWord of [true, false]) {
    for (let len = crossWord ? CROSS_WORD_MIN_LEN : MIN_SUBSTRING_LEN; len <= maxLen; len++) {
      for (const part of parts) {
        for (let start = 0; start + len <= part.length; start++) {
          const c = part.substring(start, start + len);
          if (crossWord !== c.includes(" ")) continue;
          if (unique(c)) return c;
        }
      }
    }
  }
  return null;
}

/**
 * When a wording has no unique snippet (its whole text also occurs in another
 * line), the longest usable run of it. For exclusions that is safe: it also
 * excludes the other line (over-filtering), never misses this one.
 */
function longestUsableRun(parts: string[]): string | null {
  let best = "";
  for (const part of parts) {
    for (const run of part.split(/[^a-z ',%-]+/)) {
      const r = run.trim();
      if (r.length > best.length && isUsable(r)) best = r;
    }
  }
  return best.length >= MIN_SUBSTRING_LEN ? best : null;
}

/**
 * When a wording has no unique snippet: the text that matches the FEWEST other
 * lines (then the shortest text matching no more than that). For highlighting,
 * where every extra match lights up another tablet: "% increased pack size"
 * would match four other pack-size mods, "breaches in map have" one.
 */
function mostSpecificRun(parts: string[], protectedTexts: string[]): string | null {
  const runs = parts.flatMap(p => p.split(/[^a-z ',%-]+/)).map(r => r.trim()).filter(r => r.length >= MIN_SUBSTRING_LEN && isUsable(r));
  if (runs.length === 0) return null;
  const hits = (c: string) => protectedTexts.filter(t => t.includes(c));
  let best = runs[0];
  let bestN = hits(best).length;
  for (const r of runs.slice(1)) {
    const n = hits(r).length;
    if (n < bestN || (n === bestN && r.length > best.length)) { best = r; bestN = n; }
  }
  const target = new Set(hits(best));
  for (let len = MIN_SUBSTRING_LEN; len < best.length; len++) {
    for (let start = 0; start + len <= best.length; start++) {
      const c = best.substring(start, start + len);
      if (!isUsable(c)) continue;
      const h = hits(c);
      if (h.length === target.size && h.every(x => target.has(x))) return c;
    }
  }
  return best;
}

/**
 * Snippet per marked wording; a snippet that contains a shorter chosen one is redundant.
 * fallback (no unique snippet): false = none (the mod is reported), "longest" =
 * the longest usable run, "specific" = the run matching the fewest other lines.
 */
function chooseSnippets<T extends RegexEntry>(marked: T[], protectedTexts: string[], fallback: false | "longest" | "specific") {
  const bySnippet = new Map<string, T[]>();
  const unmatchable: T[] = [];
  const fallbacks: { mod: T; snippet: string }[] = [];
  for (const m of marked) {
    for (const parts of variantsOf(m)) {
      let s = shortestUniqueSnippet(parts, protectedTexts);
      if (!s && fallback) {
        s = fallback === "specific" ? mostSpecificRun(parts, protectedTexts) : longestUsableRun(parts);
        if (s) fallbacks.push({ mod: m, snippet: s });
      }
      if (!s) { unmatchable.push(m); continue; }
      bySnippet.set(s, [...(bySnippet.get(s) ?? []), m]);
    }
  }
  // Drop snippets that contain another chosen snippet (the shorter one matches anyway)
  const all = [...bySnippet.keys()];
  for (const s of all) {
    if (all.some(o => o !== s && s.includes(o))) {
      const owner = all.find(o => o !== s && s.includes(o))!;
      bySnippet.set(owner, [...bySnippet.get(owner)!, ...bySnippet.get(s)!]);
      bySnippet.delete(s);
    }
  }
  return { bySnippet, unmatchable: [...new Set(unmatchable)], fallbacks };
}

/**
 * Regex filter mode:
 * - 0: Exclude dangerous only
 * - 1: Exclude dangerous & warning
 * - 2: Exclude dangerous & warning + include good
 */
export type RegexMode = 0 | 1 | 2;

export interface StashRegexResult {
  /** The search string ("" when nothing is marked) */
  regex: string;
  /** Excluded mods that did NOT fit in PoE's 250 characters (not filtered!) */
  droppedExcluded: AreaModEntry[];
  /** Good mods left out for length (mode 2) */
  droppedGood: AreaModEntry[];
  /** Marked-to-exclude mods no usable snippet exists for (NOT filtered!) */
  unmatchable: AreaModEntry[];
  /** Good mods that can't be required: every number-free part of their text
   *  also occurs in a non-good line (e.g. "Rare Monsters have # additional
   *  Modifier" vs "...Surpassing chance to have an additional Modifier") */
  unrequirable: AreaModEntry[];
  /** Excluded mods whose snippet also matches other, unmarked lines (over-filtering) */
  overlaps: { mod: AreaModEntry; alsoMatches: string[] }[];
  /** Self-check failures: the regex misses a marked line or matches item metadata */
  problems: string[];
}

/** Does a stash-search group (list of OR'd snippets) match this tooltip line? */
function groupMatches(snippets: string[], line: string): boolean {
  const text = line.toLowerCase().replace(/#/g, "10"); // numbers as the game shows them
  return snippets.some(s => text.includes(s));
}

/**
 * Re-check a finished regex against every known line: each excluded mod's every
 * wording must be matched by the exclusion group, each included good mod by the
 * inclusion group, and no metadata line by the exclusion group.
 */
function verifyRegex(
  excludedSnips: string[], goodSnips: string[],
  excluded: AreaModEntry[], good: AreaModEntry[],
): string[] {
  const problems: string[] = [];
  for (const m of excluded) {
    for (const parts of variantsOf(m)) {
      if (!parts.some(p => groupMatches(excludedSnips, p))) problems.push(`not excluded: ${m.text}`);
    }
  }
  for (const m of good) {
    for (const parts of variantsOf(m)) {
      if (!parts.some(p => groupMatches(goodSnips, p))) problems.push(`not included: ${m.text}`);
    }
  }
  for (const meta of ITEM_METADATA_STRINGS) {
    if (groupMatches(excludedSnips, meta)) problems.push(`would exclude every map ("${meta}")`);
  }
  return problems;
}

/**
 * Generate the stash search regex for the marked map/waystone mods.
 * @param mode 0 = dangerous only, 1 = dangerous + warning, 2 = also require a good mod
 */
export function generateStashRegex(areaMods: AreaModEntry[], mode: RegexMode = 2): StashRegexResult {
  const excludeTiers = mode >= 1 ? [2, 3] : [3];
  const excluded = areaMods.filter(m => excludeTiers.includes(m.tier));
  const good = mode === 2 ? areaMods.filter(m => m.tier === 1) : [];
  const empty: StashRegexResult = { regex: "", droppedExcluded: [], droppedGood: [], unmatchable: [], unrequirable: [], overlaps: [], problems: [] };
  if (excluded.length === 0 && good.length === 0) return empty;

  // Exclusion snippets must not occur in any line that isn't being excluded
  const notExcludedLines = linesOf(areaMods.filter(m => !excludeTiers.includes(m.tier))).concat(ITEM_METADATA_STRINGS);
  // Inclusion snippets must not occur in any line that isn't good
  const notGoodLines = linesOf(areaMods.filter(m => m.tier !== 1)).concat(ITEM_METADATA_STRINGS);

  // Exclusions may fall back to a broader snippet (over-filtering is safe);
  // inclusions may not (a broad "good" snippet would admit dangerous maps).
  const ex = chooseSnippets(excluded, notExcludedLines, "longest");
  const gd = chooseSnippets(good, notGoodLines, false);

  const overlaps = ex.fallbacks.map(f => ({
    mod: f.mod,
    alsoMatches: areaMods
      .filter(m => !excludeTiers.includes(m.tier) && variantsOf(m).flat().some(l => l.includes(f.snippet)))
      .map(m => m.text),
  }));

  const fitted = fitToLimit([...ex.bySnippet.keys()], [...gd.bySnippet.keys()], MAX_LENGTH);
  const droppedExcluded = [...new Set(fitted.droppedEx.flatMap(s => ex.bySnippet.get(s) ?? []))];
  const droppedGood = [...new Set(fitted.droppedGood.flatMap(s => gd.bySnippet.get(s) ?? []))];

  const keptExcluded = excluded.filter(m => !droppedExcluded.includes(m) && !ex.unmatchable.includes(m));
  const keptGood = good.filter(m => !droppedGood.includes(m) && !gd.unmatchable.includes(m));
  const problems = verifyRegex(fitted.ex, fitted.good, keptExcluded, keptGood);

  return {
    regex: fitted.regex,
    droppedExcluded,
    droppedGood,
    unmatchable: ex.unmatchable,
    unrequirable: gd.unmatchable,
    overlaps,
    problems,
  };
}

/** What the waystone stash search would do with one mod, whatever is marked */
export interface WaystoneModNote {
  /** Hidden as Dangerous / Warning: other mods it can't be told apart from (hidden too) */
  alsoHides: string[];
  /** Hidden as Dangerous / Warning: no searchable text at all (it can't be hidden) */
  unhideable: boolean;
  /** Marked Good: its text also occurs in other mods, so it can't be required */
  unrequirable: boolean;
}

/**
 * WaystoneModNote for every mod that has something to say, by stat_id: each
 * mod marked alone, once as Dangerous and once as Good. A property of the mod,
 * so it's shown whether or not it's marked (~100 ms for the PoE2 pool; only
 * recompute when the pool changes, not when a mark does).
 */
export function waystoneModNotes(areaMods: AreaModEntry[]): Map<string, WaystoneModNote> {
  const out = new Map<string, WaystoneModNote>();
  const blank = areaMods.map(m => ({ ...m, tier: 0 }));
  for (let i = 0; i < blank.length; i++) {
    const only = (tier: number) => blank.map((m, k) => (k === i ? { ...m, tier } : m));
    const asBad = generateStashRegex(only(3), 0);
    const asGood = generateStashRegex(only(1), 2);
    const alsoHides = [...new Set(asBad.overlaps.flatMap(o => o.alsoMatches))];
    const unhideable = asBad.unmatchable.length > 0;
    const unrequirable = asGood.unrequirable.length > 0;
    if (alsoHides.length > 0 || unhideable || unrequirable) {
      out.set(areaMods[i].stat_id, { alsoHides, unhideable, unrequirable });
    }
  }
  return out;
}

function groupLength(snips: string[], negated: boolean): number {
  if (snips.length === 0) return 0;
  return (negated ? 3 : 2) + snips.reduce((n, s) => n + s.length, 0) + (snips.length - 1);
}

function buildGroup(snips: string[], negated: boolean): string {
  return snips.length === 0 ? "" : (negated ? '"!' : '"') + snips.join("|") + '"';
}

/**
 * Fit within the limit. Good (inclusion) snippets go first; exclusions only if
 * still too long. Longest first, to keep as many mods as possible. Everything
 * dropped is returned so the UI can say so.
 */
function fitToLimit(exSnips: string[], goodSnips: string[], limit: number) {
  const ex = [...exSnips].sort((a, b) => a.length - b.length);
  const good = [...goodSnips].sort((a, b) => a.length - b.length);
  const droppedEx: string[] = [];
  const droppedGood: string[] = [];
  const total = () => {
    const e = groupLength(ex, true);
    const g = groupLength(good, false);
    return e && g ? e + 1 + g : e + g;
  };
  while (total() > limit && good.length > 0) droppedGood.push(good.pop()!);
  while (total() > limit && ex.length > 0) droppedEx.push(ex.pop()!);
  const e = buildGroup(ex, true);
  const g = buildGroup(good, false);
  return { regex: e && g ? `${e} ${g}` : e || g, ex, good, droppedEx, droppedGood };
}

// ===== Tablets: highlight the ones with a wanted mod =====

/**
 * Text on every tablet (or on every tablet of a kind): a snippet matching one
 * of these would highlight tablets with no wanted mod. Tablet names include
 * the base ("Abyss Tablet") and, on magic tablets, the affix names.
 */
const TABLET_METADATA_STRINGS = [
  "item class: tablet", "item class: tablets", "precursor tablet", "tablet",
  "rarity: normal", "rarity: magic", "rarity: rare", "rarity: unique",
  "item level:", "uses remaining", "corrupted", "unidentified", "mirrored",
  "can be used in a map device to add modifiers to a map.",
];

export interface TabletRegexResult<T extends RegexEntry = RegexEntry> {
  /** The search string ("" when nothing is marked) */
  regex: string;
  /** Marked mods left out because the search would pass 250 characters */
  dropped: T[];
  /** Marked mods with no usable search text at all (NOT found by the search) */
  unmatchable: T[];
  /** Marked mods whose search text also matches other lines: tablets with
   *  those are highlighted too (better than missing a wanted one) */
  overlaps: { mod: T; alsoMatches: string[] }[];
  /** Self-check failures: a marked wording isn't matched, or every tablet is */
  problems: string[];
}

/**
 * Stash search that highlights tablets with at least one wanted mod
 * ("snippet1|snippet2|…"). Unlike the waystone "require Good" group, a mod
 * whose wording also occurs in an unmarked mod still gets a (broader) snippet:
 * highlighting a few extra tablets is better than missing a valuable one. It
 * is reported as an overlap.
 *
 * @param tabletMods every listed tablet mod (marked ones are searched for)
 * @param isMarked   which ones are wanted
 * @param otherLines other text found on tablets (built-in lines, unique tablets)
 *                   and on items likely in the same tab (waystone mods)
 */
export function generateTabletRegex<T extends RegexEntry>(
  tabletMods: T[], isMarked: (m: T) => boolean, otherLines: string[] = [],
): TabletRegexResult<T> {
  const marked = tabletMods.filter(isMarked);
  if (marked.length === 0) return { regex: "", dropped: [], unmatchable: [], overlaps: [], problems: [] };
  const unmarked = tabletMods.filter(m => !isMarked(m));
  const extra = otherLines.map(l => l.toLowerCase()).concat(TABLET_METADATA_STRINGS);
  const protectedLines = linesOf(unmarked).concat(extra);

  const chosen = chooseSnippets(marked, protectedLines, "specific");
  const overlaps = chosen.fallbacks.map(f => ({
    mod: f.mod,
    alsoMatches: [
      ...unmarked.filter(m => variantsOf(m).flat().some(l => l.includes(f.snippet))).map(m => m.text),
      ...otherLines.filter(l => l.toLowerCase().includes(f.snippet)),
    ],
  }));

  const fitted = fitToLimit([], [...chosen.bySnippet.keys()], MAX_LENGTH);
  const dropped = [...new Set(fitted.droppedGood.flatMap(sn => chosen.bySnippet.get(sn) ?? []))];
  const kept = marked.filter(m => !dropped.includes(m) && !chosen.unmatchable.includes(m));

  const problems: string[] = [];
  for (const m of kept) {
    for (const parts of variantsOf(m)) {
      if (!parts.some(p => groupMatches(fitted.good, p))) problems.push(`not matched: ${m.text}`);
    }
  }
  for (const meta of TABLET_METADATA_STRINGS) {
    if (groupMatches(fitted.good, meta)) problems.push(`would highlight every tablet ("${meta}")`);
  }

  return { regex: fitted.regex, dropped, unmatchable: chosen.unmatchable, overlaps, problems };
}
