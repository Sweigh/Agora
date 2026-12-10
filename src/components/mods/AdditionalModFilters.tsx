/**
 * AdditionalModFilters - PoE trade-style stat filter search and list.
 *
 * Renders a list of manually-added stat filters (each with toggle, category badge,
 * mod text, min/max inputs, and remove button), followed by an always-visible fuzzy
 * search input that lets the user add more filters from the filter database.
 * Pseudo stats appear at the top of search results. "Match" sets how the main
 * list (these rows, plus the item's mods when one is loaded) is searched:
 * And (default) / Not / If / Count, like the in-game Market's group types.
 */

import { createSignal, createEffect, on, For, Show } from "solid-js";
import type { FilterSearchResult, AdditionalModFilter } from "../../types";
import { pressable } from "../../utils/a11y";
import { NumberBox } from "../trade/NumberBox";
import { MAIN_GROUP_TYPES } from "../../utils/statGroups";
import type { MainGroupState, MainGroupType } from "../../utils/statGroups";

interface AdditionalModFiltersProps {
  filters: AdditionalModFilter[];
  onAdd: (result: FilterSearchResult) => void;
  onRemove: (id: string) => void;
  onToggle: (id: string) => void;
  onToggleAll: () => void;
  onUpdateMin: (id: string, value: string) => void;
  onUpdateMax: (id: string, value: string) => void;
  onSearch: (query: string) => Promise<FilterSearchResult[]>;
  resetKey?: number;
  /** How the main list matches (And / Not / If / Count) */
  mainGroup?: MainGroupState;
  onMainGroupChange?: (g: MainGroupState) => void;
  /** An item is loaded: its enabled mods are in the main list too */
  hasItemStats?: boolean;
}

const MAIN_HINTS: Record<MainGroupType, string> = {
  and: "Every enabled stat must match.",
  not: "Excludes items that have any of these stats.",
  if: "Each stat is optional, but if the item has it, its value must be in range.",
  count: "At least Min (and at most Max) of these stats must match.",
};

/** Map category label to a short badge text and CSS class */
export function categoryBadge(category: string): { text: string; cssClass: string } {
  const cat = category.toLowerCase();
  if (cat === 'pseudo') return { text: 'Pseudo', cssClass: 'tier-badge--pseudo' };
  if (cat === 'implicit') return { text: 'Imp', cssClass: 'tier-badge--implicit' };
  if (cat === 'crafted') return { text: 'Craft', cssClass: 'tier-badge--crafted' };
  if (cat === 'fractured') return { text: 'Frac', cssClass: 'tier-badge--fractured' };
  if (cat === 'enchant') return { text: 'Ench', cssClass: 'tier-badge--enchant' };
  if (cat === 'monster') return { text: 'Mon', cssClass: 'tier-badge--implicit' };
  if (cat === 'delve') return { text: 'Delve', cssClass: 'tier-badge--implicit' };
  if (cat === 'scourge') return { text: 'Scourge', cssClass: 'tier-badge--scourge' };
  return { text: 'Exp', cssClass: 'tier-badge--explicit' };
}

