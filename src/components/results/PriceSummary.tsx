/**
 * PriceSummary - the answer to "what is this worth?" above the trade results:
 * cheapest listing, typical price of the cheapest few, how many are listed
 * (utils/priceSummary.ts), and what the search filtered on, with a way back to
 * the filters. Made for the quick price check (Ctrl+Shift+D), shown for every
 * search.
 */

import { Show, createMemo, createSignal, onCleanup } from "solid-js";
import type { TradeResultItem } from "../../types";
import {
  FEW_LISTINGS,
  formatSearchAge,
  formatSummaryAmount,
  summarizePrices,
  type Price,
} from "../../utils/priceSummary";
import { getCurrencyAbbrev } from "../../utils/tradeResultUtils";
import { summarizeQuery } from "../../utils/querySummary";

interface PriceSummaryProps {
  results: TradeResultItem[];
  /** Listings the search found (not just the loaded ones) */
  total: number;
  /** The loaded listings are the cheapest ones (the price figures need that) */
  cheapestFirst: boolean;
  isPoe2: boolean;
  /** A price in the game's base unit from live rates; null for the base unit itself or an unknown rate */
  priceInBase?: (amount: number, currency: string) => { value: number; unit: string } | null;
  /** The search's GGG query (SearchResult.query) */
  query?: unknown;
  /** When GGG answered the search (unix seconds) */
  searchedAt?: number | null;
  onAdjustFilters?: () => void;
  /** Run the search again (fresh, no reuse) */
  onSearchAgain?: () => void;
}

/** A reused search older than this says how old it is. A minute: below it the
 *  age would read "just now", which made "Search from just now" + "Search
 *  again" look like a fresh search offering to search again. */
const SHOW_AGE_AFTER_SECS = 60;

export function PriceSummary(props: PriceSummaryProps) {
  const baseCurrency = () => (props.isPoe2 ? "exalted" : "chaos");
  const valueInBase = (amount: number, currency: string): number | null =>
    currency === baseCurrency() ? amount : props.priceInBase?.(amount, currency)?.value ?? null;

  const prices = createMemo(() =>
    props.cheapestFirst && props.results.length > 0 ? summarizePrices(props.results, valueInBase) : null,
  );
  const query = createMemo(() => (props.query ? summarizeQuery(props.query, props.isPoe2) : null));
  const queryDetails = () => {
    const q = query();
    if (!q) return undefined;
    const lines = [
      q.stats.length > 0 ? `${q.stats.length} stat filter${q.stats.length === 1 ? "" : "s"} (see the Filters tab)` : "",
      ...q.others,
    ].filter(Boolean);
    return lines.length > 0 ? lines.join("\n") : undefined;
  };

  // Age of a reused search (quick price check), kept current
  const [now, setNow] = createSignal(Date.now() / 1000);
  const timer = window.setInterval(() => setNow(Date.now() / 1000), 15_000);
  onCleanup(() => window.clearInterval(timer));
  const age = () => {
    const at = props.searchedAt;
    if (!at) return null;
    return now() - at >= SHOW_AGE_AFTER_SECS ? formatSearchAge(at, now()) : null;
  };

  const fmt = (p: Price) => `${formatSummaryAmount(p.amount)} ${getCurrencyAbbrev(p.currency)}`;

  return (
    <section class="price-summary" aria-label="Price summary">
      <Show when={prices()}>
        {(p) => (
          <div class="price-summary__prices">
            <span class="price-summary__stat">
              <span class="price-summary__label">Cheapest</span>
              <strong class="price-summary__value">{fmt(p().cheapest)}</strong>
            </span>
            <Show when={p().typical}>
              {(t) => (
                <span
                  class="price-summary__stat"
                  data-tip={`Median price of the ${p().sample} cheapest listings: what the item usually sells for, less swayed by one low listing than the cheapest price.`}
                >
                  <span class="price-summary__label">Typical</span>
                  <strong class="price-summary__value">{fmt(t())}</strong>
                </span>
              )}
            </Show>
            <span class="price-summary__stat">
              <strong class="price-summary__count">{props.total.toLocaleString()}</strong>
              <span class="price-summary__label">listed</span>
            </span>
            <Show when={props.total < FEW_LISTINGS}>
              <span
                class="price-summary__warn"
                data-tip="With this few listings one seller sets the price. Check how long they have been listed, or loosen the filters for a wider comparison."
              >
                Few listings: a rough guess
              </span>
            </Show>
          </div>
        )}
      </Show>
      <div class="price-summary__query">
        <Show when={query()}>
          {(q) => (
            <span class="price-summary__searched" data-tip={queryDetails()}>
              <span class="price-summary__label">Searched with</span>{" "}
              <span class="price-summary__line">{q().line}</span>
            </span>
          )}
        </Show>
        <Show when={age()}>
          {(a) => (
            <span class="price-summary__age" data-tip="An identical search from the last few minutes was reused (no search spent). The listings and prices shown were fetched just now.">
              Search from {a()}
            </span>
          )}
        </Show>
        <span class="price-summary__actions">
          <Show when={age() && props.onSearchAgain}>
            <button type="button" class="price-summary__btn" onClick={() => props.onSearchAgain?.()}>
              Search again
            </button>
          </Show>
          <Show when={props.onAdjustFilters}>
            <button type="button" class="price-summary__btn" onClick={() => props.onAdjustFilters?.()}>
              Adjust filters
            </button>
          </Show>
        </span>
      </div>
    </section>
  );
}
