/**
 * TradeView - Main view for item price checking and trade search
 * Tabbed layout: Filters tab (header, search toggles, mods) | Results tab (trade results)
 */

import { Show, For, createSignal, createEffect, onCleanup } from "solid-js";
import type { Accessor, JSX } from "solid-js";
import type { ItemData, TradeResultItem, ModHighlightTierType, StatFilters, DescriptionLine, FilterSearchResult, AdditionalModFilter } from "../../types";
import type { BaseSearchResult, PseudoKey, PseudoFilterState } from "../../types/trade";
import { ItemHeader } from "../item";
import { ModList, AdditionalModFilters, PseudoModList } from "../mods";
import { TradeResults } from "../results";
import { searchCategories, getCategoryLabel } from "../../utils/itemCategoryMap";
import type { CategoryEntry } from "../../utils/itemCategoryMap";

type TradeTab = 'filters' | 'results' | 'browser';

interface TradeViewProps {
  // Item data
  item: ItemData | null;
  // Pseudo stat rows (Total Life / Resistances / ES)
  pseudoFilters: Record<PseudoKey, PseudoFilterState>;
  onTogglePseudo: (key: PseudoKey) => void;
  onUpdatePseudoMin: (key: PseudoKey, value: string) => void;
  // True once the user has pressed the lookup hotkey (even on blank space)
  tradeViewActivated?: boolean;
  // Current game version (needed in blank mode when item is null)
  isPoe2?: boolean;
  // Clear all filters and return to blank state
  onClear?: () => void;

  // Tab state
  activeTab: TradeTab;
  onTabChange: (tab: TradeTab) => void;

  // Mod state
  enabledMods: Set<number>;
  modAdjustments: Map<number, { min?: number; max?: number }>;
  modTiers: Map<number, ModHighlightTierType>;
  fracturedAsExplicit: Set<number>;
  modSearchability?: boolean[];
  uniqueKindMods?: boolean[];

  // Additional (manually-added) stat filters
  additionalFilters: AdditionalModFilter[];
  additionalFilterResetKey?: number;
  onAddAdditionalFilter: (result: FilterSearchResult) => void;
  onRemoveAdditionalFilter: (id: string) => void;
  onToggleAdditionalFilter: (id: string) => void;
  onToggleAllAdditionalFilters: () => void;
  onUpdateAdditionalMin: (id: string, value: string) => void;
  onUpdateAdditionalMax: (id: string, value: string) => void;
  onSearchFilters: (query: string) => Promise<FilterSearchResult[]>;

  // Stat filter state
  statFilters: StatFilters;

  // Trade state
  isSearching: boolean;
  searchError: string | null;
  tradeResults: TradeResultItem[];
  totalResults: number;

  // Callbacks
  onSetModsEnabled: (indices: number[], enabled: boolean) => void;
  onToggleAllMods: () => void;
  onUpdateAdjustment: (index: number, field: 'min' | 'max', value: string) => void;
  onCycleTier: (index: number) => void;
  onToggleFracturedAsExplicit: (index: number) => void;
  onToggleStatFilter: (field: keyof StatFilters) => void;
  onUpdateStatMin: (field: keyof StatFilters, value: string) => void;
  onUpdateStatMax: (field: keyof StatFilters, value: string) => void;
  // Search toggles (Category, Base Type, Rarity + tri-state misc filters)
  searchToggles: {
    category_value: string;
    base_type_value: string;
    rarity_value: string;
    corrupted: string;
    mirrored: string;
    identified: string;
    synthesised: string;
    fractured: string;
    split: string;
    crafted: string;
    veiled: string;
    foulborn: string;
    foreseeing: string;
    foil: string;
    alternate_art: string;
    transfigured: string;
    vaal_gem: string;
    crucible: string;
    searing: string;
    tangled: string;
    scourged: string;
    built_in_support: string;
    shaper: string;
    elder: string;
    crusader: string;
    redeemer: string;
    hunter: string;
    warlord: string;
  };
  onSetCategory: (value: string) => void;
  onSetBaseType: (value: string) => void;
  onCycleRarity: (direction: 1 | -1) => void;
  onSearchBases: (query: string, categoryFilter: string) => Promise<BaseSearchResult[]>;
  onCycleFilterState: (field: string) => void;
  onToggleImbuedSupport: () => void;
  // Pagination props (for results tab)
  hasSearched: boolean;
  loadedCount: number;
  searchInfo: { queryId: string; total: number } | null;
  allResultIds: string[];
  isLoadingMore: boolean;
  onLoadMore: (count?: number) => void;
  // Results interaction (star/expand)
  starredItems: Map<string, TradeResultItem>;
  onToggleStar: (id: string) => void;
  onClearStarred: () => void;
  expandedResultId: string | null;
  onToggleExpand: (id: string) => void;
  descriptiveAffixLabels?: boolean;
  searchByTier?: boolean;
  onToggleSearchByTier?: () => void;

  // Browser tab
  browserContainerRef?: (el: HTMLDivElement) => void;

  // Rate limit state (shown in tab text)
  isRateLimited?: boolean;
  isRateWaiting?: boolean;
  rateLimitCountdown?: number;
  rateWaitCountdown?: number;

  // Purchase / auth props
  onPurchaseClick?: (result: TradeResultItem) => void;
  purchaseStates?: Map<string, 'idle' | 'loading' | 'success' | 'error'>;
  isTradeAuthed?: boolean | null;

  // Diagnostic
  onDiagnose?: () => void;
}

/** Inline stat filter chip with editable number value */
function StatFilterChip(chipProps: {
  label: string;
  value: number | null;
  suffix?: string;
  enabled: boolean;
  filterMin: number | null;
  onToggle: () => void;
  onValueChange: (value: string) => void;
  step?: number;
}) {
  const increment = () => chipProps.step ?? 1;
  const handleWheel = (e: WheelEvent) => {
    if (!chipProps.enabled) return;
    e.preventDefault();
    const current = chipProps.filterMin ?? chipProps.value ?? 0;
    const delta = e.deltaY < 0 ? increment() : -increment();
    const newVal = Math.min(9999, Math.max(0, Math.round((Number(current) + delta) * 100) / 100));
    chipProps.onValueChange(String(newVal));
  };

  return (
    <label class="search-toggle">
      <input
        type="checkbox"
        checked={chipProps.enabled}
        onChange={() => chipProps.onToggle()}
      />
      <span class="search-toggle__label">{chipProps.label}</span>
      <input
        type="number"
        step={increment()}
        class="search-toggle__stat-input"
        value={chipProps.filterMin ?? ''}
        placeholder={String(chipProps.value ?? '')}
        max={9999}
        min={0}
        onInput={(e) => chipProps.onValueChange(e.currentTarget.value)}
        onWheel={handleWheel}
        disabled={!chipProps.enabled}
        onClick={(e) => e.stopPropagation()}
      />
      <Show when={chipProps.suffix}>
        <span class="search-toggle__suffix">{chipProps.suffix}</span>
      </Show>
    </label>
  );
}

