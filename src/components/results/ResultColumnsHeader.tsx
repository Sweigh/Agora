/**
 * ResultColumnsHeader - the stat names above a result list, once, aligned with
 * every card's value cells (same grid as .rc / .rc__body / .rc__cells).
 * - Non-explicit stats carry their category as a tag ("pseudo", "implicit" ...).
 * - With `onSort`, each name (and Price) re-runs the search sorted by it, so the
 *   order covers every listing of the search, not just the loaded page. The
 *   searched stats that don't fit as columns are sortable from "Sort by +N more".
 */

import { For, Index, Show } from "solid-js";
import type { ResultColumn } from "../../types";
import { categoryTag, columnTitle, labelsWithin, sortKeyFor, type ResultSort } from "../../utils/resultColumns";

interface ResultColumnsHeaderProps {
  columns: ResultColumn[];
  /** Every searched column (labels are unique across all of them; the ones
   *  not in `columns` are offered in "Sort by +N more") */
  allColumns?: ResultColumn[];
  isPoe2?: boolean;
  /** Current sort (omit for a header that can't sort, e.g. the live feed) */
  sort?: ResultSort;
  /** Column clicked (null = Price) */
  onSort?: (col: ResultColumn | null) => void;
  /** Sort key of a re-sort in progress */
  sortingKey?: string | null;
  /** The value area, measured to decide how many columns fit (columnFit.ts) */
  cellsRef?: (el: HTMLElement) => void;
  /** No stat columns (the search filtered on no stats): say so in the stats
   *  column instead of leaving it blank, with a way to the filters */
  emptyNote?: boolean;
  onAdjustFilters?: () => void;
}

export function ResultColumnsHeader(props: ResultColumnsHeaderProps) {
  const labels = () => labelsWithin(props.columns, props.allColumns);
  const extra = () => (props.allColumns ?? []).filter((c) => !props.columns.includes(c));
  const extraLabels = () => labelsWithin(extra(), props.allColumns);
  const busy = () => !!props.sortingKey;
  const arrow = (key: string) =>
    props.sortingKey === key ? " …" : props.sort?.key === key ? (props.sort.dir === "desc" ? " ▼" : " ▲") : "";

  /** Label, with the category tag above it for non-explicit stats */
  const Text = (p: { col: ResultColumn; label: string }) => (
    <span class="rc-head__text">
      <Show when={categoryTag(p.col, props.isPoe2)}>
        {(tag) => <span class="rc-tag">{tag()}</span>}
      </Show>
      <span class="rc-head__label">{p.label}</span>
    </span>
  );

  return (
    <div class="rc-head" data-guide="trade.columns" aria-hidden={props.onSort ? undefined : "true"}>
      <div class="rc rc--head">
        <div class="rc__lead" />
        <div class="rc__body rc__body--cols">
          <div class="rc__id rc-head__item">
            <span class="rc-head__item-label">Item</span>
            <Show when={props.onSort && extra().length > 0}>
              <select
                class="rc-head__more"
                aria-label="Sort by a searched stat that isn't a column"
                data-tip="These searched stats are listed under each listing's values. Pick one to sort every listing by it (it becomes a column)."
                disabled={busy()}
                onChange={(e) => {
                  const col = extra().find((c) => sortKeyFor(c) === e.currentTarget.value);
                  e.currentTarget.selectedIndex = 0;
                  if (col) props.onSort!(col);
                }}
              >
                <option value="" selected hidden>Sort by +{extra().length} more</option>
                <For each={extra()}>
                  {(c, i) => {
                    const tag = categoryTag(c, props.isPoe2);
                    return <option value={sortKeyFor(c)}>{extraLabels()[i()]}{tag ? ` (${tag})` : ""}</option>;
                  }}
                </For>
              </select>
            </Show>
          </div>
          <Show when={props.emptyNote && props.columns.length === 0}>
            <div class="rc-head__empty">
              <span>No stats searched: the listings aren't compared on their rolls.</span>
              <Show when={props.onAdjustFilters}>
                <button type="button" class="rc-head__empty-btn" onClick={() => props.onAdjustFilters!()}>
                  Adjust filters
                </button>
              </Show>
            </div>
          </Show>
          <div class="rc__cells" ref={(el) => props.cellsRef?.(el)} style={{ "--rc-ncols": String(props.columns.length) }}>
            <Index each={props.columns}>
              {(c, i) => (
                <Show
                  when={props.onSort}
                  fallback={<div class="rc-head__col" data-tip={columnTitle(c())}><Text col={c()} label={labels()[i]} /></div>}
                >
                  <button
                    class="rc-head__col rc-head__sort"
                    classList={{ "rc-head__sort--active": props.sort?.key === sortKeyFor(c()) }}
                    data-tip={`${columnTitle(c())}\n${props.sort?.key === sortKeyFor(c()) ? "Click to reverse the order" : "Click: sort all listings by this, best first"}`}
                    aria-label={`Sort by ${categoryTag(c(), props.isPoe2) ? `${categoryTag(c(), props.isPoe2)} ` : ""}${labels()[i]}`}
                    aria-pressed={props.sort?.key === sortKeyFor(c())}
                    disabled={busy()}
                    onClick={() => props.onSort!(c())}
                  >
                    <Text col={c()} label={labels()[i]} />
                    <span class="rc-head__arrow" aria-hidden="true">{arrow(sortKeyFor(c()))}</span>
                  </button>
                </Show>
              )}
            </Index>
          </div>
        </div>
        {/* Above the cards' deal panel (price, ↻, Purchase): always shown, in
            every layout, so the list can always be sorted by price */}
        <Show
          when={props.onSort}
          fallback={<div class="rc__deal rc-head__price">Price</div>}
        >
          <div class="rc__deal rc-head__price">
            <button
              class="rc-head__sort"
              classList={{ "rc-head__sort--active": props.sort?.key === "price" }}
              data-tip={props.sort?.key === "price" ? "Click to reverse: cheapest / most expensive first" : "Click: cheapest first"}
              aria-label="Sort by price"
              aria-pressed={props.sort?.key === "price"}
              disabled={busy()}
              onClick={() => props.onSort!(null)}
            >
              <span class="rc-head__label">Price</span>
              <span class="rc-head__arrow" aria-hidden="true">{arrow("price")}</span>
            </button>
          </div>
        </Show>
      </div>
    </div>
  );
}
