/**
 * Smart mod defaults for price checking.
 *
 * Determines which mods to enable by default and pre-fills min/max
 * values based on tier boundaries, item rarity, and mod properties.
 */

import type { ItemData, ItemModifier } from "../types";

export interface SmartDefaultResult {
  enabledIndices: Set<number>;
  defaultAdjustments: Map<number, { min?: number; max?: number }>;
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
  searchability: boolean[]
): SmartDefaultResult {
  const enabled = new Set<number>();
  const adjustments = new Map<number, { min?: number; max?: number }>();

  if (!item || item.all_mods.length === 0) {
    return { enabledIndices: enabled, defaultAdjustments: adjustments };
  }

  // Gems: no mods (gem-level filters handle pricing)
  if (item.flag.gem) {
    return { enabledIndices: enabled, defaultAdjustments: adjustments };
  }

  // Unidentified: no mods enabled
  if (!item.flag.identified) {
    return { enabledIndices: enabled, defaultAdjustments: adjustments };
  }

  // Dispatch by category/rarity
  if (item.flag.map || item.flag.waystones) {
    enableAllSearchable(item, searchability, enabled);
  } else if (item.flag.flask) {
    enableAllSearchable(item, searchability, enabled);
    applyTierBoundaryAdjustments(item, enabled, adjustments);
  } else if (item.flag.jewel) {
    enableAllSearchable(item, searchability, enabled);
    applyTierBoundaryAdjustments(item, enabled, adjustments);
  } else if (item.flag.magic) {
    enableAllSearchable(item, searchability, enabled);
    applyTierBoundaryAdjustments(item, enabled, adjustments);
  } else if (item.flag.unique) {
    applyUniqueStrategy(item, searchability, enabled);
  } else if (item.flag.rare) {
    applyRareStrategy(item, searchability, enabled, adjustments);
  } else {
    // Fallback (normal rarity, etc.): enable all
    enableAllSearchable(item, searchability, enabled);
  }

  return { enabledIndices: enabled, defaultAdjustments: adjustments };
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

/**
 * Rare item strategy:
 * - T1-T2 explicit mods enabled
 * - Implicits disabled (except corrupted implicits)
 * - Fractured mods always enabled
 * - Essence mods always enabled
 * - Tier-boundary min/max applied
 */
function applyRareStrategy(
  item: ItemData,
  searchability: boolean[],
  enabled: Set<number>,
  adjustments: Map<number, { min?: number; max?: number }>
): void {
  for (let i = 0; i < item.all_mods.length; i++) {
    if (searchability[i] === false) continue;

    const mod = item.all_mods[i];
    if (mod.is_continuation) continue; // continuation lines follow their parent

    if (shouldAutoEnableRareMod(item, mod)) {
      enabled.add(i);
      // Also enable continuation lines for multi-line mods
      enableContinuations(item, i, enabled);
    }
  }

  applyTierBoundaryAdjustments(item, enabled, adjustments);
}

/** Determine if a mod on a rare item should be auto-enabled. */
function shouldAutoEnableRareMod(item: ItemData, mod: ItemModifier): boolean {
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

  // Non-corrupted implicits: disabled on rares
  if (mod.mod_kind === 'implicit') {
    return false;
  }

  // Explicit mods (prefix/suffix): only T1-T2
  if (mod.mod_kind === 'prefix' || mod.mod_kind === 'suffix') {
    return mod.tier != null && mod.tier <= 2;
  }

  // Crafted mods: disabled (crafted mods can be changed)
  if (mod.mod_kind === 'crafted') {
    return false;
  }

  // Enchant mods: disabled
  if (mod.mod_kind === 'enchant') {
    return false;
  }

  // Influence mods (shaper, elder, etc.): enable if T1-T2
  const influenceKinds = [
    'shaper', 'elder', 'crusader', 'redeemer', 'hunter', 'warlord',
    'searingexarch', 'eaterofworlds',
  ];
  if (influenceKinds.includes(mod.mod_kind)) {
    return mod.tier != null && mod.tier <= 2;
  }

  // Rune, scourge, desecrated, unique-kind on rares, unknown: disabled
  return false;
}

/**
 * Unique item strategy:
 * - Constant-roll mods (no range) → visible but disabled
 * - Variable-roll mods: if ≤3, all enabled; else all disabled
 */
function applyUniqueStrategy(
  item: ItemData,
  searchability: boolean[],
  enabled: Set<number>
): void {
  // Find variable-roll mods (those with a tier range)
  const variableIndices: number[] = [];

  for (let i = 0; i < item.all_mods.length; i++) {
    if (searchability[i] === false) continue;

    const mod = item.all_mods[i];
    if (mod.is_continuation) continue;

    if (hasVariableRoll(mod)) {
      variableIndices.push(i);
    }
  }

  // If 3 or fewer variable mods, enable them all
  if (variableIndices.length > 0 && variableIndices.length <= 3) {
    for (const idx of variableIndices) {
      enabled.add(idx);
      enableContinuations(item, idx, enabled);
    }
  }
  // Otherwise, all remain disabled — user picks what matters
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

  // Has multiple possible values (range)
  if (mod.values.length >= 2 && mod.values[0] !== mod.values[1]) {
    return true;
  }

  return false;
}

/**
 * For enabled mods with tier data, set min/max to the current tier's boundaries.
 *
 * Positive mods → min = tier floor ("at least this good")
 * Negative mods → max = tier ceiling ("at most this bad")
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

    if (mod.is_negative) {
      // Negative mods: search for "at most this bad"
      adjustments.set(idx, { max: boundary.max });
    } else {
      // Positive mods: search for "at least this good"
      adjustments.set(idx, { min: boundary.min });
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
