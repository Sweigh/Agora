/**
 * TradeResultRow - Single trade result item with price display
 * Supports hover-to-show and click-to-pin for item popup
 * Includes auth-aware "Purchase Now" button for direct hideout travel
 */

import { Show } from "solid-js";
import type { TradeResultItem } from "../../types";

interface TradeResultRowProps {
  result: TradeResultItem;
  /** Called when mouse enters the info button (hover to show popup) */
  onInfoMouseEnter?: (result: TradeResultItem, event: MouseEvent) => void;
  /** Called when mouse leaves the info button */
  onInfoMouseLeave?: (result: TradeResultItem, event: MouseEvent) => void;
  /** Called when info button is clicked (pin the popup) */
  onInfoClick?: (result: TradeResultItem, event: MouseEvent) => void;
  /** Called when purchase button is clicked */
  onPurchaseClick?: (result: TradeResultItem) => void;
  /** Per-listing purchase state */
  purchaseState?: 'idle' | 'loading' | 'success' | 'error';
  /** Whether the user is authenticated on the PoE trade site (null = checking) */
  isTradeAuthed?: boolean | null;
}

/** Format price for display */
function formatPrice(price: number): string {
  if (price >= 1000) return `${(price / 1000).toFixed(1)}k`;
  if (price >= 100) return price.toFixed(0);
  if (price >= 10) return price.toFixed(1);
  return price.toFixed(2);
}

/** Get currency abbreviation */
function getCurrencyAbbrev(currency: string): string {
  const abbrevs: Record<string, string> = {
    'chaos': 'c',
    'divine': 'div',
    'exalted': 'ex',
    'mirror': 'mir',
    'vaal': 'vaal',
    'alchemy': 'alch',
    'regal': 'regal',
    'annulment': 'ann',
    'chance': 'chance',
  };
  return abbrevs[currency.toLowerCase()] || currency.slice(0, 4);
}

/** Get frame type class for item name coloring */
function getFrameTypeClass(frameType: number): string {
  switch (frameType) {
    case 3: return 'trade-result-row__name--unique';
    case 2: return 'trade-result-row__name--rare';
    case 1: return 'trade-result-row__name--magic';
    default: return 'trade-result-row__name--normal';
  }
}

/** Get purchase button label text based on auth + purchase state */
function getPurchaseLabel(isAuthed: boolean | null | undefined, purchaseState: string | undefined): string {
  const state = purchaseState ?? 'idle';

  if (state === 'loading') return 'Navigating to H/O...';
  if (state === 'success') return 'Success!';
  if (state === 'error') return 'Failed - Retry';

  // Idle state: depends on auth
  if (isAuthed === null) return 'Checking...';
  if (isAuthed === false) return 'Login to Purchase';
  return 'Purchase Now';
}

export function TradeResultRow(props: TradeResultRowProps) {
  const displayName = () => props.result.name || props.result.type_line;

  const purchaseLabel = () => getPurchaseLabel(props.isTradeAuthed, props.purchaseState);

  return (
    <div class="trade-result-row">
      <span class={`trade-result-row__name ${getFrameTypeClass(props.result.frame_type)}`}>
        {displayName()}
      </span>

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

      <Show when={props.onInfoMouseEnter || props.onInfoClick}>
        <button
          class="trade-result-row__details-btn"
          onMouseEnter={(e) => props.onInfoMouseEnter?.(props.result, e)}
          onMouseLeave={(e) => props.onInfoMouseLeave?.(props.result, e)}
          onClick={(e) => {
            e.stopPropagation();
            props.onInfoClick?.(props.result, e);
          }}
          title="Hover for details, click to pin"
        >
          i
        </button>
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
            if (props.purchaseState !== 'loading' && props.isTradeAuthed !== null) {
              props.onPurchaseClick!(props.result);
            }
          }}
          disabled={props.purchaseState === 'loading' || props.isTradeAuthed === null}
        >
          {purchaseLabel()}
        </button>
      </Show>
    </div>
  );
}
