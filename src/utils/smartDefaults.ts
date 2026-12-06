/**
 * Smart mod defaults for price checking.
 *
 * Determines which mods to enable by default and pre-fills min/max
 * values based on tier boundaries, item rarity, and mod properties.
 */

import type { ItemData, ItemModifier } from "../types";
import type { PseudoKey } from "../types/trade";

/** Where an enabled mod's minimum starts (Settings → Search "Starting Minimum") */
export type MinMode = "tier_floor" | "own_value" | "below_own";

/** The user's choices from Settings → Search (config SearchDefaults) */
export interface SmartDefaultOptions {
  /** Rare items: affixes up to this tier start enabled (1-3) */
  rareMaxTier: number;
  /** Rare items with no such affix: enable the best-tier ones instead */
  rareFallback: boolean;
  minMode: MinMode;
  /** For "below_own": percent below the item's roll (1-50) */
  minBelowPct: number;
  /** Search GGG's life / resistance totals instead of the lines they replace */
  lifeResTotals: boolean;
  /** Uniques: an enabled roll's minimum = its roll less this % of its range
   *  (0 = exact; Settings → Search "Unique Roll Tolerance") */
  uniqueTolerancePct: number;
  /** Uniques: filter every roll, not only when there are 3 or fewer */
  uniqueFilterAll: boolean;
}

/** Today's behaviour (and what a config without the settings gets) */
export const DEFAULT_SMART_OPTIONS: SmartDefaultOptions = {
  rareMaxTier: 2,
  rareFallback: true,
  minMode: "tier_floor",
  minBelowPct: 10,
  lifeResTotals: false,
  uniqueTolerancePct: 10,
  uniqueFilterAll: false,
};

export interface SmartDefaultResult {
  enabledIndices: Set<number>;
  defaultAdjustments: Map<number, { min?: number; max?: number }>;
  /** Pseudo total rows to enable, with their starting minimum ("totals" mode) */
  pseudo: Partial<Record<PseudoKey, number>>;
  /** Shown as result columns without narrowing the search (a count group with
   *  min 0 in the backend): a unique's rolling mods, always (for a unique the
   *  rolls are the price). A filtered one is a column anyway; switching it off
   *  keeps its column. No UI of its own (a "Compare" button confused: user,
   *  Dec 3 2026). */
  compareIndices: Set<number>;
}

/**
 * Compute smart defaults for an item's mods.
 *
 * @param item - The parsed item data
 * @param searchability - Per-mod array indicating whether the mod has a matching trade filter
 * @returns Which mods to enable and their pre-filled min/max adjustments
 */
export function computeSmartDefaults(
  item: ItemData,
  searchability: boolean[],
  opts: SmartDefaultOptions = DEFAULT_SMART_OPTIONS,
): SmartDefaultResult {
  const enabled = new Set<number>();
  const adjustments = new Map<number, { min?: number; max?: number }>();
  const pseudo: Partial<Record<PseudoKey, number>> = {};
  const compare = new Set<number>();
  const result = { enabledIndices: enabled, defaultAdjustments: adjustments, pseudo, compareIndices: compare };

  if (!item || item.all_mods.length === 0) {
    return result;
  }

  // Gems: no mods (gem-level filters handle pricing)
  if (item.flag.gem) {
    return result;
  }

  // Unidentified: no mods enabled
  if (!item.flag.identified) {
    return result;
  }

  // Dispatch by category/rarity.
  // Uniques must be checked BEFORE the flask/jewel/magic category branches:
  // otherwise unique flasks/jewels get every mod enabled with tier minimums,
  // which makes the search far too narrow. (Maps/waystones keep their own
  // map-specific behaviour.)
  if (item.flag.map || item.flag.waystones) {
    enableAllSearchable(item, searchability, enabled);
  } else if (item.flag.unique) {
    applyUniqueStrategy(item, searchability, enabled, compare, adjustments, opts);
  } else if (item.flag.flask) {
    enableAllSearchable(item, searchability, enabled);
    applyMinimums(item, enabled, adjustments, opts);
  } else if (item.flag.jewel) {
    enableAllSearchable(item, searchability, enabled);
    applyMinimums(item, enabled, adjustments, opts);
  } else if (item.flag.magic) {
    enableAllSearchable(item, searchability, enabled);
    applyMinimums(item, enabled, adjustments, opts);
  } else if (item.flag.rare) {
    applyRareStrategy(item, searchability, enabled, adjustments, opts);
  } else {
    // Fallback (normal rarity, etc.): enable all
    enableAllSearchable(item, searchability, enabled);
  }

  if (opts.lifeResTotals) applyLifeResTotals(item, enabled, adjustments, pseudo, opts);

  return result;
}

