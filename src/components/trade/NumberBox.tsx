/**
 * NumberBox - number input for filter values.
 * - Scroll-wheel adjusts the value, but only while focused (scrolling the panel
 *   never changes values by accident).
 * - Uncontrolled while focused: a controlled number input rewrites itself while
 *   typing ("1." reads as invalid/empty and would be wiped), so the DOM value is
 *   synced from state only when not focused, and on blur.
 */

import { createEffect } from "solid-js";

export const parseNum = (s: string): number | null => {
  if (s.trim() === "") return null;
  const n = parseFloat(s);
  return Number.isFinite(n) ? n : null;
};

export function NumberBox(p: {
  value: number | null;
  placeholder: string;
  label: string;
  step: number;
  /** Stat values can be negative ("-10% to Fire Resistance"); filter values can't */
  allowNegative?: boolean;
  /** Its class (default the filter field's); "mod-value-input" = a stat row's small box */
  class?: string;
  onChange: (v: number | null) => void;
}) {
  let el!: HTMLInputElement;
  const show = (v: number | null) => { el.value = v == null ? "" : String(v); };
  createEffect(() => {
    const v = p.value;
    if (document.activeElement !== el) show(v);
  });
  const onWheel = (e: WheelEvent) => {
    if (document.activeElement !== el) return;
    e.preventDefault();
    const base = p.value ?? (parseNum(p.placeholder) ?? 0);
    const raw = Math.round((base + (e.deltaY < 0 ? p.step : -p.step)) * 100) / 100;
    const next = p.allowNegative ? raw : Math.max(0, raw);
    show(next);
    p.onChange(next);
  };
  return (
    <input
      ref={el}
      type="number"
      class={p.class ?? "tf-input tf-input--num"}
      placeholder={p.placeholder}
      aria-label={p.label}
      step={p.step}
      onInput={(e) => {
        const raw = e.currentTarget.value;
        // Mid-typing states ("1.", "-") read as "" — don't clear the filter for them
        if (raw === "" && e.currentTarget.validity.badInput) return;
        p.onChange(parseNum(raw));
      }}
      onBlur={() => show(p.value)}
      onWheel={onWheel}
    />
  );
}

