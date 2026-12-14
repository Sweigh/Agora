/**
 * Column widths fitted to what the list's cards hold (one width per list, so
 * every card and the header line up; measured after render, re-measured when
 * rows, values or the layout change). Sets on the list:
 * - `--rc-deal-fit`: the deal panel = the widest price line + Purchase (user,
 *   Dec 5 2026: a fixed width left space between Purchase and the price);
 * - `--rc-facts-fit`: the item-stat column = the widest "label value"
 *   ("pDPS 114") + its padding and divider (user: 84 px was much too wide);
 * - `--rc-item-fit` (Relaxed / Detailed wide lists): the item column = the
 *   widest name or tag line, within 110-200 px × text scale, so all the
 *   rest goes to the searched stats (user: "only as wide as needed"; the cap
 *   was 300 px until Dec 11 2026: a magic item's long name took the room
 *   from the stats, "item names are rarely important"; a cut name shows in
 *   full in its tooltip).
 *
 * **Only elements sized by their own content are measured**, never one sized
 * by the column being fitted, **and never with an auto margin** (the header's
 * sort button is `width: 100%`: measuring it grew the deal panel on every fit;
 * the beaten mark's `margin-left: auto` did the same to the item column; both
 * Dec 5 2026).
 */

import { onCleanup } from "solid-js";

const px = (v: string) => parseFloat(v) || 0;

/** The item column's widest (× text scale): the stats matter, names rarely */
const ITEM_MAX_PX = 200;

/** Outer width of an element (margins included); 0 when not shown */
function outerWidth(el: Element): number {
  const r = el.getBoundingClientRect();
  if (r.width === 0) return 0;
  const cs = getComputedStyle(el);
  return r.width + px(cs.marginLeft) + px(cs.marginRight);
}

/** What a box adds around its content in a grid track: padding, border and
 *  (negative) margins */
function chrome(el: Element): number {
  const cs = getComputedStyle(el);
  return px(cs.paddingLeft) + px(cs.paddingRight) + px(cs.borderLeftWidth) + px(cs.borderRightWidth)
    + px(cs.marginLeft) + px(cs.marginRight);
}

const scale = () => parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--text-scale")) || 1;

function fitDeal(list: HTMLElement) {
  const deals = Array.from(list.querySelectorAll<HTMLElement>(".rc:not(.rc--head) > .rc__deal"));
  if (deals.length === 0) {
    list.style.removeProperty("--rc-deal-fit");
    return;
  }
  let price = 0;
  for (const el of list.querySelectorAll(".rc__price-col > *")) price = Math.max(price, outerWidth(el));
  // Purchase and the listing's age side by side: their sum (+ the gap), the
  // widest card's (it was the widest child, when Purchase was alone)
  let button = 0;
  for (const actions of list.querySelectorAll<HTMLElement>(".rc:not(.rc--head) .rc__actions")) {
    const kids = Array.from(actions.children).map(outerWidth).filter((w) => w > 0);
    const sum = kids.reduce((a, b) => a + b, 0) + Math.max(0, kids.length - 1) * px(getComputedStyle(actions).columnGap);
    button = Math.max(button, sum);
  }
  // The header's "Price ▲": its label and arrow, NOT the sort button (width: 100%)
  let head = 0;
  for (const el of list.querySelectorAll(".rc-head__price .rc-head__label, .rc-head__price .rc-head__arrow")) head += outerWidth(el);
  const cs = getComputedStyle(deals[0]);
  // Price beside the button (Compact; lists from 900 px) or over it
  const beside = cs.flexDirection.startsWith("row");
  const gap = px(cs.columnGap);
  const content = Math.max(head, beside ? price + (button > 0 ? gap + button : 0) : Math.max(price, button));
  list.style.setProperty("--rc-deal-fit", `${Math.ceil(content + chrome(deals[0]) + 1)}px`);
}

