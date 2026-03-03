/**
 * ModSlider - Slider for adjusting mod values
 *
 * Value mode (default):
 *   Priority for slider range:
 *     1. allTierMin/allTierMax (full tier data): exact min/max across all tiers
 *     2. tierMin/tierMax (current tier only): exact tier bounds
 *     3. Fallback: ±50% of original value (or ±10 for small values)
 *
 * Tier mode (searchByTier=true, requires allTiers):
 *   Slider snaps to tier positions. Each step = one tier.
 *   Displays tier label (T1, T2...) and the tier's min value.
 *   Selected tier's min → sent as search minimum (finds items with this tier or better).
 */

import { createSignal, createEffect, onMount } from "solid-js";
import type { TierRangeInfo } from "../../types";

interface ModSliderProps {
  /** Current slider value (may be adjusted) */
  currentValue: number;
  /** Original mod value from the item (used to calculate range when no tier info) */
  originalValue: number;
  /** Minimum value for this tier (optional) */
  tierMin?: number | null;
  /** Maximum value for this tier (optional) */
  tierMax?: number | null;
  /** Absolute minimum across all tiers (from tier data file) */
  allTierMin?: number | null;
  /** Absolute maximum across all tiers (from tier data file) */
  allTierMax?: number | null;
  /** All tier entries for this mod family */
  allTiers?: TierRangeInfo[];
  /** Current item's tier number (1-based, for pre-selecting in tier mode) */
  currentTier?: number | null;
  /** Whether to use tier-stepping mode */
  searchByTier?: boolean;
  /** Callback when value changes (in value mode: the slider value; in tier mode: the tier's min) */
  onValueChange: (value: number) => void;
  /** Use compact layout (smaller track, inline value) for multi-line mods */
  condensed?: boolean;
}

