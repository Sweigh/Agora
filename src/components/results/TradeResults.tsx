/**
 * TradeResults - Container for trade search results with comparison panel and sort controls.
 */

import { Show, For } from "solid-js";
import type { TradeResultItem, ResultsSortMode } from "../../types";
import { TradeResultRow } from "./TradeResultRow";
import { ComparisonPanel } from "./ComparisonPanel";
import { SortBar } from "./SortBar";
import { sortTradeResults } from "../../utils/tradeResultUtils";

interface TradeResultsProps {
  results: TradeResultItem[];
  totalCount: number;
  isLoading?: boolean;
  error?: string | null;
  // Star/comparison
  starredItems: Map<string, TradeResultItem>;
  onToggleStar: (id: string) => void;
  onClearStarred: () => void;
  // Expand/collapse
  expandedId: string | null;
  onToggleExpand: (id: string) => void;
  // Sorting
  sortMode: ResultsSortMode;
  onSortChange: (mode: ResultsSortMode) => void;
  // Purchase
  onPurchaseClick?: (result: TradeResultItem) => void;
  purchaseStates?: Map<string, 'idle' | 'loading' | 'success' | 'error'>;
  isTradeAuthed?: boolean | null;
  // Diagnostics
  onDiagnose?: () => void;
}

export function TradeResults(props: TradeResultsProps) {
  const sortedResults = () => sortTradeResults(props.results, props.sortMode);

  return (
    <div class="trade-results">
      <div class="trade-results__header">
        <span class="trade-results__title">Results</span>
        <Show when={props.totalCount > 0}>
          <span class="trade-results__count">{props.totalCount} total</span>
        </Show>
        <Show when={props.onDiagnose}>
          <button
            class="trade-results__diag-btn"
            onClick={() => props.onDiagnose?.()}
            title="Run DOM diagnostics on trade webview (check console)"
          >
            Diag DOM
          </button>
        </Show>
      </div>

      {/* Comparison Panel */}
      <ComparisonPanel
        starredItems={props.starredItems}
        onRemoveStar={props.onToggleStar}
        onClearAll={props.onClearStarred}
      />

      {/* Sort Controls */}
      <Show when={props.results.length > 0}>
        <SortBar sortMode={props.sortMode} onSortChange={props.onSortChange} />
      </Show>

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
          <For each={sortedResults()}>
            {(result) => (
              <TradeResultRow
                result={result}
                isExpanded={props.expandedId === result.id}
                onToggleExpand={props.onToggleExpand}
                isStarred={props.starredItems.has(result.id)}
                onToggleStar={props.onToggleStar}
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