/** Enable all searchable mods. */
function enableAllSearchable(
  item: ItemData,
  searchability: boolean[],
  enabled: Set<number>
): void {
  for (let i = 0; i < item.all_mods.length; i++) {
    if (searchability[i] !== false) {
      enabled.add(i);
    }
  }
}

/** Rare with no affix within the tier setting: this many of its best-tier affixes are enabled instead */
export const RARE_FALLBACK_MODS = 3;

/** Kinds that are rolled affixes (the ones the T1-T2 rule and its fallback cover) */
const AFFIX_KINDS = [
  'prefix', 'suffix',
  'shaper', 'elder', 'crusader', 'redeemer', 'hunter', 'warlord',
  'searingexarch', 'eaterofworlds',
];

/**
 * Rare item strategy:
 * - Explicit mods up to opts.rareMaxTier enabled (default T1-T2)
 * - None within it: the best-tier affixes instead (up to RARE_FALLBACK_MODS,
 *   unless opts.rareFallback is off),
 *   so a mediocre rare is still compared on its best mods instead of with
 *   nothing selected (which matched every rare of the category)
 * - Implicits disabled (except corrupted implicits)
 * - Fractured mods always enabled
 * - Essence mods always enabled
 * - Starting minimums per opts.minMode
 */
function applyRareStrategy(
  item: ItemData,
  searchability: boolean[],
  enabled: Set<number>,
  adjustments: Map<number, { min?: number; max?: number }>,
  opts: SmartDefaultOptions,
): void {
  for (let i = 0; i < item.all_mods.length; i++) {
    if (searchability[i] === false) continue;

    const mod = item.all_mods[i];
    if (mod.is_continuation) continue; // continuation lines follow their parent

    if (shouldAutoEnableRareMod(item, mod, opts.rareMaxTier)) {
      enabled.add(i);
      // Also enable continuation lines for multi-line mods
      enableContinuations(item, i, enabled);
    }
  }

  const affixEnabled = [...enabled].some(i => AFFIX_KINDS.includes(item.all_mods[i].mod_kind));
  if (!affixEnabled && opts.rareFallback) {
    for (const i of bestTierAffixes(item, searchability, RARE_FALLBACK_MODS)) {
      enabled.add(i);
      enableContinuations(item, i, enabled);
    }
  }

  applyMinimums(item, enabled, adjustments, opts);
}

/** Indices of the item's best-tier rolled affixes (lowest tier number first;
 *  equal tiers keep the item's order), searchable ones with tier data only.
 *  Crafted, enchant, implicit and other kinds are left out, as in the T1-T2 rule. */
function bestTierAffixes(item: ItemData, searchability: boolean[], count: number): number[] {
  const candidates: { i: number; tier: number }[] = [];
  for (let i = 0; i < item.all_mods.length; i++) {
    const mod = item.all_mods[i];
    if (searchability[i] === false || mod.is_continuation) continue;
    if (!AFFIX_KINDS.includes(mod.mod_kind) || mod.tier == null) continue;
    candidates.push({ i, tier: mod.tier });
  }
  candidates.sort((a, b) => a.tier - b.tier || a.i - b.i);
  return candidates.slice(0, count).map(c => c.i);
}

/** Determine if a mod on a rare item should be auto-enabled. */
function shouldAutoEnableRareMod(item: ItemData, mod: ItemModifier, maxTier: number): boolean {
  // Fractured mods: always enabled (they define crafting value)
  if (mod.mod_kind === 'fractured' || mod.affix_flag.fractured) {
    return true;
  }

  // Essence mods: always enabled (uncraftable, key price driver)
  if (mod.is_essence) {
    return true;
  }

  // Corrupted implicits: always enabled (corruption result = item value)
  if (item.flag.corrupted && mod.mod_kind === 'implicit') {
    return true;
  }

  // PoE2 tablets: the implicit ("Adds Irradiated to a Map" / "7 uses remaining")
  // carries the uses left, searched as at least this many. A tablet sold with
  // 1 use of 10 is a common scam, so the search must not ignore it.
  if (item.flag.tablet && mod.mod_kind === 'implicit') {
    return true;
  }

  // Non-corrupted implicits: disabled on rares
  if (mod.mod_kind === 'implicit') {
    return false;
  }

  // Explicit mods (prefix/suffix): only up to the tier setting (default T1-T2)
  if (mod.mod_kind === 'prefix' || mod.mod_kind === 'suffix') {
    return mod.tier != null && mod.tier <= maxTier;
  }

  // Crafted mods: disabled (crafted mods can be changed)
  if (mod.mod_kind === 'crafted') {
    return false;
  }

  // Enchant mods: disabled
  if (mod.mod_kind === 'enchant') {
    return false;
  }

  // Influence mods (shaper, elder, etc.): same tier rule
  if (AFFIX_KINDS.includes(mod.mod_kind)) {
    return mod.tier != null && mod.tier <= maxTier;
  }

  // Rune, scourge, desecrated, unique-kind on rares, unknown: disabled
  return false;
}

