/**
 * ModRow - Single mod row with toggle, tier badge, and value inputs
 */

import { Show } from "solid-js";
import type { ItemModifier, ModHighlightTierType } from "../../types";
import { ModHighlightTier } from "../../types";
import { TierBadge } from "./TierBadge";
import { ModSlider } from "./ModSlider";

interface ModRowProps {
  mod: ItemModifier;
  index: number;
  enabled: boolean;
  adjustment?: { min?: number; max?: number };
  tier?: ModHighlightTierType;
  showTierHighlight: boolean;
  isFracturedAsExplicit?: boolean;
  onToggle: () => void;
  onAdjustmentChange: (field: 'min' | 'max', value: string) => void;
  onTierCycle?: () => void;
  onToggleFracturedAsExplicit?: () => void;
}

export function ModRow(props: ModRowProps) {
  const tier = () => props.tier ?? ModHighlightTier.None;

  const getTierIcon = (tier: ModHighlightTierType): string => {
    switch (tier) {
      case ModHighlightTier.Good: return "✓";
      case ModHighlightTier.Warning: return "!";
      case ModHighlightTier.Dangerous: return "✗";
      default: return "";
    }
  };

  const getTierClass = (tier: ModHighlightTierType): string => {
    switch (tier) {
      case ModHighlightTier.Good: return "mod-row--good";
      case ModHighlightTier.Warning: return "mod-row--warning";
      case ModHighlightTier.Dangerous: return "mod-row--dangerous";
      default: return "";
    }
  };

  const handleClick = () => {
    if (props.showTierHighlight && props.onTierCycle) {
      props.onTierCycle();
    }
  };

  return (
    <div
      class="mod-row"
      classList={{
        'mod-row--disabled': !props.enabled,
        'mod-row--clickable': props.showTierHighlight,
        [getTierClass(tier())]: props.showTierHighlight,
      }}
      onClick={handleClick}
      title={props.showTierHighlight ? "Click to cycle highlight tier" : undefined}
    >
      {/* Tier highlight icon */}
      <Show when={props.showTierHighlight && tier() !== ModHighlightTier.None}>
        <span class={`tier-icon tier-icon--${tier()}`}>
          {getTierIcon(tier())}
        </span>
      </Show>

      {/* Tier label badge (P5, S2, I, etc.) */}
      <Show when={props.mod.tier_label}>
        <span class={`tier-label-badge tier-label-badge--${props.mod.mod_kind}`}>
          {props.mod.tier_label}
        </span>
      </Show>

      {/* Fractured badge - clickable toggle between Fractured/Explicit search */}
      <Show when={props.mod.affix_flag.fractured}>
        <span
          class={`tier-badge tier-badge--clickable ${props.isFracturedAsExplicit ? 'tier-badge--explicit' : 'tier-badge--fractured'}`}
          onClick={(e) => {
            e.stopPropagation();
            props.onToggleFracturedAsExplicit?.();
          }}
          title={props.isFracturedAsExplicit
            ? "Searching as Explicit (click for Fractured)"
            : "Searching as Fractured (click for Explicit)"}
        >
          {props.isFracturedAsExplicit ? 'Exp' : 'Frac'}
        </span>
      </Show>

      {/* Mod type badge (Exp, Craft, Imp, etc.) - only if no tier_label and not fractured */}
      <Show when={!props.mod.tier_label && !props.mod.affix_flag.fractured}>
        <TierBadge mod={props.mod} />
      </Show>

      {/* Mod text */}
      <span class="mod-row__text">
        {props.mod.parsed_text || props.mod.raw_text}
      </span>

      {/* Value adjustment slider - shown when mod has numeric values and is enabled */}
      <Show when={props.enabled && props.mod.values.length > 0}>
        <ModSlider
          currentValue={props.adjustment?.min ?? props.mod.values[0] ?? 0}
          originalValue={props.mod.values[0] ?? 0}
          tierMin={props.mod.tier_min}
          tierMax={props.mod.tier_max}
          onValueChange={(value) => props.onAdjustmentChange('min', String(value))}
        />
      </Show>

      {/* Tier range display (shown when mod is disabled but has tier range) */}
      <Show when={!props.enabled && props.mod.tier_min !== null && props.mod.tier_max !== null}>
        <span class="mod-row__range">
          ({props.mod.tier_min}-{props.mod.tier_max})
        </span>
      </Show>

      {/* Toggle switch */}
      <label class="toggle-switch" onClick={(e) => e.stopPropagation()}>
        <input
          type="checkbox"
          checked={props.enabled}
          onChange={props.onToggle}
        />
        <span class="toggle-slider"></span>
      </label>
    </div>
  );
}
