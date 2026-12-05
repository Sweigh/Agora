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
 *  Compact keeps three columns as long as the lead, the item column at its
 *  minimum (100 × scale), two stat columns (58 × scale each + the "+N" room)
 *  and the deal with Purchase as an icon fit: ~370 px × text scale + 80
 *  (Dec 5 2026, user: a stacked list squeezed the stats under the name and
 *  left the space before the price empty; the stats come first, the name
 *  gives way, "…" + tooltip). Before: max(560, 480 × scale + 70). */
export function fitsWide(width: number, scale = 1, compact = false, facts = 0): boolean {
  const min = compact ? 370 * scale + 80 + factsWidth(scale, facts) : MIN_WIDE_PX;
  return width >= min;
}

/** Room Compact's item-stat sub-columns take (`facts` of them: total DPS, or
 *  AR / EV / ES): ~40 px × text scale each + the gaps and the divider. An
 *  estimate (listFit.ts measures the real width) for the layout choices. */
export function factsWidth(scale: number, facts: number): number {
  return facts > 0 ? facts * 40 * scale + (facts - 1) * 6 + 25 : 0;
}

/** Compact only: whether Purchase shrinks to its icon (`rc-list--buy-icon`).
 *  The stats come first, then the price, then the name (user, Dec 5 2026:
 *  "the name almost never matters, the mods always do"): the item column gives
 *  way down to its minimum first (CSS `--rc-item-min`), and only when the
 *  searched stats still don't get the width they want does Purchase become an
 *  icon. Stacked (narrow) lists always use the icon. Pure; keep the numbers in
 *  step with components.css (Compact: .rc padding 8 + 8, lead 28 × scale, grid
 *  gaps 2 × 10, deal 140 × scale + 12, body gap 14, item minimum 100 × scale,
 *  each stat 120 × scale + 12 gap, "+N" room 30 × scale). */
export function compactBuyIcon(width: number, scale: number, totalCols: number, wide: boolean, facts = 0): boolean {
  if (width <= 0) return false;
  if (!wide) return true;
  const body = width - 2 - 16 - 28 * scale - 20 - (140 * scale + 12);
  const stats = body - 100 * scale - 14 - factsWidth(scale, facts);
  return stats < statsWant(scale, totalCols);
}

/** The width the searched stats want in Compact (CSS `--rc-stats-want`): at
 *  least two columns' worth, so a one-stat search doesn't hand it all to the name */
export function statsWant(scale: number, totalCols: number): number {
  return Math.max(totalCols, 2) * (120 * scale + 12) + 30 * scale - 12;
}

/** Watches a list element's width; `compact`: the list is in Compact;
 *  `facts`: how many item-stat sub-columns Compact shows */
export function createListLayout(compact: () => boolean = () => false, facts: () => number = () => 0) {
  const [width, setWidth] = createSignal(0);
  let observer: ResizeObserver | undefined;

  const ref = (el: HTMLElement) => {
    observer?.disconnect();
    observer = new ResizeObserver(() => setWidth(el.getBoundingClientRect().width));
    observer.observe(el);
    setWidth(el.getBoundingClientRect().width);
  };
  onCleanup(() => observer?.disconnect());

  const scale = () => parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--text-scale")) || 1;
  const wide = () => fitsWide(width(), scale(), compact(), compact() ? facts() : 0);
  /** Compact: Purchase as an icon (compactBuyIcon); `totalCols`: every searched column */
  const buyIcon = (totalCols: number) => compact() && compactBuyIcon(width(), scale(), totalCols, wide(), facts());
  return { ref, wide, buyIcon };
}
