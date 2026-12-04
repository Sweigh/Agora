/**
 * How many result columns fit on one row: measured from the header's value
 * area (ResultColumnsHeader `cellsRef`) whenever it resizes.
 *
 * Stable by construction: the area's max-width is `max(columns, 2) × 130px`,
 * and when `n` columns fit but `n + 1` don't, `max(n, 2) × 130 ≥ (n + 1) × 82`,
 * so the cap never stops the area growing to fit one more column. With a cap
 * of `columns × 130px` (until Dec 3 2026) one column was 130 px < 2 × 82, so a
 * list that was ever narrow (while resizing) stayed at one column for good.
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
