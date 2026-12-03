/**
 * TierBadge - Displays mod type/tier indicator
 * Shows type (Exp, Imp, Craft, etc.) with appropriate styling
 * Supports abbreviated (default) and descriptive (full word) modes
 */

import type { ItemModifier } from "../../types";

interface TierBadgeProps {
  mod: ItemModifier;
  descriptive?: boolean;
  /** Labels mutated mods "Mutated" (PoE2 corruption) or "Foulborn" (PoE1) */
  isPoe2?: boolean;
}

/**
 * Get badge info from mod affix flags
 * When descriptive=true, returns full words instead of abbreviations
 */
export function getModTypeBadge(mod: ItemModifier, descriptive?: boolean, isPoe2?: boolean): { text: string; class: string; tooltip?: string } {
  const mutated = isPoe2 === false ? "Foulborn" : "Mutated";
  if (descriptive) {
    if (mod.affix_flag.implicit) return { text: 'Implicit', class: 'tier-badge--implicit' };
    if (mod.affix_flag.crafted) return { text: 'Crafted', class: 'tier-badge--crafted' };
    if (mod.affix_flag.enchant) return { text: 'Enchant', class: 'tier-badge--enchant' };
    if (mod.affix_flag.fractured) return { text: 'Fractured', class: 'tier-badge--fractured' };
    if (mod.affix_flag.scourged) return { text: 'Scourge', class: 'tier-badge--scourge' };
    if (mod.affix_flag.augmented) return { text: 'Augmented', class: 'tier-badge--augmented' };
    if (mod.affix_flag.rune) return { text: 'Rune', class: 'tier-badge--rune' };
    if (mod.affix_flag.desecrated) return { text: 'Desecrated', class: 'tier-badge--desecrated' };
    if (mod.affix_flag.mutated) return { text: mutated, class: 'tier-badge--mutated' };
    if (mod.affix_flag.veiled) return { text: isPoe2 === false ? 'Veiled' : 'Unrevealed', class: 'tier-badge--veiled' };
    return { text: 'Explicit', class: 'tier-badge--explicit' };
  }
  if (mod.affix_flag.implicit) return { text: 'Imp', class: 'tier-badge--implicit', tooltip: 'Implicit' };
  if (mod.affix_flag.crafted) return { text: 'Craft', class: 'tier-badge--crafted', tooltip: 'Crafted' };
  if (mod.affix_flag.enchant) return { text: 'Ench', class: 'tier-badge--enchant', tooltip: 'Enchant' };
  if (mod.affix_flag.fractured) return { text: 'Frac', class: 'tier-badge--fractured', tooltip: 'Fractured' };
  if (mod.affix_flag.scourged) return { text: 'Scourge', class: 'tier-badge--scourge', tooltip: 'Scourge' };
  if (mod.affix_flag.augmented) return { text: 'Aug', class: 'tier-badge--augmented', tooltip: 'Augmented' };
  if (mod.affix_flag.rune) return { text: 'Rune', class: 'tier-badge--rune', tooltip: 'Rune' };
  if (mod.affix_flag.desecrated) return { text: 'Desec', class: 'tier-badge--desecrated', tooltip: 'Desecrated' };
  if (mod.affix_flag.mutated) return { text: isPoe2 === false ? 'Foul' : 'Mut', class: 'tier-badge--mutated', tooltip: mutated };
  if (mod.affix_flag.veiled) return { text: isPoe2 === false ? 'Veil' : 'Unrev', class: 'tier-badge--veiled', tooltip: isPoe2 === false ? 'Veiled' : 'Unrevealed desecrated mod' };
  return { text: 'Exp', class: 'tier-badge--explicit', tooltip: 'Explicit' };
}

export function TierBadge(props: TierBadgeProps) {
  const badge = () => getModTypeBadge(props.mod, props.descriptive, props.isPoe2);

  return (
    <span class={`tier-badge ${badge().class}`} data-tip={badge().tooltip}>
      {badge().text}
    </span>
  );
}
