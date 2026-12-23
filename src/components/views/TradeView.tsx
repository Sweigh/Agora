/**
 * TradeView - Main view for item price checking and trade search
 * Tabbed layout: Filters tab (header, search toggles, mods) | Results tab (trade results)
 */

import { Show, For, createSignal, createEffect, on, onCleanup } from "solid-js";
import type { JSX } from "solid-js";
import type { UniquePriceLookup, ItemData, TradeResultItem, ResultColumn, ModHighlightTierType, StatFilters, DescriptionLine, FilterSearchResult, AdditionalModFilter } from "../../types";
import type { ItemSearchResult, PseudoKey, PseudoFilterState } from "../../types/trade";
import { ItemHeader, UniquePriceCard } from "../item";
import { ModList, AdditionalModFilters, PseudoModList } from "../mods";
import { TradeResults, ComparisonPanel } from "../results";
import { visibleColumns } from "../../utils/resultColumns";
import { queryUniqueName } from "../../utils/querySummary";
import { searchCategories, getCategoryLabel } from "../../utils/itemCategoryMap";
import type { CategoryEntry } from "../../utils/itemCategoryMap";
import { TradeFilterSections } from "../trade/TradeFilterSections";
import { StatGroupsEditor } from "../trade/StatGroupsEditor";
import { SaveSearchButton } from "../trade/SaveSearchButton";
import type { MainGroupState, StatGroupState } from "../../utils/statGroups";
import type { FilterGroupDef, FilterSelectionState } from "../../utils/tradeFilters";
import type { ResultSort } from "../../utils/resultColumns";
import { hotkeyText } from "../../utils/guides";

type TradeTab = 'filters' | 'results' | 'browser' | 'compare';

interface TradeViewProps {
  // Item data
  item: ItemData | null;
  // Pseudo stat rows (Total Life / Resistances / ES)
  pseudoFilters: Record<PseudoKey, PseudoFilterState>;
  onTogglePseudo: (key: PseudoKey) => void;
  onUpdatePseudoMin: (key: PseudoKey, value: string) => void;
  // True once the user has pressed the lookup hotkey (even on blank space)
  tradeViewActivated?: boolean;
  // poe.ninja price of a price-checked unique (shown under the item header)
  uniquePrice?: UniquePriceLookup | null;
  uniquePriceLoading?: boolean;
  uniquePriceError?: string | null;
  // Current game version (needed in blank mode when item is null)
  isPoe2?: boolean;
  // Clear all filters and return to blank state
  onClear?: () => void;
  /** Open the editor blank, without an item (the empty view's "New search") */
  onNewSearch?: () => void;

  // Tab state
  activeTab: TradeTab;
  onTabChange: (tab: TradeTab) => void;

  // Mod state
  enabledMods: Set<number>;
  modAdjustments: Map<number, { min?: number; max?: number }>;
  modTiers: Map<number, ModHighlightTierType>;
  fracturedAsExplicit: Set<number>;
  modSearchability?: boolean[];
  /** Per mod: false = its trade stat has no number (yes/no) */
  modValued?: boolean[];
  uniqueKindMods?: boolean[];