/**
 * Unique item strategy:
 * - Exact-value mods (use_exact_value, e.g. Timeless Jewel seeds) → always enabled
 *   (the seed is THE price driver; parser sets tier_min == tier_max == seed, so
 *   it would otherwise look like a constant roll and be disabled)
 * - Constant-roll mods (no range) → visible but disabled
 * - Variable-roll mods: if ≤3, all enabled (at least the item's own rolls),
 *   else none; either way all of them are shown as result columns (`compare`),
 *   so the list shows each listing's rolls beside its price (Dec 3 2026;
 *   before, a unique with more than 3 rolls searched nothing and showed none)
 */
function applyUniqueStrategy(
  item: ItemData,
  searchability: boolean[],
  enabled: Set<number>,
  compare: Set<number>,
  adjustments: Map<number, { min?: number; max?: number }>,
  opts: SmartDefaultOptions,
): void {
  // Find variable-roll mods (those with a tier range)
  const variableIndices: number[] = [];

  for (let i = 0; i < item.all_mods.length; i++) {
    if (searchability[i] === false) continue;

    const mod = item.all_mods[i];
    if (mod.is_continuation) continue;

    if (mod.use_exact_value) {
      enabled.add(i);
      enableContinuations(item, i, enabled);
      continue;
    }

    if (hasVariableRoll(mod)) {
      variableIndices.push(i);
    }
  }

  // 3 or fewer variable mods: enable them all (as Awakened PoE Trade and
  // Exiled Exchange 2 do: `countVisible <= 3`; with more, minimums on every
  // roll leave few listings, mostly better-rolled ones). "Filter every roll"
  // (Settings → Search) enables them whatever their number.
  if (variableIndices.length > 0 && (variableIndices.length <= 3 || opts.uniqueFilterAll)) {
    for (const idx of variableIndices) {
      enabled.add(idx);
      enableContinuations(item, idx, enabled);
      const bound = uniqueToleranceBound(item.all_mods[idx], opts.uniqueTolerancePct);
      if (bound) adjustments.set(idx, bound);
    }
  }
  // Always shown as columns, filtered or not
  for (const idx of variableIndices) {
    compare.add(idx);
    for (let j = idx + 1; j < item.all_mods.length && item.all_mods[j].is_continuation; j++) compare.add(j);
  }
}

/**
 * A unique roll's starting bound with the tolerance: the item's roll less
 * `pct` percent of the roll's RANGE (as Awakened PoE Trade / Exiled Exchange 2
 * do: a % of the range, not of the value, so a narrow 10-15 range loosens by
 * half a point, a 100-200 one by 10), never past the range's weak end, rounded
 * towards a looser search. Positive rolls get a minimum, negative ones a
 * maximum (as the slider: first value, display space). None when `pct` is 0,
 * the range is unknown, or the roll is already perfect (searched exactly then,
 * like those tools). Pure.
 */
export function uniqueToleranceBound(mod: ItemModifier, pct: number): { min?: number; max?: number } | null {
  const own = mod.values[0];
  if (pct <= 0 || own == null || !Number.isFinite(own)) return null;
  const range = rollRange(mod);
  if (!range) return null;
  const [lo, hi] = range;
  const step = (pct / 100) * (hi - lo);
  const whole = Number.isInteger(own) && Number.isInteger(lo) && Number.isInteger(hi);
  const scale = whole ? 1 : 100;
  if (own >= 0) {
    if (own >= hi) return null; // perfect: exact
    const min = Math.max(lo, Math.floor((own - step) * scale) / scale);
    return min < own ? { min } : null;
  }
  if (own <= lo) return null; // perfect (most negative): exact
  const max = Math.min(hi, Math.ceil((own + step) * scale) / scale);
  return max > own ? { max } : null;
}

