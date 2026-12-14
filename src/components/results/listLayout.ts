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
 *  minimum (100 × scale), the searched stat columns (58 × scale each, at most
 *  two counted, + the "+N" room) and the deal with Purchase as an icon fit:
 *  ~240 px × text scale (with the listing age) + 80 + 58 × scale a column (Dec 5 2026, user: a
 *  stacked list squeezed the stats under the name and left the space before
 *  the price empty; the stats come first, the name gives way, "…" + tooltip).
 *  `cols`: the searched columns; one stat used to be counted as two, which
 *  stacked a one-stat armour search with AR / EV / ES at ~560 px (user, same
 *  day). Before: max(560, 480 × scale + 70). */
export function fitsWide(width: number, scale = 1, compact = false, facts = 0, cols = 2): boolean {
  const stats = Math.min(Math.max(cols, 1), 2) * 58 * scale;
  // (+ 26 × scale: the listing's age beside Purchase, Dec 13 2026)
  const min = compact ? 240 * scale + 80 + stats + factsWidth(scale, facts) : MIN_WIDE_PX;
  return width >= min;
}

/** Room Compact's item-stat sub-columns take (`facts` of them: total DPS, or
 *  AR / EV / ES): ~32 px × text scale each (a 3-4 digit value + padding) +
 *  the gaps and the divider. An estimate (listFit.ts measures the real width)
 *  for the layout choices. */
export function factsWidth(scale: number, facts: number): number {
  return facts > 0 ? facts * 32 * scale + (facts - 1) * 6 + 25 : 0;
}

/** Compact only: whether Purchase shrinks to its icon (`rc-list--buy-icon`).
 *  The stats come first, then the price, then the name (user, Dec 5 2026:
 *  "the name almost never matters, the mods always do"): the item column gives
 *  way down to its minimum first (CSS `--rc-item-min`), and only when the
 *  searched stats still don't get the width they want does Purchase become an
 *  icon. Stacked (narrow) lists always use the icon. Pure; keep the numbers in
 *  step with components.css (Compact: .rc padding 8 + 8, lead 28 × scale, grid
 *  gaps 2 × 10, deal 166 × scale + 12 (with the age), body gap 14, item minimum 100 × scale,
 *  each stat 120 × scale + 12 gap, "+N" room 30 × scale). */
export function compactBuyIcon(width: number, scale: number, totalCols: number, wide: boolean, facts = 0): boolean {
  if (width <= 0) return false;
  if (!wide) return true;
  // (deal: 140 × scale + 26 × scale for the listing's age, Dec 13 2026)
  const body = width - 2 - 16 - 28 * scale - 20 - (166 * scale + 12);
  const stats = body - 100 * scale - 14 - factsWidth(scale, facts);
  return stats < statsWant(scale, totalCols);
}

/** The width the searched stats want in Compact (CSS `--rc-stats-want`):
 *  each searched column's worth. It was at least two columns' worth, so a
 *  one-stat search wouldn't hand everything to the name; since the item column
 *  is also capped at what its name and tags need (listFit.ts --rc-item-fit),
 *  that only cut names short beside a half-empty stat column (user, Dec 5 2026) */
export function statsWant(scale: number, totalCols: number): number {
  return Math.max(totalCols, 1) * (120 * scale + 12) + (totalCols > 1 ? 30 * scale : 0) - 12;
}

/** Watches a list element's width; `compact`: the list is in Compact;
 *  `facts`: how many item-stat sub-columns Compact shows */
export function createListLayout(
  compact: () => boolean = () => false,
  facts: () => number = () => 0,
  /** Searched columns (Compact's three-column choice) */
  cols: () => number = () => 2,
) {
  const [width, setWidth] = createSignal(0);
  /** Compact: the narrowest width its three columns fit, measured (see measure) */
  const [measured, setMeasured] = createSignal<{ key: string; min: number } | null>(null);
  let observer: ResizeObserver | undefined;
  let list: HTMLElement | undefined;

  const scale = () => parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--text-scale")) || 1;
  /** What the measure depends on besides the listings: a change starts over */
  const measureKey = () => `${cols()}|${facts()}|${scale()}`;

  /**
   * Compact, while in three columns: how much narrower the list could get
   * before they no longer fit. The item column may shrink to its minimum
   * (100 × scale) and the stats to one column (58 × scale, two when two or
   * more are searched) + the "+N" room; the lead, the item-stat column and
   * the deal keep their (fitted) widths. So the switch to stacked happens
   * where the room really runs out, not at an estimate (Dec 5 2026, user: a
   * one-stat list stacked with ~120 px still free in its stat column).
   */
  const measure = (w: number) => {
    if (!list || !compact() || !list.classList.contains("rc-list--wide")) return;
    const row = list.querySelector(".rc:not(.rc--head)");
    const id = row?.querySelector<HTMLElement>(".rc__body > .rc__id");
    const cells = row?.querySelector<HTMLElement>(".rc__cells");
    if (!id) return;
    const s = scale();
    const idSlack = Math.max(0, id.getBoundingClientRect().width - 100 * s);
    const statsNeed = Math.min(Math.max(cols(), 1), 2) * 58 * s + (cols() > 1 ? 30 * s : 0);
    const cellsSlack = cells ? Math.max(0, cells.getBoundingClientRect().width - statsNeed) : 0;
    setMeasured({ key: measureKey(), min: Math.ceil(w - idSlack - cellsSlack) });
  };

  const ref = (el: HTMLElement) => {
    observer?.disconnect();
    list = el;
    observer = new ResizeObserver(() => {
      const w = el.getBoundingClientRect().width;
      setWidth(w);
      measure(w);
    });
    observer.observe(el);
    setWidth(el.getBoundingClientRect().width);
  };
  onCleanup(() => observer?.disconnect());

  const wide = () => {
    const m = measured();
    // The measure when it's for this list's setup; the estimate otherwise
    if (compact() && m && m.key === measureKey()) return width() >= m.min;
    return fitsWide(width(), scale(), compact(), compact() ? facts() : 0, cols());
  };
  /** Compact: Purchase as an icon (compactBuyIcon); `totalCols`: every searched column */
  const buyIcon = (totalCols: number) => compact() && compactBuyIcon(width(), scale(), totalCols, wide(), facts());
  return { ref, wide, buyIcon };
}