  // Additional (manually-added) stat filters
  additionalFilters: AdditionalModFilter[];
  additionalFilterResetKey?: number;
  onAddAdditionalFilter: (result: FilterSearchResult, query?: string) => void;
  /** Change an added stat to another in its place */
  onReplaceAdditionalFilter?: (oldId: string, result: FilterSearchResult, query: string) => void;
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
  /** What the results' search filtered on (columns of the result list) */
  resultColumns?: ResultColumn[];
  /** How the results are sorted, and re-sorting by a column */
  resultSort?: ResultSort;
  onSortResults?: (col: ResultColumn | null) => void;
  sortingKey?: string | null;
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
  /** "Search Items": a unique (name + base), a base (name null), or null to clear */
  onSelectItem: (r: ItemSearchResult | null) => void;
  onCycleRarity: (direction: 1 | -1) => void;
  onSearchItems: (query: string, categoryFilter: string) => Promise<ItemSearchResult[]>;
  onCycleFilterState: (field: string) => void;
  /** The Influence section is off: its choices are kept but searched as "Any" */
  influenceOff?: boolean;
  onInfluenceOffChange?: (off: boolean) => void;
  /** Set a tri-state search toggle directly ("any" | "true" | "false") */
  onSetFilterState: (field: string, value: string) => void;
  onSetRarity: (value: string) => void;
  onToggleImbuedSupport: () => void;
  // Data-driven filter sections (GGG definitions + generic selections)
  filterDefs: FilterGroupDef[] | null;
  filterSelections: FilterSelectionState;
  onFilterSelectionsChange: (update: (s: FilterSelectionState) => FilterSelectionState) => void;
  showAllFilters: boolean;
  onShowAllFiltersChange: (v: boolean) => void;
  /** Result cards: price in the game's base unit (PoE2 ex, PoE1 c) from live rates */
  priceInBase?: (amount: number, currency: string) => { value: number; unit: string } | null;
  // Saved searches
  defaultSaveName: string;
  defaultSaveGroup: string;
  savedSearchGroups: string[];
  editingSaved: { id: string; name: string; group: string } | null;
  onSaveSearch: (name: string, group: string, asNew: boolean) => Promise<string | null>;
  /** Start a live search with the current filters */
  onGoLive?: () => void;
  /** True while a live search is being started */
  isStartingLive?: boolean;
  /** Set while a live search's filters are being edited (Edit in the Live tab) */
  editingLiveName?: string | null;
  onCancelLiveEdit?: () => void;
  // Extra stat groups (Not / If / Count / Weighted Sum)
  statGroups: StatGroupState[];
  onStatGroupsChange: (update: (groups: StatGroupState[]) => StatGroupState[]) => void;
  /** How the main Stat Filters list matches (And / Not / If / Count) */
  mainStatGroup: MainGroupState;
  onMainStatGroupChange: (g: MainGroupState) => void;
  // Pagination props (for results tab)
  hasSearched: boolean;
  loadedCount: number;
  searchInfo: { queryId: string; total: number; query?: unknown; searchedAt?: number; freshAfter?: number | null } | null;
  /** "Search again" on a reused quick-check search: a fresh search */
  onSearchAgain?: () => void;
  allResultIds: string[];
  isLoadingMore: boolean;
  onLoadMore: (count?: number) => void;
  // Results interaction (star/expand)
  starredItems: Map<string, TradeResultItem>;
  onToggleStar: (id: string) => void;
  onClearStarred: () => void;
  /** Compare tab: show a starred listing's card in the Search tab */
  onShowResult?: (id: string) => void;
  expandedResultId: string | null;
  onToggleExpand: (id: string) => void;
  descriptiveAffixLabels?: boolean;
  searchByTier?: boolean;
  onToggleSearchByTier?: () => void;

  // Browser tab
  browserContainerRef?: (el: HTMLDivElement) => void;
  /** The trade site is hidden for a popup drawn where it sits (e.g. the rate breakdown) */
  browserCovered?: boolean;

  // Rate limit state (shown in tab text)
  isRateLimited?: boolean;
  isRateWaiting?: boolean;
  rateLimitCountdown?: number;
  rateWaitCountdown?: number;

  // Purchase / auth props
  onPurchaseClick?: (result: TradeResultItem) => void;
  /** "Check if still listed" in a result's details: is the listing still listed? */
  onRefreshListing?: (result: TradeResultItem) => void;
  /** A result's mods → the stat filters (to narrow the search) */
  onAddModsToFilters?: (result: TradeResultItem) => void;
  purchaseStates?: Map<string, 'idle' | 'loading' | 'success' | 'error'>;
  isTradeAuthed?: boolean | null;
  /** The item is the guides' example item (Getting Started), not one copied in game */
  isExampleItem?: boolean;
}

/** A click anywhere on a chip (its label, the padding) focuses its field,
 *  except on the field itself, its clear button or its list. */
const focusChipField = (e: MouseEvent, input: HTMLInputElement | undefined) => {
  if ((e.target as HTMLElement).closest("input, button, ul")) return;
  e.preventDefault(); // keep the focus where it lands
  input?.focus();
};