/** A mod's roll range for its first value: the copied range ("95(80-120)"),
 *  else its tier's; null when constant or unknown */
function rollRange(mod: ItemModifier): [number, number] | null {
  if (mod.tier_min != null && mod.tier_max != null && mod.tier_min !== mod.tier_max) {
    return [Math.min(mod.tier_min, mod.tier_max), Math.max(mod.tier_min, mod.tier_max)];
  }
  const t = mod.all_tiers?.find((x) => x.tier === mod.tier);
  if (t && t.min.length > 0 && t.max.length > 0 && t.min[0] !== t.max[0]) {
    return [Math.min(t.min[0], t.max[0]), Math.max(t.min[0], t.max[0])];
  }
  return null;
}

/** Check if a mod has a variable roll (not constant). */
function hasVariableRoll(mod: ItemModifier): boolean {
  // Has an explicit tier range from the item text
  if (mod.tier_min != null && mod.tier_max != null && mod.tier_min !== mod.tier_max) {
    return true;
  }

  // Has tier data with a non-trivial range
  if (mod.all_tiers && mod.all_tiers.length > 0 && mod.tier != null) {
    const currentTier = mod.all_tiers.find(t => t.tier === mod.tier);
    if (currentTier && currentTier.min.length > 0 && currentTier.max.length > 0) {
      return currentTier.min[0] !== currentTier.max[0];
    }
  }

  // (Two different numbers in one line are not a range: "within 1.5 metres
  // for 1 second" counted as a roll, made a unique look like it had 3 rolling
  // mods, and filtered on a yes/no stat: no results. The advanced copy marks
  // every roll with its range: "95(80-120)%". Dec 3 2026.)
  return false;
}

/** Starting minimums of the enabled mods, per Settings → Search "Starting Minimum" */
function applyMinimums(
  item: ItemData,
  enabled: Set<number>,
  adjustments: Map<number, { min?: number; max?: number }>,
  opts: SmartDefaultOptions,
): void {
  if (opts.minMode === "tier_floor") {
    applyTierBoundaryAdjustments(item, enabled, adjustments);
    return;
  }
  for (const idx of enabled) {
    const mod = item.all_mods[idx];
    if (!mod || mod.is_continuation || mod.use_exact_value || mod.values.length === 0) continue;
    // A tablet's uses: searched as at least its own uses, never fewer
    if (item.flag.tablet && mod.mod_kind === 'implicit') continue;
    const bound = ownValueBound(mod.values, opts.minMode === "below_own" ? opts.minBelowPct : 0);
    if (bound == null) continue;
    adjustments.set(idx, mod.is_negative ? { max: bound } : { min: bound });
  }
}

/**
 * The item's own roll, or `pct` percent less strong: the minimum for a positive
 * value, the maximum for a negative one (both in display space, first value,
 * as the slider; see applyTierBoundaryAdjustments). Mods with two numbers
 * ("Adds 10 to 20") are compared by their average in the trade API (the backend
 * shifts the first value to it), so the percentage is taken off the average.
 * Rounded towards a looser search: whole numbers stay whole.
 */
export function ownValueBound(values: number[], pct: number): number | null {
  const first = values[0];
  if (first == null || !Number.isFinite(first)) return null;
  if (pct <= 0) return first;
  const nums = values.length >= 2 ? values.slice(0, 2) : [first];
  const mean = nums.reduce((a, b) => a + b, 0) / nums.length;
  const raw = first - (pct / 100) * mean;
  const whole = values.every(v => Number.isInteger(v));
  const scale = whole ? 1 : 100;
  // Looser = smaller for positive values, closer to zero (larger) for negative ones
  const rounded = first >= 0 ? Math.floor(raw * scale) / scale : Math.ceil(raw * scale) / scale;
  return Object.is(rounded, -0) ? 0 : rounded;
}

/**
 * "Life and Resistances: totals": the enabled flat life lines are replaced by
 * GGG's total life, the enabled resistance lines by the total resistance
 * (elemental + chaos when the item has positive chaos resistance, else the
 * elemental total). The total counts every source on the item (also lines that
 * weren't enabled, and Strength for life), which is what buyers compare.
 * Kept as lines: fractured ones (they are the crafting base) and lines of a
 * multi-line mod (they can't be switched apart).
 */
