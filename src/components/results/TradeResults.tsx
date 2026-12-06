/**
 * TradeResults - Container for trade search results (the comparison of
 * starred listings is the Trade view's Compare tab, ComparisonPanel.tsx).
 * Adds the list-level analytics (utils/resultColumns.ts): the column header
 * and "beaten by" marks. Status tags stay on every card (Dec 3 2026: the line
 * "Every listing shown: Fractured" that replaced shared ones was easy to miss;
 * a stat value from a mechanic is coloured instead, see Cell.source).
 */

import { Show, For, createMemo } from "solid-js";
import type { ResultColumn, TradeResultItem, UniquePriceLookup } from "../../types";
import { TradeResultRow, resultCardId } from "./TradeResultRow";
import { MoreSort, ResultColumnsHeader } from "./ResultColumnsHeader";
import { comparablePrice, factColumns, findBeaten, isCheapestFirst, labelsWithin, sortKeyFor, splitColumns, visibleColumns, type ResultSort } from "../../utils/resultColumns";
import { createColumnFit, CELL_MIN_PX, COMPACT_CELL_MIN_PX } from "./columnFit";
import { createListLayout } from "./listLayout";
import { listFitRef } from "./listFit";
import { PriceSummary } from "./PriceSummary";
import { DensitySwitch } from "./DensitySwitch";
import { resultDensity } from "../../utils/resultDensity";

interface TradeResultsProps {
  results: TradeResultItem[];
  isLoading?: boolean;
  error?: string | null;
  // Star/comparison
  starredItems: Map<string, TradeResultItem>;
  onToggleStar: (id: string) => void;
  onClearStarred: () => void;
  // Expand/collapse
  expandedId: string | null;
  onToggleExpand: (id: string) => void;
  // Purchase
  onPurchaseClick?: (result: TradeResultItem) => void;
  /** ↻ on a card: re-check that the listing is still listed */
  onRefreshListing?: (result: TradeResultItem) => void;
  purchaseStates?: Map<string, 'idle' | 'loading' | 'success' | 'error'>;
  isTradeAuthed?: boolean | null;
  /** Price in the game's base unit from live rates (result cards) */
  priceInBase?: (amount: number, currency: string) => { value: number; unit: string } | null;
  /** What the search filtered on (SearchResult.columns) */
  columns?: ResultColumn[];
  /** How the results are sorted (default: price, cheapest first). "Beaten by"
   *  marks are only valid when sorted by price. */
  sort?: ResultSort;
  /** A column header (or Price, null) was clicked: re-run the search sorted by it */
  onSort?: (col: ResultColumn | null) => void;
  /** Sort key of a re-sort in progress */
  sortingKey?: string | null;
  /** Number of listings the search found (all of them are sorted, not just the loaded page) */
  total?: number;
  /** Price summary + "Searched with" line (PriceSummary.tsx) */
  isPoe2?: boolean;
  /** The search's GGG query and when it was answered (SearchResult.query / searched_at) */
  query?: unknown;
  searchedAt?: number | null;
  /** SearchResult.fresh_after: a repeated search was answered from memory */
  freshAfter?: number | null;
  onAdjustFilters?: () => void;
  onSearchAgain?: () => void;
  /** Seconds the search waits for GGG's rate limit (0 = not waiting) */
  waitSecs?: number;
  /** poe.ninja's price of the price-checked unique (shown when the search is for it) */
  ninjaPrice?: UniquePriceLookup | null;
}

/** Scroll a result card into view and highlight it briefly. `top`: bring it to
 *  the top of the list (below the sticky column header), e.g. when it was just
 *  expanded and its details should be visible too; otherwise scroll as little
 *  as possible. */
export function showResultCard(id: string, top = false) {
  const el = document.getElementById(resultCardId(id));
  if (!el) return;
  const reduce = window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;
  el.scrollIntoView({ block: top ? "start" : "nearest", behavior: reduce ? "auto" : "smooth" });
  el.classList.remove("rc-wrap--flash");
  void el.offsetWidth; // restart the highlight
  el.classList.add("rc-wrap--flash");
  window.setTimeout(() => el.classList.remove("rc-wrap--flash"), 1600);
}