/** Category selector with dropdown autocomplete (↑ / ↓, Enter, Esc) */
function CategorySelector(chipProps: {
  value: string;
  isPoe2: boolean;
  onSelect: (value: string) => void;
}) {
  const [query, setQuery] = createSignal("");
  const [open, setOpen] = createSignal(false);
  const [focused, setFocused] = createSignal(false);
  const [active, setActive] = createSignal(0);
  let inputEl: HTMLInputElement | undefined;
  let listEl: HTMLUListElement | undefined;
  /** Typed in since it got focus: only then does Tab complete (tabbing through doesn't pick) */
  let typed = false;
  const moveTo = (i: number) => {
    setOpen(true);
    setActive(i);
    queueMicrotask(() => listEl?.children[i]?.scrollIntoView({ block: "nearest" }));
  };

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
    <div
      class={`item-search-chip item-search-chip--category${hasValue() ? " item-search-chip--active" : ""}`}
      onMouseDown={(e) => focusChipField(e, inputEl)}
    >
      <span class="search-toggle__label">Item Category</span>
      <div class="item-search-chip__input-wrap">
        <input
          ref={inputEl}
          type="text"
          class="item-search-chip__input"
          value={query()}
          placeholder="Any category"
          aria-label="Item category"
          onInput={(e) => { typed = true; setQuery(e.currentTarget.value); setOpen(true); setActive(0); }}
          onFocus={() => { typed = false; setFocused(true); setOpen(true); setActive(0); }}
          onBlur={() => { setTimeout(() => { setFocused(false); setOpen(false); }, 150); }}
          onKeyDown={(e) => {
            const n = results().length;
            if (e.key === "ArrowDown" && n) { e.preventDefault(); moveTo(open() ? (active() + 1) % n : 0); }
            else if (e.key === "ArrowUp" && n) { e.preventDefault(); moveTo((active() - 1 + n) % n); }
            else if (e.key === "Enter" && open() && n) { e.preventDefault(); select(results()[active()]); }
            // Tab completes: picks the highlighted suggestion, then moves on as usual
            else if (e.key === "Tab" && !e.shiftKey && typed && open() && n) { select(results()[active()]); }
            else if (e.key === "Escape") { setOpen(false); }
          }}
        />
        <Show when={hasValue()}>
          <button class="item-search-chip__clear" onClick={clear} aria-label="Clear category" data-tip="Clear category">×</button>
        </Show>
      </div>
      <Show when={open() && results().length > 0}>
        <ul class="item-search-chip__dropdown" role="listbox" ref={listEl}>
          <For each={results()}>{(entry, i) => (
            <li
              class="item-search-chip__option"
              classList={{ "item-search-chip__option--selected": i() === active() }}
              role="option"
              aria-selected={i() === active()}
              onMouseDown={(e) => { e.preventDefault(); select(entry); }}
              onMouseEnter={() => setActive(i())}
            >
              {entry.label}
            </li>
          )}</For>
        </ul>
      </Show>
    </div>
  );
}

/** In-game style "Search Items": uniques (name + base) and base types, with
 *  keyboard navigation (↑/↓, Enter, Esc). Picking a unique searches its name. */
