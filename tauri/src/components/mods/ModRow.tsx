/**
 * ModRow - Single mod row with toggle, tier badge, and value inputs
 */

import { Show } from "solid-js";
import type { ItemModifier, ModHighlightTierType } from "../../types";
import { ModHighlightTier } from "../../types";
import { TierBadge } from "./TierBadge";

interface ModRowProps {
  mod: ItemModifier;
  index: number;
  enabled: boolean;
  adjustment?: { min?: number; max?: number };
  tier?: ModHighlightTierType;
  showTierHighlight: boolean;
  onToggle: () => void;
  onAdjustmentChange: (field: 'min' | 'max', value: string) => void;
  onTierCycle?: () => void;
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
        'mod-row--negative': props.mod.is_negative,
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

      {/* Mod type badge */}
      <TierBadge mod={props.mod} />

      {/* Mod text */}
      <span class="mod-row__text" classList={{ 'mod-row__text--negative': props.mod.is_negative }}>
        {props.mod.parsed_text || props.mod.raw_text}
      </span>

      {/* Tier range display */}
      <Show when={props.mod.tier_min !== null && props.mod.tier_max !== null}>
        <span class="mod-row__range">
          ({props.mod.tier_min}-{props.mod.tier_max})
        </span>
      </Show>

      {/* Min/Max value inputs */}
      <Show when={props.enabled && props.mod.values.length > 0}>
        <div class="mod-row__inputs" onClick={(e) => e.stopPropagation()}>
          <input
            type="number"
            class="mod-value-input"
            placeholder={props.mod.values[0]?.toString() ?? ''}
            value={props.adjustment?.min ?? ''}
            onInput={(e) => props.onAdjustmentChange('min', e.currentTarget.value)}
            title="Min value for search"
          />
          <Show when={props.mod.values.length > 1}>
            <span class="mod-row__inputs-separator">-</span>
            <input
              type="number"
              class="mod-value-input"
              placeholder={props.mod.values[1]?.toString() ?? ''}
              value={props.adjustment?.max ?? ''}
              onInput={(e) => props.onAdjustmentChange('max', e.currentTarget.value)}
              title="Max value for search"
            />
          </Show>
        </div>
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
