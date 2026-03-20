/**
 * Generates PoE stash tab search regex patterns from categorized map mods.
 *
 * PoE stash search syntax:
 * - Quoted groups: "pattern" — multiple groups are AND'd
 * - Negation: "!pattern" — excludes matching items
 * - OR within groups: "alt1|alt2|alt3"
 * - Case-insensitive substring matching
 * - Max 250 characters
 */

import type { AreaModEntry } from "../types";

const MAX_LENGTH = 250;
const MIN_SUBSTRING_LEN = 4;
const CROSS_WORD_MIN_LEN = 5;

/**
 * Common non-mod text that appears on map/waystone items.
 * Substrings must not match these to avoid false positives against item metadata.
 */
const ITEM_METADATA_STRINGS = [
  // Rarity / class / properties
  "rarity: normal", "rarity: magic", "rarity: rare", "rarity: unique",
  "waystone", "map tier", "area level", "item level", "item class",
  "monster pack size", "magic monsters", "rare monsters",
  "item rarity", "item quantity", "waystone drop chance",
  "augmented", "unidentified", "corrupted", "mirrored",
  "quality:", "monster level",
  // Map flavor text (appears on ALL maps)
  "travel to this map by using it in a map device. maps can only be used once.",
  "travel to a map by using this in a personal map device. maps can only be used once.",
  // Common mod description parentheticals
  "unscalable value",
];

/**
 * Find the shortest substring of `modText` that uniquely identifies it.
 *
 * Prefers cross-word substrings (containing spaces) because they span word
 * boundaries unique to mod phrasing and won't match random item names or
 * standalone words in other item text. Falls back to within-word substrings
 * only if no cross-word candidate exists (e.g., single-word mods).
 *
 * Skips substrings containing '#' (placeholder for numbers in mod templates).
 */
