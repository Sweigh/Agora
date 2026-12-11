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

import { createSignal, For, Show } from "solid-js";
import type { FilterSearchResult, AdditionalModFilter } from "../../types";
import { pressable } from "../../utils/a11y";
import { NumberBox } from "../trade/NumberBox";
import { StatSearchInput } from "../trade/StatSearchInput";
import { MAIN_GROUP_TYPES } from "../../utils/statGroups";
import type { MainGroupState, MainGroupType } from "../../utils/statGroups";

interface AdditionalModFiltersProps {
  filters: AdditionalModFilter[];
  /** `query`: the words it was found with (offered again when changing it) */
  onAdd: (result: FilterSearchResult, query: string) => void;
  /** Change an added stat to another (click its text), keeping its place */
  onReplace?: (oldId: string, result: FilterSearchResult, query: string) => void;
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

/** Map category label to a short badge text and CSS class. Every category the
 *  trade site's stat list has (both games) gets its own text: one that fell
 *  through to "Exp" made e.g. a rune's "Adds # to # Fire Damage" look like a
 *  duplicate of the explicit one. The full name is the badge's tip. */
export function categoryBadge(category: string): { text: string; cssClass: string } {
  const cat = category.toLowerCase();
  if (cat === 'pseudo') return { text: 'Pseudo', cssClass: 'tier-badge--pseudo' };
  if (cat === 'explicit') return { text: 'Exp', cssClass: 'tier-badge--explicit' };
  if (cat === 'implicit') return { text: 'Imp', cssClass: 'tier-badge--implicit' };
  if (cat === 'crafted') return { text: 'Craft', cssClass: 'tier-badge--crafted' };
  if (cat === 'fractured') return { text: 'Frac', cssClass: 'tier-badge--fractured' };
  if (cat === 'enchant') return { text: 'Ench', cssClass: 'tier-badge--enchant' };
  if (cat === 'scourge') return { text: 'Scourge', cssClass: 'tier-badge--scourge' };
  // PoE2: augments are runes / soul cores / talismans socketed in the item
  if (cat === 'augment' || cat === 'rune') return { text: 'Rune', cssClass: 'tier-badge--rune' };
  if (cat === 'desecrated') return { text: 'Desec', cssClass: 'tier-badge--desecrated' };
  if (cat === 'veiled') return { text: 'Veiled', cssClass: 'tier-badge--veiled' };
  // The rest (neutral look, own text)
  const other: Record<string, string> = {
    monster: 'Mon', delve: 'Delve', imbued: 'Imbued', mercenary: 'Merc', ultimatum: 'Ultim',
    sanctum: 'Sanct', crucible: 'Cruc', skill: 'Skill',
  };
  if (other[cat]) return { text: other[cat], cssClass: 'tier-badge--implicit' };
  return { text: category.slice(0, 6) || 'Exp', cssClass: 'tier-badge--implicit' };
}

export function AdditionalModFilters(props: AdditionalModFiltersProps) {
  /** The added stat being changed (its text became a search, as on the trade site) */
  const [changingId, setChangingId] = createSignal<string | null>(null);
  /** A stat's text as search words: "#% increased Global Physical Damage" →
   *  "increased Global Physical Damage" (for stats added without a search) */
  const wordsOf = (text: string) => text.replace(/[#+%]/g, " ").replace(/\s+/g, " ").trim();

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

                  <Show
                    when={changingId() === filter.id && props.onReplace}
                    fallback={
                      <Show when={props.onReplace} fallback={<span class="mod-row__text">{filter.text}</span>}>
                        <button
                          class="mod-row__text mod-row__text--change"
                          data-tip="Click to change this stat"
                          aria-label={`${filter.text} (change)`}
                          onClick={() => setChangingId(filter.id)}
                        >
                          {filter.text}
                        </button>
                      </Show>
                    }
                  >
                    <StatSearchInput
                      class="mod-row__change"
                      placeholder="Search for another stat..."
                      label={`Change ${filter.text}`}
                      initialQuery={filter.query || wordsOf(filter.text)}
                      autoFocus
                      onSearch={props.onSearch}
                      onPick={(r, q) => { setChangingId(null); if (r.id !== filter.id) props.onReplace!(filter.id, r, q); }}
                      onCancel={() => setChangingId(null)}
                    />
                  </Show>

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

      {/* No added rows yet: Match here, so it can be set before the first stat */}
      <Show when={showMatch() && props.filters.length === 0}>
        <MatchControl />
      </Show>

      {/* Search section header */}
      <div class="mod-list__header">
        <span class="mod-list__title">Add Stat Filters</span>
      </div>

      {/* Always-visible search (↑ ↓ Enter, Esc clears); a new item starts it empty */}
      <For each={[props.resetKey ?? 0]}>
        {() => (
          <StatSearchInput
            placeholder="Search for a stat filter..."
            label="Search for a stat filter"
            onSearch={props.onSearch}
            onPick={(r, q) => props.onAdd(r, q)}
          />
        )}
      </For>
    </div>
  );
}