/** Rarity selector chip — left click forward, right click backward */
function RarityChip(chipProps: { value: string; onCycle: (d: 1 | -1) => void }) {
  const LABELS: Record<string, string> = {
    any: "Any Rarity", normal: "Normal", magic: "Magic",
    rare: "Rare", unique: "Unique", foil: "Unique (Foil)", nonunique: "Non-Unique",
  };
  const label = () => LABELS[chipProps.value] ?? chipProps.value;
  const cls = () => `rarity-chip rarity-chip--${chipProps.value}`;
  return (
    <label
      class={cls()}
      onClick={(e) => { e.preventDefault(); chipProps.onCycle(1); }}
      onContextMenu={(e) => { e.preventDefault(); chipProps.onCycle(-1); }}
      title="Left-click: next rarity | Right-click: previous"
    >
      <span class="search-toggle__label">Item Rarity</span>
      <span class="search-toggle__value">{label()}</span>
    </label>
  );
}

/** Category selector with dropdown autocomplete */
function CategorySelector(chipProps: {
  value: string;
  isPoe2: boolean;
  onSelect: (value: string) => void;
}) {
  const [query, setQuery] = createSignal("");
  const [open, setOpen] = createSignal(false);
  const [focused, setFocused] = createSignal(false);

  // Sync query input with external value changes (e.g., item loaded)
  createEffect(() => {
    const v = chipProps.value;
    if (!focused()) {
      setQuery(v ? getCategoryLabel(v, chipProps.isPoe2) : "");
    }
  });

  // Only offer categories that exist in the current game's trade API
  const results = () => searchCategories(query(), chipProps.isPoe2);
  const hasValue = () => chipProps.value !== "";

  const select = (entry: CategoryEntry) => {
    chipProps.onSelect(entry.value);
    setQuery(entry.label);
    setOpen(false);
  };
  const clear = (e: MouseEvent) => {
    e.stopPropagation();
    chipProps.onSelect("");
    setQuery("");
    setOpen(false);
  };

  return (
    <div class="item-search-chip item-search-chip--category">
      <span class="search-toggle__label">Item Category</span>
      <div class="item-search-chip__input-wrap">
        <input
          type="text"
          class="item-search-chip__input"
          value={query()}
          placeholder="Any category"
          onInput={(e) => { setQuery(e.currentTarget.value); setOpen(true); }}
          onFocus={() => { setFocused(true); setOpen(true); }}
          onBlur={() => { setTimeout(() => { setFocused(false); setOpen(false); }, 150); }}
        />
        <Show when={hasValue()}>
          <button class="item-search-chip__clear" onClick={clear} title="Clear category">×</button>
        </Show>
      </div>
      <Show when={open() && results().length > 0}>
        <ul class="item-search-chip__dropdown">
          <For each={results()}>{(entry) => (
            <li
              class={`item-search-chip__option${entry.value === chipProps.value ? " item-search-chip__option--selected" : ""}`}
              onMouseDown={(e) => { e.preventDefault(); select(entry); }}
            >
              {entry.label}
            </li>
          )}</For>
        </ul>
      </Show>
    </div>
  );
}

/** Base type search with async fuzzy lookup */
function BaseTypeSearch(chipProps: {
  value: string;
  categoryFilter: string;
  onSelect: (name: string) => void;
  onSearch: (query: string, categoryFilter: string) => Promise<BaseSearchResult[]>;
}) {
  const [query, setQuery] = createSignal("");
  const [open, setOpen] = createSignal(false);
  const [focused, setFocused] = createSignal(false);
  const [results, setResults] = createSignal<BaseSearchResult[]>([]);
  let debounceTimer: ReturnType<typeof setTimeout> | undefined;

  // Sync query input with external value changes (e.g., item loaded)
  createEffect(() => {
    const v = chipProps.value;
    if (!focused()) setQuery(v);
  });

  const runSearch = (q: string) => {
    clearTimeout(debounceTimer);
    debounceTimer = setTimeout(async () => {
      try {
        const r = await chipProps.onSearch(q, chipProps.categoryFilter);
        setResults(r);
        setOpen(r.length > 0);
      } catch (e) {
        console.error("[BaseTypeSearch] search failed:", e);
        setResults([]);
        setOpen(false);
      }
    }, 180);
  };

  onCleanup(() => clearTimeout(debounceTimer));

  const hasValue = () => chipProps.value !== "";

  const select = (name: string) => {
    chipProps.onSelect(name);
    setQuery(name);
    setOpen(false);
  };
  const clear = (e: MouseEvent) => {
    e.stopPropagation();
    chipProps.onSelect("");
    setQuery("");
    setResults([]);
    setOpen(false);
  };

  return (
    <div class="item-search-chip item-search-chip--base">
      <span class="search-toggle__label">Base Type</span>
      <div class="item-search-chip__input-wrap">
        <input
          type="text"
          class="item-search-chip__input"
          value={query()}
          placeholder="Any base type"
          onInput={(e) => { setQuery(e.currentTarget.value); setFocused(true); runSearch(e.currentTarget.value); }}
          onFocus={() => { setFocused(true); runSearch(query()); }}
          onBlur={() => { setTimeout(() => { setFocused(false); setOpen(false); }, 150); }}
        />
        <Show when={hasValue()}>
          <button class="item-search-chip__clear" onClick={clear} title="Clear base type">×</button>
        </Show>
      </div>
      <Show when={open() && results().length > 0}>
        <ul class="item-search-chip__dropdown">
          <For each={results()}>{(r) => (
            <li
              class={`item-search-chip__option${r.name === chipProps.value ? " item-search-chip__option--selected" : ""}`}
              onMouseDown={(e) => { e.preventDefault(); select(r.name); }}
            >
              {r.name}
            </li>
          )}</For>
        </ul>
      </Show>
    </div>
  );
}

/** Tri-state filter chip: cycles Any → Yes → No → Any on click */
function TriStateChip(chipProps: {
  label: string;
  state: string;  // "any" | "true" | "false"
  onCycle: () => void;
}) {
  const displayValue = () => {
    switch (chipProps.state) {
      case "true": return "Yes";
      case "false": return "No";
      default: return "Any";
    }
  };

  const stateClass = () => {
    switch (chipProps.state) {
      case "true": return "search-toggle--tristate-yes";
      case "false": return "search-toggle--tristate-no";
      default: return "search-toggle--tristate-any";
    }
  };

  return (
    <label
      class={`search-toggle search-toggle--tristate ${stateClass()}`}
      onClick={(e) => { e.preventDefault(); chipProps.onCycle(); }}
    >
      <span class="search-toggle__label">{chipProps.label}</span>
      <span class="search-toggle__value">{displayValue()}</span>
    </label>
  );
}

