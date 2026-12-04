/**
 * TradeResultRow - one trade result as a compact card, built for comparison:
 *
 *   [v *] Name  Base                 | 22%   37%   31%  (one cell per column) |  1.00 div
 *         EV 180 · chips · beaten · 75d                                       |  [Buy]
 *
 * - Cells: the listing's value for each column (what the search filtered on),
 *   aligned with the list's header (ResultColumnsHeader). Without columns
 *   (e.g. a live feed mixing searches) the searched lines are listed as text.
 * - Only what differs between listings is shown: status chips every loaded
 *   listing has are said once above the list (hiddenChips), and "≈ value" only
 *   when the list mixes currencies.
 * - Tiers, roll ranges, item level and the full mod list are in the expanded view
 *   (always open in the Detailed density; see utils/resultDensity.ts).
 * - Buttons (↻, Purchase) sit in their own column left of the price, not in a
 *   row of their own under it (Dec 3 2026).
 * - Availability (utils/listingStatus): ↻ re-checks the listing; a listing found
 *   gone (re-check or purchase attempt) is crossed out, a repriced one shows
 *   its old price.
 * Click to expand.
 */

import { For, Show } from "solid-js";
import type { JSX } from "solid-js";
import type { ResultColumn, TradeResultItem } from "../../types";
import { TradeResultDetail } from "./TradeResultDetail";
import { PurchaseButton } from "./PurchaseButton";
import { listingStatus } from "../../utils/listingStatus";
import type { ResultDensity } from "../../utils/resultDensity";
import {
  formatAmount,
  formatPrice,
  getCurrencyAbbrev,
  getFrameTypeClass,
  itemFrame,
} from "../../utils/tradeResultUtils";
import {
  cardFacts,
  cellFor,
  formatAge,
  isStaleListing,
  itemNumbers,
  categoryTag,
  filledLabel,
  labelsWithin,
  listedTitle,
  statusChips,
} from "../../utils/resultColumns";

interface TradeResultRowProps {
  result: TradeResultItem;
  isExpanded: boolean;
  onToggleExpand: (id: string) => void;
  /** Comparison star; omitted where there's no comparison panel (live feed) */
  isStarred?: boolean;
  onToggleStar?: (id: string) => void;
  onPurchaseClick?: (result: TradeResultItem) => void;
  purchaseState?: 'idle' | 'loading' | 'success' | 'error';
  /** True while a purchase for ANOTHER listing is pending (single shared trade webview) */
  purchaseBlocked?: boolean;
  isTradeAuthed?: boolean | null;
  /** Price in the game's base unit (PoE2 ex, PoE1 c) from live rates, or null */
  priceInBase?: (amount: number, currency: string) => { value: number; unit: string } | null;
  /** The list's columns (visible ones); undefined = no column layout */
  columns?: ResultColumn[];
  /** Searched stats that don't fit as columns: listed under the values as filled-in text */
  extraColumns?: ResultColumn[];
  /** Every searched column (labels are unique across all of them) */
  allColumns?: ResultColumn[];
  /** Status chip keys every loaded listing has (shown once above the list) */
  hiddenChips?: Set<string>;
  /** A listing that costs the same or less and is at least as good on every column */
  beatenBy?: TradeResultItem | null;
  /** Scroll to / highlight another listing (the "beaten by" link) */
  onShowListing?: (id: string) => void;
  /** Show "≈ value in base unit" (only useful when the list mixes currencies); default true */
  showEquiv?: boolean;
  /** Re-check whether the listing is still listed (↻); omitted = no button */
  onRefresh?: (result: TradeResultItem) => void;
  /** Detail level of the list (default relaxed); detailed = the mod list always open */
  density?: ResultDensity;
  /** Shown first on the card's meta line (Live feed, Compact: the search's name,
   *  age and deal badge, which otherwise sit on a line above the card) */
  metaLead?: JSX.Element;
}