function applyLifeResTotals(
  item: ItemData,
  enabled: Set<number>,
  adjustments: Map<number, { min?: number; max?: number }>,
  pseudo: Partial<Record<PseudoKey, number>>,
  opts: SmartDefaultOptions,
): void {
  const ps = item.pseudo_stats;
  if (!ps) return; // uniques, jewels, unidentified: no totals
  const standalone = (i: number) => {
    const mod = item.all_mods[i];
    const next = item.all_mods[i + 1];
    return !!mod && !mod.is_continuation && !(next && next.is_continuation) && !mod.affix_flag.fractured;
  };
  const swap = (lines: number[] | undefined, key: PseudoKey, total: number) => {
    const replaced = (lines ?? []).filter(i => enabled.has(i) && standalone(i));
    if (replaced.length === 0 || !(total > 0)) return;
    for (const i of replaced) {
      enabled.delete(i);
      adjustments.delete(i);
    }
    const pct = opts.minMode === "below_own" ? opts.minBelowPct : 0;
    pseudo[key] = Math.floor(total * (1 - pct / 100));
  };
  swap(ps.life_mods, "total_life", ps.total_life);
  const withChaos = ps.total_resistance > ps.total_elemental_resistance || ps.total_elemental_resistance <= 0;
  swap(
    ps.resistance_mods,
    withChaos ? "total_resistance" : "total_elemental_resistance",
    withChaos ? ps.total_resistance : ps.total_elemental_resistance,
  );
}

/**
 * For enabled mods with tier data, pre-fill the search threshold at the current
 * tier's weakest roll.
 *
 * Adjustments are DISPLAY-space values for the mod's FIRST value — the same space
 * the slider uses (`values[0]`, `tier_min`/`tier_max`, `all_tiers`). The backend
 * (trade_api.rs, "SEARCH THRESHOLD RULE") converts them for the trade API:
 *  - multi-value mods ("Adds # to #") are shifted to the average of the values,
 *    which is what the trade API compares;
 *  - "reduced"/"less" mods matched against an "increased"/"more" stat are negated
 *    and their bounds swapped.
 * So do NOT average or negate here — that would be applied twice.
 *
 * Direction ("at least as strong as this tier, in the displayed direction"):
 *  - positive value (is_negative = false) → { min: weakest roll = smaller bound }
 *  - negative value (is_negative = true, e.g. "-10% to Fire Resistance")
 *    → { max: weakest roll = bound closest to zero }
 * Bounds are ordered numerically here because tier data for negative stats may
 * list them in magnitude order.
 */
function applyTierBoundaryAdjustments(
  item: ItemData,
  enabled: Set<number>,
  adjustments: Map<number, { min?: number; max?: number }>
): void {
  for (const idx of enabled) {
    const mod = item.all_mods[idx];
    if (!mod || mod.is_continuation) continue;

    const boundary = getTierBoundary(mod);
    if (!boundary) continue;

    const low = Math.min(boundary.min, boundary.max);
    const high = Math.max(boundary.min, boundary.max);
    // Never stricter than the item itself: a sanctified (PoE2) or mirrored roll
    // can sit outside its tier ("187% increased Spell Damage" in tier 2 = 189-208),
    // and a search that excludes the item being priced is useless. For a normal
    // item the value is inside its tier, so nothing changes.
    const own = mod.values[0];

    if (mod.is_negative) {
      // Negative values: at least this negative → max = weakest (closest to zero) roll
      adjustments.set(idx, { max: own != null ? Math.max(high, own) : high });
    } else {
      // Positive values: at least this good → min = tier floor
      adjustments.set(idx, { min: own != null ? Math.min(low, own) : low });
    }
  }
}

/** Get the current tier's min/max boundary for a mod. */
function getTierBoundary(mod: ItemModifier): { min: number; max: number } | null {
  if (!mod.all_tiers || mod.all_tiers.length === 0 || mod.tier == null) {
    return null;
  }

  const currentTier = mod.all_tiers.find(t => t.tier === mod.tier);
  if (!currentTier || currentTier.min.length === 0 || currentTier.max.length === 0) {
    return null;
  }

  return {
    min: currentTier.min[0],
    max: currentTier.max[0],
  };
}

/** Enable continuation lines that follow a primary mod at the given index. */
function enableContinuations(
  item: ItemData,
  primaryIndex: number,
  enabled: Set<number>
): void {
  for (let j = primaryIndex + 1; j < item.all_mods.length; j++) {
    if (item.all_mods[j].is_continuation) {
      enabled.add(j);
    } else {
      break;
    }
  }
}
