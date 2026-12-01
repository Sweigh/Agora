/**
 * Shared stash UI pieces (PoE1 StashView + PoE2 Poe2StashView).
 */

import { Show } from "solid-js";
import type { ModTierResult } from "../../types/stash";

export function getTierClass(tier: number | null): string {
  if (tier === null) return "tier-unknown";
  if (tier === 1) return "tier-1";
  if (tier === 2) return "tier-2";
  return "tier-low";
}

export function getTierLabel(tier: number | null): string {
  if (tier === null) return "T?";
  return `T${tier}`;
}

export function ModTierBadge(props: { result: ModTierResult }) {
  return (
    <div class={`stash-mod ${getTierClass(props.result.tier)}`}>
      <span class="stash-mod__badge">{getTierLabel(props.result.tier)}</span>
      <span class="stash-mod__text">{props.result.mod_text}</span>
      <Show when={props.result.min !== null && props.result.max !== null}>
        <span class="stash-mod__range">({props.result.min}–{props.result.max})</span>
      </Show>
    </div>
  );
}
