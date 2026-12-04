/**
 * Whether a result list uses the three-column card (`rc-list--wide`):
 * item | searched stats | deal (price + buttons), or stacks (the stats under
 * the name) because the list is too narrow for three columns.
 *
 * Three columns from 560 px (user's layout, Dec 3 2026). Stats that don't fit
 * as columns in the middle are listed under the values there (splitColumns).
 * Before that the choice was measured: three columns only when EVERY searched
 * column fit beside the name (stacked otherwise, even at 1,100 px with 6
 * stats), which mixed the stats with the name's line and read as confusing.
 */

import { createSignal, onCleanup } from "solid-js";

/** Below this the cards stack (the item column and the deal need the room) */
export const MIN_WIDE_PX = 560;

/** True when the list is wide enough for the three-column card. Pure.
 *  Compact's item column and deal panel grow with the text size, so its
 *  threshold does too (room for the lead, item column, one stat and the
 *  deal: ~480 px × text scale + 70; at 150% a 700 px list left no stat room). */
export function fitsWide(width: number, scale = 1, compact = false): boolean {
  const min = compact ? Math.max(MIN_WIDE_PX, 480 * scale + 70) : MIN_WIDE_PX;
  return width >= min;
}

/** Watches a list element's width; `compact`: the list is in Compact */
export function createListLayout(compact: () => boolean = () => false) {
  const [width, setWidth] = createSignal(0);
  let observer: ResizeObserver | undefined;

  const ref = (el: HTMLElement) => {
    observer?.disconnect();
    observer = new ResizeObserver(() => setWidth(el.getBoundingClientRect().width));
    observer.observe(el);
    setWidth(el.getBoundingClientRect().width);
  };
  onCleanup(() => observer?.disconnect());

  const wide = () => {
    const scale = parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--text-scale")) || 1;
    return fitsWide(width(), scale, compact());
  };
  return { ref, wide };
}
