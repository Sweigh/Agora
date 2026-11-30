/**
 * TradeResults - Container for trade search results with comparison panel.
 */

import { Show, For } from "solid-js";
import type { TradeResultItem } from "../../types";
import { TradeResultRow } from "./TradeResultRow";
import { ComparisonPanel } from "./ComparisonPanel";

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
  purchaseStates?: Map<string, 'idle' | 'loading' | 'success' | 'error'>;
  isTradeAuthed?: boolean | null;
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

  return (
    <div class="trade-results">
      {/* Comparison Panel */}
      <ComparisonPanel
        starredItems={props.starredItems}
        onRemoveStar={props.onToggleStar}
        onClearAll={props.onClearStarred}
      />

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
          {/* Column headers */}
          <div class="trade-results__header-row">
            <span></span>
            <span></span>
            <span>Name</span>
            <span>Tiers</span>
            <span>Badges</span>
            <span style="text-align: right">Price</span>
            <span></span>
          </div>
          <For each={props.results}>
            {(result) => (
              <TradeResultRow
                result={result}
                isExpanded={props.expandedId === result.id}
                onToggleExpand={props.onToggleExpand}
                isStarred={props.starredItems.has(result.id)}
                onToggleStar={props.onToggleStar}
                onPurchaseClick={props.onPurchaseClick}
                purchaseState={props.purchaseStates?.get(result.id) ?? 'idle'}
                purchaseBlocked={purchasePending() && props.purchaseStates?.get(result.id) !== 'loading'}
                isTradeAuthed={props.isTradeAuthed}
              />
            )}
          </For>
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
