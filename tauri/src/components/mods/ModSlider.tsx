/**
 * ModSlider - Slider for adjusting mod values
 * When tier range is available: uses tier min/max with 20% buffer on each end
 *   - Lower bound: tierMin - (tierMin * 0.2)
 *   - Upper bound: tierMax + (tierMax * 0.2)
 * When no tier range: calculates reasonable range from original mod value (±50% or ±10 for small values)
 */

import { createSignal, createEffect, onMount } from "solid-js";

interface ModSliderProps {
  /** Current slider value (may be adjusted) */
  currentValue: number;
  /** Original mod value from the item (used to calculate range when no tier info) */
  originalValue: number;
  /** Minimum value for this tier (optional) */
  tierMin?: number | null;
  /** Maximum value for this tier (optional) */
  tierMax?: number | null;
  /** Callback when value changes */
  onValueChange: (value: number) => void;
  /** Use compact layout (smaller track, inline value) for multi-line mods */
  condensed?: boolean;
}

export function ModSlider(props: ModSliderProps) {
  let sliderRef: HTMLInputElement | undefined;

  // Calculate slider range based on tier info or fallback to original value-based range
  // IMPORTANT: Use originalValue (not currentValue) to keep range stable during adjustment
  const hasTierRange = () => props.tierMin != null && props.tierMax != null;

  // When we have tier range: buffer is 20% of min for lower, 20% of max for upper
  // Example: tier 30-40 → lower = 30-(30*0.2)=24, upper = 40+(40*0.2)=48
  // When no tier range: use ±50% of ORIGINAL value (min ±10 for small values)
  const sliderMin = () => {
    if (hasTierRange()) {
      // 20% of the min value as buffer
      const buffer = Math.max(Math.abs(props.tierMin!) * 0.2, 1);
      return Math.floor(props.tierMin! - buffer);
    }
    // Fallback: 50% below ORIGINAL value, minimum of 10 units below or 0
    const val = props.originalValue;
    const buffer = Math.max(Math.abs(val * 0.5), 10);
    return Math.floor(Math.max(0, val - buffer));
  };

  const sliderMax = () => {
    if (hasTierRange()) {
      // 20% of the max value as buffer
      const buffer = Math.max(Math.abs(props.tierMax!) * 0.2, 1);
      return Math.ceil(props.tierMax! + buffer);
    }
    // Fallback: 50% above ORIGINAL value, minimum of 10 units above
    const val = props.originalValue;
    const buffer = Math.max(Math.abs(val * 0.5), 10);
    return Math.ceil(val + buffer);
  };

  // Track the current slider value (local state for immediate UI feedback)
  const [value, setValue] = createSignal(props.currentValue);

  // Sync with external value changes (when props.currentValue changes, e.g., reset)
  createEffect(() => {
    setValue(props.currentValue);
  });

  // Calculate fill percentage for visual indicator
  const fillPercent = () => {
    const min = sliderMin();
    const max = sliderMax();
    const val = value();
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
    value(); // Track value changes
    updateSliderVisual();
  });

  // Initialize on mount
  onMount(() => {
    updateSliderVisual();
  });

  const handleInput = (e: InputEvent) => {
    const target = e.currentTarget as HTMLInputElement;
    const newValue = parseInt(target.value, 10);
    setValue(newValue);
    updateSliderVisual();
    props.onValueChange(newValue);
  };

  const tooltipText = () => {
    if (hasTierRange()) {
      return `Tier range: ${props.tierMin} - ${props.tierMax} (current: ${value()})`;
    }
    return `Range: ${sliderMin()} - ${sliderMax()} (current: ${value()})`;
  };

  return (
    <div class={`mod-slider${props.condensed ? ' mod-slider--condensed' : ''}`} onClick={(e) => e.stopPropagation()}>
      <span class="mod-slider__min">{sliderMin()}</span>
      <div class="mod-slider__track-wrapper">
        <input
          ref={(el) => { sliderRef = el; }}
          type="range"
          class="mod-slider__range"
          min={sliderMin()}
          max={sliderMax()}
          value={value()}
          onInput={handleInput}
          title={tooltipText()}
        />
        <span
          class="mod-slider__thumb-value"
          style={{ left: `${fillPercent()}%` }}
        >
          {value()}
        </span>
      </div>
      <span class="mod-slider__max">{sliderMax()}</span>
    </div>
  );
}
