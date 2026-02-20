/**
 * TradeView - Main view for item price checking and trade search
 * Displays item header, stats, mods, pseudo-mods, and trade results
 */

import { Show } from "solid-js";
import type { ItemData, TradeResultItem, LeagueResult, ModHighlightTierType, PseudoModFilters, StatFilters } from "../../types";
import type { PseudoField } from "../../context";
import { ItemHeader } from "../item";
import { ModList, PseudoModList } from "../mods";
import { TradeResults } from "../results";

interface TradeViewProps {
  // Item data
  item: ItemData | null;

  // Mod state
  enabledMods: Set<number>;
  modAdjustments: Map<number, { min?: number; max?: number }>;
  modTiers: Map<number, ModHighlightTierType>;

  // Pseudo-mod state
  pseudoFilters: PseudoModFilters;

  // Stat filter state
  statFilters: StatFilters;

  // Trade state
  leagues: LeagueResult[];
  selectedLeague: string;
  isSearching: boolean;
  searchError: string | null;
  tradeResults: TradeResultItem[];
  totalResults: number;

  // Callbacks
  onToggleMod: (index: number) => void;
  onToggleAllMods: () => void;
  onUpdateAdjustment: (index: number, field: 'min' | 'max', value: string) => void;
  onCycleTier: (index: number) => void;
  onTogglePseudoFilter: (field: PseudoField) => void;
  onUpdatePseudoMin: (field: PseudoField, value: string) => void;
  onUpdatePseudoMax: (field: PseudoField, value: string) => void;
  onToggleStatFilter: (field: keyof StatFilters) => void;
  onUpdateStatMin: (field: keyof StatFilters, value: string) => void;
  onUpdateStatMax: (field: keyof StatFilters, value: string) => void;
  // Search toggles (Category, Base Type, Rarity)
  searchToggles: { include_category: boolean; include_base_type: boolean; include_rarity: boolean };
  onToggleSearchOption: (field: 'include_category' | 'include_base_type' | 'include_rarity') => void;
  onLeagueChange: (league: string) => void;
  onSearch: () => void;
  // Pagination props
  hasSearched: boolean;
  onOpenBrowser: () => void;
  loadedCount: number;
  searchInfo: { queryId: string; total: number } | null;
  allResultIds: string[];
  isLoadingMore: boolean;
  onLoadMore: (count?: number) => void;
  // Item popup callbacks
  onInfoMouseEnter?: (result: TradeResultItem, event: MouseEvent) => void;
  onInfoMouseLeave?: (result: TradeResultItem, event: MouseEvent) => void;
  onInfoClick?: (result: TradeResultItem, event: MouseEvent) => void;
}