export function ModSlider(props: ModSliderProps) {
  let sliderRef: HTMLInputElement | undefined;

  // --- Tier mode helpers ---
  const hasTierMode = () => props.searchByTier && props.allTiers && props.allTiers.length > 1;
  // Regular mod tiers arrive T1→Tn (best→worst), reverse for worst→best left→right
  // Eldritch tiers arrive Lesser→Perfect (already worst→best), no reverse needed
  const sortedTiers = () => {
    if (!props.allTiers) return [];
    const firstTierName = props.allTiers[0]?.name?.toLowerCase() ?? '';
    const eldritchNames = ['lesser', 'greater', 'grand', 'exceptional', 'exquisite', 'perfect'];
    if (eldritchNames.includes(firstTierName)) return props.allTiers;
    return [...props.allTiers].reverse();
  };
  const tierCount = () => sortedTiers().length;

  // Find which tier index the item's current tier corresponds to
  const currentTierIndex = () => {
    if (!props.currentTier || !hasTierMode()) return 0;
    const tiers = sortedTiers();
    const idx = tiers.findIndex(t => t.tier === props.currentTier);
    return idx >= 0 ? idx : 0;
  };

  // --- Value mode range ---
  const hasAllTierRange = () => props.allTierMin != null && props.allTierMax != null;
  const hasTierRange = () => props.tierMin != null && props.tierMax != null;

  const sliderMin = () => {
    if (hasTierMode()) return 0;
    if (hasAllTierRange()) return props.allTierMin!;
    if (hasTierRange()) return props.tierMin!;
    const val = props.originalValue;
    const buffer = Math.max(Math.abs(val * 0.5), Math.abs(val) >= 10 ? 10 : 1);
    return Math.floor(Math.max(0, val - buffer));
  };

  const sliderMax = () => {
    if (hasTierMode()) return Math.max(tierCount() - 1, 0);
    if (hasAllTierRange()) return props.allTierMax!;
    if (hasTierRange()) return props.tierMax!;
    const val = props.originalValue;
    const buffer = Math.max(Math.abs(val * 0.5), Math.abs(val) >= 10 ? 10 : 1);
    return Math.ceil(val + buffer);
  };

  // Track the current slider value (local state for immediate UI feedback)
  const [value, setValue] = createSignal(props.currentValue);
  // Track tier index separately for tier mode
  const [tierIndex, setTierIndex] = createSignal(0);

  // Sync with external value changes and mode switches
  createEffect(() => {
    if (hasTierMode()) {
      setTierIndex(currentTierIndex());
    } else {
      setValue(props.currentValue);
    }
  });

  // Get the selected tier (in tier mode)
  const selectedTier = () => {
    const tiers = sortedTiers();
    const idx = tierIndex();
    return tiers[idx] ?? null;
  };

  // Check if this looks like an eldritch tier (tier names are "Lesser", "Grand", etc.)
  const isEldritchTier = () => {
    const tiers = props.allTiers;
    if (!tiers || tiers.length === 0) return false;
    const eldritchNames = ['lesser', 'greater', 'grand', 'exceptional', 'exquisite', 'perfect'];
    return eldritchNames.includes(tiers[0].name.toLowerCase());
  };

  // Count decimal places in a number (trimming trailing zeros)
  const getDecimals = (v: number): number => {
    const str = String(v);
    const dot = str.indexOf('.');
    if (dot < 0) return 0;
    return str.replace(/0+$/, '').length - dot - 1;
  };

  // Compute step size from the decimal precision of all available value sources
  const computeStep = (): number => {
    let maxDecimals = 0;
    // Check tier entry values (most accurate when available)
    const tiers = props.allTiers;
    if (tiers?.length) {
      for (const t of tiers) {
        for (const v of [...(t.min || []), ...(t.max || [])]) {
          maxDecimals = Math.max(maxDecimals, getDecimals(v));
        }
      }
    }
    // Also check tierMin/tierMax from clipboard and original value
    if (props.tierMin != null) maxDecimals = Math.max(maxDecimals, getDecimals(props.tierMin));
    if (props.tierMax != null) maxDecimals = Math.max(maxDecimals, getDecimals(props.tierMax));
    maxDecimals = Math.max(maxDecimals, getDecimals(props.originalValue));
    return maxDecimals === 0 ? 1 : Math.pow(10, -maxDecimals);
  };

  // Format a tier value: show decimals matching the step precision
  const fmtVal = (v: number) => {
    const step = computeStep();
    if (step >= 1) return String(Math.round(v));
    const decimals = Math.round(-Math.log10(step));
    return v.toFixed(decimals);
  };

  // Display value: in tier mode show tier label + min value
  const displayText = () => {
    if (hasTierMode()) {
      const tier = selectedTier();
      if (tier) {
        const min = tier.min[0] ?? 0;
        const max = tier.max[0] ?? 0;
        if (isEldritchTier()) {
          // Eldritch: show tier name + value (fixed per tier, so min === max)
          return min === max ? `${tier.name} (${fmtVal(min)})` : `${tier.name} (${fmtVal(min)}-${fmtVal(max)})`;
        }
        return `T${tier.tier} (${fmtVal(min)}-${fmtVal(max)})`;
      }
    }
    return fmtVal(value());
  };

  // Calculate fill percentage for visual indicator
  const fillPercent = () => {
    const min = sliderMin();
    const max = sliderMax();
    const val = hasTierMode() ? tierIndex() : value();
    if (max === min) return 50;
    return Math.max(0, Math.min(100, ((val - min) / (max - min)) * 100));
  };

  // Update CSS custom property for fill visualization
  const updateSliderVisual = () => {
    if (sliderRef) {
      sliderRef.style.setProperty('--fill-percent', `${fillPercent()}%`);
    }
  };

  // Update visual on value change
  createEffect(() => {
    value();
    tierIndex();
    updateSliderVisual();
  });

  onMount(() => {
    updateSliderVisual();
  });

  const handleInput = (e: InputEvent) => {
    const target = e.currentTarget as HTMLInputElement;
    const newValue = parseFloat(target.value);

    if (hasTierMode()) {
      setTierIndex(Math.round(newValue));
      updateSliderVisual();
      // In tier mode, emit the selected tier's min value as the search value
      const tiers = sortedTiers();
      const tier = tiers[Math.round(newValue)];
      if (tier) {
        props.onValueChange(tier.min[0] ?? 0);
      }
    } else {
      setValue(newValue);
      updateSliderVisual();
      props.onValueChange(newValue);
    }
  };

  const tooltipText = () => {
    if (hasTierMode()) {
      const tier = selectedTier();
      if (tier) {
        if (isEldritchTier()) {
          return `${tier.name} (${fmtVal(tier.min[0])}) — searches for ${tier.name} or better`;
        }
        return `T${tier.tier} "${tier.name}" (${fmtVal(tier.min[0])}-${fmtVal(tier.max[0])}) — searches for T${tier.tier} or better`;
      }
    }
    if (hasAllTierRange() && hasTierRange()) {
      return `This tier: ${fmtVal(props.tierMin!)}-${fmtVal(props.tierMax!)} | All tiers: ${fmtVal(props.allTierMin!)}-${fmtVal(props.allTierMax!)}`;
    }
    if (hasTierRange()) {
      return `This tier: ${fmtVal(props.tierMin!)}-${fmtVal(props.tierMax!)}`;
    }
    return `Range: ${sliderMin()} - ${sliderMax()}`;
  };

  // Labels for slider ends
  const minLabel = () => {
    if (hasTierMode()) {
      const tiers = sortedTiers();
      if (tiers.length > 0) {
        return isEldritchTier() ? tiers[0].name.substring(0, 3) : `T${tiers[0].tier}`;
      }
      return '0';
    }
    return fmtVal(sliderMin());
  };

  const maxLabel = () => {
    if (hasTierMode()) {
      const tiers = sortedTiers();
      if (tiers.length > 0) {
        return isEldritchTier() ? tiers[tiers.length - 1].name.substring(0, 3) : `T${tiers[tiers.length - 1].tier}`;
      }
      return '0';
    }
    return fmtVal(sliderMax());
  };

  return (
    <div class={`mod-slider${props.condensed ? ' mod-slider--condensed' : ''}${hasTierMode() ? ' mod-slider--tier-mode' : ''}`} onClick={(e) => e.stopPropagation()}>
      <span class="mod-slider__min">{minLabel()}</span>
      <div class="mod-slider__track-wrapper">
        <input
          ref={(el) => { sliderRef = el; }}
          type="range"
          class="mod-slider__range"
          min={sliderMin()}
          max={sliderMax()}
          step={hasTierMode() ? 1 : computeStep()}
          value={hasTierMode() ? tierIndex() : value()}
          onInput={handleInput}
          title={tooltipText()}
        />
        <span
          class="mod-slider__thumb-value"
          style={{ left: `${fillPercent()}%` }}
        >
          {displayText()}
        </span>
      </div>
      <span class="mod-slider__max">{maxLabel()}</span>
    </div>
  );
}
