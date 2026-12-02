/**
 * How many result columns fit on one row: measured from the header's value
 * area (ResultColumnsHeader `cellsRef`) whenever it resizes.
 *
 * Stable by construction: the area's max-width is `columns × 130px`, and when
 * `n` columns fit but `n + 1` don't, `n × 130 ≥ (n + 1) × 82` for n ≥ 2, so the
 * cap never shrinks the area below what it measured (n = 1 stays 1).
 */

import { createSignal, onCleanup } from "solid-js";

/** Keep in sync with .rc (--rc-cell-w: 70px × text scale) and .rc__cells (column gap 12px) */
const CELL_MIN_PX = 70;
const CELL_GAP_PX = 12;

export function createColumnFit() {
  const [fit, setFit] = createSignal(Number.POSITIVE_INFINITY);
  let observer: ResizeObserver | undefined;

  const measure = (el: HTMLElement) => {
    const scale = parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--text-scale")) || 1;
    const width = el.getBoundingClientRect().width;
    if (width <= 0) return;
    const n = Math.max(1, Math.floor((width + CELL_GAP_PX) / (CELL_MIN_PX * scale + CELL_GAP_PX)));
    if (n !== fit()) setFit(n);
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