export function TradeResults(props: TradeResultsProps) {
  // Purchases drive the single shared trade webview and the purchase-result event
  // carries no listing id, so only one purchase can be pending at a time: while one
  // is loading, every other row's purchase button is disabled.
  const purchasePending = () => {
    const states = props.purchaseStates;
    if (!states) return false;
    for (const s of states.values()) if (s === 'loading') return true;
    return false;
  };

  const columns = createMemo(() => visibleColumns(props.columns, props.results));
  // Only as many columns as fit on one row (wrapped columns can't be read);
  // the rest are listed under each listing's values
  const columnFit = createColumnFit(() => (resultDensity() === "compact" ? COMPACT_CELL_MIN_PX : CELL_MIN_PX));
  // Item | stats | deal from 560 px, stacked below (listLayout.ts)
  const layout = createListLayout(() => resultDensity() === "compact", () => facts().length, () => columns().length);
  const split = createMemo(() => splitColumns(columns(), columnFit.fit(), props.sort?.key));
  // The item-stat column: DPS or defences. Compact (one line per listing):
  // weapons only the total DPS, side by side with the defences otherwise,
  // one sub-column each (user, Dec 5 2026: the name took the room)
  const facts = createMemo(() => {
    const all = factColumns(props.results, columns());
    if (resultDensity() !== "compact") return all;
    return all.some((f) => f.col.key === "dps") ? all.filter((f) => f.col.key === "dps") : all.filter((f) => !f.col.key.endsWith("dps"));
  });
  const allLabels = createMemo(() => labelsWithin(columns(), columns()));
  const cheapestFirst = () => isCheapestFirst(props.sort);
  /** What the results are sorted by, said above the list (null = the default, cheapest first) */
  const sortNote = createMemo(() => {
    const sort = props.sort;
    if (cheapestFirst() || !sort) return null;
    const all = `across all ${props.total ?? props.results.length} listings`;
    if (sort.key === "price") return `Sorted by price, most expensive first, ${all}`;
    const i = columns().findIndex((c) => sortKeyFor(c) === sort.key);
    // A searched column's label, else the item-stat column's ("EV"), never the raw key ("ev")
    const label = i >= 0 ? allLabels()[i] : facts().find((f) => sortKeyFor(f.col) === sort.key)?.short ?? sort.key;
    return `Sorted by ${label}, ${sort.dir === "desc" ? "highest" : "lowest"} first, ${all}`;
  });
  const beaten = createMemo(() =>
    cheapestFirst() ? findBeaten(props.results, columns(), comparablePrice(props.results, props.priceInBase)) : new Map<string, TradeResultItem>(),
  );
  const mixedCurrencies = createMemo(() => new Set(props.results.map((r) => r.price_currency).filter(Boolean)).size > 1);

  return (
    <div class="trade-results">
      {/* Error Display */}
      <Show when={props.error}>
        <div class="trade-results__error">
          {props.error}
        </div>
      </Show>

      {/* Loading State */}
      <Show when={props.isLoading}>
        <div class="trade-results__loading" role="status">
          <div class="trade-results__spinner"></div>
          <span>
            {(props.waitSecs ?? 0) > 0
              ? `Searching in ${props.waitSecs}s (waiting for GGG's rate limit)...`
              : "Searching..."}
          </span>
        </div>
      </Show>

      {/* What it's worth + what was searched (also above "No results found") */}
      <Show when={!props.isLoading && !props.error && (props.results.length > 0 || props.query)}>
        <PriceSummary
          results={props.results}
          total={props.total ?? props.results.length}
          cheapestFirst={cheapestFirst()}
          isPoe2={props.isPoe2 ?? props.results[0]?.is_poe2 ?? false}
          priceInBase={props.priceInBase}
          query={props.query}
          searchedAt={props.searchedAt}
          freshAfter={props.freshAfter}
          onAdjustFilters={props.onAdjustFilters}
          onSearchAgain={props.onSearchAgain}
          ninjaPrice={props.ninjaPrice}
        />
      </Show>

      {/* Results List */}
      <Show when={!props.isLoading && props.results.length > 0}>
        <div class="rc-list-wrap" data-guide="trade.results">
          <div class="rc-toolbar">
          <Show when={sortNote()}>
            <p class="rc-summary">
              <span class="rc-summary__sort">{sortNote()}</span>
              {/* Back to the default order (Price: cheapest first, 1 search) */}
              <Show when={props.onSort}>
                <button
                  type="button"
                  class="rc-summary__reset"
                  disabled={!!props.sortingKey}
                  onClick={() => props.onSort!(null)}
                >
                  Cheapest first
                </button>
              </Show>
            </p>
          </Show>
          {/* The searched stats that aren't columns (Detailed's sort bar lists them all) */}
          <Show when={resultDensity() !== "detailed" && props.onSort && split().extra.length > 0}>
            <MoreSort
              extra={split().extra}
              allColumns={columns()}
              isPoe2={props.results[0]?.is_poe2}
              onSort={(c) => props.onSort!(c)}
              busy={!!props.sortingKey}
            />
          </Show>
          <DensitySwitch guide="trade.density" />
          </div>
          <div
            ref={(el) => { layout.ref(el); listFitRef(el); }}
            /* One class string: with `class` AND `classList`, a density change
               rewrote `class` and dropped the classList's rc-list--wide */
            class={`trade-results__list rc-list rc-list--${resultDensity()}${layout.wide() ? " rc-list--wide" : ""}${layout.buyIcon(columns().length) ? " rc-list--buy-icon" : ""}${split().extra.length > 0 ? " rc-list--more" : ""}`}
            /* Compact: the item column gives way to this many columns (--rc-stats-want) */
            style={{
              "--rc-total-cols": String(columns().length),
              // Room for Compact's "+N" in the stats' wanted width: only when a stat can fold
              "--rc-more-room": columns().length > 1 ? "calc(30px * var(--text-scale))" : "0px",
            }}
          >
            {/* Detailed: no column header (the cards have no summary row to
                line up with: each card is its detail panel), only the sort */}
            <Show when={resultDensity() === "detailed"}>
              <DetailedSortBar
                columns={columns()}
                facts={facts().map((f) => f.col)}
                sort={props.sort}
                onSort={props.onSort}
                sortingKey={props.sortingKey}
              />
            </Show>
            {/* Otherwise always: with no stat columns it says so (and keeps the Price sort) */}
            <Show when={resultDensity() !== "detailed"}>
            <ResultColumnsHeader
              columns={split().main}
              allColumns={columns()}
              isPoe2={props.results[0]?.is_poe2}
              cellsRef={columnFit.ref}
              sort={props.sort}
              onSort={props.onSort}
              sortingKey={props.sortingKey}
              emptyNote={columns().length === 0}
              onAdjustFilters={props.onAdjustFilters}
              facts={facts()}
            />
            </Show>
            <For each={props.results}>
              {(result) => (
                <TradeResultRow
                  result={result}
                  isExpanded={props.expandedId === result.id}
                  density={resultDensity()}
                  onToggleExpand={props.onToggleExpand}
                  isStarred={props.starredItems.has(result.id)}
                  onToggleStar={props.onToggleStar}
                  onPurchaseClick={props.onPurchaseClick}
                  onRefresh={props.onRefreshListing}
                  purchaseState={props.purchaseStates?.get(result.id) ?? 'idle'}
                  purchaseBlocked={purchasePending() && props.purchaseStates?.get(result.id) !== 'loading'}
                  isTradeAuthed={props.isTradeAuthed}
                  priceInBase={props.priceInBase}
                  columns={columns().length > 0 ? split().main : undefined}
                  extraColumns={split().extra}
                  allColumns={columns()}
                  beatenBy={beaten().get(result.id) ?? null}
                  onShowListing={showResultCard}
                  showEquiv={mixedCurrencies()}
                  facts={facts()}
                  sort={props.sort}
                  onSort={props.onSort}
                  sortingKey={props.sortingKey}
                />
              )}
            </For>
          </div>
        </div>
      </Show>

      {/* Empty State */}
      <Show when={!props.isLoading && !props.error && props.results.length === 0}>
        <div class="trade-results__empty">
          No results found
        </div>
      </Show>
    </div>
  );
}

