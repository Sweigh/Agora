/**
 * TradeResultRow - one trade result as a compact card:
 *   [v *] Name . Base                                  Price
 *         key properties (DPS / defences, Q, iLvl), badges   ~ value in ex / c
 *         T1/T2/T3+ counts, listed age                 [Purchase]
 *         searched stats with this listing's values and tiers
 * Click to expand the full detail.
 */

import { For, Show } from "solid-js";
import type { TradeResultItem } from "../../types";
import { TradeInfluenceChips } from "./TradeInfluenceChips";
import { TradeResultDetail } from "./TradeResultDetail";
import {
  formatAmount,
  formatListedTime,
  formatPrice,
  getCurrencyAbbrev,
  getFrameTypeClass,
  getTierBadgeClass,
  keyFacts,
} from "../../utils/tradeResultUtils";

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
}

function getPurchaseLabel(isAuthed: boolean | null | undefined, purchaseState: string | undefined): string {
  const state = purchaseState ?? 'idle';
  if (state === 'loading') return 'Navigating to H/O...';
  if (state === 'success') return 'Success!';
  if (state === 'error') return 'Failed - Retry';
  if (isAuthed === null) return 'Checking...';
  if (isAuthed === false) return 'Login to Purchase';
  return 'Purchase Now';
}

export function TradeResultRow(props: TradeResultRowProps) {
  const displayName = () => props.result.name || props.result.type_line;
  const purchaseLabel = () => getPurchaseLabel(props.isTradeAuthed, props.purchaseState);

  const handleRowClick = (e: MouseEvent) => {
    // Don't expand when clicking star or purchase buttons
    const target = e.target as HTMLElement;
    if (target.closest('.trade-result-row__star-btn') || target.closest('.trade-result-row__purchase-btn')) {
      return;
    }
    props.onToggleExpand(props.result.id);
  };

  const facts = () => keyFacts(props.result);
  const matched = () => props.result.matched_mods ?? [];
  const equiv = () =>
    props.result.price_amount != null && props.result.price_currency
      ? props.priceInBase?.(props.result.price_amount, props.result.price_currency) ?? null
      : null;
  const showBase = () => !!props.result.name && props.result.type_line !== props.result.name;

  return (
    <div class="rc-wrap">
      {/* Collapsed card: everything needed to compare listings */}
      <div class="rc" classList={{ 'rc--expanded': props.isExpanded }} onClick={handleRowClick}>
        <div class="rc__lead">
          <button
            class="trade-result-row__expand-btn"
            aria-expanded={props.isExpanded}
            aria-label={props.isExpanded ? 'Collapse details' : 'Expand details'}
            title={props.isExpanded ? 'Collapse details' : 'Expand details'}
          >
            {props.isExpanded ? '\u25B2' : '\u25BC'}
          </button>
          <Show when={props.onToggleStar}>
            <button
              class="trade-result-row__star-btn"
              classList={{ 'trade-result-row__star-btn--starred': props.isStarred }}
              onClick={(e) => { e.stopPropagation(); props.onToggleStar!(props.result.id); }}
              aria-pressed={!!props.isStarred}
              aria-label={props.isStarred ? 'Remove from comparison' : 'Add to comparison'}
              title={props.isStarred ? 'Remove from comparison' : 'Add to comparison'}
            >
              {props.isStarred ? '\u2605' : '\u2606'}
            </button>
          </Show>
        </div>

        <div class="rc__body">
          <div class="rc__title">
            <span class={`rc__name ${getFrameTypeClass(props.result.frame_type)}`} title={displayName()}>{displayName()}</span>
            <Show when={showBase()}><span class="rc__base">{props.result.type_line}</span></Show>
          </div>

          <div class="rc__facts">
            <For each={facts()}>
              {(f) => (
                <span class="rc__fact" title={f.title}>
                  <span class="rc__fact-label">{f.label}</span> {f.value}
                </span>
              )}
            </For>
            <TradeInfluenceChips item={props.result} />
          </div>

          <div class="rc__tiers">
            <Show when={(props.result.tier_t1_count ?? 0) > 0}>
              <span class="tier-number-badge tier-number-badge--t1" title="Affixes at tier 1">T1 ×{props.result.tier_t1_count}</span>
            </Show>
            <Show when={(props.result.tier_t2_count ?? 0) > 0}>
              <span class="tier-number-badge tier-number-badge--t2" title="Affixes at tier 2">T2 ×{props.result.tier_t2_count}</span>
            </Show>
            <Show when={(props.result.tier_t3plus_count ?? 0) > 0}>
              <span class="tier-number-badge tier-number-badge--t3plus" title="Affixes at tier 3 or lower">T3+ ×{props.result.tier_t3plus_count}</span>
            </Show>
            <span class="rc__age" title={`Listed ${props.result.listed_time}`}>{formatListedTime(props.result.listed_time)}</span>
          </div>

          {/* The searched stats, with this listing's values and tiers */}
          <Show when={matched().length > 0}>
            <ul class="rc__matched" aria-label="Searched stats on this listing">
              <For each={matched()}>
                {(m) => (
                  <li class="rc__match" classList={{ [`rc__match--${m.kind}`]: true }}>
                    <Show when={m.tier}>
                      <span class={`tier-badge ${getTierBadgeClass(m.tier)}`}>{m.tier}</span>
                    </Show>
                    <span class="rc__match-text">{m.text}</span>
                  </li>
                )}
              </For>
            </ul>
          </Show>
        </div>

        <div class="rc__price-col">
          <Show
            when={props.result.price_amount !== null}
            fallback={<span class="trade-result-row__price--none">No price</span>}
          >
            <div class="rc__price">
              <span class="rc__price-amount">{formatPrice(props.result.price_amount!)}</span>
              <span class="rc__price-currency">{getCurrencyAbbrev(props.result.price_currency!)}</span>
            </div>
            <Show when={equiv()}>
              {(e) => <div class="rc__equiv" title="Value in one currency, from Agora's live rates">≈ {formatAmount(e().value)} {e().unit}</div>}
            </Show>
          </Show>
          <Show when={props.onPurchaseClick}>
            <button
              class="trade-result-row__purchase-btn"
              classList={{
                'trade-result-row__purchase-btn--loading': props.purchaseState === 'loading',
                'trade-result-row__purchase-btn--success': props.purchaseState === 'success',
                'trade-result-row__purchase-btn--error': props.purchaseState === 'error',
                'trade-result-row__purchase-btn--login': props.isTradeAuthed === false && props.purchaseState !== 'loading',
                'trade-result-row__purchase-btn--checking': props.isTradeAuthed === null && props.purchaseState !== 'loading',
              }}
              onClick={(e) => {
                e.stopPropagation();
                if (props.purchaseState !== 'loading' && !props.purchaseBlocked && props.isTradeAuthed !== null) {
                  props.onPurchaseClick!(props.result);
                }
              }}
              disabled={props.purchaseState === 'loading' || props.purchaseBlocked || props.isTradeAuthed === null}
            >
              {purchaseLabel()}
            </button>
          </Show>
        </div>
      </div>

      {/* Expanded detail view */}
      <Show when={props.isExpanded}>
        <TradeResultDetail item={props.result} />
      </Show>
    </div>
  );
}