function fitFacts(list: HTMLElement) {
  const cells = Array.from(list.querySelectorAll<HTMLElement>(".rc:not(.rc--head) .rc__facts"));
  if (cells.length === 0) {
    list.style.removeProperty("--rc-facts-fit");
    return;
  }
  // Each button: its label and value spans (content-sized) + the gap and padding
  let widest = 0;
  for (const b of list.querySelectorAll<HTMLElement>(".rc:not(.rc--head) .rc__fact-btn")) {
    const cs = getComputedStyle(b);
    let w = px(cs.paddingLeft) + px(cs.paddingRight);
    // Only the parts shown, with a gap between them: Compact hides the label
    // ("AR") in the cell, and counting its gap made every sub-column 6 px too
    // wide, ×3 for AR / EV / ES (user, Dec 5 2026)
    const shown = (Array.from(b.children) as HTMLElement[]).map(outerWidth).filter((v) => v > 0);
    w += shown.reduce((sum, v) => sum + v, 0) + Math.max(0, shown.length - 1) * px(cs.columnGap);
    widest = Math.max(widest, w);
  }
  // Compact: the values side by side, one sub-column each (the labels are in
  // the header, one over each): every sub-column as wide as the widest value
  // or label, the column their sum
  if (list.classList.contains("rc-list--compact")) {
    // (the label + arrow spans: the key button itself is --rc-fact-w wide)
    for (const key of list.querySelectorAll(".rc-head__fact-key")) {
      let w = 0;
      for (const el of key.children) w += outerWidth(el);
      widest = Math.max(widest, w);
    }
    const n = cells[0].querySelectorAll(".rc__fact-btn").length;
    const gap = px(getComputedStyle(cells[0]).columnGap);
    list.style.setProperty("--rc-fact-w", `${Math.ceil(widest)}px`);
    list.style.setProperty("--rc-facts-fit", `${Math.ceil(n * widest + (n - 1) * gap + chrome(cells[0]) + 1)}px`);
    return;
  }
  list.style.removeProperty("--rc-fact-w");
  const head = list.querySelector(".rc-head__facts-label");
  widest = Math.max(widest, head ? outerWidth(head) : 0);
  list.style.setProperty("--rc-facts-fit", `${Math.ceil(widest + chrome(cells[0]) + 1)}px`);
}

function fitItem(list: HTMLElement) {
  if (!list.classList.contains("rc-list--wide")) {
    list.style.removeProperty("--rc-item-fit");
    return;
  }
  const ids = Array.from(list.querySelectorAll<HTMLElement>(".rc:not(.rc--head) .rc__id"));
  if (ids.length === 0) return;
  const s = scale();
  // Compact: one line, name + tags; each row says what it needs unfolded
  // (TradeResultRow fitLine `data-need`; the visible line shrinks as tags fold)
  if (list.classList.contains("rc-list--compact")) {
    const need = Math.max(0, ...ids.map((id) => Number(id.dataset.need) || 0));
    if (need <= 0) return;
    const w = Math.min(ITEM_MAX_PX * s, Math.max(100 * s, need + chrome(ids[0]) + 2));
    list.style.setProperty("--rc-item-fit", `${Math.ceil(w)}px`);
    return;
  }
  let widest = 0;
  for (const id of ids) {
    // The name: its full text (scrollWidth: it's cut with "…" when narrower)
    const name = id.querySelector<HTMLElement>(".rc__name");
    if (name) widest = Math.max(widest, name.scrollWidth);
    // The name's row with the beaten mark on it: the name in full + the mark
    // (its width, never its auto margin) + the gap
    const mark = id.querySelector<HTMLElement>(".rc__title > .rc__beaten");
    if (name && mark) {
      const title = id.querySelector<HTMLElement>(".rc__title")!;
      widest = Math.max(widest, name.scrollWidth + px(getComputedStyle(title).columnGap) + mark.getBoundingClientRect().width);
    }
    // Each tag / line under it (they wrap, so the widest one counts): its
    // full content (scrollWidth), since a line held to the column's width
    // would keep the column as narrow as it is. **Never with its margins:**
    // the beaten mark is pushed right by `margin-left: auto`, whose margin is
    // the column's free space, so counting it grew the column on every fit
    // until it took all the room (Dec 5 2026).
    for (const el of id.querySelectorAll<HTMLElement>(".rc__meta > *")) {
      widest = Math.max(widest, el.getBoundingClientRect().width, el.scrollWidth);
    }
  }
  const w = Math.min(ITEM_MAX_PX * s, Math.max(110 * s, widest + chrome(ids[0]) + 2));
  list.style.setProperty("--rc-item-fit", `${Math.ceil(w)}px`);
}

/** Ref for a result list (`.rc-list`): keeps the fitted widths up to date as
 *  listings, prices, button states, the text size and the layout change */
export function listFitRef(list: HTMLElement) {
  let frame = 0;
  const schedule = () => {
    if (frame) return;
    frame = requestAnimationFrame(() => {
      frame = 0;
      fitDeal(list);
      fitFacts(list);
      fitItem(list);
    });
  };
  const sizes = new ResizeObserver(schedule);
  const watch = () => {
    sizes.disconnect();
    sizes.observe(list);
    for (const el of list.querySelectorAll(
      ".rc__price-col > *, .rc__actions > *, .rc-head__label, .rc-head__arrow, .rc__fact-btn > *, .rc-head__facts-label, .rc__meta > *",
    )) sizes.observe(el);
    schedule();
  };
  const changes = new MutationObserver(watch);
  // (class changes: the list switching between wide and stacked, or density)
  changes.observe(list, { childList: true, subtree: true, characterData: true, attributes: true, attributeFilter: ["class", "data-need"] });
  watch();
  onCleanup(() => {
    sizes.disconnect();
    changes.disconnect();
    if (frame) cancelAnimationFrame(frame);
  });
}