/**
 * Detailed's sort control (it has no column header to click): "Sort by" a
 * searched stat, an item stat or the price, and the direction. The same
 * re-sort as a header click (every listing of the search, not just the page).
 */
function DetailedSortBar(props: {
  columns: ResultColumn[];
  facts: ResultColumn[];
  sort?: ResultSort;
  onSort?: (col: ResultColumn | null) => void;
  sortingKey?: string | null;
}) {
  const options = createMemo(() => {
    const labels = labelsWithin(props.columns, props.columns);
    return [
      { key: "price", label: "Price", col: null as ResultColumn | null },
      ...props.facts.map((c) => ({ key: sortKeyFor(c), label: c.text, col: c as ResultColumn | null })),
      ...props.columns.map((c, i) => ({ key: sortKeyFor(c), label: labels[i], col: c as ResultColumn | null })),
    ];
  });
  const current = () => props.sort?.key ?? "price";
  const currentCol = () => options().find((o) => o.key === current())?.col ?? null;
  const dirLabel = () => {
    const desc = props.sort?.dir === "desc";
    return current() === "price" ? (desc ? "Most expensive first" : "Cheapest first") : (desc ? "Highest first" : "Lowest first");
  };
  return (
    <Show when={props.onSort}>
      <div class="rc-sortbar" data-guide="trade.columns">
        <label class="rc-sortbar__label" for="rc-sortbar-select">Sort by</label>
        <select
          id="rc-sortbar-select"
          class="tf-input tf-input--select rc-sortbar__select"
          disabled={!!props.sortingKey}
          onChange={(e) => {
            const o = options().find((x) => x.key === e.currentTarget.value);
            if (o) props.onSort!(o.col);
          }}
        >
          <For each={options()}>
            {(o) => <option value={o.key} selected={o.key === current()}>{o.label}</option>}
          </For>
        </select>
        <button
          type="button"
          class="rc-sortbar__dir"
          disabled={!!props.sortingKey}
          aria-label={`${dirLabel()}: click to reverse`}
          data-tip="Click to reverse the order"
          onClick={() => props.onSort!(currentCol())}
        >
          {props.sortingKey ? "Sorting…" : `${props.sort?.dir === "desc" ? "▼" : "▲"} ${dirLabel()}`}
        </button>
      </div>
    </Show>
  );
}