export function AdditionalModFilters(props: AdditionalModFiltersProps) {
  const [searchQuery, setSearchQuery] = createSignal('');
  const [searchResults, setSearchResults] = createSignal<FilterSearchResult[]>([]);
  let inputRef: HTMLInputElement | undefined;

  // Clear search state when a new item is looked up
  createEffect(on(() => props.resetKey, () => {
    setSearchQuery('');
    setSearchResults([]);
  }, { defer: true }));

  const handleInput = async (query: string) => {
    setSearchQuery(query);

    if (!query.trim()) {
      setSearchResults([]);
      return;
    }

    const results = await props.onSearch(query);
    setSearchResults(results);
  };

  const handleSelect = (result: FilterSearchResult) => {
    props.onAdd(result);
    setSearchQuery('');
    setSearchResults([]);
    // Keep focus in the input so the user can add another filter immediately
    inputRef?.focus();
  };

  /** "Match: And / Not / If / Count" for the main list */
  const MatchControl = () => {
    const g = () => props.mainGroup!;
    const set = (patch: Partial<MainGroupState>) => props.onMainGroupChange!({ ...g(), ...patch });
    return (
      <div class="main-group" data-guide="trade.stat-match">
        <span class="main-group__label">Match</span>
        <select
          class="tf-input tf-input--select main-group__type"
          aria-label="How the stat filters match"
          value={g().type}
          onChange={(e) => set({ type: e.currentTarget.value as MainGroupType })}
        >
          <For each={MAIN_GROUP_TYPES}>{(t) => <option value={t.id} selected={t.id === g().type}>{t.label}</option>}</For>
        </select>
        <Show when={g().type === "count"}>
          <div class="tf-row__controls">
            <NumberBox value={g().min} placeholder="min" label="Minimum number of matching stats" step={1} onChange={(v) => set({ min: v })} />
            <NumberBox value={g().max} placeholder="max" label="Maximum number of matching stats" step={1} onChange={(v) => set({ max: v })} />
          </div>
        </Show>
        <span class="main-group__hint">
          {MAIN_HINTS[g().type]}{props.hasItemStats ? " Includes the item's mods above." : ""}
        </span>
      </div>
    );
  };
  const showMatch = () => !!props.mainGroup && !!props.onMainGroupChange;

  const handleWheel = (
    e: WheelEvent,
    id: string,
    field: 'min' | 'max',
    currentValue: number | null
  ) => {
    e.preventDefault();
    const delta = e.deltaY < 0 ? 1 : -1;
    const newVal = Math.min(9999, Math.max(-9999, (currentValue ?? 0) + delta));
    if (field === 'min') props.onUpdateMin(id, String(newVal));
    else props.onUpdateMax(id, String(newVal));
  };

  return (
    <div class="mod-list" data-guide="trade.add-stats">
      {/* Added filter rows */}
      <Show when={props.filters.length > 0}>
        <div class="mod-list__header">
          <div class="mod-list__header-left">
            <span class="mod-list__title">
              Stat Filters ({props.filters.filter(f => f.enabled).length}/{props.filters.length})
            </span>
          </div>
          <div class="mod-list__header-right">
            <div
              class="search-mode-toggle"
              onClick={props.onToggleAll}
              {...pressable(props.onToggleAll, "switch")}
              aria-checked={props.filters.every(f => f.enabled)}
              aria-label="Enable all stat filters"
              data-tip={props.filters.every(f => f.enabled) ? "Disable all stat filters" : "Enable all stat filters"}
            >
              <span
                class="search-mode-toggle__option"
                classList={{ 'search-mode-toggle__option--active': props.filters.every(f => f.enabled) }}
              >
                On
              </span>
              <span
                class="search-mode-toggle__option"
                classList={{ 'search-mode-toggle__option--active': !props.filters.every(f => f.enabled) }}
              >
                Off
              </span>
              <span
                class="search-mode-toggle__indicator"
                classList={{ 'search-mode-toggle__indicator--right': !props.filters.every(f => f.enabled) }}
              />
            </div>
          </div>
        </div>
        <Show when={showMatch()}>
          <MatchControl />
        </Show>
        <div class="mod-list__items">
          <For each={props.filters}>
            {(filter) => {
              const badge = categoryBadge(filter.category);
              return (
                <div
                  class="mod-row"
                  classList={{ 'mod-row--disabled': !filter.enabled }}
                >
                  <span class={`tier-badge ${badge.cssClass}`} data-tip={filter.category}>
                    {badge.text}
                  </span>

                  <span class="mod-row__text">{filter.text}</span>

                  <div class="mod-row__inputs">
                    <input
                      type="number"
                      class="mod-value-input"
                      placeholder="min"
                      value={filter.min ?? ''}
                      min={-9999}
                      max={9999}
                      onInput={(e) => props.onUpdateMin(filter.id, e.currentTarget.value)}
                      onWheel={(e) => handleWheel(e, filter.id, 'min', filter.min)}
                    />
                    <span class="mod-row__inputs-separator">-</span>
                    <input
                      type="number"
                      class="mod-value-input"
                      placeholder="max"
                      value={filter.max ?? ''}
                      min={-9999}
                      max={9999}
                      onInput={(e) => props.onUpdateMax(filter.id, e.currentTarget.value)}
                      onWheel={(e) => handleWheel(e, filter.id, 'max', filter.max)}
                    />
                  </div>

                  <label class="toggle-switch">
                    <input
                      type="checkbox"
                      checked={filter.enabled}
                      onChange={() => props.onToggle(filter.id)}
                    />
                    <span class="toggle-slider"></span>
                  </label>

                  <button
                    class="stat-filter-search__remove-btn"
                    onClick={() => props.onRemove(filter.id)}
                    aria-label="Remove filter" data-tip="Remove filter"
                  >
                    ×
                  </button>
                </div>
              );
            }}
          </For>
        </div>
      </Show>

      {/* No added rows, but the item's mods form the list: its Match here */}
      <Show when={showMatch() && props.filters.length === 0 && props.hasItemStats}>
        <MatchControl />
      </Show>

      {/* Search section header */}
      <div class="mod-list__header">
        <span class="mod-list__title">Add Stat Filters</span>
      </div>

      {/* Always-visible search input */}
      <div class="stat-filter-search">
        <input
          ref={inputRef}
          class="stat-filter-search__input"
          type="text"
          placeholder="Search for a stat filter..."
          value={searchQuery()}
          onInput={(e) => handleInput(e.currentTarget.value)}
          onBlur={() => {
            // Delay clearing results to allow click on a result to register
            setTimeout(() => setSearchResults([]), 150);
          }}
          onFocus={() => {
            if (searchQuery().trim()) {
              // Re-run search on re-focus if query is still there
              handleInput(searchQuery());
            }
          }}
        />

        <Show when={searchResults().length > 0}>
          <div class="stat-filter-search__results">
            <For each={searchResults()}>
              {(result) => (
                <div
                  class="stat-filter-search__result-item"
                  onMouseDown={(e) => {
                    // Use mousedown (fires before blur) to prevent blur from clearing results first
                    e.preventDefault();
                    handleSelect(result);
                  }}
                >
                  <span class={`tier-badge ${categoryBadge(result.category).cssClass}`} data-tip={result.category}>
                    {categoryBadge(result.category).text}
                  </span>
                  <span class="stat-filter-search__result-text">{result.text}</span>
                </div>
              )}
            </For>
          </div>
        </Show>

        <Show when={searchQuery().trim().length > 0 && searchResults().length === 0}>
          <div class="stat-filter-search__results">
            <div class="stat-filter-search__empty">No results</div>
          </div>
        </Show>
      </div>
    </div>
  );
}
