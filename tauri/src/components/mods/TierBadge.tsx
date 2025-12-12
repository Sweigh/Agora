/**
 * TierBadge - Displays mod type/tier indicator
 * Shows type (Exp, Imp, Craft, etc.) with appropriate styling
 */

import type { ItemModifier } from "../../types";

interface TierBadgeProps {
  mod: ItemModifier;
}

/**
 * Get badge info from mod affix flags
 */
export function getModTypeBadge(mod: ItemModifier): { text: string; class: string } {
  if (mod.affix_flag.implicit) return { text: 'Imp', class: 'tier-badge--implicit' };
  if (mod.affix_flag.crafted) return { text: 'Craft', class: 'tier-badge--crafted' };
  if (mod.affix_flag.enchant) return { text: 'Ench', class: 'tier-badge--enchant' };
  if (mod.affix_flag.fractured) return { text: 'Frac', class: 'tier-badge--fractured' };
  if (mod.affix_flag.scourged) return { text: 'Scourge', class: 'tier-badge--scourge' };
  if (mod.affix_flag.augmented) return { text: 'Aug', class: 'tier-badge--augmented' };
  if (mod.affix_flag.rune) return { text: 'Rune', class: 'tier-badge--rune' };
  if (mod.affix_flag.desecrated) return { text: 'Desec', class: 'tier-badge--desecrated' };
  return { text: 'Exp', class: 'tier-badge--explicit' };
}

export function TierBadge(props: TierBadgeProps) {
  const badge = () => getModTypeBadge(props.mod);

  return (
    <span class={`tier-badge ${badge().class}`}>
      {badge().text}
    </span>
  );
}