function findShortestSubstring(modText: string, excludeTexts: string[]): string {
  const text = modText.toLowerCase();
  const maxLen = text.length;

  for (let len = CROSS_WORD_MIN_LEN; len <= maxLen; len++) {
    // Prefer cross-word candidates — word combinations are specific to mod
    // phrasing and won't match random item names or unrelated text
    for (let start = 0; start <= maxLen - len; start++) {
      const candidate = text.substring(start, start + len);
      if (candidate.includes('#')) continue;
      if (!candidate.includes(' ')) continue;
      if (excludeTexts.some(t => t.includes(candidate))) continue;
      return candidate;
    }
  }

  // Fallback: within-word substrings (for mods where no cross-word match exists)
  for (let len = MIN_SUBSTRING_LEN; len <= maxLen; len++) {
    for (let start = 0; start <= maxLen - len; start++) {
      const candidate = text.substring(start, start + len);
      if (candidate.includes('#') || candidate.includes(' ')) continue;
      if (excludeTexts.some(t => t.includes(candidate))) continue;
      return candidate;
    }
  }

  // Last resort: return full text without # characters
  return text.replace(/#/g, '').trim();
}

/**
 * Build a quoted group string from substrings.
 * @param substrings - Array of substring patterns
 * @param negated - If true, prefix with ! for exclusion
 * @returns Quoted group like `"!sub1|sub2"` or `"sub1|sub2"`
 */
function buildGroup(substrings: string[], negated: boolean): string {
  if (substrings.length === 0) return "";
  const prefix = negated ? '"!' : '"';
  return prefix + substrings.join('|') + '"';
}

/**
 * Calculate the character length of a group built from these substrings.
 */
function groupLength(substrings: string[], negated: boolean): number {
  if (substrings.length === 0) return 0;
  // "! or " = 2 or 1, plus closing " = 1, plus separators
  const overhead = negated ? 3 : 2; // "!" + quotes or just quotes
  const contentLen = substrings.reduce((sum, s) => sum + s.length, 0);
  const separators = Math.max(0, substrings.length - 1); // | between items
  return overhead + contentLen + separators;
}

/**
 * Regex filter mode:
 * - 0: Exclude dangerous only
 * - 1: Exclude dangerous & warning
 * - 2: Exclude dangerous & warning + include good
 */
export type RegexMode = 0 | 1 | 2;

/**
 * Generate a PoE stash tab search regex from categorized area mods.
 *
 * - Excluded mods (dangerous, optionally warning) → exclusion group: "!sub1|sub2"
 * - Good mods (when mode=2) → inclusion group: "sub1|sub2"
 * - Exclusions are prioritized when hitting the 250-char limit.
 *
 * @param mode - 0=dangerous only, 1=dangerous+warning, 2=dangerous+warning+include good
 * @returns The regex string, or empty string if no relevant mods are categorized
 */
export function generateStashRegex(areaMods: AreaModEntry[], mode: RegexMode = 2): string {
  // Determine which tiers to exclude
  const excludeTiers = mode >= 1 ? [2, 3] : [3];
  const excluded = areaMods.filter(m => excludeTiers.includes(m.tier));
  const good = mode === 2 ? areaMods.filter(m => m.tier === 1) : [];

  if (excluded.length === 0 && good.length === 0) return "";

  // Exclusion substrings must not match ANY mod that isn't being excluded
  const nonExcludedTexts = areaMods
    .filter(m => !excludeTiers.includes(m.tier))
    .map(m => m.text.toLowerCase())
    .concat(ITEM_METADATA_STRINGS);

  // Inclusion substrings must not match ANY mod that isn't good
  const nonGoodTexts = areaMods
    .filter(m => m.tier !== 1)
    .map(m => m.text.toLowerCase())
    .concat(ITEM_METADATA_STRINGS);

  // Find shortest unique substrings for each category
  const excludedSubs = excluded.map(m => findShortestSubstring(m.text, nonExcludedTexts));
  const goodSubs = good.map(m => findShortestSubstring(m.text, nonGoodTexts));

  // Deduplicate within each category
  const uniqueExcluded = [...new Set(excludedSubs)];
  const uniqueGood = [...new Set(goodSubs)];

  // Fit within the 250-char limit
  return fitToLimit(uniqueExcluded, uniqueGood, MAX_LENGTH);
}

/**
 * Build the final regex string, trimming entries if needed to fit the limit.
 * Priority: dangerous (exclusions) first, then good (inclusions).
 */
function fitToLimit(dangerousSubs: string[], goodSubs: string[], limit: number): string {
  // Start with all entries
  let dSubs = [...dangerousSubs];
  let gSubs = [...goodSubs];

  // Calculate total length
  const calcTotal = () => {
    const dLen = groupLength(dSubs, true);
    const gLen = groupLength(gSubs, false);
    if (dLen === 0 && gLen === 0) return 0;
    if (dLen === 0) return gLen;
    if (gLen === 0) return dLen;
    return dLen + 1 + gLen; // 1 for space separator
  };

  // Drop good entries first (least critical), longest first
  while (calcTotal() > limit && gSubs.length > 0) {
    // Remove the longest substring to free the most space
    let longestIdx = 0;
    for (let i = 1; i < gSubs.length; i++) {
      if (gSubs[i].length > gSubs[longestIdx].length) longestIdx = i;
    }
    gSubs.splice(longestIdx, 1);
  }

  // If still over, drop dangerous entries (longest first)
  while (calcTotal() > limit && dSubs.length > 0) {
    let longestIdx = 0;
    for (let i = 1; i < dSubs.length; i++) {
      if (dSubs[i].length > dSubs[longestIdx].length) longestIdx = i;
    }
    dSubs.splice(longestIdx, 1);
  }

  // Build final string
  const dGroup = buildGroup(dSubs, true);
  const gGroup = buildGroup(gSubs, false);

  if (dGroup && gGroup) return dGroup + ' ' + gGroup;
  return dGroup || gGroup;
}