function ItemSearch(chipProps: {
  /** Picked unique name (null for a base or nothing) */
  name: string | null;
  /** Picked base type ("" = any) */
  baseType: string;
  categoryFilter: string;
  onSelect: (r: ItemSearchResult | null) => void;
  onSearch: (query: string, categoryFilter: string) => Promise<ItemSearchResult[]>;
}) {
  const label = () => (chipProps.name ? `${chipProps.name} ${chipProps.baseType}` : chipProps.baseType);
  const [query, setQuery] = createSignal("");
  const [open, setOpen] = createSignal(false);
  const [focused, setFocused] = createSignal(false);
  const [results, setResults] = createSignal<ItemSearchResult[]>([]);
  const [active, setActive] = createSignal(0);
  let debounceTimer: ReturnType<typeof setTimeout> | undefined;
  let seq = 0;
  let inputEl: HTMLInputElement | undefined;
  /** Typed in since it got focus: only then does Tab complete */
  let typed = false;

  // Sync with external changes (item loaded, cleared) while not typing
  createEffect(() => {
    const v = label();
    if (!focused()) setQuery(v);
  });

  const runSearch = (q: string) => {
    clearTimeout(debounceTimer);
    const mine = ++seq;
    debounceTimer = setTimeout(async () => {
      try {
        const r = await chipProps.onSearch(q, chipProps.categoryFilter);
        if (mine !== seq) return; // a newer search is running
        setResults(r);
        setActive(0);
        setOpen(r.length > 0);
      } catch (e) {
        console.error("[ItemSearch] search failed:", e);
        if (mine === seq) { setResults([]); setOpen(false); }
      }
    }, 150);
  };

  onCleanup(() => clearTimeout(debounceTimer));

  const hasValue = () => !!chipProps.name || chipProps.baseType !== "";

  const select = (r: ItemSearchResult) => {
    chipProps.onSelect(r);
    setQuery(r.name ? `${r.name} ${r.type}` : r.type);
    setOpen(false);
  };
  const clear = (e: MouseEvent) => {
    e.stopPropagation();
    chipProps.onSelect(null);
    setQuery("");
    setResults([]);
    setOpen(false);
  };

  return (
    <div
      class={`item-search-chip item-search-chip--base${chipProps.name || chipProps.baseType ? " item-search-chip--active" : ""}`}
      data-guide="trade.item-search"
      onMouseDown={(e) => focusChipField(e, inputEl)}
    >
      <span class="search-toggle__label">Search Items</span>
      <div class="item-search-chip__input-wrap">
        <input
          ref={inputEl}
          type="text"
          class="item-search-chip__input"
          value={query()}
          placeholder="Unique name or base type"
          aria-label="Search items: unique name or base type"
          onInput={(e) => { typed = true; setQuery(e.currentTarget.value); setFocused(true); runSearch(e.currentTarget.value); }}
          onFocus={() => { typed = false; setFocused(true); runSearch(query()); }}
          onBlur={() => { setTimeout(() => { setFocused(false); setOpen(false); }, 150); }}
          onKeyDown={(e) => {
            const n = results().length;
            if (e.key === "ArrowDown" && n) { e.preventDefault(); setOpen(true); setActive((x) => (x + 1) % n); }
            else if (e.key === "ArrowUp" && n) { e.preventDefault(); setOpen(true); setActive((x) => (x - 1 + n) % n); }
            else if (e.key === "Enter" && open() && n) { e.preventDefault(); select(results()[active()]); }
            // Tab completes: picks the highlighted suggestion, then moves on as usual
            else if (e.key === "Tab" && !e.shiftKey && typed && open() && n) { select(results()[active()]); }
            else if (e.key === "Escape") { setOpen(false); }
          }}
        />
        <Show when={hasValue()}>
          <button class="item-search-chip__clear" onClick={clear} data-tip="Clear" aria-label="Clear item search">×</button>
        </Show>
      </div>
      <Show when={open() && results().length > 0}>
        <ul class="item-search-chip__dropdown" role="listbox">
          <For each={results()}>{(r, i) => (
            <li
              class="item-search-chip__option"
              classList={{ "item-search-chip__option--selected": i() === active() }}
              role="option"
              aria-selected={i() === active()}
              onMouseDown={(e) => { e.preventDefault(); select(r); }}
              onMouseEnter={() => setActive(i())}
            >
              <Show when={r.name} fallback={r.type}>
                <span class="item-search-chip__unique">{r.name}</span>{" "}
                <span class="item-search-chip__unique-base">{r.type}</span>
              </Show>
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
/**
 * Influence (PoE1; an Agora extra: GGG's filter list has no Shaper / Elder /
 * Conqueror filter, Agora searches them through pseudo stats). Drawn like the
 * GGG filter sections (TradeFilterSections): unticked and muted while every
 * influence is "Any", ticked once one is set, and unticking a used section
 * keeps the choices but searches them as "Any" (influenceOff, AppRefactored).
 * Opens by itself when an influence is set, and stays open for the item.
 */
function InfluenceSection(sp: {
  item: ItemData | null;
  count: number;
  off: boolean;
  onOffChange: (off: boolean) => void;
  children: JSX.Element;
}) {
  const [override, setOverride] = createSignal<boolean | null>(null);
  const [autoOpened, setAutoOpened] = createSignal(false);
  createEffect(on(() => sp.item, () => { setOverride(null); setAutoOpened(false); }, { defer: true }));
  createEffect(() => { if (sp.count > 0) setAutoOpened(true); });
  const open = () => override() ?? (autoOpened() || sp.count > 0);
  const idle = () => !sp.off && sp.count === 0;
  const toggleOpen = () => setOverride(!open());
  return (
    <section class="tf-section" classList={{ "tf-section--open": open(), "tf-section--off": sp.off, "tf-section--idle": idle() }}>
      <div
        class="tf-section__header"
        role="button"
        tabIndex={0}
        aria-expanded={open()}
        onClick={toggleOpen}
        onKeyDown={(e) => {
          if (e.target !== e.currentTarget) return;
          if (e.key === "Enter" || e.key === " ") { e.preventDefault(); toggleOpen(); }
        }}
      >
        <span class="tf-section__title">Influence</span>
        <Show when={sp.count > 0}>
          <span class="tf-section__badge" data-tip={`${sp.count} set`}>{sp.count}</span>
        </Show>
        <label
          class="tf-section__enable"
          data-tip={
            sp.off ? "Section off: its choices are kept but not searched"
              : idle() ? "Not used: every influence is Any. Set one to use it."
              : "Section on"
          }
          onClick={(e) => e.stopPropagation()}
        >
          <input
            type="checkbox"
            checked={!sp.off && !idle()}
            aria-label="Use Influence"
            onChange={(e) => {
              if (idle()) {
                if (e.currentTarget.checked) setOverride(true); // nothing to switch on: open it
              } else {
                sp.onOffChange(!e.currentTarget.checked);
              }
              e.currentTarget.checked = !sp.off && !idle();
            }}
          />
        </label>
        <span class="tf-section__chevron" aria-hidden="true">›</span>
      </div>
      <Show when={open()}>
        <div class="tf-grid">
          <Show when={sp.off}>
            <p class="tf-section__off-note">Section off: these choices are kept but not searched. Tick the box above to use them.</p>
          </Show>
          <div class="tf-row tf-row--full influence-chips">{sp.children}</div>
        </div>
      </Show>
    </section>
  );
}

export function TradeView(props: TradeViewProps) {
  // Tier highlighting is only shown in mapcheck view and Mods tab, not on Trade tab
  const showTierHighlight = () => false;

  // Starred listings waiting in Compare: the tab glows softly while there are
  // any (and you're elsewhere), and pings once each time one is added (user,
  // Dec 5 2026: the count alone was easy to miss in some themes)
  const compareWaiting = () => props.starredItems.size > 0 && props.activeTab !== 'compare';
  const [comparePing, setComparePing] = createSignal(false);
  let pingTimer: number | undefined;
  createEffect(on(() => props.starredItems.size, (size, prev) => {
    if (prev === undefined || size <= prev) return;
    setComparePing(false);
    window.clearTimeout(pingTimer);
    // Off for a frame, so a second star restarts the animation
    requestAnimationFrame(() => {
      setComparePing(true);
      pingTimer = window.setTimeout(() => setComparePing(false), 1000);
    });
  }));
  onCleanup(() => window.clearTimeout(pingTimer));

  // Each tab scrolls by itself and keeps its place. A new item starts at the top
  // of the filters, a new search at the top of the results; a hidden element
  // can't be scrolled, so that waits until its tab is shown.
  let filtersEl: HTMLDivElement | undefined;
  let resultsEl: HTMLDivElement | undefined;
  const toTop = new Set<TradeTab>();
  const scrollShownTab = () => {
    const el = props.activeTab === 'filters' ? filtersEl : props.activeTab === 'results' ? resultsEl : undefined;
    if (el && toTop.delete(props.activeTab)) el.scrollTop = 0;
  };
  createEffect(on(() => props.additionalFilterResetKey, () => { toTop.add('filters'); scrollShownTab(); }, { defer: true }));
  createEffect(on(() => props.isSearching, (searching) => { if (searching) { toTop.add('results'); scrollShownTab(); } }, { defer: true }));
  createEffect(on(() => props.activeTab, scrollShownTab, { defer: true }));

  // Show content once an item is loaded OR the lookup hotkey has been pressed
  const showContent = () => Boolean(props.item) || Boolean(props.tradeViewActivated);

  // Use item's game version if available, otherwise fall back to prop
  const isPoe2 = () => props.item?.is_poe2 ?? props.isPoe2 ?? false;

  /** Lore: a unique's whole description (it's all lore; unquoted lore reads
   *  as "detail", so the category can't tell it apart) and any item's flavour
   *  lines. Behind an "i" by the name, not a block under the mods (user,
   *  Dec 5 2026, as in the Currency view). */
  const isLore = (line: DescriptionLine) => props.item?.flag.unique === true || line.category === "flavor";
  const loreText = (): string =>
    (props.item?.description ?? []).filter((l) => l?.text && isLore(l)).map((l) => l.text).join("\n");

  /** Description lines shown under the mods: what isn't lore (a gem's
   *  description, a divination card's reward, a currency's effect) */
  const descriptionLines = (): DescriptionLine[] => {
    const lines: DescriptionLine[] = [];
    if (!props.item) return lines;
    if (props.item.description && props.item.description.length > 0) {
      for (const line of props.item.description) {
        if (line && line.text && !isLore(line)) lines.push(line);
      }
    }
    return lines;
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
          <p class="trade-view__empty-hint">Press {hotkeyText("quickcheck", "Ctrl+D")} in Path of Exile to look up an item</p>
          <p class="trade-view__empty-hint">Press {hotkeyText("mapquickcheck", "Ctrl+X")} to check a map, waystone or tablet</p>
          <Show when={props.onNewSearch}>
            <div class="trade-view__new-search">
              <button
                type="button"
                class="searches-view__btn searches-view__btn--primary"
                data-guide="trade.new-search"
                onClick={() => props.onNewSearch!()}
              >
                New search
              </button>
              <p class="trade-view__empty-hint">Or build a search by hand: pick an item type, add stats, then search or save it</p>
            </div>
          </Show>
        </div>
      </Show>

      {/* Main Content - shown when item loaded OR when manually activated */}
      <Show when={showContent()}>
        <>
          {/* Tab Bar */}
          <div class="trade-tabs" data-guide="trade.tabs">
            <button
              class="trade-tabs__tab"
              data-guide="trade.tab.filters"
              classList={{ 'trade-tabs__tab--active': props.activeTab === 'filters' }}
              onClick={() => props.onTabChange('filters')}
            >
              <span class="trade-tabs__label">Filters</span>
            </button>
            <button
              class="trade-tabs__tab"
              classList={{
                'trade-tabs__tab--active': props.activeTab === 'results',
                'trade-tabs__tab--disabled': props.isSearching || props.isRateLimited || props.isRateWaiting,
              }}
              onClick={() => props.onTabChange('results')}
              data-guide="trade.tab.search"
              disabled={props.isSearching || props.isRateLimited || props.isRateWaiting}
              title={props.activeTab === 'results' && !props.isSearching ? 'Click to refresh' : undefined}
            >
              <span class="trade-tabs__label">
              {props.isRateLimited && props.activeTab === 'results'
                ? `Blocked (${props.rateLimitCountdown}s)`
                : props.isRateWaiting && props.activeTab === 'results'
                  ? `Wait (${props.rateWaitCountdown}s)`
                  : props.isSearching && props.activeTab === 'results'
                    ? 'Searching...'
                    : 'Search'}
              <Show when={props.totalResults > 0 && !props.isSearching}>
                <span class="trade-tabs__badge">{props.totalResults}</span>
              </Show>
              <Show when={props.searchError && props.activeTab === 'results'}>
                <span class="trade-tabs__error" data-tip={props.searchError!}>!</span>
              </Show>
              <Show when={props.activeTab === 'results' && props.isSearching}>
                <span class="trade-tabs__spinner" />
              </Show>
              <Show when={props.activeTab === 'results' && !props.isSearching && !props.isRateLimited && !props.isRateWaiting}>
                <span class="trade-tabs__refresh-icon">&#x21bb;</span>
              </Show>
              </span>
            </button>
            <button
              class="trade-tabs__tab"
              classList={{
                'trade-tabs__tab--active': props.activeTab === 'browser',
                'trade-tabs__tab--disabled': props.isSearching || props.isRateLimited || props.isRateWaiting,
              }}
              onClick={() => props.onTabChange('browser')}
              data-guide="trade.tab.site"
              disabled={props.isSearching || props.isRateLimited || props.isRateWaiting}
              title={props.activeTab === 'browser' && !props.isSearching ? 'Click to refresh' : undefined}
            >
              <span class="trade-tabs__label">
              {props.isRateLimited && props.activeTab === 'browser'
                ? `Blocked (${props.rateLimitCountdown}s)`
                : props.isRateWaiting && props.activeTab === 'browser'
                  ? `Wait (${props.rateWaitCountdown}s)`
                  : props.isSearching && props.activeTab === 'browser'
                    ? 'Searching...'
                    : 'Trade Site'}
              <Show when={props.searchError && props.activeTab === 'browser'}>
                <span class="trade-tabs__error" data-tip={props.searchError!}>!</span>
              </Show>
              <Show when={props.activeTab === 'browser' && props.isSearching}>
                <span class="trade-tabs__spinner" />
              </Show>
              <Show when={props.activeTab === 'browser' && !props.isSearching && !props.isRateLimited && !props.isRateWaiting}>
                <span class="trade-tabs__refresh-icon">&#x21bb;</span>
              </Show>
              </span>
            </button>
            {/* Starred listings side by side (the comparison used to push the results down) */}
            <button
              class="trade-tabs__tab"
              data-guide="trade.tab.compare"
              classList={{
                'trade-tabs__tab--active': props.activeTab === 'compare',
                'trade-tabs__tab--waiting': compareWaiting(),
                'trade-tabs__tab--ping': compareWaiting() && comparePing(),
              }}
              onClick={() => props.onTabChange('compare')}
              data-tip={props.starredItems.size > 0
                ? `${props.starredItems.size} starred listing${props.starredItems.size === 1 ? "" : "s"} waiting: compare them side by side`
                : "Compare the listings you starred (☆) in Search"}
            >
              <span class="trade-tabs__label">
                Compare
                <Show when={props.starredItems.size > 0}>
                  <span class="trade-tabs__badge">{props.starredItems.size}</span>
                </Show>
              </span>
            </button>
            {/* Not on the Trade Site tab: the native webview would cover the form */}
            <Show when={props.activeTab !== 'browser'}>
              <SaveSearchButton
                defaultName={props.defaultSaveName}
                defaultGroup={props.defaultSaveGroup}
                groups={props.savedSearchGroups}
                editing={props.editingSaved}
                onSave={props.onSaveSearch}
              />
              <Show when={props.onGoLive}>
                <button
                  class="trade-tabs__clear-btn trade-tabs__live-btn"
                  data-guide="trade.live"
                  classList={{ 'trade-tabs__live-btn--editing': !!props.editingLiveName }}
                  onClick={() => props.onGoLive!()}
                  disabled={props.isStartingLive}
                  data-tip={props.editingLiveName
                    ? `Apply these filters to the live search "${props.editingLiveName}"`
                    : "Watch these filters live: new listings appear in the Live tab as soon as they're listed"}
                >
                  {props.isStartingLive ? (props.editingLiveName ? 'Updating…' : 'Starting…') : (props.editingLiveName ? '⚡ Update live search' : '⚡ Live')}
                </button>
                <Show when={props.editingLiveName && props.onCancelLiveEdit}>
                  <button
                    class="trade-tabs__clear-btn"
                    aria-label="Stop editing the live search"
                    data-tip="Stop editing the live search (it keeps running unchanged)"
                    onClick={() => props.onCancelLiveEdit!()}
                  >
                    ✕
                  </button>
                </Show>
              </Show>
            </Show>
            <Show when={props.onClear}>
              <button class="trade-tabs__clear-btn" onClick={() => props.onClear!()}>Clear</button>
            </Show>
          </div>

          {/* Filters Tab Content - always rendered, hidden via CSS for scroll preservation */}
          <div class="trade-tab-content" ref={filtersEl} classList={{ 'trade-tab-content--hidden': props.activeTab !== 'filters' }}>
            {/* Item Header (name, rarity, influences, class/base, display-only stats) */}
            <Show when={props.item && props.isExampleItem}>
              <p class="trade-view__example" role="note">
                Example item from the guide. Press {hotkeyText("run", "Ctrl+Shift+D")} on an item in the game to check your own.
              </p>
            </Show>
            <Show when={props.item}>
              <ItemHeader item={props.item!} lore={loreText() || undefined} />
            </Show>

            {/* Uniques: poe.ninja's price right away, before any trade search */}
            <Show when={props.item?.flag.unique && (props.uniquePrice || props.uniquePriceLoading || props.uniquePriceError)}>
              <UniquePriceCard
                lookup={props.uniquePrice ?? null}
                loading={!!props.uniquePriceLoading}
                error={props.uniquePriceError ?? null}
                isPoe2={isPoe2()}
              />
            </Show>

            {/* Filter sections, rendered from GGG's filter definitions (all filters the
                trade site offers; see utils/tradeFilters.ts + TradeFilterSections). */}
            <TradeFilterSections
              defs={props.filterDefs}
              isPoe2={isPoe2()}
              item={props.item}
              statFilters={props.statFilters}
              onToggleStatFilter={props.onToggleStatFilter}
              onUpdateStatMin={props.onUpdateStatMin}
              onUpdateStatMax={props.onUpdateStatMax}
              toggles={props.searchToggles as unknown as Record<string, string>}
              onSetToggle={props.onSetFilterState}
              onSetRarity={props.onSetRarity}
              onSetCategory={props.onSetCategory}
              selections={props.filterSelections}
              onSelectionsChange={props.onFilterSelectionsChange}
              showAll={props.showAllFilters}
              onShowAllChange={props.onShowAllFiltersChange}
              typeExtrasActive={props.searchToggles.base_type_value || props.filterSelections.name ? 1 : 0}
              typeExtras={
                <ItemSearch
                  name={props.filterSelections.name}
                  baseType={props.searchToggles.base_type_value}
                  categoryFilter={props.searchToggles.category_value}
                  onSelect={props.onSelectItem}
                  onSearch={props.onSearchItems}
                />
              }
              typeCategory={<CategorySelector value={props.searchToggles.category_value} isPoe2={isPoe2()} onSelect={props.onSetCategory} />}
            />

            <div class="filter-sections">
              {/* Influence - PoE1 only (Agora extra; not a section on the trade site) */}
              <Show when={!isPoe2()}>
                <InfluenceSection
                  item={props.item}
                  count={influenceFiltersActive()}
                  off={!!props.influenceOff}
                  onOffChange={(off) => props.onInfluenceOffChange?.(off)}
                >
                  <TriStateChip label="Shaper" state={props.searchToggles.shaper} onCycle={() => props.onCycleFilterState('shaper')} />
                  <TriStateChip label="Elder" state={props.searchToggles.elder} onCycle={() => props.onCycleFilterState('elder')} />
                  <TriStateChip label="Crusader" state={props.searchToggles.crusader} onCycle={() => props.onCycleFilterState('crusader')} />
                  <TriStateChip label="Redeemer" state={props.searchToggles.redeemer} onCycle={() => props.onCycleFilterState('redeemer')} />
                  <TriStateChip label="Hunter" state={props.searchToggles.hunter} onCycle={() => props.onCycleFilterState('hunter')} />
                  <TriStateChip label="Warlord" state={props.searchToggles.warlord} onCycle={() => props.onCycleFilterState('warlord')} />
                </InfluenceSection>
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
                modValued={props.modValued}
                uniqueKindMods={props.uniqueKindMods}
                descriptiveAffixLabels={props.descriptiveAffixLabels}
                isPoe2={props.item!.is_poe2}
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
              onReplace={props.onReplaceAdditionalFilter}
              onToggle={props.onToggleAdditionalFilter}
              onToggleAll={props.onToggleAllAdditionalFilters}
              onUpdateMin={props.onUpdateAdditionalMin}
              onUpdateMax={props.onUpdateAdditionalMax}
              onSearch={props.onSearchFilters}
              mainGroup={props.mainStatGroup}
              onMainGroupChange={props.onMainStatGroupChange}
              hasItemStats={!!props.item}
            />

            {/* Extra stat groups: Not / If / Count / Weighted Sum (in-game group types) */}
            <StatGroupsEditor groups={props.statGroups} onChange={props.onStatGroupsChange} onSearch={props.onSearchFilters} />

            {/* Manual search with no item: say how to get one instead of a blank void */}
            <Show when={!props.item}>
              <div class="trade-view__manual-hint">
                <p>No item loaded. Hover an item in PoE and press <kbd>{hotkeyText("run", "Ctrl+Shift+D")}</kbd> to price
                  check it, or <kbd>{hotkeyText("mapcheck", "Ctrl+Shift+X")}</kbd> on a map/waystone.</p>
                <p>You can also build a search by hand with the filters above.</p>
              </div>
            </Show>
          </div>

          {/* Compare Tab Content: the decision matrix of starred listings */}
          <Show when={props.activeTab === 'compare'}>
            <div class="trade-tab-content">
              <ComparisonPanel
                starredItems={props.starredItems}
                onRemoveStar={props.onToggleStar}
                onClearAll={props.onClearStarred}
                columns={visibleColumns(props.resultColumns, [...props.starredItems.values()])}
                priceInBase={props.priceInBase}
                onShowListing={props.onShowResult}
                canShowListing={(id) => props.tradeResults.some((r) => r.id === id)}
                onPurchaseClick={props.onPurchaseClick}
                purchaseStates={props.purchaseStates}
                isTradeAuthed={props.isTradeAuthed}
              />
            </div>
          </Show>

          {/* Results Tab Content - always rendered, hidden via CSS for scroll preservation */}
          <div class="trade-tab-content" ref={resultsEl} classList={{ 'trade-tab-content--hidden': props.activeTab !== 'results' }}>
            {/* Trade Results */}
            <Show when={props.tradeResults.length > 0 || props.isSearching || props.searchError || props.hasSearched}>
              <TradeResults
                priceInBase={props.priceInBase}
                results={props.tradeResults}
                columns={props.resultColumns}
                sort={props.resultSort}
                onSort={props.onSortResults}
                sortingKey={props.sortingKey}
                total={props.totalResults}
                ninjaPrice={props.uniquePrice}
                isLoading={props.isSearching}
                error={props.searchError}
                isPoe2={props.isPoe2}
                query={props.searchInfo?.query}
                searchedAt={props.searchInfo?.searchedAt}
                freshAfter={props.searchInfo?.freshAfter}
                onAdjustFilters={() => props.onTabChange('filters')}
                onSearchAgain={props.onSearchAgain}
                waitSecs={props.isRateWaiting ? props.rateWaitCountdown : 0}
                starredItems={props.starredItems}
                onToggleStar={props.onToggleStar}
                onClearStarred={props.onClearStarred}
                expandedId={props.expandedResultId}
                onToggleExpand={props.onToggleExpand}
                onPurchaseClick={props.onPurchaseClick}
                onRefreshListing={props.onRefreshListing}
                onAddModsToFilters={props.onAddModsToFilters}
                searchedUnique={queryUniqueName(props.searchInfo?.query)}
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
          </div>

          {/* Browser Tab Content - placeholder div that the native webview overlays */}
          <div
            class="trade-tab-content trade-tab-content--browser"
            classList={{ 'trade-tab-content--hidden': props.activeTab !== 'browser' }}
            ref={props.browserContainerRef}
          >
            <div class="trade-results__empty">
              {props.browserCovered ? 'The trade site is hidden while the rate breakdown is open.' : 'Loading trade site...'}
            </div>
          </div>
        </>
      </Show>
    </div>
  );
}