/** Collapsible filter section with active-count badge and smooth animation */
function FilterSection(sectionProps: {
  title: string;
  activeCount?: Accessor<number>;
  defaultExpanded?: Accessor<boolean> | boolean;
  children: JSX.Element;
}) {
  const [userOverride, setUserOverride] = createSignal<boolean | null>(null);

  const autoDefault = () => {
    const def = typeof sectionProps.defaultExpanded === 'function'
      ? sectionProps.defaultExpanded()
      : (sectionProps.defaultExpanded ?? false);
    return def;
  };

  const shouldExpand = () => {
    const override = userOverride();
    if (override !== null) return override;
    if ((sectionProps.activeCount?.() ?? 0) > 0) return true;
    return autoDefault();
  };

  // When the auto-default changes (new item loaded), clear user override
  createEffect(() => {
    autoDefault(); // track reactively
    setUserOverride(null);
  });

  const toggle = () => setUserOverride(!shouldExpand());
  const count = () => sectionProps.activeCount?.() ?? 0;

  return (
    <div class="filter-section" classList={{ 'filter-section--expanded': shouldExpand() }}>
      <button class="filter-section__header" onClick={toggle}>
        <span class="filter-section__title">{sectionProps.title}</span>
        <div class="filter-section__header-right">
          <Show when={count() > 0}>
            <span class="filter-section__badge">{count()}</span>
          </Show>
          <span class="filter-section__chevron" classList={{ 'filter-section__chevron--open': shouldExpand() }}>›</span>
        </div>
      </button>
      <div class="filter-section__content" classList={{ 'filter-section__content--visible': shouldExpand() }}>
        <div class="filter-section__inner">
          <div class="filter-section__chips">
            {sectionProps.children}
          </div>
        </div>
      </div>
    </div>
  );
}

