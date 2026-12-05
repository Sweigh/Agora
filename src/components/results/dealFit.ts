/**
 * The deal panel's width (price + Purchase), fitted to the list's widest
 * price and button (user, Dec 5 2026: a fixed width left unused space between
 * Purchase and the price, worst once Purchase became an icon). Every card and
 * the header share the width, so prices and buttons still line up down the
 * list, with Purchase right beside the widest price.
 *
 * Sets `--rc-deal-fit` on the list; the `.rc` grid uses it before its fixed
 * `--rc-deal-w` (the fallback until measured). No feedback: only elements
 * sized by their content are measured (the price lines: `width: max-content`
 * in CSS; Purchase; the header's label + arrow spans). **Never measure an
 * element sized by the panel** (the header's sort button is `width: 100%`:
 * measuring it grew the panel on every fit).
 */

import { onCleanup } from "solid-js";

const px = (v: string) => parseFloat(v) || 0;

/** Outer width of an element (margins included); 0 when not shown */
function outerWidth(el: Element): number {
  const r = el.getBoundingClientRect();
  if (r.width === 0) return 0;
  const cs = getComputedStyle(el);
  return r.width + px(cs.marginLeft) + px(cs.marginRight);
}

function fit(list: HTMLElement) {
  const deals = Array.from(list.querySelectorAll<HTMLElement>(".rc:not(.rc--head) > .rc__deal"));
  if (deals.length === 0) {
    list.style.removeProperty("--rc-deal-fit");
    return;
  }
  let price = 0;
  for (const el of list.querySelectorAll(".rc__price-col > *")) price = Math.max(price, outerWidth(el));
  let button = 0;
  for (const el of list.querySelectorAll(".rc:not(.rc--head) .rc__actions > *")) button = Math.max(button, outerWidth(el));
  // The header's "Price ▲": its label and arrow, NOT the sort button, which is
  // `width: 100%` of the panel (measuring it made the panel grow without end:
  // each fit widened the button, which widened the next fit; Dec 5 2026)
  let head = 0;
  for (const el of list.querySelectorAll(".rc-head__price .rc-head__label, .rc-head__price .rc-head__arrow")) head += outerWidth(el);

  const cs = getComputedStyle(deals[0]);
  // Price beside the button (Compact; lists from 900 px) or over it
  const beside = cs.flexDirection.startsWith("row");
  const gap = px(cs.columnGap);
  const content = Math.max(head, beside ? price + (button > 0 ? gap + button : 0) : Math.max(price, button));
  // The grid track: content + padding + border + the panel's (negative) margins
  const chrome = px(cs.paddingLeft) + px(cs.paddingRight) + px(cs.borderLeftWidth) + px(cs.borderRightWidth)
    + px(cs.marginLeft) + px(cs.marginRight);
  list.style.setProperty("--rc-deal-fit", `${Math.ceil(content + chrome + 1)}px`);
}

/** Ref for a result list (`.rc-list`): keeps `--rc-deal-fit` up to date as
 *  listings, prices, button states, the text size and the layout change */
export function dealFitRef(list: HTMLElement) {
  let frame = 0;
  const schedule = () => {
    if (frame) return;
    frame = requestAnimationFrame(() => { frame = 0; fit(list); });
  };
  const sizes = new ResizeObserver(schedule);
  const watch = () => {
    sizes.disconnect();
    sizes.observe(list);
    for (const el of list.querySelectorAll(".rc__price-col > *, .rc__actions > *, .rc-head__label, .rc-head__arrow")) sizes.observe(el);
    schedule();
  };
  const changes = new MutationObserver(watch);
  changes.observe(list, { childList: true, subtree: true, characterData: true });
  watch();
  onCleanup(() => {
    sizes.disconnect();
    changes.disconnect();
    if (frame) cancelAnimationFrame(frame);
  });
}