export function TradeView(props: TradeViewProps) {
  // Tier highlighting is only shown in mapcheck view and Mods tab, not on Trade tab
  const showTierHighlight = () => false;

  const hasPseudoStats = () => {
    if (!props.item || !props.item.pseudo_stats) return false;
    return props.item.pseudo_stats.total_life > 0 ||
           props.item.pseudo_stats.total_resistance > 0 ||
           props.item.pseudo_stats.total_energy_shield > 0;
  };

  const shouldShowPseudoMods = () => {
    return hasPseudoStats() &&
           props.item &&
           !props.item.flag.unique &&
           !props.item.flag.jewel &&
           !props.item.flag.waystones &&
           !props.item.flag.map;
  };

  return (
    <div class="trade-view">
      {/* Empty State */}
      <Show when={!props.item}>
        <div class="trade-view__empty">
          <p class="trade-view__empty-title">No item loaded</p>
          <p class="trade-view__empty-hint">Press CTRL+D in PoE to lookup an item</p>
          <p class="trade-view__empty-hint">Press CTRL+X for map/waystone check</p>
        </div>
      </Show>

      {/* Item Content */}
      <Show when={props.item}>
        {(item) => (
          <>
            {/* Item Header */}
            <ItemHeader
              item={item()}
              statFilters={props.statFilters}
              onToggleStatFilter={props.onToggleStatFilter}
              onUpdateStatMin={props.onUpdateStatMin}
              onUpdateStatMax={props.onUpdateStatMax}
            />

            {/* Search Toggles (Category, Base Type, Rarity) */}
            <div class="search-toggles">
              <Show when={item().item_class}>
                <label class="search-toggle">
                  <input
                    type="checkbox"
                    checked={props.searchToggles.include_category}
                    onChange={() => props.onToggleSearchOption('include_category')}
                  />
                  <span class="search-toggle__label">Category</span>
                  <span class="search-toggle__value">{item().item_class}</span>
                </label>
              </Show>

              <Show when={!item().flag.unique && item().type_line}>
                <label class="search-toggle">
                  <input
                    type="checkbox"
                    checked={props.searchToggles.include_base_type}
                    onChange={() => props.onToggleSearchOption('include_base_type')}
                  />
                  <span class="search-toggle__label">Base</span>
                  <span class="search-toggle__value">{item().type_line}</span>
                </label>
              </Show>

              <Show when={!item().flag.unique && item().rarity !== 'Unique'}>
                <label class="search-toggle">
                  <input
                    type="checkbox"
                    checked={props.searchToggles.include_rarity}
                    onChange={() => props.onToggleSearchOption('include_rarity')}
                  />
                  <span class="search-toggle__label">Rarity</span>
                  <span class="search-toggle__value">{item().rarity}</span>
                </label>
              </Show>
            </div>

            {/* Mod List */}
            <Show when={item().all_mods.length > 0}>
              <ModList
                mods={item().all_mods}
                enabledMods={props.enabledMods}
                modAdjustments={props.modAdjustments}
                modTiers={props.modTiers}
                showTierHighlight={showTierHighlight()}
                onToggleMod={props.onToggleMod}
                onToggleAllMods={props.onToggleAllMods}
                onUpdateAdjustment={props.onUpdateAdjustment}
                onCycleTier={props.onCycleTier}
              />
            </Show>

            {/* Pseudo-Mods */}
            <Show when={shouldShowPseudoMods() && item().pseudo_stats}>
              <PseudoModList
                pseudoStats={item().pseudo_stats!}
                filters={props.pseudoFilters}
                onToggleFilter={props.onTogglePseudoFilter}
                onUpdateMin={props.onUpdatePseudoMin}
                onUpdateMax={props.onUpdatePseudoMax}
              />
            </Show>

            {/* Trade Results - show when searching, has results, has error, or search completed with no results */}
            <Show when={props.tradeResults.length > 0 || props.isSearching || props.searchError || props.hasSearched}>
              <TradeResults
                results={props.tradeResults}
                totalCount={props.totalResults}
                isLoading={props.isSearching}
                error={props.searchError}
                onInfoMouseEnter={props.onInfoMouseEnter}
                onInfoMouseLeave={props.onInfoMouseLeave}
                onInfoClick={props.onInfoClick}
              />
            </Show>
          </>
        )}
      </Show>

      {/* Footer with Search Controls */}
      <Show when={props.item}>
        <TradeViewFooter
          leagues={props.leagues}
          selectedLeague={props.selectedLeague}
          isSearching={props.isSearching}
          searchError={props.searchError}
          onLeagueChange={props.onLeagueChange}
          onSearch={props.onSearch}
          hasSearched={props.hasSearched}
          onOpenBrowser={props.onOpenBrowser}
          loadedCount={props.loadedCount}
          searchInfo={props.searchInfo}
          allResultIds={props.allResultIds}
          isLoadingMore={props.isLoadingMore}
          onLoadMore={props.onLoadMore}
        />
      </Show>
    </div>
  );
}

/** Footer component with league selector and search button */
interface TradeViewFooterProps {
  leagues: LeagueResult[];
  selectedLeague: string;
  isSearching: boolean;
  searchError: string | null;
  onLeagueChange: (league: string) => void;
  onSearch: () => void;
  // Pagination props
  hasSearched: boolean;
  onOpenBrowser: () => void;
  loadedCount: number;
  searchInfo: { queryId: string; total: number } | null;
  allResultIds: string[];
  isLoadingMore: boolean;
  onLoadMore: (count?: number) => void;
}

function TradeViewFooter(props: TradeViewFooterProps) {
  return (
    <div class="trade-view__footer">
      <Show when={props.searchError}>
        <div class="trade-view__footer-error">
          {props.searchError}
        </div>
      </Show>

      <div class="trade-view__footer-controls">
        {/* League Selector */}
        <div class="league-selector">
          <select
            class="league-selector__select"
            value={props.selectedLeague}
            onChange={(e) => props.onLeagueChange(e.currentTarget.value)}
          >
            {props.leagues.map((league) => (
              <option value={league.id}>{league.text}</option>
            ))}
          </select>
        </div>

        {/* Search button - always available to re-run search */}
        <button
          class="trade-view__search-btn"
          onClick={() => props.onSearch()}
          disabled={props.isSearching}
        >
          {props.isSearching ? 'Searching...' : 'Search'}
        </button>

        {/* Browser button - only shown after a successful search */}
        <Show when={props.hasSearched && props.searchInfo?.queryId}>
          <button
            class="trade-view__browser-btn"
            onClick={() => props.onOpenBrowser()}
            disabled={props.isSearching}
          >
            Browser
          </button>
        </Show>
      </div>

      {/* Load More button - shown after search when there are more results */}
      <Show when={props.hasSearched && props.loadedCount < (props.searchInfo?.total ?? 0) && props.loadedCount < props.allResultIds.length}>
        <button
          class="trade-view__load-more-btn"
          onClick={() => props.onLoadMore(20)}
          disabled={props.isLoadingMore}
        >
          {props.isLoadingMore ? 'Loading...' : `Load More (${props.loadedCount}/${Math.min(props.searchInfo?.total ?? 0, props.allResultIds.length)})`}
        </button>
      </Show>
    </div>
  );
}
