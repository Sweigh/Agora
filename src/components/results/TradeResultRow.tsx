/**
 * TradeResultRow - Single trade result with badges, star, expand/collapse, and purchase.
 * Layout: [Chevron] [Star] [Name] [Tiers] [Badges] [Price] [Purchase]
 */

import { Show } from "solid-js";
import type { TradeResultItem } from "../../types";
import { TradeInfluenceChips } from "./TradeInfluenceChips";
import { TradeResultDetail } from "./TradeResultDetail";
import {
  formatPrice,
  getCurrencyAbbrev,
  getFrameTypeClass,
} from "../../utils/tradeResultUtils";

interface TradeResultRowProps {
  result: TradeResultItem;
  isExpanded: boolean;
  onToggleExpand: (id: string) => void;
  isStarred: boolean;
  onToggleStar: (id: string) => void;
  onPurchaseClick?: (result: TradeResultItem) => void;
  purchaseState?: 'idle' | 'loading' | 'success' | 'error';
  /** True while a purchase for ANOTHER listing is pending (single shared trade webview) */
  purchaseBlocked?: boolean;
  isTradeAuthed?: boolean | null;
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

  return (
    <div class="trade-result-row-wrapper">
      {/* Collapsed row - always visible */}
      <div
        class="trade-result-row"
        classList={{ 'trade-result-row--expanded': props.isExpanded }}
        onClick={handleRowClick}
      >
        {/* Expand chevron (far left) */}
        <button
          class="trade-result-row__expand-btn"
          title={props.isExpanded ? 'Collapse details' : 'Expand details'}
        >
          {props.isExpanded ? '\u25B2' : '\u25BC'}
        </button>

        {/* Star button */}
        <button
          class="trade-result-row__star-btn"
          classList={{ 'trade-result-row__star-btn--starred': props.isStarred }}
          onClick={(e) => {
            e.stopPropagation();
            props.onToggleStar(props.result.id);
          }}
          title={props.isStarred ? 'Remove from comparison' : 'Add to comparison'}
        >
          {props.isStarred ? '\u2605' : '\u2606'}
        </button>

        {/* Item name (bold, rarity-colored) */}
        <span class={`trade-result-row__name ${getFrameTypeClass(props.result.frame_type)}`} title={displayName()}>
          {displayName()}
        </span>

        {/* Tier count badges — fixed 3-slot grid so T1/T2/T3+ align vertically */}
        <span class="trade-result-row__tiers">
          <Show when={(props.result.tier_t1_count ?? 0) > 0} fallback={<span></span>}>
            <span class="tier-number-badge tier-number-badge--t1">
              T1: {props.result.tier_t1_count}
            </span>
          </Show>
          <Show when={(props.result.tier_t2_count ?? 0) > 0} fallback={<span></span>}>
            <span class="tier-number-badge tier-number-badge--t2">
              T2: {props.result.tier_t2_count}
            </span>
          </Show>
          <Show when={(props.result.tier_t3plus_count ?? 0) > 0} fallback={<span></span>}>
            <span class="tier-number-badge tier-number-badge--t3plus">
              T3+: {props.result.tier_t3plus_count}
            </span>
          </Show>
        </span>

        {/* Influence/status badges */}
        <span class="trade-result-row__badges">
          <TradeInfluenceChips item={props.result} />
        </span>

        {/* Price */}
        <span class="trade-result-row__price">
          <Show
            when={props.result.price_amount !== null}
            fallback={<span class="trade-result-row__price--none">No price</span>}
          >
            <span class="trade-result-row__price-amount">
              {formatPrice(props.result.price_amount!)}
            </span>
            <span class="trade-result-row__price-currency">
              {getCurrencyAbbrev(props.result.price_currency!)}
            </span>
          </Show>
        </span>

        {/* Purchase button */}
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

      {/* Expanded detail view */}
      <Show when={props.isExpanded}>
        <TradeResultDetail item={props.result} />
      </Show>
    </div>
  );
}
