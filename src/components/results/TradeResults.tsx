/**
 * TradeResults - Container for trade search results
 */

import { Show, For } from "solid-js";
import type { TradeResultItem } from "../../types";
import { TradeResultRow } from "./TradeResultRow";

interface TradeResultsProps {
  results: TradeResultItem[];
  totalCount: number;
  isLoading?: boolean;
  error?: string | null;
  /** Called when mouse enters an info button (hover to show popup) */
  onInfoMouseEnter?: (result: TradeResultItem, event: MouseEvent) => void;
  /** Called when mouse leaves an info button */
  onInfoMouseLeave?: (result: TradeResultItem, event: MouseEvent) => void;
  /** Called when info button is clicked (pin the popup) */
  onInfoClick?: (result: TradeResultItem, event: MouseEvent) => void;
  /** Called when purchase button is clicked */
  onPurchaseClick?: (result: TradeResultItem) => void;
  /** Per-listing purchase state */
  purchaseStates?: Map<string, 'idle' | 'loading' | 'success' | 'error'>;
  /** Whether the user is authenticated on the PoE trade site */
  isTradeAuthed?: boolean | null;
  /** Temporary: trigger DOM diagnostics on the trade webview */
  onDiagnose?: () => void;
}

export function TradeResults(props: TradeResultsProps) {
  return (
    <div class="trade-results">
      <div class="trade-results__header">
        <span class="trade-results__title">Results</span>
        <Show when={props.totalCount > 0}>
          <span class="trade-results__count">{props.totalCount} total</span>
        </Show>
        <Show when={props.onDiagnose}>
          <button
            class="trade-result-row__purchase-btn"
            style="margin-left: auto; font-size: 9px; padding: 1px 6px;"
            onClick={() => props.onDiagnose!()}
          >
            Diag DOM
          </button>
        </Show>
      </div>

      {/* Error Display */}
      <Show when={props.error}>
        <div class="trade-results__error">
          {props.error}
        </div>
      </Show>

      {/* Loading State */}
      <Show when={props.isLoading}>
        <div class="trade-results__loading">
          <div class="trade-results__spinner"></div>
          <span>Searching...</span>
        </div>
      </Show>

      {/* Results List */}
      <Show when={!props.isLoading && props.results.length > 0}>
        <div class="trade-results__list">
          <For each={props.results}>
            {(result) => (
              <TradeResultRow
                result={result}
                onInfoMouseEnter={props.onInfoMouseEnter}
                onInfoMouseLeave={props.onInfoMouseLeave}
                onInfoClick={props.onInfoClick}
                onPurchaseClick={props.onPurchaseClick}
                purchaseState={props.purchaseStates?.get(result.id) ?? 'idle'}
                isTradeAuthed={props.isTradeAuthed}
              />
            )}
          </For>
        </div>
      </Show>

      {/* Empty State */}
      <Show when={!props.isLoading && !props.error && props.results.length === 0 && props.totalCount === 0}>
        <div class="trade-results__empty">
          No results found
        </div>
      </Show>
    </div>
  );
}
