/**
 * How many result columns fit on one row: measured from the header's value
 * area (ResultColumnsHeader `cellsRef`) whenever it resizes.
 *
 * Stable by construction: the area has no cap (Dec 5 2026: the columns share
 * all the width left), so its width never depends on how many are shown.
 * (A cap of `columns × 130px` until Dec 3 2026 kept a list that was ever
 * narrow at one column for good; then `max(columns, 2) × 130px` left an empty
 * gap before the price.)
 */

import { createSignal, onCleanup } from "solid-js";

/** Keep in sync with .rc (--rc-cell-w: 70px × text scale; Compact 58px) and
 *  .rc__cells (column gap 12px) */
export const CELL_MIN_PX = 70;
export const COMPACT_CELL_MIN_PX = 58;
const CELL_GAP_PX = 12;

/** `cellMin`: the cell's minimum width in px at 100% text (Compact's is smaller) */
export function createColumnFit(cellMin: () => number = () => CELL_MIN_PX) {
  const [width, setWidth] = createSignal(0);
  const [scale, setScale] = createSignal(1);
  let observer: ResizeObserver | undefined;

  const measure = (el: HTMLElement) => {
    setScale(parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--text-scale")) || 1);
    // Content width: Compact reserves padding after the last column for "+N"
    const cs = getComputedStyle(el);
    setWidth(el.getBoundingClientRect().width - (parseFloat(cs.paddingLeft) || 0) - (parseFloat(cs.paddingRight) || 0));
  };

  /** How many columns fit (Infinity until measured) */
  const fit = () => {
    const w = width();
    if (w <= 0) return Number.POSITIVE_INFINITY;
    return Math.max(1, Math.floor((w + CELL_GAP_PX) / (cellMin() * scale() + CELL_GAP_PX)));
  };

  /** Ref for the header's value area */
  const ref = (el: HTMLElement) => {
    observer?.disconnect();
    observer = new ResizeObserver(() => measure(el));
    observer.observe(el);
    measure(el);
  };

  onCleanup(() => observer?.disconnect());
  return { fit, ref };
}