export function TradeView(props: TradeViewProps) {
  // Tier highlighting is only shown in mapcheck view and Mods tab, not on Trade tab
  const showTierHighlight = () => false;

  // Show content once an item is loaded OR the lookup hotkey has been pressed
  const showContent = () => Boolean(props.item) || Boolean(props.tradeViewActivated);

  // Use item's game version if available, otherwise fall back to prop
  const isPoe2 = () => props.item?.is_poe2 ?? props.isPoe2 ?? false;

  /** Collect description lines: item description/flavor text */
  const descriptionLines = (): DescriptionLine[] => {
    const lines: DescriptionLine[] = [];
    if (!props.item) return lines;
    if (props.item.description && props.item.description.length > 0) {
      for (const line of props.item.description) {
        if (line && line.text) lines.push(line);
      }
    }
    return lines;
  };

  // Calculate physical DPS for display
  const physicalDps = () => {
    if (!props.item?.physical_damage || !props.item?.attack_speed) return null;
    const avgPhys = (props.item.physical_damage[0] + props.item.physical_damage[1]) / 2;
    return Math.round(avgPhys * props.item.attack_speed);
  };

  // Calculate elemental DPS (fire + cold + lightning)
  const elementalDps = () => {
    const item = props.item;
    if (!item?.attack_speed) return null;
    let elemAvg = 0;
    if (item.fire_damage) elemAvg += (item.fire_damage[0] + item.fire_damage[1]) / 2;
    if (item.cold_damage) elemAvg += (item.cold_damage[0] + item.cold_damage[1]) / 2;
    if (item.lightning_damage) elemAvg += (item.lightning_damage[0] + item.lightning_damage[1]) / 2;
    if (elemAvg === 0) return null;
    return Math.round(elemAvg * item.attack_speed);
  };

  // Calculate total DPS (all damage types)
  const totalDps = () => {
    const item = props.item;
    if (!item?.attack_speed) return null;
    let totalAvg = 0;
    if (item.physical_damage) totalAvg += (item.physical_damage[0] + item.physical_damage[1]) / 2;
    if (item.fire_damage) totalAvg += (item.fire_damage[0] + item.fire_damage[1]) / 2;
    if (item.cold_damage) totalAvg += (item.cold_damage[0] + item.cold_damage[1]) / 2;
    if (item.lightning_damage) totalAvg += (item.lightning_damage[0] + item.lightning_damage[1]) / 2;
    if (totalAvg === 0) return null;
    return Math.round(totalAvg * item.attack_speed);
  };

  // === Active count accessors for filter section badges ===

  // PoE2: Item Level / Item Quality live in Type Filters (PoE1: Miscellaneous)
  const typeFiltersActive = () => {
    let n = 0;
    if (props.searchToggles.rarity_value !== 'any') n++;
    if (props.searchToggles.category_value) n++;
    if (props.searchToggles.base_type_value) n++;
    if (isPoe2()) {
      if (props.statFilters.item_level.enabled) n++;
      if (props.statFilters.quality.enabled) n++;
    }
    return n;
  };

  const miscFiltersActive = () => {
    let n = 0;
    if (!isPoe2()) {
      if (props.statFilters.item_level.enabled) n++;
      if (props.statFilters.quality.enabled) n++;
    }
    if (props.statFilters.memory_strands.enabled) n++;
    if (props.statFilters.gem_level.enabled) n++;
    if (isPoe2() && props.statFilters.area_level.enabled) n++;
    const tristates: (keyof typeof props.searchToggles)[] = [
      'corrupted', 'mirrored', 'identified', 'synthesised', 'fractured', 'split',
      'veiled', 'crucible', 'searing', 'tangled', 'scourged', 'foulborn',
      'foreseeing', 'foil', 'transfigured', 'vaal_gem', 'alternate_art', 'built_in_support',
    ];
    for (const key of tristates) {
      if (props.searchToggles[key] !== 'any') n++;
    }
    return n;
  };

  const weaponFiltersActive = () => {
    let n = 0;
    if (props.statFilters.physical_dps.enabled) n++;
    if (props.statFilters.elemental_dps.enabled) n++;
    if (props.statFilters.total_dps.enabled) n++;
    if (props.statFilters.crit_chance.enabled) n++;
    if (props.statFilters.attack_speed.enabled) n++;
    return n;
  };

  const armourFiltersActive = () => {
    let n = 0;
    if (props.statFilters.armour.enabled) n++;
    if (props.statFilters.energy_shield.enabled) n++;
    if (props.statFilters.evasion.enabled) n++;
    if (props.statFilters.ward.enabled) n++;
    if (props.statFilters.block.enabled) n++;
    if (props.statFilters.spirit.enabled) n++;
    return n;
  };

  // PoE2 Equipment Filters = weapon + defence + spirit + sockets in one section
  const equipmentFiltersActive = () => weaponFiltersActive() + armourFiltersActive() + (props.statFilters.sockets.enabled ? 1 : 0);
  // Which equipment stats are relevant for the loaded item (all when no item)
  const showWeaponStats = () => !props.item || !!props.item.flag.weapon;
  const showDefenceStats = () => !props.item || !!props.item.flag.armour;
  const showEquipment = () => showWeaponStats() || showDefenceStats()
    || props.item?.spirit != null || (props.item?.socket_count ?? 0) > 0;

  const mapFiltersActive = () => {
    let n = 0;
    if (props.statFilters.map_tier.enabled) n++;
    if (!isPoe2() && props.statFilters.area_level.enabled) n++;
    if (props.statFilters.monster_pack_size.enabled) n++;
    if (props.statFilters.item_rarity_bonus.enabled) n++;
    if (props.statFilters.item_quantity_bonus.enabled) n++;
    if (props.statFilters.waystone_drop_chance.enabled) n++;
    if (props.statFilters.magic_monsters.enabled) n++;
    if (props.statFilters.rare_monsters.enabled) n++;
    if (props.statFilters.more_maps.enabled) n++;
    if (props.statFilters.more_scarabs.enabled) n++;
    return n;
  };

  const socketFiltersActive = () => {
    let n = 0;
    if (props.statFilters.sockets.enabled) n++;
    if (props.statFilters.links.enabled) n++;
    return n;
  };

  const reqFiltersActive = () => {
    let n = 0;
    if (props.statFilters.req_level.enabled) n++;
    if (props.statFilters.req_str.enabled) n++;
    if (props.statFilters.req_dex.enabled) n++;
    if (props.statFilters.req_int.enabled) n++;
    return n;
  };

  const influenceFiltersActive = () => {
    let n = 0;
    const keys: (keyof typeof props.searchToggles)[] = ['shaper', 'elder', 'crusader', 'redeemer', 'hunter', 'warlord'];
    for (const key of keys) {
      if (props.searchToggles[key] !== 'any') n++;
    }
    return n;
  };

  return (
    <div class="trade-view">
      {/* Empty State - only shown before any hotkey press */}
      <Show when={!showContent()}>
        <div class="trade-view__empty">
          <p class="trade-view__empty-title">No item loaded</p>
          <p class="trade-view__empty-hint">Press CTRL+D in PoE to lookup an item</p>
          <p class="trade-view__empty-hint">Press CTRL+X for map/waystone check</p>
        </div>
      </Show>

      {/* Main Content - shown when item loaded OR when manually activated */}
      <Show when={showContent()}>
        <>
          {/* Tab Bar */}
          <div class="trade-tabs">
            <button
              class="trade-tabs__tab"
              classList={{ 'trade-tabs__tab--active': props.activeTab === 'filters' }}
              onClick={() => props.onTabChange('filters')}
            >
              Filters
            </button>
            <button
              class="trade-tabs__tab"
              classList={{
                'trade-tabs__tab--active': props.activeTab === 'results',
                'trade-tabs__tab--disabled': props.isSearching || props.isRateLimited || props.isRateWaiting,
              }}
              onClick={() => props.onTabChange('results')}
              disabled={props.isSearching || props.isRateLimited || props.isRateWaiting}
              title={props.activeTab === 'results' && !props.isSearching ? 'Click to refresh' : undefined}
            >
              {props.isRateLimited && props.activeTab === 'results'
                ? `Blocked (${props.rateLimitCountdown}s)`
                : props.isRateWaiting && props.activeTab === 'results'
                  ? `Wait (${props.rateWaitCountdown}s)`
                  : props.isSearching && props.activeTab === 'results'
                    ? 'Searching...'
                    : 'Results'}
              <Show when={props.totalResults > 0 && !props.isSearching}>
                <span class="trade-tabs__badge">{props.totalResults}</span>
              </Show>
              <Show when={props.searchError && props.activeTab === 'results'}>
                <span class="trade-tabs__error" title={props.searchError!}>!</span>
              </Show>
              <Show when={props.activeTab === 'results' && props.isSearching}>
                <span class="trade-tabs__spinner" />
              </Show>
              <Show when={props.activeTab === 'results' && !props.isSearching && !props.isRateLimited && !props.isRateWaiting}>
                <span class="trade-tabs__refresh-icon">&#x21bb;</span>
              </Show>
            </button>
            <button
              class="trade-tabs__tab"
              classList={{
                'trade-tabs__tab--active': props.activeTab === 'browser',
                'trade-tabs__tab--disabled': props.isSearching || props.isRateLimited || props.isRateWaiting,
              }}
              onClick={() => props.onTabChange('browser')}
              disabled={props.isSearching || props.isRateLimited || props.isRateWaiting}
              title={props.activeTab === 'browser' && !props.isSearching ? 'Click to refresh' : undefined}
            >
              {props.isRateLimited && props.activeTab === 'browser'
                ? `Blocked (${props.rateLimitCountdown}s)`
                : props.isRateWaiting && props.activeTab === 'browser'
                  ? `Wait (${props.rateWaitCountdown}s)`
                  : props.isSearching && props.activeTab === 'browser'
                    ? 'Searching...'
                    : 'Trade Site'}
              <Show when={props.searchError && props.activeTab === 'browser'}>
                <span class="trade-tabs__error" title={props.searchError!}>!</span>
              </Show>
              <Show when={props.activeTab === 'browser' && props.isSearching}>
                <span class="trade-tabs__spinner" />
              </Show>
              <Show when={props.activeTab === 'browser' && !props.isSearching && !props.isRateLimited && !props.isRateWaiting}>
                <span class="trade-tabs__refresh-icon">&#x21bb;</span>
              </Show>
            </button>
            <Show when={props.onClear}>
              <button class="trade-tabs__clear-btn" onClick={() => props.onClear!()}>Clear</button>
            </Show>
          </div>

          {/* Filters Tab Content - always rendered, hidden via CSS for scroll preservation */}
          <div class="trade-tab-content" classList={{ 'trade-tab-content--hidden': props.activeTab !== 'filters' }}>
            {/* Item Header (name, rarity, influences, class/base, display-only stats) */}
            <Show when={props.item}>
              <ItemHeader item={props.item!} />
            </Show>

            {/* Categorized Filter Sections */}
            <div class="filter-sections">

              {/* Sections, order and labels mirror each game's trade site
                  (GET /api/trade/data/filters, /api/trade2/data/filters):
                  PoE2: Type → Equipment → Requirements → Endgame → Miscellaneous
                  PoE1: Type → Weapon → Armour → Socket → Requirements → Map → Miscellaneous
                  (+ Influence, an Agora extra). Labels use GGG's filter text. */}

              {/* Type Filters - always expanded. PoE2 also holds Item Level / Item Quality. */}
              <FilterSection title="Type Filters" activeCount={typeFiltersActive} defaultExpanded={true}>
                <BaseTypeSearch
                  value={props.searchToggles.base_type_value}
                  categoryFilter={props.searchToggles.category_value}
                  onSelect={props.onSetBaseType}
                  onSearch={props.onSearchBases}
                />
                <CategorySelector value={props.searchToggles.category_value} isPoe2={isPoe2()} onSelect={props.onSetCategory} />
                <RarityChip value={props.searchToggles.rarity_value} onCycle={props.onCycleRarity} />
                <Show when={isPoe2()}>
                  <StatFilterChip
                    label="Item Level"
                    value={props.item?.item_level ?? null}
                    enabled={props.statFilters.item_level.enabled}
                    filterMin={props.statFilters.item_level.min}
                    onToggle={() => props.onToggleStatFilter('item_level')}
                    onValueChange={(v) => props.onUpdateStatMin('item_level', v)}
                  />
                  <StatFilterChip
                    label="Item Quality"
                    value={props.item?.quality ?? null}
                    suffix="%"
                    enabled={props.statFilters.quality.enabled}
                    filterMin={props.statFilters.quality.min}
                    onToggle={() => props.onToggleStatFilter('quality')}
                    onValueChange={(v) => props.onUpdateStatMin('quality', v)}
                  />
                </Show>
              </FilterSection>

              {/* ===== PoE2: Equipment Filters (weapon + defence + spirit + sockets) ===== */}
              <Show when={isPoe2() && showEquipment()}>
                <FilterSection
                  title="Equipment Filters"
                  activeCount={equipmentFiltersActive}
                  defaultExpanded={() => !!(props.item?.flag.weapon || props.item?.flag.armour || (props.item?.socket_count ?? 0) > 0)}
                >
                  <Show when={showWeaponStats()}>
                    <StatFilterChip
                      label="Attacks per Second"
                      value={props.item?.attack_speed ?? null}
                      enabled={props.statFilters.attack_speed.enabled}
                      filterMin={props.statFilters.attack_speed.min}
                      onToggle={() => props.onToggleStatFilter('attack_speed')}
                      onValueChange={(v) => props.onUpdateStatMin('attack_speed', v)}
                      step={0.01}
                    />
                    <StatFilterChip
                      label="Critical Chance"
                      value={props.item?.crit_chance ?? null}
                      suffix="%"
                      enabled={props.statFilters.crit_chance.enabled}
                      filterMin={props.statFilters.crit_chance.min}
                      onToggle={() => props.onToggleStatFilter('crit_chance')}
                      onValueChange={(v) => props.onUpdateStatMin('crit_chance', v)}
                      step={0.01}
                    />
                    <StatFilterChip
                      label="Damage per Second"
                      value={totalDps()}
                      enabled={props.statFilters.total_dps.enabled}
                      filterMin={props.statFilters.total_dps.min}
                      onToggle={() => props.onToggleStatFilter('total_dps')}
                      onValueChange={(v) => props.onUpdateStatMin('total_dps', v)}
                    />
                    <StatFilterChip
                      label="Physical DPS"
                      value={physicalDps()}
                      enabled={props.statFilters.physical_dps.enabled}
                      filterMin={props.statFilters.physical_dps.min}
                      onToggle={() => props.onToggleStatFilter('physical_dps')}
                      onValueChange={(v) => props.onUpdateStatMin('physical_dps', v)}
                    />
                    <StatFilterChip
                      label="Elemental DPS"
                      value={elementalDps()}
                      enabled={props.statFilters.elemental_dps.enabled}
                      filterMin={props.statFilters.elemental_dps.min}
                      onToggle={() => props.onToggleStatFilter('elemental_dps')}
                      onValueChange={(v) => props.onUpdateStatMin('elemental_dps', v)}
                    />
                  </Show>
                  <Show when={showDefenceStats()}>
                    <StatFilterChip
                      label="Armour"
                      value={props.item?.armour ?? null}
                      enabled={props.statFilters.armour.enabled}
                      filterMin={props.statFilters.armour.min}
                      onToggle={() => props.onToggleStatFilter('armour')}
                      onValueChange={(v) => props.onUpdateStatMin('armour', v)}
                    />
                    <StatFilterChip
                      label="Evasion"
                      value={props.item?.evasion ?? null}
                      enabled={props.statFilters.evasion.enabled}
                      filterMin={props.statFilters.evasion.min}
                      onToggle={() => props.onToggleStatFilter('evasion')}
                      onValueChange={(v) => props.onUpdateStatMin('evasion', v)}
                    />
                    <StatFilterChip
                      label="Energy Shield"
                      value={props.item?.energy_shield ?? null}
                      enabled={props.statFilters.energy_shield.enabled}
                      filterMin={props.statFilters.energy_shield.min}
                      onToggle={() => props.onToggleStatFilter('energy_shield')}
                      onValueChange={(v) => props.onUpdateStatMin('energy_shield', v)}
                    />
                    <StatFilterChip
                      label="Runic Ward"
                      value={props.item?.ward ?? null}
                      enabled={props.statFilters.ward.enabled}
                      filterMin={props.statFilters.ward.min}
                      onToggle={() => props.onToggleStatFilter('ward')}
                      onValueChange={(v) => props.onUpdateStatMin('ward', v)}
                    />
                    <StatFilterChip
                      label="Block"
                      value={props.item?.block ?? null}
                      suffix="%"
                      enabled={props.statFilters.block.enabled}
                      filterMin={props.statFilters.block.min}
                      onToggle={() => props.onToggleStatFilter('block')}
                      onValueChange={(v) => props.onUpdateStatMin('block', v)}
                    />
                  </Show>
                  <Show when={!props.item || props.item?.spirit != null || showDefenceStats() || showWeaponStats()}>
                    <StatFilterChip
                      label="Spirit"
                      value={props.item?.spirit ?? null}
                      enabled={props.statFilters.spirit.enabled}
                      filterMin={props.statFilters.spirit.min}
                      onToggle={() => props.onToggleStatFilter('spirit')}
                      onValueChange={(v) => props.onUpdateStatMin('spirit', v)}
                    />
                  </Show>
                  <Show when={!props.item || (props.item?.socket_count ?? 0) > 0 || showDefenceStats() || showWeaponStats()}>
                    <StatFilterChip
                      label="Total Augment Sockets"
                      value={props.item?.socket_count ?? null}
                      enabled={props.statFilters.sockets.enabled}
                      filterMin={props.statFilters.sockets.min}
                      onToggle={() => props.onToggleStatFilter('sockets')}
                      onValueChange={(v) => props.onUpdateStatMin('sockets', v)}
                    />
                  </Show>
                </FilterSection>
              </Show>

              {/* ===== PoE1: Weapon / Armour / Socket Filters ===== */}
              <Show when={!isPoe2()}>
                <FilterSection
                  title="Weapon Filters"
                  activeCount={weaponFiltersActive}
                  defaultExpanded={() => !!props.item?.flag.weapon}
                >
                  <StatFilterChip
                    label="Attacks per Second"
                    value={props.item?.attack_speed ?? null}
                    enabled={props.statFilters.attack_speed.enabled}
                    filterMin={props.statFilters.attack_speed.min}
                    onToggle={() => props.onToggleStatFilter('attack_speed')}
                    onValueChange={(v) => props.onUpdateStatMin('attack_speed', v)}
                    step={0.01}
                  />
                  <StatFilterChip
                    label="Critical Chance"
                    value={props.item?.crit_chance ?? null}
                    suffix="%"
                    enabled={props.statFilters.crit_chance.enabled}
                    filterMin={props.statFilters.crit_chance.min}
                    onToggle={() => props.onToggleStatFilter('crit_chance')}
                    onValueChange={(v) => props.onUpdateStatMin('crit_chance', v)}
                    step={0.01}
                  />
                  <StatFilterChip
                    label="Physical DPS"
                    value={physicalDps()}
                    enabled={props.statFilters.physical_dps.enabled}
                    filterMin={props.statFilters.physical_dps.min}
                    onToggle={() => props.onToggleStatFilter('physical_dps')}
                    onValueChange={(v) => props.onUpdateStatMin('physical_dps', v)}
                  />
                  <StatFilterChip
                    label="Elemental DPS"
                    value={elementalDps()}
                    enabled={props.statFilters.elemental_dps.enabled}
                    filterMin={props.statFilters.elemental_dps.min}
                    onToggle={() => props.onToggleStatFilter('elemental_dps')}
                    onValueChange={(v) => props.onUpdateStatMin('elemental_dps', v)}
                  />
                </FilterSection>

                <FilterSection
                  title="Armour Filters"
                  activeCount={armourFiltersActive}
                  defaultExpanded={() => !!props.item?.flag.armour}
                >
                  <StatFilterChip
                    label="Armour"
                    value={props.item?.armour ?? null}
                    enabled={props.statFilters.armour.enabled}
                    filterMin={props.statFilters.armour.min}
                    onToggle={() => props.onToggleStatFilter('armour')}
                    onValueChange={(v) => props.onUpdateStatMin('armour', v)}
                  />
                  <StatFilterChip
                    label="Evasion"
                    value={props.item?.evasion ?? null}
                    enabled={props.statFilters.evasion.enabled}
                    filterMin={props.statFilters.evasion.min}
                    onToggle={() => props.onToggleStatFilter('evasion')}
                    onValueChange={(v) => props.onUpdateStatMin('evasion', v)}
                  />
                  <StatFilterChip
                    label="Energy Shield"
                    value={props.item?.energy_shield ?? null}
                    enabled={props.statFilters.energy_shield.enabled}
                    filterMin={props.statFilters.energy_shield.min}
                    onToggle={() => props.onToggleStatFilter('energy_shield')}
                    onValueChange={(v) => props.onUpdateStatMin('energy_shield', v)}
                  />
                  <StatFilterChip
                    label="Ward"
                    value={props.item?.ward ?? null}
                    enabled={props.statFilters.ward.enabled}
                    filterMin={props.statFilters.ward.min}
                    onToggle={() => props.onToggleStatFilter('ward')}
                    onValueChange={(v) => props.onUpdateStatMin('ward', v)}
                  />
                  <StatFilterChip
                    label="Block"
                    value={props.item?.block ?? null}
                    suffix="%"
                    enabled={props.statFilters.block.enabled}
                    filterMin={props.statFilters.block.min}
                    onToggle={() => props.onToggleStatFilter('block')}
                    onValueChange={(v) => props.onUpdateStatMin('block', v)}
                  />
                </FilterSection>

                <FilterSection title="Socket Filters" activeCount={socketFiltersActive} defaultExpanded={false}>
                  <StatFilterChip
                    label="Sockets"
                    value={props.item?.socket_count ?? null}
                    enabled={props.statFilters.sockets.enabled}
                    filterMin={props.statFilters.sockets.min}
                    onToggle={() => props.onToggleStatFilter('sockets')}
                    onValueChange={(v) => props.onUpdateStatMin('sockets', v)}
                  />
                  <StatFilterChip
                    label="Links"
                    value={props.item?.largest_link ?? null}
                    enabled={props.statFilters.links.enabled}
                    filterMin={props.statFilters.links.min}
                    onToggle={() => props.onToggleStatFilter('links')}
                    onValueChange={(v) => props.onUpdateStatMin('links', v)}
                  />
                </FilterSection>
              </Show>

              {/* Requirements - collapsed by default */}
              <FilterSection title="Requirements" activeCount={reqFiltersActive} defaultExpanded={false}>
                <StatFilterChip
                  label="Level"
                  value={props.item?.required_level ?? null}
                  enabled={props.statFilters.req_level.enabled}
                  filterMin={props.statFilters.req_level.min}
                  onToggle={() => props.onToggleStatFilter('req_level')}
                  onValueChange={(v) => props.onUpdateStatMin('req_level', v)}
                />
                <StatFilterChip
                  label="Strength"
                  value={props.item?.req_str ?? null}
                  enabled={props.statFilters.req_str.enabled}
                  filterMin={props.statFilters.req_str.min}
                  onToggle={() => props.onToggleStatFilter('req_str')}
                  onValueChange={(v) => props.onUpdateStatMin('req_str', v)}
                />
                <StatFilterChip
                  label="Dexterity"
                  value={props.item?.req_dex ?? null}
                  enabled={props.statFilters.req_dex.enabled}
                  filterMin={props.statFilters.req_dex.min}
                  onToggle={() => props.onToggleStatFilter('req_dex')}
                  onValueChange={(v) => props.onUpdateStatMin('req_dex', v)}
                />
                <StatFilterChip
                  label="Intelligence"
                  value={props.item?.req_int ?? null}
                  enabled={props.statFilters.req_int.enabled}
                  filterMin={props.statFilters.req_int.min}
                  onToggle={() => props.onToggleStatFilter('req_int')}
                  onValueChange={(v) => props.onUpdateStatMin('req_int', v)}
                />
              </FilterSection>

              {/* Map Filters (PoE1) / Endgame Filters (PoE2) - maps/waystones or blank state */}
              <Show when={props.item?.flag.map || props.item?.flag.waystones || !props.item}>
                <FilterSection
                  title={isPoe2() ? "Endgame Filters" : "Map Filters"}
                  activeCount={mapFiltersActive}
                  defaultExpanded={() => !!(props.item?.flag.map || props.item?.flag.waystones)}
                >
                  <StatFilterChip
                    label={isPoe2() ? "Waystone Tier" : "Map Tier"}
                    value={props.item?.map_tier ?? null}
                    enabled={props.statFilters.map_tier.enabled}
                    filterMin={props.statFilters.map_tier.min}
                    onToggle={() => props.onToggleStatFilter('map_tier')}
                    onValueChange={(v) => props.onUpdateStatMin('map_tier', v)}
                  />
                  <StatFilterChip
                    label={isPoe2() ? "Waystone Packsize" : "Increased Packsize"}
                    value={props.item?.monster_pack_size ?? null}
                    enabled={props.statFilters.monster_pack_size.enabled}
                    filterMin={props.statFilters.monster_pack_size.min}
                    onToggle={() => props.onToggleStatFilter('monster_pack_size')}
                    onValueChange={(v) => props.onUpdateStatMin('monster_pack_size', v)}
                  />
                  <Show when={isPoe2()}>
                    <StatFilterChip
                      label="Monster Effectiveness"
                      value={props.item?.magic_monsters ?? null}
                      enabled={props.statFilters.magic_monsters.enabled}
                      filterMin={props.statFilters.magic_monsters.min}
                      onToggle={() => props.onToggleStatFilter('magic_monsters')}
                      onValueChange={(v) => props.onUpdateStatMin('magic_monsters', v)}
                    />
                  </Show>
                  <Show when={!isPoe2()}>
                    <StatFilterChip
                      label="Increased Item Quantity"
                      value={props.item?.item_quantity_bonus ?? null}
                      enabled={props.statFilters.item_quantity_bonus.enabled}
                      filterMin={props.statFilters.item_quantity_bonus.min}
                      onToggle={() => props.onToggleStatFilter('item_quantity_bonus')}
                      onValueChange={(v) => props.onUpdateStatMin('item_quantity_bonus', v)}
                    />
                  </Show>
                  <StatFilterChip
                    label={isPoe2() ? "Waystone IIR" : "Increased Item Rarity"}
                    value={props.item?.item_rarity_bonus ?? null}
                    enabled={props.statFilters.item_rarity_bonus.enabled}
                    filterMin={props.statFilters.item_rarity_bonus.min}
                    onToggle={() => props.onToggleStatFilter('item_rarity_bonus')}
                    onValueChange={(v) => props.onUpdateStatMin('item_rarity_bonus', v)}
                  />
                  <Show when={isPoe2()}>
                    <StatFilterChip
                      label="Monster Rarity"
                      value={props.item?.rare_monsters ?? null}
                      enabled={props.statFilters.rare_monsters.enabled}
                      filterMin={props.statFilters.rare_monsters.min}
                      onToggle={() => props.onToggleStatFilter('rare_monsters')}
                      onValueChange={(v) => props.onUpdateStatMin('rare_monsters', v)}
                    />
                    <StatFilterChip
                      label="Waystone Drop Chance"
                      value={props.item?.waystone_drop_chance ?? null}
                      enabled={props.statFilters.waystone_drop_chance.enabled}
                      filterMin={props.statFilters.waystone_drop_chance.min}
                      onToggle={() => props.onToggleStatFilter('waystone_drop_chance')}
                      onValueChange={(v) => props.onUpdateStatMin('waystone_drop_chance', v)}
                    />
                  </Show>
                  {/* PoE1 Area Level lives in map_filters */}
                  <Show when={!isPoe2()}>
                    <StatFilterChip
                      label="Area Level"
                      value={props.item?.area_level ?? null}
                      enabled={props.statFilters.area_level.enabled}
                      filterMin={props.statFilters.area_level.min}
                      onToggle={() => props.onToggleStatFilter('area_level')}
                      onValueChange={(v) => props.onUpdateStatMin('area_level', v)}
                    />
                  </Show>
                </FilterSection>
              </Show>

              {/* Miscellaneous - PoE1: expanded (holds Quality / Item Level);
                  PoE2: collapsed unless active or the item is a gem / endgame item */}
              <FilterSection
                title="Miscellaneous"
                activeCount={miscFiltersActive}
                defaultExpanded={() => !isPoe2() || !!(props.item?.flag.gem || props.item?.flag.map || props.item?.flag.waystones)}
              >
                <Show when={!isPoe2()}>
                  <StatFilterChip
                    label="Quality"
                    value={props.item?.quality ?? null}
                    suffix="%"
                    enabled={props.statFilters.quality.enabled}
                    filterMin={props.statFilters.quality.min}
                    onToggle={() => props.onToggleStatFilter('quality')}
                    onValueChange={(v) => props.onUpdateStatMin('quality', v)}
                  />
                  <StatFilterChip
                    label="Item Level"
                    value={props.item?.item_level ?? null}
                    enabled={props.statFilters.item_level.enabled}
                    filterMin={props.statFilters.item_level.min}
                    onToggle={() => props.onToggleStatFilter('item_level')}
                    onValueChange={(v) => props.onUpdateStatMin('item_level', v)}
                  />
                </Show>
                <Show when={props.item?.flag.gem || !props.item}>
                  <StatFilterChip
                    label="Gem Level"
                    value={props.item?.gem_level ?? null}
                    enabled={props.statFilters.gem_level.enabled}
                    filterMin={props.statFilters.gem_level.min}
                    onToggle={() => props.onToggleStatFilter('gem_level')}
                    onValueChange={(v) => props.onUpdateStatMin('gem_level', v)}
                  />
                </Show>
                {/* PoE2 Area Level lives in misc_filters */}
                <Show when={isPoe2() && (props.item?.flag.waystones || props.item?.flag.map || !props.item)}>
                  <StatFilterChip
                    label="Area Level"
                    value={props.item?.area_level ?? null}
                    enabled={props.statFilters.area_level.enabled}
                    filterMin={props.statFilters.area_level.min}
                    onToggle={() => props.onToggleStatFilter('area_level')}
                    onValueChange={(v) => props.onUpdateStatMin('area_level', v)}
                  />
                </Show>
                {/* PoE1 gem / item-type tri-states, in site order */}
                <Show when={!isPoe2()}>
                  <Show when={props.item?.flag.transfigured && !props.item?.flag.gem}>
                    <TriStateChip label="Transfigured Gem" state={props.searchToggles.transfigured} onCycle={() => props.onCycleFilterState('transfigured')} />
                  </Show>
                  <Show when={props.item?.flag.vaal_gem && props.item?.flag.gem}>
                    <TriStateChip label="Vaal Gem" state={props.searchToggles.vaal_gem} onCycle={() => props.onCycleFilterState('vaal_gem')} />
                  </Show>
                  <Show when={props.item?.flag.imbued && props.item?.built_in_support}>
                    <TriStateChip label={"Imbued Gem: " + props.item!.built_in_support} state={props.searchToggles.built_in_support !== "any" ? "true" : "any"} onCycle={() => props.onToggleImbuedSupport()} />
                  </Show>
                  <TriStateChip label="Fractured Item" state={props.searchToggles.fractured} onCycle={() => props.onCycleFilterState('fractured')} />
                  <TriStateChip label="Synthesised Item" state={props.searchToggles.synthesised} onCycle={() => props.onCycleFilterState('synthesised')} />
                  <Show when={props.item?.flag.searing_exarch}>
                    <TriStateChip label="Searing Exarch Item" state={props.searchToggles.searing} onCycle={() => props.onCycleFilterState('searing')} />
                  </Show>
                  <Show when={props.item?.flag.eater_of_worlds}>
                    <TriStateChip label="Eater of Worlds Item" state={props.searchToggles.tangled} onCycle={() => props.onCycleFilterState('tangled')} />
                  </Show>
                </Show>
                <TriStateChip label="Identified" state={props.searchToggles.identified} onCycle={() => props.onCycleFilterState('identified')} />
                <TriStateChip label="Corrupted" state={props.searchToggles.corrupted} onCycle={() => props.onCycleFilterState('corrupted')} />
                <TriStateChip label="Mirrored" state={props.searchToggles.mirrored} onCycle={() => props.onCycleFilterState('mirrored')} />
                <Show when={!isPoe2()}>
                  <TriStateChip label="Split" state={props.searchToggles.split} onCycle={() => props.onCycleFilterState('split')} />
                  <TriStateChip label="Veiled" state={props.searchToggles.veiled} onCycle={() => props.onCycleFilterState('veiled')} />
                  <Show when={props.item?.flag.foreseeing}>
                    <TriStateChip label="Foreseeing" state={props.searchToggles.foreseeing} onCycle={() => props.onCycleFilterState('foreseeing')} />
                  </Show>
                  <Show when={props.item?.memory_strands || !props.item}>
                    <StatFilterChip
                      label="Memory Strands"
                      value={props.item?.memory_strands ?? null}
                      enabled={props.statFilters.memory_strands.enabled}
                      filterMin={props.statFilters.memory_strands.min}
                      onToggle={() => props.onToggleStatFilter('memory_strands')}
                      onValueChange={(v) => props.onUpdateStatMin('memory_strands', v)}
                    />
                  </Show>
                  <Show when={props.item?.flag.alternate_art}>
                    <TriStateChip label="Alternate Art" state={props.searchToggles.alternate_art} onCycle={() => props.onCycleFilterState('alternate_art')} />
                  </Show>
                  <Show when={props.item?.flag.foil_variant}>
                    <TriStateChip label="Foil Variation" state={props.searchToggles.foil} onCycle={() => props.onCycleFilterState('foil')} />
                  </Show>
                  <TriStateChip label="Scourged" state={props.searchToggles.scourged} onCycle={() => props.onCycleFilterState('scourged')} />
                  <TriStateChip label="Crucible Item" state={props.searchToggles.crucible} onCycle={() => props.onCycleFilterState('crucible')} />
                  <Show when={props.item?.flag.foulborn && props.item?.flag.unique}>
                    <TriStateChip label="Foulborn" state={props.searchToggles.foulborn} onCycle={() => props.onCycleFilterState('foulborn')} />
                  </Show>
                </Show>
              </FilterSection>

              {/* Influence - PoE1 only (Agora extra; not a section on the trade site) */}
              <Show when={!isPoe2()}>
                <FilterSection
                  title="Influence"
                  activeCount={influenceFiltersActive}
                  defaultExpanded={() => !!(props.item?.flag.shaper || props.item?.flag.elder || props.item?.flag.crusader || props.item?.flag.redeemer || props.item?.flag.hunter || props.item?.flag.warlord)}
                >
                  <TriStateChip label="Shaper" state={props.searchToggles.shaper} onCycle={() => props.onCycleFilterState('shaper')} />
                  <TriStateChip label="Elder" state={props.searchToggles.elder} onCycle={() => props.onCycleFilterState('elder')} />
                  <TriStateChip label="Crusader" state={props.searchToggles.crusader} onCycle={() => props.onCycleFilterState('crusader')} />
                  <TriStateChip label="Redeemer" state={props.searchToggles.redeemer} onCycle={() => props.onCycleFilterState('redeemer')} />
                  <TriStateChip label="Hunter" state={props.searchToggles.hunter} onCycle={() => props.onCycleFilterState('hunter')} />
                  <TriStateChip label="Warlord" state={props.searchToggles.warlord} onCycle={() => props.onCycleFilterState('warlord')} />
                </FilterSection>
              </Show>

            </div>

            {/* Mod List - only when item loaded */}
            <Show when={props.item && props.item.all_mods.length > 0}>
              <ModList
                mods={props.item!.all_mods}
                enabledMods={props.enabledMods}
                modAdjustments={props.modAdjustments}
                modTiers={props.modTiers}
                showTierHighlight={showTierHighlight()}
                fracturedAsExplicit={props.fracturedAsExplicit}
                modSearchability={props.modSearchability}
                uniqueKindMods={props.uniqueKindMods}
                descriptiveAffixLabels={props.descriptiveAffixLabels}
                isJewel={props.item!.flag.jewel && !props.item!.flag.item_class.toLowerCase().includes("abyss")}
                searchByTier={props.searchByTier}
                onSetModsEnabled={props.onSetModsEnabled}
                onToggleAllMods={props.onToggleAllMods}
                onUpdateAdjustment={props.onUpdateAdjustment}
                onCycleTier={props.onCycleTier}
                onToggleFracturedAsExplicit={props.onToggleFracturedAsExplicit}
                onToggleSearchByTier={props.onToggleSearchByTier}
              />
            </Show>

            {/* Pseudo Stats - calculated totals, searchable via GGG's pseudo.* stats */}
            <Show when={props.item?.pseudo_stats}>
              <PseudoModList
                pseudoStats={props.item!.pseudo_stats!}
                filters={props.pseudoFilters}
                onToggle={props.onTogglePseudo}
                onUpdateMin={props.onUpdatePseudoMin}
              />
            </Show>

            {/* Item Description (for currency, div cards, etc.) */}
            <Show when={descriptionLines().length > 0}>
              <div class="item-description">
                <For each={descriptionLines()}>
                  {(line) => (
                    <Show when={line.category === 'gem-separator'} fallback={
                      <p class={`item-description__line item-description__line--${line.category}`}>
                        {line.text}
                      </p>
                    }>
                      <hr class="item-description__separator" />
                    </Show>
                  )}
                </For>
              </div>
            </Show>

            {/* Additional stat filters (unified search + manually-added) */}
            <AdditionalModFilters
              filters={props.additionalFilters}
              resetKey={props.additionalFilterResetKey}
              onAdd={props.onAddAdditionalFilter}
              onRemove={props.onRemoveAdditionalFilter}
              onToggle={props.onToggleAdditionalFilter}
              onToggleAll={props.onToggleAllAdditionalFilters}
              onUpdateMin={props.onUpdateAdditionalMin}
              onUpdateMax={props.onUpdateAdditionalMax}
              onSearch={props.onSearchFilters}
            />

            {/* Manual search with no item: say how to get one instead of a blank void */}
            <Show when={!props.item}>
              <div class="trade-view__manual-hint">
                <p>No item loaded. Hover an item in PoE and press <kbd>Ctrl+D</kbd> to price check it,
                  or <kbd>Ctrl+X</kbd> on a map/waystone.</p>
                <p>You can also build a search by hand with the filters above.</p>
              </div>
            </Show>
          </div>

          {/* Results Tab Content - always rendered, hidden via CSS for scroll preservation */}
          <div class="trade-tab-content" classList={{ 'trade-tab-content--hidden': props.activeTab !== 'results' }}>
            {/* Trade Results */}
            <Show when={props.tradeResults.length > 0 || props.isSearching || props.searchError || props.hasSearched}>
              <TradeResults
                results={props.tradeResults}
                isLoading={props.isSearching}
                error={props.searchError}
                starredItems={props.starredItems}
                onToggleStar={props.onToggleStar}
                onClearStarred={props.onClearStarred}
                expandedId={props.expandedResultId}
                onToggleExpand={props.onToggleExpand}
                onPurchaseClick={props.onPurchaseClick}
                purchaseStates={props.purchaseStates}
                isTradeAuthed={props.isTradeAuthed}
              />
            </Show>

            {/* Empty state when no search has been done */}
            <Show when={!props.hasSearched && !props.isSearching}>
              <div class="trade-results__empty">
                Click Search to find listings
              </div>
            </Show>

            {/* Load More button */}
            <Show when={props.hasSearched && props.loadedCount < (props.searchInfo?.total ?? 0) && props.loadedCount < props.allResultIds.length}>
              <button
                class="trade-view__load-more-btn"
                onClick={() => props.onLoadMore(20)}
                disabled={props.isLoadingMore}
              >
                {props.isLoadingMore ? 'Loading...' : `Load More (${props.loadedCount}/${props.searchInfo?.total ?? 0})`}
              </button>
            </Show>

            {/* Diag DOM - developer debug button (dev builds only) */}
            <Show when={import.meta.env.DEV && props.onDiagnose}>
              <div class="trade-view__diag-row">
                <button
                  class="trade-view__diag-btn"
                  onClick={() => props.onDiagnose?.()}
                  title="Run DOM diagnostics on trade webview (check console)"
                >
                  Diag DOM
                </button>
              </div>
            </Show>
          </div>

          {/* Browser Tab Content - placeholder div that the native webview overlays */}
          <div
            class="trade-tab-content trade-tab-content--browser"
            classList={{ 'trade-tab-content--hidden': props.activeTab !== 'browser' }}
            ref={props.browserContainerRef}
          >
            <div class="trade-results__empty">
              Loading trade site...
            </div>
          </div>
        </>
      </Show>
    </div>
  );
}
