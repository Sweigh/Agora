/**
 * PriceSummary - the answer to "what is this worth?" above the trade results:
 * cheapest listing, typical price of the cheapest few, how many are listed
 * (utils/priceSummary.ts), and what the search filtered on, with a way back to
 * the filters. Made for the quick price check (Ctrl+Shift+D), shown for every
 * search.
 */

import { Show, createEffect, createMemo, createSignal, onCleanup } from "solid-js";
import type { TradeResultItem, UniquePriceLookup } from "../../types";
import { headline } from "../item/UniquePriceCard";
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
  /** SearchResult.fresh_after: the same search was sent too often, so this is
   *  an earlier answer; a fresh one can be sent from then (unix seconds) */
  freshAfter?: number | null;
  onAdjustFilters?: () => void;
  /** Run the search again (fresh, no reuse) */
  onSearchAgain?: () => void;
  /** poe.ninja's price of the price-checked unique: shown when the search is
   *  for that unique (by name), so a quick check (straight to the results)
   *  doesn't skip it (it's on the Filters tab too) */
  ninjaPrice?: UniquePriceLookup | null;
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
  // Every second while a repeated search waits (its countdown), else every 15 s
  const [tick, setTick] = createSignal(15_000);
  createEffect(() => {
    const ms = tick();
    const id = window.setInterval(() => setNow(Date.now() / 1000), ms);
    onCleanup(() => window.clearInterval(id));
  });
  createEffect(() => setTick(props.freshAfter && props.freshAfter > Date.now() / 1000 ? 1000 : 15_000));
  /** Seconds until a repeated search may be sent again (null: it may) */
  const freshIn = () => {
    const at = props.freshAfter;
    return at && at > now() ? Math.ceil(at - now()) : null;
  };
  const age = () => {
    const at = props.searchedAt;
    if (!at) return null;
    if (props.freshAfter) return formatSearchAge(at, now());
    return now() - at >= SHOW_AGE_AFTER_SECS ? formatSearchAge(at, now()) : null;
  };

  const fmt = (p: Price) => `${formatSummaryAmount(p.amount)} ${getCurrencyAbbrev(p.currency)}`;

  /** poe.ninja's price, when this search is for the price-checked unique */
  const ninja = createMemo(() => {
    const n = props.ninjaPrice;
    const best = n?.best;
    if (!best || (n!.status !== "matched" && n!.status !== "ambiguous")) return null;
    const q = props.query as { name?: unknown } | undefined;
    const name = typeof q?.name === "string" ? q.name : (q?.name as { option?: string } | undefined)?.option;
    if (!name || name.toLowerCase() !== best.name.toLowerCase()) return null;
    const mins = Math.max(0, Math.round((Date.now() / 1000 - n!.fetched_at) / 60));
    const when = mins < 1 ? "just now" : mins < 60 ? `${mins} min ago` : `${Math.round(mins / 60)} h ago`;
    const change = best.change_7d != null ? `, ${best.change_7d > 0 ? "+" : ""}${best.change_7d.toFixed(1)}% in 7 days` : "";
    return {
      text: headline(best, props.isPoe2),
      tip: `poe.ninja's price for ${best.name}${n!.status === "ambiguous" ? " (closest variant)" : ""}: ${best.listings} listed${change}. Updated ${when}. A market average over time, not these listings.`,
    };
  });

  /** The searched item's art: from a listing of the same unique (query name)
   *  or, for a rare, the same base (query type). A search by category alone
   *  gets none: its listings may be other bases. */
  const art = createMemo(() => {
    const q = props.query as { name?: unknown; type?: unknown } | undefined;
    const pick = (v: unknown): string =>
      typeof v === "string" ? v : v && typeof v === "object" && typeof (v as { option?: unknown }).option === "string" ? (v as { option: string }).option : "";
    const name = pick(q?.name).toLowerCase();
    const type = pick(q?.type).toLowerCase();
    if (!name && !type) return null;
    const hit = props.results.find((r) =>
      r.icon && (name ? r.name.toLowerCase() === name : (r.base_type ?? r.type_line).toLowerCase() === type),
    );
    return hit?.icon ? { icon: hit.icon, label: pick(q?.name) || pick(q?.type) } : null;
  });

  return (
    <section class="price-summary" aria-label="Price summary" data-guide="trade.price-summary">
      <Show when={prices() || ninja()}>
          <div class="price-summary__prices">
            <Show when={art()}>
              {(a) => <img class="price-summary__art" src={a().icon} alt={a().label} title={a().label} decoding="async" />}
            </Show>
            <Show when={prices()}>
        {(p) => (
          <>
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
          </>
        )}
            </Show>
            <Show when={ninja()}>
              {(n) => (
                <span class="price-summary__stat price-summary__ninja" data-tip={n().tip}>
                  <span class="price-summary__label">poe.ninja</span>
                  <strong class="price-summary__value">{n().text}</strong>
                </span>
              )}
            </Show>
          </div>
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
            <span
              class="price-summary__age"
              data-tip={props.freshAfter
                ? "The same search was sent several times in a few minutes, so its last answer was reused: the trade site blocks every search for 10 minutes when one request is repeated too often. The listings and prices were fetched again. A search you start may repeat every 30 seconds; one repeated by the quick check key waits longer each time (1, 2, 4, 5 minutes). Changing a filter makes it a new search."
                : "An identical search from the last few minutes was reused (no search spent). The listings and prices shown were fetched just now."}
            >
              Search from {a()}
            </span>
          )}
        </Show>
        <span class="price-summary__actions">
          <Show when={freshIn()}>
            {(secs) => (
              <span class="price-summary__age">
                Fresh search in {secs() >= 60 ? `${Math.floor(secs() / 60)}:${String(secs() % 60).padStart(2, "0")}` : `${secs()} s`}
              </span>
            )}
          </Show>
          <Show when={age() && !freshIn() && props.onSearchAgain}>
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