const clockTime = (ms: number) => new Date(ms).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });

/** DOM id of a result card (the "beaten by" link scrolls to it) */
export const resultCardId = (id: string) => `rc-${id}`;

export function TradeResultRow(props: TradeResultRowProps) {
  const displayName = () => props.result.name || props.result.type_line;

  const detailed = () => props.density === "detailed";
  const compact = () => props.density === "compact";

  const handleRowClick = (e: MouseEvent) => {
    if (detailed()) return; // every listing's details are open already
    // Buttons inside the card do their own thing
    const target = e.target as HTMLElement;
    if (
      target.closest('.trade-result-row__star-btn') ||
      target.closest('.trade-result-row__purchase-btn') ||
      target.closest('.rc__beaten') ||
      target.closest('.rc__refresh') ||
      target.closest('.rc__actions')
    ) {
      return;
    }
    props.onToggleExpand(props.result.id);
  };

  const hasColumns = () => (props.columns?.length ?? 0) > 0;
  const nums = () => itemNumbers(props.result);
  const cells = () => {
    const cols = props.columns ?? [];
    const labels = labelsWithin(cols, props.allColumns);
    return cols.map((c, i) => ({ label: labels[i], tag: categoryTag(c, props.result.is_poe2), cell: cellFor(props.result, c, nums()) }));
  };
  /** The stats that aren't columns, as "+40% Fire Res" (only those the listing has) */
  const extras = () => {
    const cols = props.extraColumns ?? [];
    const labels = labelsWithin(cols, props.allColumns);
    return cols
      .map((c, i) => ({ cell: cellFor(props.result, c, nums()), label: labels[i], tag: categoryTag(c, props.result.is_poe2) }))
      .filter((x) => x.cell.value != null)
      .map((x) => ({ ...x, pieces: filledLabel(x.label, x.cell) }));
  };
  const facts = () => cardFacts(props.result, props.columns);
  const chips = () => statusChips(props.result).filter((c) => !props.hiddenChips?.has(c.key));
  const matched = () => props.result.matched_mods ?? [];
  const equiv = () =>
    props.showEquiv !== false && props.result.price_amount != null && props.result.price_currency
      ? props.priceInBase?.(props.result.price_amount, props.result.price_currency) ?? null
      : null;
  const showBase = () => !!props.result.name && props.result.type_line !== props.result.name;
  const status = () => listingStatus(props.result.id);
  const gone = () => status()?.state === "gone";
  const checking = () => status()?.state === "checking";
  /** "was 5 ex" when a re-check found another price */
  const wasPrice = () => {
    const w = status()?.was;
    if (!w || gone()) return null;
    return w.amount != null && w.currency ? `${formatPrice(w.amount)} ${getCurrencyAbbrev(w.currency)}` : "no price";
  };
  /** Compact hides the "≈" and "was" lines: the price's tooltip says them */
  const priceTip = () => {
    const parts: string[] = [];
    const e = equiv();
    if (e) parts.push(`≈ ${formatAmount(e.value)} ${e.unit}`);
    const w = wasPrice();
    if (w) parts.push(`was ${w}`);
    return parts.length > 0 ? parts.join("\n") : undefined;
  };
  const beatenPrice = () => {
    const b = props.beatenBy;
    return b && b.price_amount != null && b.price_currency ? `${formatPrice(b.price_amount)} ${getCurrencyAbbrev(b.price_currency)}` : "";
  };

  return (
    <div class="rc-wrap" id={resultCardId(props.result.id)}>
      <div
        class="rc"
        classList={{ 'rc--expanded': props.isExpanded && !detailed(), 'rc--gone': gone(), 'rc--static': detailed() }}
        onClick={handleRowClick}
      >
        <div class="rc__lead">
          <Show when={!detailed()}>
            <button
              class="trade-result-row__expand-btn"
              aria-expanded={props.isExpanded}
              aria-label={props.isExpanded ? 'Collapse details' : 'Expand details'}
              data-tip={props.isExpanded ? 'Collapse details' : 'Expand details'}
            >
              {props.isExpanded ? '▲' : '▼'}
            </button>
          </Show>
          <Show when={props.onToggleStar}>
            <button
              class="trade-result-row__star-btn"
              classList={{ 'trade-result-row__star-btn--starred': props.isStarred }}
              onClick={(e) => { e.stopPropagation(); props.onToggleStar!(props.result.id); }}
              aria-pressed={!!props.isStarred}
              aria-label={props.isStarred ? 'Remove from comparison' : 'Add to comparison'}
              data-tip={props.isStarred ? 'Remove from comparison' : 'Add to comparison'}
            >
              {props.isStarred ? '★' : '☆'}
            </button>
          </Show>
        </div>

        <div class="rc__body" classList={{ 'rc__body--cols': hasColumns() }}>
          <div class="rc__id">
            <div class="rc__title">
              {/* Compact hides the base type: the name's tooltip has it */}
              <Show
                when={compact() && showBase()}
                fallback={<span class={`rc__name ${getFrameTypeClass(itemFrame(props.result))}`} data-tip-overflow data-tip={displayName()}>{displayName()}</span>}
              >
                <span class={`rc__name ${getFrameTypeClass(itemFrame(props.result))}`} data-tip={`${displayName()}\n${props.result.type_line}`}>{displayName()}</span>
              </Show>
              <Show when={showBase()}><span class="rc__base" data-tip-overflow data-tip={props.result.type_line}>{props.result.type_line}</span></Show>
            </div>
            <div class="rc__meta">
              {props.metaLead}
              <For each={facts()}>
                {(f) => (
                  <span class="rc__fact" data-tip={f.title}>
                    <span class="rc__fact-label">{f.label}</span> {f.display}
                  </span>
                )}
              </For>
              <For each={chips()}>
                {(c) => <span class={`influence-chip ${c.cls}`} data-tip={c.title}>{c.label}</span>}
              </For>
              <Show when={props.beatenBy}>
                {(b) => (
                  <button
                    class="rc__beaten"
                    onClick={(e) => { e.stopPropagation(); props.onShowListing?.(b().id); }}
                    data-tip={`${b().name || b().type_line} (${beatenPrice()}) costs the same or less and is at least as good on every searched column and on the defences / DPS shown on the cards. Unsearched mods aren't compared. Click to show it.`}
                  >
                    Beaten by {b().name || b().type_line}
                  </button>
                )}
              </Show>
              <Show when={status()}>
                {(st) => (
                  <Show
                    when={st().state === "gone"}
                    fallback={
                      <Show when={st().state === "available" || st().state === "error"}>
                        <span
                          class="rc__check"
                          classList={{ "rc__check--error": st().state === "error" }}
                          data-tip={st().state === "error"
                            ? `Couldn't check this listing: ${st().message ?? "unknown error"}`
                            : `Agora checked this listing at ${new Date(st().at).toLocaleTimeString()} and it was still for sale. The age on the right is when it was listed.`}
                        >
                          <Show
                            when={st().state === "error"}
                            fallback={<>
                              <span class="rc__check-long">✓ Still available · checked {clockTime(st().at)}</span>
                              <span class="rc__check-short">✓ {clockTime(st().at)}</span>
                            </>}
                          >
                            Couldn't check
                          </Show>
                        </span>
                      </Show>
                    }
                  >
                    <span
                      class="rc__gone"
                      data-tip={st().via === "purchase"
                        ? `Found gone when buying, at ${new Date(st().at).toLocaleTimeString()}: sold or taken down`
                        : `Gone when checked at ${new Date(st().at).toLocaleTimeString()}: sold or taken down`}
                    >
                      No longer listed
                    </span>
                  </Show>
                )}
              </Show>
              <span
                class="rc__age"
                classList={{ 'rc__age--stale': isStaleListing(props.result.listed_time) }}
                data-tip={listedTitle(props.result.listed_time)}
              >
                {formatAge(props.result.listed_time)}
              </span>
            </div>
          </div>

          <Show
            when={hasColumns()}
            fallback={
              <Show when={matched().length > 0}>
                <div class="rc__matched-text" aria-label="Searched stats on this listing">
                  <For each={matched()}>
                    {(m, i) => <><Show when={i() > 0}><span class="rc__sep" aria-hidden="true"> · </span></Show><span data-tip={m.tier || undefined}>{m.text}</span></>}
                  </For>
                </div>
              </Show>
            }
          >
            <div class="rc__values">
            <div class="rc__cells" style={{ "--rc-ncols": String(cells().length) }}>
              <For each={cells()}>
                {({ label, tag, cell }) => (
                  <div
                    class="rc__cell"
                    classList={{ 'rc__cell--none': cell.value == null, 'rc__cell--multi': cell.multi }}
                    data-tip={cell.title}
                  >
                    <span class="rc-sr">{tag ? `${tag} ` : ""}{label}: </span>
                    {cell.display}
                    <Show when={cell.multi}><span class="rc__cell-mark" aria-hidden="true">Σ</span></Show>
                  </div>
                )}
              </For>
            </div>
            <Show when={extras().length > 0}>
              <div class="rc__extras" aria-label="Other searched stats on this listing">
                <For each={extras()}>
                  {(x) => (
                    <span class="rc__extra" data-tip={x.cell.title}>
                      <For each={x.pieces}>
                        {(piece, i) => (i() % 2 === 1 ? <strong>{piece}</strong> : piece)}
                      </For>
                      <Show when={x.tag}>{(t) => <span class="rc-tag">{t()}</span>}</Show>
                    </span>
                  )}
                </For>
              </div>
            </Show>
            </div>
          </Show>
        </div>

        <div class="rc__price-col">
          <Show
            when={props.result.price_amount !== null}
            fallback={<span class="trade-result-row__price--none">No price</span>}
          >
            <div class="rc__price" data-tip={priceTip()}>
              <span class="rc__price-amount">{formatPrice(props.result.price_amount!)}</span>
              <span class="rc__price-currency">{getCurrencyAbbrev(props.result.price_currency!)}</span>
            </div>
            <Show when={wasPrice()}>
              {(w) => <div class="rc__was" data-tip="The seller changed the price since the listing was loaded">was {w()}</div>}
            </Show>
            <Show when={equiv()}>
              {(e) => <div class="rc__equiv" data-tip="Value in one currency, from Agora's live rates">≈ {formatAmount(e().value)} {e().unit}</div>}
            </Show>
          </Show>
        </div>

        <Show when={props.onPurchaseClick || props.onRefresh}>
          <div class="rc__actions">
          <Show when={props.onRefresh}>
            <button
              class="rc__refresh"
              classList={{ 'rc__refresh--busy': checking() }}
              disabled={checking()}
              aria-label={checking() ? "Checking if this listing is still listed" : "Check if this listing is still listed"}
              title={checking() ? "Checking…" : "Check if it's still listed (and its current price)"}
              onClick={(e) => { e.stopPropagation(); if (!checking()) props.onRefresh!(props.result); }}
            >
              <span aria-hidden="true">↻</span>
            </button>
          </Show>
          <Show when={props.onPurchaseClick}>
            <PurchaseButton
              result={props.result}
              onPurchase={props.onPurchaseClick!}
              state={props.purchaseState}
              blocked={props.purchaseBlocked}
              isTradeAuthed={props.isTradeAuthed}
            />
          </Show>
          </div>
        </Show>
      </div>

      {/* Expanded detail view (always open in the Detailed density) */}
      <Show when={props.isExpanded || detailed()}>
        <TradeResultDetail item={props.result} columns={props.columns} />
      </Show>
    </div>
  );
}
