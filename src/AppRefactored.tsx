/**
 * App - Refactored Version
 * Demonstrates the new component architecture with theming
 *
 * NOTE: This is the target architecture. The existing App.tsx still works.
 * To switch to this version:
 * 1. Update index.tsx to import AppRefactored instead of App
 * 2. Update App.css import to styles/index.css
 */

import { createSignal, createMemo, onMount, onCleanup, Show, For, createEffect, untrack, on } from "solid-js";
import { createStore, reconcile } from "solid-js/store";
import { invoke } from "@tauri-apps/api/core";
import { listen, UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";

// New styles system - import each CSS file directly for proper Vite handling
import "./styles/variables.css";
// Design tokens (Dark + Light values): what migrated rules read
import "./styles/tokens.css";
import "./styles/base.css";
import "./styles/layout.css";
import "./styles/components.css";
import "./styles/views.css";
import "./styles/settings.css";
import "./styles/toast.css";
import "./styles/market.css";
import "./styles/guides.css";
// Font roles (game text / labels / UI / numbers): after the component sheets
import "./styles/typography.css";

// Types
import type {
  ItemData,
  ItemCopiedPayload,
  LeagueResult,
  TradeResultItem,
  ResultColumn,
  SearchResult,
  ModAdjustment,
  StatFilter,
  StatFilters,
  ModHighlightTierType,
  AreaModEntry,
  TabletModEntry,
  TabletModList,
  StartupNotificationPayload,
  ViewType,
  ThemeId,
  PricingSnapshot,
  PricingItem,
  UniquePriceLookup,
  HourlyPricePoint,
  FilterSearchResult,
  AdditionalModFilter,
} from "./types";
import { ModHighlightTier } from "./types";

// Utils
import { mapItemClassToCategory } from "./utils/itemCategoryMap";
import { computeSmartDefaults } from "./utils/smartDefaults";
import { emptyGenericValue, emptySelections, exceptionalFilters, initialSelections, toApiSelections, typedStatFiltersForSend } from "./utils/tradeFilters";
import type { FilterGroupDef, FilterSelectionState } from "./utils/tradeFilters";
import { defaultMainGroup, toApiMainGroup, toApiStatGroups } from "./utils/statGroups";
import { applyTransparency, clampTransparency, holdSolid, releaseHold, revealWindow, setGuiding, setPointerInside, setResizing, setSolidOnHover, setSolidOnShow } from "./utils/transparency";
import { DEFAULT_SEARCH_DEFAULTS, defaultBaseType, smartOptionsFrom, withCollapseDefault, type SearchDefaults } from "./utils/searchDefaults";
import type { MainGroupState, StatGroupState } from "./utils/statGroups";
import { PRICE_SORT, isCheapestFirst, nextSort, rollColumns, type ResultSort } from "./utils/resultColumns";
import { showResultCard } from "./components/results/TradeResults";
import { SearchCheckDialog } from "./components/SearchCheckDialog";
import { InfoTip } from "./components/InfoTip";
import { SEARCH_ACCOUNT_TIP, type SearchAccount } from "./types/searchAccount";
import type { ItemSearchResult, PseudoKey, PseudoFilterState } from "./types/trade";
import { PSEUDO_ROWS } from "./components/mods/PseudoModList";

// Theme system
import { savedThemeId } from "./themes";
import { useThemeInit, chooseTheme } from "./hooks";

// Components
import { WindowChrome, Navigation } from "./components/layout";
import { TradeView, ModsView, CurrencyView, StashView } from "./components/views";
import { SearchesView } from "./components/views/SearchesView";
import { LiveView } from "./components/views/LiveView";
import { HelpView } from "./components/views/HelpView";
import { initLiveSearch, liveUnseen, setLiveViewVisible, startLiveSearch, updateLiveSearch } from "./utils/liveSearch";
import { queryTitle } from "./utils/querySummary";
import type { LiveSearchInfo } from "./types";
import { showToast } from "./components/Toast";
import { markListingGone, refreshListings } from "./utils/listingStatus";
import { evaluateAlerts, loadMarket, setMarketToast, unseenAlertCount } from "./utils/market";
import { computeSignals } from "./utils/marketSignals";
import { CURRENCY_NAMES, getCurrencyAbbrev } from "./utils/tradeResultUtils";
import { formatSummaryAmount, summarizePrices } from "./utils/priceSummary";
import { queryStatIds, queryToEditorState } from "./utils/savedSearches";
import type { DecodedTradeUrl, SavedSearch } from "./utils/savedSearches";
import { SettingsPanel, type SettingsSection } from "./components/SettingsPanel";
import { ToastContainer } from "./components/Toast";
import { TooltipLayer } from "./components/TooltipLayer";
import { GuideLayer } from "./components/guide/GuideLayer";
import {
  activeGuide, guideActive, guideCoversPage, guideDocked, guideKeepsWindowOpen, loadGuideState, noteGuideEvent,
  registerGuideHost, startGuide,
} from "./utils/guides";
import { requestModsSection } from "./components/views/ModsView";
import { requestCurrencyTab } from "./components/views/CurrencyView";
import "./guides";
import type { UpdateInfo, UpdateStatus } from "./types/update";

/** Window resize handles (edge / corner names of the start_window_resize command) */
const RESIZE_HANDLES = ["n", "s", "e", "w", "nw", "ne", "sw", "se"] as const;

function AppRefactored() {
  // Window state
  const [_isClickThrough, setIsClickThrough] = createSignal(true);

  // View navigation
  const [currentView, setCurrentView] = createSignal<ViewType>('trade');
  // The Currency view stays mounted once opened (hidden while another view is
  // shown): rebuilding its table of up to ~1,400 rows on every currency price
  // check was the visible delay.
  const currencyViewMounted = createMemo<boolean>(prev => prev || currentView() === 'currency', false);
  const [showSettings, setShowSettings] = createSignal(false);
  // Section Settings opens on (the header's Update pill opens 'updates'); reset on close
  const [settingsSection, setSettingsSection] = createSignal<SettingsSection | undefined>(undefined);
  createEffect(on(showSettings, (open) => { if (!open) setSettingsSection(undefined); }, { defer: true }));

  // In-app updates: the header pill shows while a check (startup or manual) has found one
  const [availableUpdate, setAvailableUpdate] = createSignal<UpdateInfo | null>(null);
  let unlistenUpdateAvailable: UnlistenFn | null = null;
  let updateListenerDisposed = false;
  onMount(async () => {
    const un = await listen<UpdateInfo>("update-available", (e) => setAvailableUpdate(e.payload));
    if (updateListenerDisposed) un(); else unlistenUpdateAvailable = un;
    // The startup check may have finished before this listener existed
    try {
      const status = await invoke<UpdateStatus>("get_update_status");
      if (status.available) setAvailableUpdate(status.available);
    } catch (e) {
      console.error("[Updater] Failed to read update status:", e);
    }
  });
  onCleanup(() => {
    updateListenerDisposed = true;
    unlistenUpdateAvailable?.();
  });
  const openUpdates = () => {
    setSettingsSection('updates');
    setShowSettings(true);
  };

  type TradeTab = 'filters' | 'results' | 'browser' | 'compare';
  const [activeTradeTab, setActiveTradeTab] = createSignal<TradeTab>('filters');
  const [tradeUrl, setTradeUrl] = createSignal<string | null>(null);
  let browserContainerEl: HTMLDivElement | undefined;

  // Theme state
  const [currentTheme, setCurrentTheme] = createSignal<ThemeId>(savedThemeId());

  // Display settings
  const [autoCloseOnBlur, setAutoCloseOnBlur] = createSignal(true);
  // Text size and transparency in percent, as saved (Settings → Display owns
  // them; kept here for the guides' choices, re-read when a guide step opens)
  const [textScalePct, setTextScalePct] = createSignal(100);
  const [transparencyPct, setTransparencyPct] = createSignal(0);
  const [descriptiveAffixLabels, setDescriptiveAffixLabels] = createSignal(false);

  // Item state
  const [parsedItem, setParsedItem] = createSignal<ItemData | null>(null);
  /** The item on screen is the guides' example item (Getting Started), not a copy from the game */
  const [exampleItem, setExampleItem] = createSignal(false);
  const [mapCheckMode, setMapCheckMode] = createSignal(false);
  // True once CTRL+D has been pressed (even on blank space) — keeps trade UI visible
  const [tradeViewActivated, setTradeViewActivated] = createSignal(false);

  // Mod state
  const [enabledMods, setEnabledMods] = createSignal<Set<number>>(new Set());
  /** A unique's rolling mods: result columns without narrowing the search
   *  (search_trade `compareModIndices`: a count group with min 0). Set by the
   *  smart defaults; no control of its own. */
  const [comparedMods, setComparedMods] = createSignal<Set<number>>(new Set());
  /** Those that aren't also filtered (a filtered mod is a column anyway) */
  const compareModIndicesForSend = () => {
    const list = Array.from(comparedMods()).filter(i => !enabledMods().has(i)).sort((a, b) => a - b);
    return list.length > 0 ? list : null;
  };
  const [modAdjustments, setModAdjustments] = createSignal<Map<number, { min?: number; max?: number }>>(new Map());
  const [modTiers, setModTiers] = createSignal<Map<number, ModHighlightTierType>>(new Map());
  // Fractured mod override: set of mod indices where fractured mods should search as Explicit
  const [fracturedAsExplicit, setFracturedAsExplicit] = createSignal<Set<number>>(new Set());
  // Mod searchability: which mods exist in the trade API filter database
  const [modSearchability, setModSearchability] = createSignal<boolean[]>([]);
  /** Per mod: false when its trade stat has no number (yes/no: no Min / Max or Compare) */
  const [modValued, setModValued] = createSignal<boolean[]>([]);
  // Unique-kind mods: mods inherent to a unique item (always present on every copy)
  const [uniqueKindMods, setUniqueKindMods] = createSignal<boolean[]>([]);
  // poe.ninja price of the price-checked unique (UniquePriceCard)
  const [uniquePrice, setUniquePrice] = createSignal<UniquePriceLookup | null>(null);
  const [uniquePriceLoading, setUniquePriceLoading] = createSignal(false);
  const [uniquePriceError, setUniquePriceError] = createSignal<string | null>(null);
  let uniquePriceGen = 0;
  /** Price a unique from poe.ninja (the backend answers from its cached table,
   *  so this is instant after startup). Only the latest request may write. */
  const lookupUniquePrice = (item: ItemData | null) => {
    const g = ++uniquePriceGen;
    setUniquePrice(null);
    setUniquePriceError(null);
    if (!item || !item.flag.unique) {
      setUniquePriceLoading(false);
      return;
    }
    setUniquePriceLoading(true);
    invoke<UniquePriceLookup>("lookup_unique_price", { item, league: selectedLeague() })
      .then(r => { if (g === uniquePriceGen) setUniquePrice(r); })
      .catch(e => { if (g === uniquePriceGen) setUniquePriceError(String(e)); })
      .finally(() => { if (g === uniquePriceGen) setUniquePriceLoading(false); });
  };
  // Search by tier toggle: when true, sliders snap to tier positions
  const [searchByTier, setSearchByTier] = createSignal(false);
  // Area mod pool (all known map/waystone mods from RePoE)
  const [areaMods, setAreaMods] = createSignal<AreaModEntry[]>([]);
  // PoE2 tablet mods (Mods view → Tablets); null for PoE1 / not loaded
  const [tabletMods, setTabletMods] = createSignal<TabletModList | null>(null);

  // Additional (manually-added) stat filters from the filter search UI
  const [additionalFilters, setAdditionalFilters] = createStore<AdditionalModFilter[]>([]);
  const [itemParseKey, setItemParseKey] = createSignal(0);

  // Stat filter state - helper functions
  const createDefaultStatFilter = (): StatFilter => ({
    enabled: false,
    min: null,
    max: null,
  });

  const createDefaultStatFilters = (): StatFilters => ({
    item_level: createDefaultStatFilter(),
    quality: createDefaultStatFilter(),
    armour: createDefaultStatFilter(),
    energy_shield: createDefaultStatFilter(),
    evasion: createDefaultStatFilter(),
    ward: createDefaultStatFilter(),
    spirit: createDefaultStatFilter(),
    block: createDefaultStatFilter(),
    physical_dps: createDefaultStatFilter(),
    elemental_dps: createDefaultStatFilter(),
    total_dps: createDefaultStatFilter(),
    crit_chance: createDefaultStatFilter(),
    attack_speed: createDefaultStatFilter(),
    map_tier: createDefaultStatFilter(),
    area_level: createDefaultStatFilter(),
    waystone_drop_chance: createDefaultStatFilter(),
    monster_pack_size: createDefaultStatFilter(),
    magic_monsters: createDefaultStatFilter(),
    rare_monsters: createDefaultStatFilter(),
    item_rarity_bonus: createDefaultStatFilter(),
    item_quantity_bonus: createDefaultStatFilter(),
    more_maps: createDefaultStatFilter(),
    more_scarabs: createDefaultStatFilter(),
    sockets: createDefaultStatFilter(),
    links: createDefaultStatFilter(),
    gem_level: createDefaultStatFilter(),
    memory_strands: createDefaultStatFilter(),
    req_level: createDefaultStatFilter(),
    req_str: createDefaultStatFilter(),
    req_dex: createDefaultStatFilter(),
    req_int: createDefaultStatFilter(),
  });

  const initStatFiltersFromItem = (item: ItemData): StatFilters => {
    const filters = createDefaultStatFilters();
    // Pre-populate min values from item stats (user can adjust)
    if (item.item_level) filters.item_level.min = item.item_level;
    if (item.quality) filters.quality.min = item.quality;
    if (item.armour) filters.armour.min = item.armour;
    if (item.energy_shield) filters.energy_shield.min = item.energy_shield;
    if (item.evasion) filters.evasion.min = item.evasion;
    if (item.spirit) filters.spirit.min = item.spirit;
    if (item.block) filters.block.min = item.block;
    if (item.crit_chance) filters.crit_chance.min = item.crit_chance;
    if (item.attack_speed) filters.attack_speed.min = item.attack_speed;
    if (item.map_tier) {
      filters.map_tier.min = item.map_tier;
      if (item.flag.map || item.flag.waystones) filters.map_tier.enabled = true;
    }
    if (item.area_level) filters.area_level.min = item.area_level;
    if (item.waystone_drop_chance) filters.waystone_drop_chance.min = item.waystone_drop_chance;
    if (item.monster_pack_size) filters.monster_pack_size.min = item.monster_pack_size;
    if (item.magic_monsters) filters.magic_monsters.min = item.magic_monsters;
    if (item.rare_monsters) filters.rare_monsters.min = item.rare_monsters;
    if (item.item_rarity_bonus) filters.item_rarity_bonus.min = item.item_rarity_bonus;
    if (item.item_quantity_bonus) filters.item_quantity_bonus.min = item.item_quantity_bonus;
    if (item.more_maps) filters.more_maps.min = item.more_maps;
    if (item.more_scarabs) filters.more_scarabs.min = item.more_scarabs;
    if (item.socket_count) {
      filters.sockets.min = item.socket_count;
      if (!item.is_poe2 && item.socket_count >= 5) filters.sockets.enabled = true;
    }
    // PoE2 exceptional gear: extra sockets, quality over 20%
    const exceptional = exceptionalFilters(item);
    if (exceptional.sockets) filters.sockets.enabled = true;
    if (exceptional.quality) filters.quality.enabled = true;
    if (item.largest_link) {
      filters.links.min = item.largest_link;
      if (item.largest_link >= 5) filters.links.enabled = true;
    }
    // Ward
    if (item.ward) filters.ward.min = item.ward;
    // Physical DPS needs calculation from physical_damage
    if (item.physical_damage && item.attack_speed) {
      const avgPhys = (item.physical_damage[0] + item.physical_damage[1]) / 2;
      filters.physical_dps.min = Math.round(avgPhys * item.attack_speed);
    }
    // Elemental DPS: (fire + cold + lightning avg) * attack_speed
    if (item.attack_speed) {
      let elemAvg = 0;
      if (item.fire_damage) elemAvg += (item.fire_damage[0] + item.fire_damage[1]) / 2;
      if (item.cold_damage) elemAvg += (item.cold_damage[0] + item.cold_damage[1]) / 2;
      if (item.lightning_damage) elemAvg += (item.lightning_damage[0] + item.lightning_damage[1]) / 2;
      if (elemAvg > 0) filters.elemental_dps.min = Math.round(elemAvg * item.attack_speed);
    }
    // Total DPS: (all damage types avg) * attack_speed
    if (item.attack_speed) {
      let totalAvg = 0;
      if (item.physical_damage) totalAvg += (item.physical_damage[0] + item.physical_damage[1]) / 2;
      if (item.fire_damage) totalAvg += (item.fire_damage[0] + item.fire_damage[1]) / 2;
      if (item.cold_damage) totalAvg += (item.cold_damage[0] + item.cold_damage[1]) / 2;
      if (item.lightning_damage) totalAvg += (item.lightning_damage[0] + item.lightning_damage[1]) / 2;
      if (totalAvg > 0) filters.total_dps.min = Math.round(totalAvg * item.attack_speed);
    }
    // Gem level
    if (item.gem_level) filters.gem_level.min = item.gem_level;
    // Memory strands (PoE1)
    if (item.memory_strands) {
      filters.memory_strands.min = item.memory_strands;
      filters.memory_strands.enabled = true;
    }
    // Requirements
    if (item.required_level) filters.req_level.min = item.required_level;
    if (item.req_str) filters.req_str.min = item.req_str;
    if (item.req_dex) filters.req_dex.min = item.req_dex;
    if (item.req_int) filters.req_int.min = item.req_int;
    // Auto-enable gem-specific defaults
    if (item.flag.gem) {
      if (item.quality) filters.quality.enabled = true;
      if (item.gem_level) filters.gem_level.enabled = true;
    }
    return filters;
  };

  // Stat filter state signal
  const [statFilters, setStatFilters] = createSignal<StatFilters>(createDefaultStatFilters());

  // Pseudo stat filters (Total Life / Resistances / ES). Pre-filled from the item's
  // calculated totals, disabled by default; enabled rows are sent as pseudo.* stats
  // with a minimum only (slider, like modifier rows — max is not offered).
  const emptyPseudoFilters = (): Record<PseudoKey, PseudoFilterState> => ({
    total_life: { enabled: false, min: null, max: null },
    total_elemental_resistance: { enabled: false, min: null, max: null },
    total_resistance: { enabled: false, min: null, max: null },
    total_energy_shield: { enabled: false, min: null, max: null },
  });
  const pseudoFiltersFromItem = (item: ItemData): Record<PseudoKey, PseudoFilterState> => {
    const f = emptyPseudoFilters();
    const ps = item.pseudo_stats;
    if (ps) {
      for (const row of PSEUDO_ROWS) {
        const v = ps[row.key];
        if (v) f[row.key].min = v;
      }
    }
    return f;
  };
  const [pseudoFilters, setPseudoFilters] = createSignal<Record<PseudoKey, PseudoFilterState>>(emptyPseudoFilters());
  const togglePseudoFilter = (key: PseudoKey) => {
    setPseudoFilters(prev => ({ ...prev, [key]: { ...prev[key], enabled: !prev[key].enabled } }));
    setFiltersChanged(true);
  };
  const updatePseudoBound = (key: PseudoKey, bound: 'min' | 'max', value: string) => {
    const n = value === '' ? null : parseFloat(value);
    if (n !== null && isNaN(n)) return;
    setPseudoFilters(prev => ({ ...prev, [key]: { ...prev[key], [bound]: n } }));
    setFiltersChanged(true);
  };
  /** Enabled pseudo rows as additional stat filters for search_trade */
  const buildPseudoFilters = () => {
    const pf = pseudoFilters();
    const ps = parsedItem()?.pseudo_stats;
    return PSEUDO_ROWS
      .filter(row => pf[row.key].enabled)
      .map(row => ({
        id: row.statId,
        min: pf[row.key].min ?? (ps ? ps[row.key] : null),
        max: pf[row.key].max,
        option: null,
      }));
  };

  // Search toggles - which parameters to include in trade search
  // Boolean toggles for category/base/rarity; tri-state strings ("any"|"true"|"false") for misc filters
  interface SearchToggles {
    category_value: string;    // API category, e.g., "accessory.ring"; empty = no filter
    base_type_value: string;   // Base type name, e.g., "Hubris Circlet"; empty = no filter
    rarity_value: string;      // "any"|"normal"|"magic"|"rare"|"unique"|"foil"|"nonunique"
    // Tri-state misc filters: "any" = don't send, "true" = yes, "false" = no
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
    built_in_support: string;  // "any" or support gem name
    // Influence filters (PoE1)
    shaper: string;
    elder: string;
    crusader: string;
    redeemer: string;
    hunter: string;
    warlord: string;
  }

  const defaultTriStateToggles: SearchToggles = {
    category_value: "",
    base_type_value: "",
    rarity_value: "any",
    corrupted: "any",
    mirrored: "any",
    identified: "any",
    synthesised: "any",
    fractured: "any",
    split: "any",
    crafted: "any",
    veiled: "any",
    foulborn: "any",
    foreseeing: "any",
    foil: "any",
    alternate_art: "any",
    transfigured: "any",
    vaal_gem: "any",
    crucible: "any",
    searing: "any",
    tangled: "any",
    scourged: "any",
    built_in_support: "any",
    shaper: "any",
    elder: "any",
    crusader: "any",
    redeemer: "any",
    hunter: "any",
    warlord: "any",
  };

  const [searchToggles, setSearchToggles] = createSignal<SearchToggles>({ ...defaultTriStateToggles });
  // The Influence section switched off (TradeView): its choices stay on screen
  // but the search sends them as "Any", like a GGG filter section that's off.
  // Back on with every fresh set of toggles (new item, Clear, editing a search).
  const [influenceOff, setInfluenceOff] = createSignal(false);
  const INFLUENCE_KEYS = ["shaper", "elder", "crusader", "redeemer", "hunter", "warlord"] as const;
  const searchTogglesForSend = (): SearchToggles => {
    const t = searchToggles();
    if (!influenceOff()) return t;
    const off = { ...t };
    for (const k of INFLUENCE_KEYS) (off as Record<string, string>)[k] = "any";
    return off;
  };

  // League state
  const [leagues, setLeagues] = createSignal<LeagueResult[]>([]);
  const [selectedLeague, setSelectedLeague] = createSignal("Standard");
  /** New leagues found at startup for the game on screen, offered in the banner until answered */
  const [newLeagues, setNewLeagues] = createSignal<LeagueResult[]>([]);
  const [currentGameIsPoe2, setCurrentGameIsPoe2] = createSignal(false);

  // Game the active lookup belongs to: the parsed item's game when one is loaded,
  // otherwise the current game. Use this for EVERY trade/purchase/filter call so
  // no-item (manual) searches never mix PoE1 and PoE2 (league prefix vs isPoe2).
  const activeIsPoe2 = () => parsedItem()?.is_poe2 ?? currentGameIsPoe2();

  // ---- Data-driven trade filters (GGG definitions + generic selections) ----
  const [filterDefsByGame, setFilterDefsByGame] = createSignal<{ poe1: FilterGroupDef[] | null; poe2: FilterGroupDef[] | null }>({ poe1: null, poe2: null });
  const filterDefs = () => (activeIsPoe2() ? filterDefsByGame().poe2 : filterDefsByGame().poe1);
  const [filterSelections, setFilterSelections] = createSignal<FilterSelectionState>(emptySelections());
  // Settings → Search (loaded at startup, refreshed by each lookup and by Settings)
  const [searchDefaults, setSearchDefaults] = createSignal<SearchDefaults>({ ...DEFAULT_SEARCH_DEFAULTS });
  /** Settings changed the defaults: the Listing type and "One listing per
   *  seller" apply to the search on screen too (not only to the next item) */
  const applySearchDefaults = (d: SearchDefaults) => {
    setSearchDefaults(d);
    setFilterSelections(s => withCollapseDefault({ ...s, status: d.listing_status }, d.collapse_by_account));
  };
  const [showAllFilters, setShowAllFilters] = createSignal(false);
  const loadFilterDefs = async () => {
    try {
      const [poe1, poe2] = await Promise.all([
        invoke<FilterGroupDef[] | null>("get_trade_filter_defs", { isPoe2: false }),
        invoke<FilterGroupDef[] | null>("get_trade_filter_defs", { isPoe2: true }),
      ]);
      setFilterDefsByGame({ poe1, poe2 });
    } catch (e) {
      console.error("Failed to load trade filter definitions:", e);
    }
  };
  /** New item / Clear: fresh generic filters, but keep the Listing choice for the
   *  session (it starts at Settings → Search's default); "One listing per seller"
   *  comes back from its default */
  const resetFilterSelections = (item: ItemData | null) => {
    const keepStatus = filterSelections().status;
    setFilterSelections(withCollapseDefault(
      { ...initialSelections(item, item?.is_poe2 ?? currentGameIsPoe2()), status: keepStatus },
      searchDefaults().collapse_by_account,
    ));
  };
  const updateFilterSelections = (update: (s: FilterSelectionState) => FilterSelectionState) => {
    setFilterSelections(update);
    setFiltersChanged(true);
  };
  // Extra stat groups (Not / If / Count / Weighted Sum); reset with each item, like Add Stat Filters
  const [statGroups, setStatGroups] = createSignal<StatGroupState[]>([]);
  const updateStatGroups = (update: (groups: StatGroupState[]) => StatGroupState[]) => {
    setStatGroups(update);
    setFiltersChanged(true);
  };
  // The main Stat Filters list's type (And / Not / If / Count); reset with each item
  const [mainStatGroup, setMainStatGroup] = createSignal<MainGroupState>(defaultMainGroup());
  const updateMainStatGroup = (g: MainGroupState) => {
    setMainStatGroup(g);
    setFiltersChanged(true);
  };

  // Trade state
  const [isSearching, setIsSearching] = createSignal(false);
  const [searchError, setSearchError] = createSignal<string | null>(null);
  const [tradeResults, setTradeResults] = createSignal<TradeResultItem[]>([]);
  /** What the current results' search filtered on: the result list's columns */
  const [resultColumns, setResultColumns] = createSignal<ResultColumn[]>([]);
  /** The list's columns: the searched stats, else (a unique searched by name
   *  alone) its rolls found on the listings (rollColumns) */
  const shownColumns = createMemo(() => resultColumns().length > 0 ? resultColumns() : rollColumns(tradeResults()));
  /** How the results are sorted (a column header re-runs the search sorted by it) */
  const [resultSort, setResultSort] = createSignal<ResultSort>(PRICE_SORT);
  /** Sort key of a re-sort in progress (header shows "…", other headers wait) */
  const [sortingKey, setSortingKey] = createSignal<string | null>(null);
  const [totalResults, setTotalResults] = createSignal(0);
  // Pagination state
  const [allResultIds, setAllResultIds] = createSignal<string[]>([]);
  const [loadedCount, setLoadedCount] = createSignal(0);
  const [hasSearched, setHasSearched] = createSignal(false);
  const [hasSearchedResults, setHasSearchedResults] = createSignal(false);
  const [filtersChanged, setFiltersChanged] = createSignal(false);
  /** The saved search being edited has filter changes not saved yet. Apart
   *  from filtersChanged, which a search resets: this one only clears when a
   *  saved search is loaded or saved (Saved view: "Editing · unsaved changes"). */
  const [editDirty, setEditDirty] = createSignal(false);
  createEffect(on(filtersChanged, (changed) => { if (changed) setEditDirty(true); }, { defer: true }));
  const [isLoadingMore, setIsLoadingMore] = createSignal(false);
  /** The shown search: pagination, trade URL, and its query + answer time for
   *  the "Searched with" line (PriceSummary) */
  const [searchInfo, setSearchInfo] = createSignal<{ queryId: string; total: number; tradeUrl: string; query?: unknown; searchedAt?: number; freshAfter?: number | null } | null>(null);

  // Rate limit state
  const [isRateLimited, setIsRateLimited] = createSignal(false);
  const [rateLimitCountdown, setRateLimitCountdown] = createSignal(0);
  const [isRateWaiting, setIsRateWaiting] = createSignal(false);
  const [rateWaitCountdown, setRateWaitCountdown] = createSignal(0);

  // Purchase / auth state
  const [purchaseStates, setPurchaseStates] = createSignal<Map<string, 'idle' | 'loading' | 'success' | 'error'>>(new Map());
  const [isTradeAuthed, setIsTradeAuthed] = createSignal<boolean | null>(null);
  let currentPurchaseId: string | null = null;
  let purchaseTimeout: ReturnType<typeof setTimeout> | null = null;

  // --- Stale-async guards ---
  // Every await is a point where a newer action may have replaced the state the
  // flow was started for (a search can wait MINUTES in the Rust rate limiter).
  // Async flows capture the relevant generation and bail after each await if it moved.
  //
  // itemGen: bumped when the parsed item is replaced (new Ctrl+D lookup, Clear).
  //   Guards handleItemCopied's own writes (mod selections, toggles, tiers, temple filters).
  //   NOT bumped on league change — the item and its mod selections stay valid.
  let itemGen = 0;
  // tradeGen: bumped whenever trade results become invalid (new item, Clear,
  //   league change, game change). Guards search / load-more / open-browser writes.
  let tradeGen = 0;
  // pricingGen: bumped on every pricing fetch and on league/game change.
  let pricingGen = 0;
  // Sequence numbers so only the LATEST flow clears a shared loading flag.
  let searchSeq = 0;
  let loadMoreSeq = 0;
  let leagueLoadGen = 0;
  // Ticket sent with each search (search_trade `ticket`): the backend lets a
  // search with an older ticket than the newest it has seen give up while it
  // waits. Time-based, so it keeps increasing across page reloads (the backend's
  // newest ticket outlives the page in dev).
  let tradeTicket = Date.now();

  /** Invalidate in-flight trade requests: their responses will be dropped.
   *  Loading flags are released so the user can search again right away (a new
   *  request simply queues behind the old one in the Rust rate limiter). */
  const invalidateTradeRequests = () => {
    tradeGen++;
    // Searches still waiting in the Rust rate limiter for the old state give up
    // there instead of being sent (they used to go out, answer dropped). A
    // quick price check (Ctrl+Shift+D) per stash item would otherwise queue a
    // search per item.
    tradeTicket = Math.max(Date.now(), tradeTicket + 1);
    invoke("supersede_trade_searches", { ticket: tradeTicket }).catch(() => {});
    setIsSearching(false);
    setIsLoadingMore(false);
  };

  // Results interaction state (star/expand/sort)
  const [starredItems, setStarredItems] = createSignal<Map<string, TradeResultItem>>(new Map());
  const [expandedResultId, setExpandedResultId] = createSignal<string | null>(null);

  // Currency state
  const [currencyItem, setCurrencyItem] = createSignal<ItemData | null>(null);
  const [isPricingLoading, setIsPricingLoading] = createSignal(false);
  const [pricingLoadingStatus, setPricingLoadingStatus] = createSignal("Loading currency data from poe.ninja...");
  const [selectedCategory, setSelectedCategory] = createSignal("All");
  const [highlightedCurrency, setHighlightedCurrency] = createSignal<string | null>(null);
  // The Currency view's detail panel: folded by default, unfolded whenever a
  // currency is chosen (a row, a lookup), folded again by its toggle
  const [currencyDetailOpen, setCurrencyDetailOpen] = createSignal(false);
  const highlightCurrency = (name: string | null) => {
    setHighlightedCurrency(name);
    if (name) setCurrencyDetailOpen(true);
  };
  // Bumped by a currency price check: CurrencyView clears its search box and
  // scrolls the checked currency into view
  const [currencyFocusSeq, setCurrencyFocusSeq] = createSignal(0);
  // A checked currency whose category is applied once prices have loaded
  let pendingCurrencyFocus: string | null = null;
  const [currencyFavorites, setCurrencyFavorites] = createSignal<Set<string>>(new Set());

  // Pricing store — fine-grained reactivity, only changed rows re-render
  const [pricingStore, setPricingStore] = createStore<{
    items: PricingItem[];
    categories: string[];
    highTierName: string;
    errorMessage: string | null;
    dataTimestamp: string | null;
    dataSource: string | null;
    fetchTime: string | null;
    /** The game these prices are for (null: none loaded) */
    isPoe2: boolean | null;
  }>({
    items: [],
    categories: [],
    highTierName: "Divine Orb",
    errorMessage: null,
    dataTimestamp: null,
    dataSource: null,
    fetchTime: null,
    isPoe2: null,
  });

  // Derived: filtered pricing items
  const filteredPricingItems = createMemo(() => {
    const category = selectedCategory();
    if (category === "All") return pricingStore.items;
    return pricingStore.items.filter(item => item.category === category);
  });

  // Derived: exchange rate lines for header (one row each, stacked)
  const exchangeRateText = createMemo<string[] | null>(() => {
    const items = pricingStore.items;
    if (!items || items.length === 0) return null;

    const isPoe2 = currentGameIsPoe2();

    if (!isPoe2) {
      // PoE1: "1 div = XXX chaos"
      const divine = items.find(i => i.name === "Divine Orb");
      if (divine) return [`1 div = ${Math.round(divine.chaos_value)} chaos`];
    } else {
      // PoE2: Exalted Orb is the base trade unit and is worth LESS than a Chaos Orb
      // (~1c = 29ex), so quote both Divine and Chaos in exalted — the standard
      // PoE2 trade conversions. high_tier_value is the item's value in exalted.
      const divine = items.find(i => i.name === "Divine Orb");
      const chaos = items.find(i => i.name === "Chaos Orb");
      const formatEx = (v: number) => (v >= 100 ? Math.round(v).toString() : v.toFixed(1));
      const parts: string[] = [];
      if (divine && divine.high_tier_value > 0) parts.push(`1 div = ${formatEx(divine.high_tier_value)} ex`);
      if (chaos && chaos.high_tier_value > 0) parts.push(`1 c = ${formatEx(chaos.high_tier_value)} ex`);
      if (parts.length > 0) return parts;
    }
    return null;
  });

  // Derived: value of 1 Divine per currency column, for the header's hover
  // breakdown (0.1 div … 1.0 div). PoE2 = exalted + chaos, PoE1 = chaos.
  // chaos_value is chaos-denominated in both games; high_tier_value is exalted in PoE2.
  const divineBreakdown = createMemo<{ perDivine: number; unit: string }[] | null>(() => {
    const divine = pricingStore.items?.find(i => i.name === "Divine Orb");
    if (!divine) return null;
    const columns = currentGameIsPoe2()
      ? [{ perDivine: divine.high_tier_value, unit: "ex" }, { perDivine: divine.chaos_value, unit: "c" }]
      : [{ perDivine: divine.chaos_value, unit: "c" }];
    const priced = columns.filter(c => c.perDivine > 0);
    return priced.length > 0 ? priced : null;
  });

  // PoE2 has no stash API (see CLAUDE.md "PoE2 Stash Is Not Available"), so the
  // Stash view is hidden there; leave it if the game switches while it is open.
  const hiddenNavItems = createMemo(() =>
    new Set<ViewType>(currentGameIsPoe2() ? ['stash'] : [])
  );
  createEffect(() => {
    if (hiddenNavItems().has(currentView())) setCurrentView('trade');
  });

  // Converter state
  const [converterAmount, setConverterAmount] = createSignal(1);
  const [converterFrom, setConverterFrom] = createSignal("Chaos Orb");
  const [converterTo, setConverterTo] = createSignal("Divine Orb");
  const [converterResult, setConverterResult] = createSignal<number | null>(null);

  /** Recent price snapshots kept in memory (matches price_history_service::RECENT_WINDOW_SECS) */
  const RECENT_HISTORY_SECS = 50 * 3600;

  // Hourly price history — persisted to disk, keyed by currency name
  // Captures timestamped price snapshots from pricing refreshes for intra-day chart data
  const [hourlyPriceHistory, setHourlyPriceHistory] = createSignal<Map<string, HourlyPricePoint[]>>(new Map());

  /** Update the in-memory price history signal from a pricing snapshot.
   *  Disk persistence is handled by the backend (price_history_service::capture_snapshot)
   *  so it runs reliably regardless of frontend/WebView state. */
  const captureHourlySnapshot = (items: PricingItem[], fetchTime: string) => {
    const timestamp = Math.floor(new Date(fetchTime.replace(' ', 'T')).getTime() / 1000);
    if (isNaN(timestamp)) return;

    // Only the recent window stays in memory (signals use 48 h, the 24h change
    // 18-30 h); charts load older points per item (load_price_history_items).
    const cutoff = timestamp - RECENT_HISTORY_SECS;
    setHourlyPriceHistory(prev => {
      const next = new Map(prev);
      for (const item of items) {
        const kept = next.get(item.name) || [];
        const points = kept.length > 0 && kept[0].timestamp < cutoff ? kept.filter(p => p.timestamp >= cutoff) : kept;
        // Dedup: skip if last point for this currency is < 5 minutes old
        const lastTs = points.length > 0 ? points[points.length - 1].timestamp : 0;
        if (timestamp - lastTs < 300) continue;

        next.set(item.name, [...points, {
          timestamp,
          chaosValue: item.chaos_value,
          highTierValue: item.high_tier_value,
          volume: item.volume,
        }]);
      }
      return next;
    });
  };

  // Unlisten functions
  let unlistenClickThrough: UnlistenFn | null = null;
  let unlistenItemCopied: UnlistenFn | null = null;
  let unlistenClickedOutside: UnlistenFn | null = null;
  let unlistenOpenSettings: UnlistenFn | null = null;
  let unlistenOpenLive: UnlistenFn | null = null;
  let unlistenReveal: UnlistenFn | null = null;
  let unlistenStartGuide: UnlistenFn | null = null;
  let unlistenOpenGuides: UnlistenFn | null = null;
  let unlistenResizeEnded: UnlistenFn | null = null;
  let unlistenOpenCurrency: UnlistenFn | null = null;
  let unlistenOpenNewLeagues: UnlistenFn | null = null;
  let unlistenGameDataRefreshed: UnlistenFn | null = null;
  let unlistenCloudflare: UnlistenFn | null = null;
  let unlistenSearchCheck: UnlistenFn | null = null;
  let unlistenSearchAccount: UnlistenFn | null = null;
  let unlistenWindowMove: UnlistenFn | null = null;
  let unlistenWindowResize: UnlistenFn | null = null;
  let unlistenStartupNotification: UnlistenFn | null = null;
  let unlistenAreaModsUpdated: UnlistenFn | null = null;
  let unlistenLeaguesUpdated: UnlistenFn | null = null;
  let unlistenMapMarksChanged: UnlistenFn | null = null;
  let unlistenMapQuickChecked: UnlistenFn | null = null;
  let unlistenFocusChanged: UnlistenFn | null = null;
  let unlistenRateLimit: UnlistenFn | null = null;
  let unlistenPricingUpdate: UnlistenFn | null = null;
  let unlistenPricingStatus: UnlistenFn | null = null;
  let unlistenSignalSummary: UnlistenFn | null = null;
  let unlistenPurchaseResult: UnlistenFn | null = null;
  let unlistenTradeAuthStatus: UnlistenFn | null = null;
  let unlistenTradeDiag: UnlistenFn | null = null;
  let unlistenLiveSearch: (() => void) | null = null;
  let blurTimeout: ReturnType<typeof setTimeout> | null = null;

  // Title-bar pin: the window stays open (no auto-close on blur, Escape doesn't
  // hide it; the backend also releases the global close hotkey). Persisted.
  const [windowPinned, setWindowPinned] = createSignal(false);
  invoke<boolean>("get_window_pinned").then(setWindowPinned).catch(() => {});
  // Maximize / restore: the overlay has no native frame, so the title bar has
  // its own button (double-clicking the title bar also works). The state
  // follows the window, however it was maximized (button, Win+Up, snapping).
  const [windowMaximized, setWindowMaximized] = createSignal(false);
  const syncMaximized = () => {
    getCurrentWindow().isMaximized().then(setWindowMaximized).catch(() => {});
  };
  syncMaximized();
  const toggleWindowMaximized = async () => {
    try {
      await getCurrentWindow().toggleMaximize();
    } catch (e) {
      console.error("Maximize failed:", e);
    }
    syncMaximized();
  };

  const toggleWindowPinned = async () => {
    const next = !windowPinned();
    setWindowPinned(next);
    if (next && blurTimeout) { clearTimeout(blurTimeout); blurTimeout = null; }
    try {
      await invoke("set_window_pinned", { pinned: next });
    } catch (e) {
      setWindowPinned(!next);
      showToast({ title: "Couldn't change the pin", message: String(e), type: "error" });
    }
  };
  let savePositionTimeout: ReturnType<typeof setTimeout> | null = null;
  let saveSizeTimeout: ReturnType<typeof setTimeout> | null = null;

  // Initialize theme (loads the saved one and applies every change)
  useThemeInit(currentTheme, setCurrentTheme);

  // Reset the pricing store to an empty state (keeps highTierName until the next fetch)
  const clearPricingStore = () => {
    setPricingStore({
      items: [],
      categories: [],
      errorMessage: null,
      dataTimestamp: null,
      dataSource: null,
      fetchTime: null,
      isPoe2: null,
    });
  };

  // Set when a game switch happened and the new game's pricing/area-mod pool still
  // needs fetching. A flag (not a local) so a superseded loadLeagues can't lose it.
  let pendingGameDataRefresh = false;

  // The game whose leagues were last asked for (null until the first load starts), and
  // that load, so a reload after the startup download waits for it.
  let leagueGame: boolean | null = null;
  let leagueLoading: Promise<void> = Promise.resolve();

  // Load leagues. refreshGameData=true (game switch from a lookup) also drops the
  // other game's pricing + map-mod pool and refetches them for the new game.
  const loadLeagues = (isPoe2: boolean, refreshGameData = false): Promise<void> => {
    leagueGame = isPoe2;
    return (leagueLoading = loadLeaguesNow(isPoe2, refreshGameData));
  };

  // The startup download replaced the league list (and, if the saved league had ended,
  // the saved league). The window may have loaded the list cached from the last
  // session before that: show the new one, and switch league if the saved one changed
  // (see "Ended League Stayed Selected").
  const reloadLeaguesAfterDownload = async () => {
    await leagueLoading;
    const isPoe2 = leagueGame;
    if (isPoe2 === null) return; // the first load hasn't started: it will read the new list
    const g = leagueLoadGen;
    try {
      const [list, saved] = await Promise.all([
        invoke<LeagueResult[]>("get_leagues", { isPoe2 }),
        invoke<string | null>("get_selected_league", { isPoe2 }),
      ]);
      if (g !== leagueLoadGen || isPoe2 !== currentGameIsPoe2() || list.length === 0) return;
      setLeagues(list);
      void refreshNewLeagues();
      const target = saved && list.some(l => l.id === saved) ? saved : list[0].id;
      await handleLeagueChange(target); // does nothing when it's already the selected one
    } catch (e) {
      console.error("Failed to reload leagues:", e);
    }
  };

  /** The new leagues still offered for the game on screen (see "New League Available") */
  const refreshNewLeagues = async () => {
    const isPoe2 = currentGameIsPoe2();
    try {
      const found = await invoke<LeagueResult[]>("get_new_leagues", { isPoe2 });
      if (isPoe2 === currentGameIsPoe2()) setNewLeagues(found);
    } catch (e) {
      console.error("Failed to read new leagues:", e);
    }
  };

  /** The banner's answer: a new league chosen (id) or "stay" (null). Answered once per game. */
  const answerNewLeagues = async (league: string | null) => {
    const isPoe2 = currentGameIsPoe2();
    setNewLeagues([]);
    invoke("dismiss_new_leagues", { isPoe2 }).catch(e => console.error("Failed to dismiss new leagues:", e));
    if (league) await handleLeagueChange(league);
  };

  const loadLeaguesNow = async (isPoe2: boolean, refreshGameData: boolean) => {
    const g = ++leagueLoadGen;
    const stale = () => g !== leagueLoadGen;
    try {
      const leagueData = await invoke<LeagueResult[]>("get_leagues", { isPoe2 });
      if (stale()) return;
      setLeagues(leagueData);
      const gameChanged = isPoe2 !== currentGameIsPoe2();
      // Clear hourly price history immediately when game version changes
      if (gameChanged) {
        setHourlyPriceHistory(new Map());
      }
      setCurrentGameIsPoe2(isPoe2);

      if (gameChanged) {
        // Trade results/URLs from the other game are meaningless now
        invalidateTradeRequests();
        if (refreshGameData) {
          // Drop the other game's prices and map-mod pool right away so they're never
          // shown against the new game; refetch once the new league is resolved.
          pricingGen++;
          clearPricingStore();
          setConverterResult(null);
          setAreaMods([]);
          setTabletMods(null);
          pendingGameDataRefresh = true;
        }
      }

      // Reload currency favorites for this game version
      try {
        const favs = await invoke<string[]>("get_currency_favorites", { isPoe2 });
        if (stale()) return;
        setCurrencyFavorites(new Set(favs));
      } catch { /* keep current */ }

      // Persist game version so next startup remembers
      invoke("set_last_game_is_poe2", { isPoe2 }).catch(() => {});

      const savedLeague = await invoke<string | null>("get_selected_league", { isPoe2 });
      if (stale()) return;
      let resolvedLeague: string;
      if (savedLeague && leagueData.some(l => l.id === savedLeague)) {
        resolvedLeague = savedLeague;
        setSelectedLeague(savedLeague);
      } else if (leagueData.length > 0) {
        resolvedLeague = leagueData[0].id;
        setSelectedLeague(leagueData[0].id);
      } else {
        resolvedLeague = "Standard";
      }
      // The banner follows the game on screen
      setNewLeagues([]);
      void refreshNewLeagues();

      if (pendingGameDataRefresh) {
        pendingGameDataRefresh = false;
        fetchPricing();
        loadAreaMods();
      }

      // Load persisted hourly history for the resolved league/game
      try {
        const persisted = await invoke<Record<string, HourlyPricePoint[]>>(
          "load_hourly_price_history",
          { league: resolvedLeague, isPoe2 }
        );
        if (stale()) return;
        if (persisted && Object.keys(persisted).length > 0) {
          setHourlyPriceHistory(new Map(Object.entries(persisted)));
        }
      } catch (e) {
        console.error("Failed to load hourly price history on game switch:", e);
      }
    } catch (e) {
      console.error("Failed to load leagues:", e);
      if (stale()) return;
      setLeagues([{ id: "Standard", text: "Standard" }]);
      setSelectedLeague("Standard");
    }
  };

  /** Drop all trade results/URLs (e.g. after a league change) while keeping the parsed
   *  item and its mod selections. Marks filters changed so the next tab visit re-searches. */
  const invalidateTradeState = () => {
    invalidateTradeRequests();
    setTradeResults([]);
    setTotalResults(0);
    setAllResultIds([]);
    setLoadedCount(0);
    setHasSearched(false);
    setHasSearchedResults(false);
    setSearchInfo(null);
    setSearchError(null);
    setTradeUrl(null); // also hides the native trade webview (see webview effect)
    setExpandedResultId(null);
    setStarredItems(new Map());
    setFiltersChanged(true);
    setActiveTradeTab('filters');
  };

  // Handle league change
  const handleLeagueChange = async (newLeague: string) => {
    if (newLeague === selectedLeague()) return;
    // Clear the stash cache from the previous league (each league has its own stash
    // tabs). Issued BEFORE the league signal changes so it reaches the backend ahead
    // of StashView's reload for the new league.
    invoke("clear_stash_cache").catch(e => console.error("Failed to clear stash cache:", e));

    setSelectedLeague(newLeague);
    // Results / Trade Site URL belong to the old league
    invalidateTradeState();
    // Drop old-league prices immediately (and any in-flight fetch for the old league)
    pricingGen++;
    clearPricingStore();
    setConverterResult(null);
    setIsPricingLoading(true); // fetchPricing below takes over (and clears) this flag
    const isCurrent = () => selectedLeague() === newLeague;

    try {
      await invoke("set_selected_league", { league: newLeague, isPoe2: currentGameIsPoe2() });
    } catch (e) {
      console.error("Failed to save league selection:", e);
    }
    if (!isCurrent()) return;
    // Load persisted hourly history for the new league
    try {
      const persisted = await invoke<Record<string, HourlyPricePoint[]>>(
        "load_hourly_price_history",
        { league: newLeague, isPoe2: currentGameIsPoe2() }
      );
      if (!isCurrent()) return;
      setHourlyPriceHistory(
        persisted && Object.keys(persisted).length > 0
          ? new Map(Object.entries(persisted))
          : new Map()
      );
    } catch (e) {
      console.error("Failed to load hourly price history for new league:", e);
      if (!isCurrent()) return;
      setHourlyPriceHistory(new Map());
    }
    // The shown unique's price belongs to the old league
    if (parsedItem()?.flag.unique) lookupUniquePrice(parsedItem());
    // Fetch fresh pricing for the newly selected league
    await fetchPricing();
  };

  // Format league for trade API (PoE2 leagues need the "poe2/" prefix)
  const formatLeagueForApi = (): string =>
    activeIsPoe2() ? `poe2/${selectedLeague()}` : selectedLeague();

  // Load more trade results (pagination)
  const loadMoreResults = async (count: number = 20) => {
    const ids = allResultIds();
    const currentCount = loadedCount();
    const info = searchInfo();

    if (!info?.queryId || currentCount >= ids.length) return;

    const gen = tradeGen;
    const seq = ++loadMoreSeq;
    // Stale if the item/league changed or a new search replaced this query
    const stale = () => gen !== tradeGen || searchInfo()?.queryId !== info.queryId;
    setIsLoadingMore(true);

    try {
      const league = formatLeagueForApi();
      const isPoe2 = activeIsPoe2();
      // Get next batch of IDs (up to 'count' items)
      const nextIds = ids.slice(currentCount, currentCount + count);

      // Fetch in batches of 10 (API limit)
      const allNewResults: TradeResultItem[] = [];
      for (let i = 0; i < nextIds.length; i += 10) {
        const batch = nextIds.slice(i, i + 10);
        const results = await invoke<TradeResultItem[]>("fetch_results", {
          queryId: info.queryId,
          resultIds: batch,
          league: league,
          isPoe2,
        });
        if (stale()) return;
        allNewResults.push(...results);
      }

      // Append to existing results
      setTradeResults(prev => [...prev, ...allNewResults]);
      setLoadedCount(currentCount + allNewResults.length);
    } catch (e) {
      console.error("Failed to load more results:", e);
    } finally {
      if (seq === loadMoreSeq) setIsLoadingMore(false);
    }
  };

  // Open trade URL in browser - re-searches with current filter values
  // so that slider/toggle changes made after the initial search are reflected.
  // Skips the search if a valid trade URL already exists and filters are unchanged,
  // saving 1 TradeSearch API call (the webview still makes its own search + fetch).
  const handleOpenBrowser = async () => {
    const item = parsedItem();
    const sf = statFilters();
    const enabledAdditional = additionalFilters.filter(f => f.enabled);
    if (!item && !tradeViewActivated() && enabledAdditional.length === 0 && !Object.values(sf).some(f => f.enabled)) return;

    const gen = tradeGen;
    const seq = ++searchSeq;

    // Reuse existing trade URL if filters haven't changed (saves 1 search call)
    const existingUrl = tradeUrl();
    if (existingUrl && !filtersChanged()) {
      setIsSearching(true);
      try {
        setActiveTradeTab('browser');
        // showTradeWebview re-hides itself if the URL was cleared meanwhile
        await showTradeWebview(existingUrl);
      } catch (e) {
        console.error("Trade search for browser failed:", e);
        if (gen === tradeGen) setSearchError(String(e));
      } finally {
        if (seq === searchSeq) setIsSearching(false);
      }
      return;
    }

    setIsSearching(true);
    try {
      const league = formatLeagueForApi();
      const isPoe2 = activeIsPoe2();
      const enabledModIndices = Array.from(enabledMods()).sort((a, b) => a - b);
      const adjustmentsArray = modAdjustmentsForSend();
      const hasStats = Object.values(sf).some(f => f.enabled);
      const enabledAdditionalMapped = [
        ...enabledAdditional.map(f => ({ id: f.id, min: f.min, max: f.max, option: f.option ?? null })),
        ...buildPseudoFilters(),
      ];

      const fracturedOverrides = Array.from(fracturedAsExplicit()).sort((a, b) => a - b);
      const searchResult = await invoke<SearchResult>("search_trade", {
        item: item ?? null,
        isPoe2,
        league,
        enabledModIndices,
        modAdjustments: adjustmentsArray,
        additionalFilters: enabledAdditionalMapped.length > 0 ? enabledAdditionalMapped : null,
        statFilters: hasStats ? typedStatFiltersForSend(sf, isPoe2) : null,
        searchToggles: searchTogglesForSend(),
        fracturedAsExplicitIndices: fracturedOverrides.length > 0 ? fracturedOverrides : null,
        filterSelections: toApiSelections(filterSelections()),
        statGroups: toApiStatGroups(statGroups()),
        mainStatGroup: toApiMainGroup(mainStatGroup()),
        compareModIndices: compareModIndicesForSend(),
        ticket: tradeTicket,
      });
      // Item / league changed while this search waited (e.g. in the rate limiter):
      // drop the response — never apply it to the new lookup or switch tabs.
      if (gen !== tradeGen) return;

      const url = searchResult.trade_url;

      // Set webviewNavigatedUrl BEFORE updating reactive signals so the createEffect
      // sees url === webviewNavigatedUrl and takes the resizeTradeWebview() path
      // instead of calling showTradeWebview() again (preventing a double-navigate).
      webviewNavigatedUrl = url;
      setSearchInfo({ queryId: searchResult.query_id, total: searchResult.total, tradeUrl: url, query: searchResult.query, searchedAt: searchResult.searched_at, freshAfter: searchResult.fresh_after });
      setTradeUrl(url);
      setFiltersChanged(false);
      setHasSearched(true);
      setActiveTradeTab('browser');

      // Await the webview navigation directly so isSearching stays true for
      // the full duration (including rate-limit waiting in Rust). This prevents
      // the button from re-enabling mid-navigation and allowing re-entrant clicks.
      await showTradeWebview(url);
    } catch (e) {
      console.error("Trade search for browser failed:", e);
      if (gen === tradeGen) {
        const queued = resumeAfterCheck(e, () => { if (gen === tradeGen) void handleOpenBrowser(); });
        setSearchError(queued ? "Waiting for the pathofexile.com browser check (see the banner); the search runs once it is passed." : String(e));
      }
    } finally {
      if (seq === searchSeq) setIsSearching(false);
    }
  };

  // Reload the trade site webview without a new search_trade call.
  // Used when filters haven't changed and a fresh listing view is needed.
  // Consumes 2 rate-limit slots (via show_trade_webview's acquire_slot calls).
  const handleRefreshBrowserPage = async () => {
    const url = tradeUrl();
    if (!url) return;
    const gen = tradeGen;
    const seq = ++searchSeq;
    setIsSearching(true);
    try {
      await showTradeWebview(url);
    } catch (e) {
      console.error("Browser page refresh failed:", e);
      if (gen === tradeGen) setSearchError(String(e));
    } finally {
      if (seq === searchSeq) setIsSearching(false);
    }
  };

  // --- Trade browser webview management ---
  // The trade webview is a NATIVE child webview layered above the whole page, so
  // CSS/<Show> can't hide it — it must be moved off-screen explicitly whenever the
  // Trade Site tab isn't what the user is looking at (incl. when Settings is open).
  // The header's rate breakdown pops up over the content: the native webview
  // would hide it, so the webview steps aside while it's open (no reload).
  const [ratesPopupOpen, setRatesPopupOpen] = createSignal(false);
  // A guide's box over the page hides it too (a docked guide bar doesn't: the
  // page shrinks for it, so the Trade Site tab can be used, e.g. to log in).
  const webviewShouldBeVisible = () =>
    tradeSiteAreaVisible() && !searchCheckOpen() && !!tradeUrl();
  /** The Trade Site tab's area is on screen, with nothing drawn over it */
  const tradeSiteAreaVisible = () =>
    !showSettings() && !ratesPopupOpen() && !guideCoversPage()
    && currentView() === 'trade' && activeTradeTab() === 'browser';

  /** Cloudflare's check for the search view, in its own dialog (SearchCheckDialog) */
  const [searchCheckOpen, setSearchCheckOpen] = createSignal(false);

  const showTradeWebview = async (url: string) => {
    if (!browserContainerEl) return;
    const rect = browserContainerEl.getBoundingClientRect();
    await invoke("show_trade_webview", {
      tradeUrl: url,
      x: rect.left,
      y: rect.top,
      width: rect.width,
      height: rect.height,
    });
    // show_trade_webview can wait on the rate limiter; if the user switched
    // view/tab/settings meanwhile, the hide already ran — hide again.
    if (!webviewShouldBeVisible()) {
      await invoke("hide_trade_webview");
    }
  };

  const hideTradeWebview = async () => {
    await invoke("hide_trade_webview");
  };

  const resizeTradeWebview = async () => {
    if (!browserContainerEl || !webviewShouldBeVisible()) return;
    const rect = browserContainerEl.getBoundingClientRect();
    await invoke("resize_trade_webview", {
      x: rect.left,
      y: rect.top,
      width: rect.width,
      height: rect.height,
    });
  };

  // Track the URL that the webview has already navigated to (avoid redundant reloads)
  let webviewNavigatedUrl: string | null = null;

  // ---- Cloudflare browser check -------------------------------------------
  // pathofexile.com's Cloudflare sometimes wants a browser check that Agora's
  // own requests can't pass. The user passes it in the Trade Site tab; Agora
  // then sends trade requests through a cleared browser view until Cloudflare
  // stops checking (backend: services/browser_bridge.rs).
  const [cfState, setCfState] = createSignal<'native' | 'needed' | 'active'>('native');
  const [cfJustPassed, setCfJustPassed] = createSignal(false);
  let cfPassedTimer: ReturnType<typeof setTimeout> | undefined;
  /** Where the user was when they opened the check (restored once it's passed) */
  let cfReturnTo: { view: ViewType; tab: TradeTab; settings: boolean; url: string | null } | null = null;
  /** The action the check interrupted (latest only): run again once it's passed */
  let cfResume: (() => void) | null = null;
  /** If `e` is the "browser check needed" error, queue `retry` for after the
   *  check and return true (the banner explains it; no other error needed). */
  const resumeAfterCheck = (e: unknown, retry: () => void): boolean => {
    if (!String(e).includes("browser check")) return false;
    cfResume = retry;
    return true;
  };
  const applyCloudflareState = (raw: string) => {
    const next = raw === 'needed' || raw === 'active' ? raw : 'native';
    const passed = next === 'active' && cfState() === 'needed';
    if (passed) {
      setCfJustPassed(true);
      clearTimeout(cfPassedTimer);
      cfPassedTimer = setTimeout(() => setCfJustPassed(false), 5000);
    }
    if (next !== 'active') setCfJustPassed(false);
    setCfState(next);
    if (passed) {
      // Back to where the user was, then finish what they started
      const back = cfReturnTo;
      cfReturnTo = null;
      if (back) {
        webviewNavigatedUrl = null;
        setTradeUrl(back.url);
        setActiveTradeTab(back.tab);
        setCurrentView(back.view);
        setShowSettings(back.settings);
      }
      const resume = cfResume;
      cfResume = null;
      resume?.();
    }
  };
  /** The trade site's home page in the Trade Site tab (no search, so no rate-limit
      cost): its Log in link is at the top. The guide's login step and the Stash
      view ("Sign in on the Trade Site") use it. */
  const openTradeLogin = () => {
    setShowSettings(false);
    setMapCheckMode(false);
    setCurrentView('trade');
    setTradeViewActivated(true);
    webviewNavigatedUrl = null;
    setTradeUrl(activeIsPoe2() ? "https://www.pathofexile.com/trade2" : "https://www.pathofexile.com/trade");
    setActiveTradeTab('browser');
  };
  /** Show the check: the trade site in the Trade Site tab (reloaded, so the check appears) */
  const openCloudflareCheck = () => {
    cfReturnTo ??= { view: currentView(), tab: activeTradeTab(), settings: showSettings(), url: tradeUrl() };
    setShowSettings(false);
    setCurrentView('trade');
    webviewNavigatedUrl = null;
    setTradeUrl(activeIsPoe2() ? "https://www.pathofexile.com/trade2" : "https://www.pathofexile.com/trade");
    setActiveTradeTab('browser');
  };
  // ---- Verified searches (backend: services/search_view.rs) ----------------
  // Searches go through their own browser view that has passed Cloudflare's
  // check. Not passed: they go directly, up to Cloudflare's own (unposted)
  // limit, then pause ("paused") until the check is passed or time goes by.
  const [searchCheck, setSearchCheck] = createSignal('unknown');
  const [searchCheckLater, setSearchCheckLater] = createSignal(false);
  const searchCheckBanner = () =>
    !searchCheckOpen() && (searchCheck() === 'paused' || (searchCheck() === 'needed' && !searchCheckLater()));
  const applySearchCheck = (state: string) => {
    setSearchCheck(state);
    if (state === 'unknown' || state === 'off') setSearchCheckOpen(false);
    if (state !== 'verified') return;
    setSearchCheckLater(false);
    setSearchCheckOpen(false);
    // Finish what the check interrupted
    if (cfState() === 'needed') return;
    const resume = cfResume;
    cfResume = null;
    resume?.();
  };
  // A hotkey brought up something else (a new item, a map check): out of its way
  createEffect(on([currentView, activeTradeTab, showSettings, mapCheckMode, itemParseKey], () => setSearchCheckOpen(false), { defer: true }));
  // Searches as the user's account (its Trade Site login) or signed out: their
  // choice, asked once in a banner after the first passed check.
  const [searchAccount, setSearchAccount] = createSignal<SearchAccount | null>(null);
  // (not over the Trade Site tab: the native page would hide the banner's tooltip)
  const searchAccountBanner = () =>
    !tradeSiteAreaVisible() && searchCheck() === 'verified' && cfState() !== 'needed' && searchAccount()?.choice === null;
  /** Chosen, but the Trade Site tab's login isn't there yet: "ask" = is it?,
      "login" = the login page is open */
  let accountLogin: 'ask' | 'login' | null = null;
  let accountLoginTimer: ReturnType<typeof setInterval> | undefined;
  const endAccountLogin = () => {
    accountLogin = null;
    clearInterval(accountLoginTimer);
  };
  const accountInUse = () =>
    showToast({ title: "Searches use your account", message: "Change it any time in Settings → Search With Your Account.", type: "success" });
  const chooseSearchAccount = async (useAccount: boolean) => {
    endAccountLogin();
    try {
      await invoke("set_search_account", { useAccount });
    } catch (e) {
      showToast({ title: "Couldn't change the searches' login", message: String(e), type: "error" });
      return;
    }
    if (!useAccount) return;
    if (isTradeAuthed() === true) return accountInUse();
    accountLogin = 'ask';
    void triggerAuthCheck(false);
  };
  /** The Trade Site tab's login status arrived (see chooseSearchAccount) */
  const continueAccountLogin = (signedIn: boolean) => {
    if (!accountLogin) return;
    if (signedIn) {
      endAccountLogin();
      accountInUse();
    } else if (accountLogin === 'ask') {
      accountLogin = 'login';
      openTradeLogin();
      // Notice the login (one page script, no API calls), for up to 5 minutes
      const until = Date.now() + 300_000;
      accountLoginTimer = setInterval(() => {
        if (Date.now() > until) endAccountLogin();
        else void triggerAuthCheck(false);
      }, 4000);
    }
  };
  onCleanup(endAccountLogin);
  // The banner changes the content height: keep the native webview aligned
  createEffect(on([searchCheckBanner, searchAccountBanner, cfState, cfJustPassed, () => newLeagues().length > 0], () => { setTimeout(() => void resizeTradeWebview(), 0); }, { defer: true }));

  // React to tab/view changes: show/hide the native webview
  createEffect(() => {
    const visible = webviewShouldBeVisible(); // tracks settings, view, tab, url
    const url = tradeUrl();
    if (visible && url) {
      if (url !== webviewNavigatedUrl) {
        // New URL — navigate the webview
        showTradeWebview(url);
        webviewNavigatedUrl = url;
      } else {
        // Same URL — just reposition (move back on-screen) without reloading
        resizeTradeWebview();
      }
    } else {
      hideTradeWebview();
    }
  });

  // Purchase: handle result event from injected JS
  const handlePurchaseResult = (status: string) => {
    if (status !== "SUCCESS") {
      console.warn("[Purchase]", status);
    }
    if (!currentPurchaseId) return;
    const id = currentPurchaseId;
    currentPurchaseId = null;
    if (purchaseTimeout) { clearTimeout(purchaseTimeout); purchaseTimeout = null; }

    // The listing's fetch came back empty: sold or taken down. The card is
    // crossed out and its button says so (utils/listingStatus).
    if (status === "GONE") {
      markListingGone(id, "purchase");
      setPurchaseStates(prev => {
        const next = new Map(prev);
        next.delete(id);
        return next;
      });
      return;
    }

    const state: 'success' | 'error' = status === "SUCCESS" ? 'success' : 'error';
    setPurchaseStates(prev => {
      const next = new Map(prev);
      next.set(id, state);
      return next;
    });

    // Auto-reset to idle after delay
    setTimeout(() => {
      setPurchaseStates(prev => {
        const next = new Map(prev);
        next.set(id, 'idle');
        return next;
      });
    }, state === 'success' ? 3000 : 5000);
  };

  // Purchase: initiate purchase for a listing
  const handlePurchaseClick = async (result: TradeResultItem, live?: LiveSearchInfo) => {
    // If not authenticated, trigger login flow
    if (isTradeAuthed() === false) {
      handleTradeLogin();
      return;
    }

    // A live listing belongs to its live search, not to the Trade tab's search
    const tradeUrl = live ? live.trade_url : searchInfo()?.tradeUrl;
    if (!tradeUrl) return;

    // Only one purchase at a time: it drives the single trade webview and the
    // purchase-result event has no listing id, so a second purchase would orphan the
    // first one's "loading" state. Other rows' buttons are disabled meanwhile (TradeResults).
    if (currentPurchaseId) return;

    currentPurchaseId = result.id;
    setPurchaseStates(prev => {
      const next = new Map(prev);
      next.set(result.id, 'loading');
      return next;
    });

    try {
      await invoke("initiate_purchase", {
        tradeUrl,
        listingId: result.id,
        isPoe2: live ? live.is_poe2 : activeIsPoe2(),
        sellerAccount: result.seller,
        league: live ? live.league : selectedLeague(),
        // Lets the backend send the hideout request directly (no search/page load)
        hideoutToken: result.hideout_token ?? null,
        // The click fallback searches by seller with this live search's filters
        liveSearchId: live?.id ?? null,
      });

      // Fallback timeout: if no purchase-result event received in 30s, mark as error.
      // Worst case: direct request gets no answer (8s watchdog), then the click
      // method (targeted search + page load + up to 10s polling).
      purchaseTimeout = setTimeout(() => {
        if (currentPurchaseId === result.id) {
          handlePurchaseResult("TIMEOUT");
        }
      }, 30000);
    } catch (e) {
      console.error("Purchase initiation failed:", e);
      currentPurchaseId = null;
      setPurchaseStates(prev => {
        const next = new Map(prev);
        next.set(result.id, 'error');
        return next;
      });
      setTimeout(() => {
        setPurchaseStates(prev => {
          const next = new Map(prev);
          next.set(result.id, 'idle');
          return next;
        });
      }, 5000);
    }
  };

  // "Check if still listed" in a result's details: is it still listed? (1 fetch)
  /** A result's mods into the stat filters (its ⏷ under ↻), to narrow a broad
   *  search from a listing that's close to what's wanted: each mod line with a
   *  trade stat, with its rolled value as the minimum (the average for "Adds #
   *  to #", as the trade site compares them); a line whose wording differs from
   *  the stat's ("reduced" vs "increased": sign unknown) gets no minimum. A stat
   *  already in the list isn't added twice. The listing's item states (Corrupted,
   *  Mirrored, …) set their filters to Yes (user, Dec 10 2026); its base type
   *  and item level are left out on purpose (a broad search stays broad). The
   *  Filters tab opens to show them. */
  const addListingModsToFilters = async (result: TradeResultItem) => {
    const isPoe2 = activeIsPoe2();
    const statesSet = copyListingStates(result, isPoe2);
    const lines = (result.mod_details ?? []).filter((m) => m.stat_id && m.section !== 'veiled');
    if (lines.length === 0) {
      setActiveTradeTab('filters');
      showToast({
        title: statesSet.length > 0 ? `Set ${statesSet.join(", ")} to Yes` : "Nothing to add",
        message: "This listing has no mods the trade site can search.",
        type: statesSet.length > 0 ? "success" : "warning",
        duration: 3000,
      });
      return;
    }
    let known = new Map<string, FilterSearchResult>();
    try {
      const rows = await invoke<FilterSearchResult[]>("get_stat_texts", { ids: [...new Set(lines.map((l) => l.stat_id!))], isPoe2 });
      known = new Map(rows.map((r) => [r.id, r]));
    } catch (e) {
      console.error("Failed to look up stat texts:", e);
    }
    let added = 0;
    let already = 0;
    let unknown = 0;
    for (const l of lines) {
      const st = known.get(l.stat_id!);
      if (!st) { unknown++; continue; }
      if (additionalFilters.some((f) => f.id === st.id)) { already++; continue; }
      const vals = l.template && l.values && l.values.length > 0 ? l.values : [];
      const min = vals.length > 0 ? Math.round((vals.reduce((a, b) => a + b, 0) / vals.length) * 100) / 100 : null;
      setAdditionalFilters(additionalFilters.length, { id: st.id, text: st.text, category: st.category, enabled: true, min, max: null });
      added++;
    }
    if (added > 0) setFiltersChanged(true);
    setActiveTradeTab('filters');
    const notes = [
      statesSet.length > 0 ? `${statesSet.join(", ")} set to Yes` : "",
      already > 0 ? `${already} already there` : "",
      unknown > 0 ? `${unknown} not searchable` : "",
    ].filter(Boolean).join(", ");
    showToast({
      title: added > 0 ? `${added} mod${added === 1 ? "" : "s"} added to the stat filters` : statesSet.length > 0 ? "Item states copied" : "No new mods to add",
      message: notes ? `${notes}. Adjust the values, then search again.` : "Adjust the values, then search again.",
      type: added > 0 ? "success" : "warning",
      duration: 3500,
    });
  };

  /** A listing's item states (TradeResultItem.states, GGG's flags) as filters
   *  set to Yes: Corrupted and Mirrored ("duplicated") in both games; PoE1's
   *  Split, Foulborn ("mutated"), Fractured, Synthesised, Searing, Tangled item
   *  toggles; PoE2's Sanctified (misc_filters). States the listing doesn't have
   *  are left as they are (not set to No). Returns the names set. */
  const copyListingStates = (result: TradeResultItem, isPoe2: boolean): string[] => {
    const states = new Set(result.states ?? []);
    const toggles: Record<string, string> = {};
    const names: string[] = [];
    const TOGGLES: [state: string, toggle: string, name: string, poe1Only: boolean][] = [
      ["corrupted", "corrupted", "Corrupted", false],
      ["duplicated", "mirrored", "Mirrored", false],
      ["split", "split", "Split", true],
      ["mutated", "foulborn", "Foulborn", true],
      ["fractured", "fractured", "Fractured", true],
      ["synthesised", "synthesised", "Synthesised", true],
      ["searing", "searing", "Searing", true],
      ["tangled", "tangled", "Tangled", true],
    ];
    for (const [state, toggle, name, poe1Only] of TOGGLES) {
      if (states.has(state) && !(poe1Only && isPoe2)) { toggles[toggle] = "true"; names.push(name); }
    }
    if (names.length > 0) setSearchToggles((prev) => ({ ...prev, ...toggles }));
    if (isPoe2 && states.has("sanctified")) {
      updateFilterSelections((prev) => {
        const g = prev.groups.misc_filters ?? { disabled: false, filters: {} };
        return {
          ...prev,
          groups: {
            ...prev.groups,
            misc_filters: { ...g, disabled: false, filters: { ...g.filters, sanctified: { ...emptyGenericValue(), ...g.filters.sanctified, option: "true" } } },
          },
        };
      });
      names.push("Sanctified");
    }
    if (names.length > 0) setFiltersChanged(true);
    return names;
  };

  const handleRefreshListing = async (result: TradeResultItem) => {
    const info = searchInfo();
    if (!info) return;
    try {
      const fresh = await refreshListings([result], { isPoe2: result.is_poe2 ?? activeIsPoe2(), queryId: info.queryId });
      if (fresh.length === 0) return;
      const byId = new Map(fresh.map(f => [f.id, f]));
      setTradeResults(prev => prev.map(r => byId.get(r.id) ?? r));
    } catch (e) {
      showToast({ title: "Couldn't check the listing", message: String(e), type: "error" });
    }
  };

  // Purchase: navigate to trade site login page
  const handleTradeLogin = async () => {
    try {
      const isPoe2 = activeIsPoe2();
      await invoke("navigate_trade_login", { isPoe2 });
      // Switch to the Trade Site tab to show the login page
      setActiveTradeTab('browser');
    } catch (e) {
      console.error("Failed to navigate to trade login:", e);
    }
  };

  // Purchase: check trade-site login (shows "Checking..." until the first answer).
  // Runs when a search starts if the status is still unknown, and again after
  // each search to stay current. Loads only the trade home page (no API calls).
  // No answer within 15 s (a lost page-title message, a page that never
  // loaded): ask once more instead of showing "Checking..." forever.
  let authRetryTimer: ReturnType<typeof setTimeout> | undefined;
  const triggerAuthCheck = async (retry = true) => {
    try {
      await invoke("check_trade_auth", {
        tradeUrl: searchInfo()?.tradeUrl ?? "", // unused by the backend
        isPoe2: activeIsPoe2(),
      });
    } catch (e) {
      console.error("Auth check failed:", e);
    }
    if (retry) {
      if (authRetryTimer) clearTimeout(authRetryTimer);
      authRetryTimer = setTimeout(() => {
        if (isTradeAuthed() === null) void triggerAuthCheck(false);
      }, 15000);
    }
  };

  // Handle tab change — cache results, only refresh on re-click of active tab
  const handleTradeTabChange = (tab: TradeTab) => {
    const item = parsedItem();
    const sf = statFilters();
    const hasFilters = item || tradeViewActivated() || additionalFilters.filter(f => f.enabled).length > 0 || Object.values(sf).some(f => f.enabled);
    const canSearch = hasFilters && !mapCheckMode() && !isSearching() && !isRateLimited() && !isRateWaiting();

    if (tab === activeTradeTab()) {
      // Re-click on active tab → refresh
      if (tab === 'results' && canSearch) handleSearch();
      else if (tab === 'browser') {
        if (canSearch && filtersChanged()) handleOpenBrowser();        // full re-search (3 slots)
        else if (canSearch && tradeUrl()) handleRefreshBrowserPage(); // page reload (2 slots)
        else if (tradeUrl()) resizeTradeWebview();                    // blocked/waiting — reposition
      }
      return;
    }

    // Switching to a different tab
    if (tab === 'results' && canSearch && (!hasSearchedResults() || filtersChanged())) {
      // No results yet or filters changed since last search → search
      setActiveTradeTab(tab);
      handleSearch();
    } else if (tab === 'browser' && canSearch && (!tradeUrl() || filtersChanged())) {
      // No browser URL yet or filters changed since last search → search for URL
      setActiveTradeTab(tab);
      handleOpenBrowser();
    } else {
      // Data already exists and filters unchanged (or can't search) → just switch tab
      setActiveTradeTab(tab);
    }
  };

  // Initialize
  onMount(async () => {
    try {
      // Transparency (Settings > Display): one opacity for the whole UI
      try {
        setSolidOnHover(await invoke<boolean>("get_ui_solid_on_hover"));
        setSolidOnShow(await invoke<boolean>("get_ui_solid_on_show"));
        const t = await invoke<number>("get_ui_transparency");
        applyTransparency(t);
        setTransparencyPct(clampTransparency(t));
      } catch (e) {
        applyTransparency(0);
      }

      // Text size (Settings > Display): multiplies every font size via --text-scale
      try {
        const scale = await invoke<number>("get_text_scale");
        document.documentElement.style.setProperty('--text-scale', String(scale / 100));
        setTextScalePct(scale);
      } catch (e) {
        console.error("Failed to load text size:", e);
      }

      // Load auto-close on blur setting
      try {
        const autoClose = await invoke<boolean>("get_auto_close_on_blur");
        setAutoCloseOnBlur(autoClose);
      } catch (e) {
        // Default to true
      }

      // Load descriptive affix labels setting
      try {
        const descriptive = await invoke<boolean>("get_descriptive_affix_labels");
        setDescriptiveAffixLabels(descriptive);
      } catch (e) {
        // Default to false (abbreviated)
      }

      // Load currency favorites
      try {
        const favs = await invoke<string[]>("get_currency_favorites", { isPoe2: false });
        if (favs && favs.length > 0) setCurrencyFavorites(new Set(favs));
      } catch (e) {
        // Default to empty
      }

      // Detect which game is running, fall back to last saved, default PoE1
      let startupIsPoe2 = false;
      try {
        const activeGame: number | null = await invoke("detect_active_game");
        if (activeGame !== null) {
          startupIsPoe2 = activeGame === 1;
        } else {
          startupIsPoe2 = await invoke<boolean>("get_last_game_is_poe2");
        }
      } catch (e) {
        // Fallback: default PoE1
      }
      // Listening before the first load: an earlier signal is then already in the
      // list that load reads, a later one reloads it
      unlistenLeaguesUpdated = await listen("leagues-updated", () => {
        void reloadLeaguesAfterDownload();
      });
      await loadLeagues(startupIsPoe2);
      // Header rates need prices from the start (not only once the Currency tab
      // opens). Uses the backend's price cache when it's fresh.
      void fetchPricing();

      // Load persisted hourly price history for the current league/game
      try {
        const persisted = await invoke<Record<string, HourlyPricePoint[]>>(
          "load_hourly_price_history",
          { league: selectedLeague(), isPoe2: startupIsPoe2 }
        );
        if (persisted && Object.keys(persisted).length > 0) {
          setHourlyPriceHistory(new Map(Object.entries(persisted)));
        }
      } catch (e) {
        console.error("Failed to load persisted hourly price history:", e);
      }

      // Search defaults (Settings → Search): the session's Listing type starts here
      try {
        applySearchDefaults(await invoke<SearchDefaults>("get_search_defaults"));
      } catch (e) {
        console.error('Failed to load search defaults:', e);
      }

      // Get initial click-through state
      // (click-through = the cursor is outside the window; drives "solid on hover")
      const state = await invoke<boolean>("get_click_through_state");
      setIsClickThrough(state);
      setPointerInside(!state);

      // Setup event listeners
      unlistenClickThrough = await listen<boolean>("click-through-changed", (event) => {
        setIsClickThrough(event.payload);
        setPointerInside(!event.payload);
      });

      // "Solid until you click elsewhere": the mouse tracker reports the click
      // A press outside Agora (mouse tracker): ends "solid until you click
      // elsewhere", and hides Agora like losing the focus does. A price check
      // shows Agora without the focus, so a click in the game never blurred it
      // and it stayed over the game (Dec 5 2026). Same rules as the blur.
      unlistenClickedOutside = await listen("clicked-outside", () => {
        releaseHold();
        if (!autoCloseOnBlur() || windowPinned() || guideKeepsWindowOpen()) return;
        invoke("hide_window").catch((e) => console.error('Failed to hide window on outside click:', e));
      });

      unlistenItemCopied = await listen<ItemCopiedPayload>("item-copied", async (event) => {
        holdSolid(); // a price / map check shows its result: solid until a click elsewhere
        setExampleItem(false);
        await handleItemCopied(event.payload);
      });

      unlistenOpenSettings = await listen("open-settings", () => {
        holdSolid();
        setShowSettings(true);
      });

      // Market tools: in-app alert toasts, and a clicked price-alert notification
      setMarketToast((t) => showToast(t));
      void loadMarket();
      unlistenOpenCurrency = await listen<{ is_poe2: boolean; name: string }>("open-currency", async (e) => {
        holdSolid();
        setShowSettings(false);
        if (e.payload.is_poe2 !== currentGameIsPoe2()) await loadLeagues(e.payload.is_poe2, true);
        setCurrentView('currency');
        focusCurrency(e.payload.name);
      });

      // The trade site's data or the game files were updated mid-session (a patch,
      // or Settings → Updates → Update game data now): show the new filters and map mods
      unlistenGameDataRefreshed = await listen<boolean>("game-data-refreshed", (e) => {
        if (e.payload !== currentGameIsPoe2()) return;
        loadFilterDefs();
        loadAreaMods();
      });

      // The "new league available" toast was clicked: the window on that game, whose
      // banner offers the new leagues
      unlistenOpenNewLeagues = await listen<{ is_poe2: boolean }>("open-new-leagues", async (e) => {
        holdSolid();
        if (e.payload.is_poe2 !== currentGameIsPoe2()) await loadLeagues(e.payload.is_poe2, true);
        else void refreshNewLeagues();
      });

      // Live searches hotkey / tray item / clicked live alert
      unlistenOpenLive = await listen("open-live", () => {
        holdSolid();
        setShowSettings(false);
        setCurrentView('live');
      });

      // "Find Agora": the first show of the session, or the tray. The request is
      // taken from the backend so one sent before this listener existed isn't lost.
      const takeReveal = () =>
        invoke<number>("take_window_reveal").then(revealWindow).catch(() => {});
      unlistenReveal = await listen("reveal-window", () => void takeReveal());
      // The resize handles' drag ended (keeps the resize cursor until then)
      unlistenResizeEnded = await listen("window-resize-ended", () => {
        delete document.documentElement.dataset.resizing;
        setResizing(false);
      });
      void takeReveal();

      // Guides (Help → Guides): the backend asks for Getting Started at a fresh
      // install; held until taken, like the reveal request above
      const takeGuide = () =>
        invoke<string | null>("take_pending_guide")
          .then((id) => { if (id) void startGuide(id); })
          .catch(() => {});
      unlistenStartGuide = await listen("start-guide", () => void takeGuide());
      // The one-time "guided tours" toast was clicked
      unlistenOpenGuides = await listen("open-guides", () => {
        setShowSettings(false);
        setMapCheckMode(false);
        setCurrentView('help');
        requestAnimationFrame(() =>
          document.querySelector('[data-guide="help.guides"]')?.scrollIntoView({ block: "start" }));
      });
      void loadGuideState().then(takeGuide);

      // Cloudflare browser check (services/browser_bridge.rs)
      unlistenCloudflare = await listen<string>("cloudflare-check", (e) => applyCloudflareState(e.payload));
      invoke<string>("get_cloudflare_check_state").then(applyCloudflareState).catch(() => {});
      unlistenSearchCheck = await listen<string>("search-check", (e) => applySearchCheck(e.payload));
      invoke<string>("get_search_check_state").then(applySearchCheck).catch(() => {});
      unlistenSearchAccount = await listen<SearchAccount>("search-account", (e) => setSearchAccount(e.payload));
      invoke<SearchAccount>("get_search_account").then(setSearchAccount).catch(() => {});

      // Window events are emitted per window. A global `listen("tauri://move")`
      // (target Any) also receives move/resize/focus/blur events from the toast,
      // splash and popup windows, so always scope them to THIS window.
      const appWindow = getCurrentWindow();

      unlistenWindowMove = await appWindow.onMoved(() => {
        if (savePositionTimeout) clearTimeout(savePositionTimeout);
        savePositionTimeout = setTimeout(async () => {
          try {
            await invoke("save_window_position");
          } catch (e) {
            console.error('Failed to save window position:', e);
          }
        }, 500);
      });

      unlistenWindowResize = await appWindow.onResized(() => {
        syncMaximized();
        if (saveSizeTimeout) clearTimeout(saveSizeTimeout);
        saveSizeTimeout = setTimeout(async () => {
          try {
            await invoke("save_window_size");
          } catch (e) {
            console.error('Failed to save window size:', e);
          }
          // Reposition the trade webview if the browser tab is active
          resizeTradeWebview();
        }, 500);
      });

      unlistenStartupNotification = await listen<StartupNotificationPayload>("startup-notification", (_event) => {
        // Desktop toast is already shown by the Rust backend via the toast window
        // Load area mods now that startup data (filters) is ready
        loadAreaMods();
        // Filter definitions were refreshed from the API during startup
        loadFilterDefs();
      });

      // The backend re-downloaded a stale map/waystone mod pool in the background
      unlistenAreaModsUpdated = await listen<boolean>("area-mods-updated", (event) => {
        if (event.payload === currentGameIsPoe2()) loadAreaMods();
      });
      // A mark changed in the quick map check's popup (Ctrl+X): show it
      // here too (the pool list, and the checked item's lines)
      // A quick map check showed its popup (Ctrl+X): the Maps guide waits for one
      unlistenMapQuickChecked = await listen("map-quick-checked", () => noteGuideEvent("mods.quickcheck"));
      unlistenMapMarksChanged = await listen<boolean>("map-marks-changed", (event) => {
        if (event.payload !== currentGameIsPoe2()) return;
        loadAreaMods();
        const item = parsedItem();
        if (item && (item.flag.map || item.flag.waystones)) void loadModTiers(item);
      });

      // Rate limit status updates (push-based from Rust backend)
      unlistenRateLimit = await listen<{
        is_blocked: boolean;
        blocked_until_secs: number;
        is_waiting: boolean;
        wait_secs: number;
      }>("rate-limit-status", (event) => {
        setIsRateLimited(event.payload.is_blocked);
        setRateLimitCountdown(Math.ceil(event.payload.blocked_until_secs));
        setIsRateWaiting(event.payload.is_waiting);
        setRateWaitCountdown(Math.ceil(event.payload.wait_secs));
      });

      // Listen for purchase result events from trade webview JS injection
      unlistenPurchaseResult = await listen<string>("purchase-result", (event) => {
        handlePurchaseResult(event.payload);
      });

      // Listen for trade auth status events from trade webview JS injection
      unlistenTradeAuthStatus = await listen<string>("trade-auth-status", (event) => {
        const status = event.payload;
        setIsTradeAuthed(status === "TRUE");
        continueAccountLogin(status === "TRUE");
      });

      // Listen for trade DOM diagnostic events
      unlistenTradeDiag = await listen<string>("trade-diag", (event) => {
        console.log("[TradeDiag]", event.payload);
      });

      // Live searches (status + new listings; see utils/liveSearch.ts)
      unlistenLiveSearch = await initLiveSearch();

      // Listen for pricing loading status updates from backend
      unlistenPricingStatus = await listen<string>("pricing-loading-status", (event) => {
        setPricingLoadingStatus(event.payload);
      });

      // Listen for background pricing refresh events (only accept snapshots matching current game version)
      unlistenPricingUpdate = await listen<PricingSnapshot>("currency-pricing-updated", (event) => {
        const snapshot = event.payload;
        // Prefer explicit game/league tags when the backend provides them; fall back
        // to inferring the game from the high-tier currency name.
        const snapshotIsPoe2 = snapshot.is_poe2 ?? (snapshot.high_tier_currency_name !== "Divine Orb");
        // Price alerts: checked for both games, not only the one on screen
        void evaluateAlerts(snapshot, snapshotIsPoe2 === currentGameIsPoe2() ? hourlyPriceHistory() : new Map());
        if (snapshotIsPoe2 !== currentGameIsPoe2()) {
          return; // Ignore snapshots for the other game version
        }
        if (snapshot.league != null && snapshot.league !== selectedLeague()) {
          return; // Ignore snapshots for a league the user has since switched away from
        }
        setPricingStore(reconcile({
          items: snapshot.items,
          categories: snapshot.categories,
          highTierName: snapshot.high_tier_currency_name,
          errorMessage: snapshot.error_message,
          dataTimestamp: snapshot.data_timestamp,
          dataSource: snapshot.data_source,
          fetchTime: snapshot.fetch_time,
          isPoe2: snapshotIsPoe2,
        }));
        captureHourlySnapshot(snapshot.items, snapshot.fetch_time);
      });

      // Signal summary hotkey — show desktop toast with top buy/sell signals
      unlistenSignalSummary = await listen("signal-summary-requested", async () => {
        const items = pricingStore.items;
        const history = hourlyPriceHistory();
        if (items.length === 0) {
          await invoke("show_desktop_toast", {
            title: "Signal Summary",
            message: "No pricing data available yet.",
            toastType: "warning",
            durationMs: 3000,
          });
          return;
        }

        // Same signals as the Currency table (utils/marketSignals.ts): moderate
        // or strong, thin markets left out
        const signals: { name: string; pct: number; direction: 'buy' | 'sell' }[] = [];
        for (const [name, sig] of computeSignals(items, history)) {
          if ((sig.strength === 'strong' || sig.strength === 'moderate') && !sig.thin && sig.direction !== 'neutral') {
            signals.push({ name, pct: sig.pctDeviation, direction: sig.direction });
          }
        }

        if (signals.length === 0) {
          await invoke("show_desktop_toast", {
            title: "Signal Summary",
            message: "No strong signals detected right now.",
            toastType: "success",
            durationMs: 3000,
          });
          return;
        }

        // Sort by absolute deviation, show top 5
        signals.sort((a, b) => Math.abs(b.pct) - Math.abs(a.pct));
        const top = signals.slice(0, 5);
        const lines = top.map(s => {
          const sign = s.pct > 0 ? '+' : '';
          return `${s.direction === 'buy' ? 'BUY' : 'SELL'}: ${s.name} (${sign}${s.pct.toFixed(1)}%)`;
        });
        await invoke("show_desktop_toast", {
          title: "Currency Signals",
          message: lines.join('\n'),
          toastType: "warning",
          durationMs: 8000,
        });
      });

      // Auto-close when window loses focus (user clicks back to game)
      // Uses a short delay so clicking within the window (blur→refocus) doesn't close it
      // Cancel auto-close if window regains focus (e.g., clicking within the window)
      // Also refresh auto-close setting in case it was changed in settings
      // Scoped to the main window (see onMoved note above) so a toast/splash
      // window losing focus can't hide the main window.
      unlistenFocusChanged = await appWindow.onFocusChanged(async ({ payload: focused }) => {
        if (!focused) {
          // A guide keeps Agora open (its steps ask the user to click around),
          // except in steps that wait for something done in the game
          if (!autoCloseOnBlur() || windowPinned() || guideKeepsWindowOpen()) return;
          if (blurTimeout) clearTimeout(blurTimeout);
          blurTimeout = setTimeout(async () => {
            try {
              await invoke("hide_window");
            } catch (e) {
              console.error('Failed to hide window on blur:', e);
            }
          }, 100);
          return;
        }
        if (blurTimeout) {
          clearTimeout(blurTimeout);
          blurTimeout = null;
        }
        try {
          const autoClose = await invoke<boolean>("get_auto_close_on_blur");
          setAutoCloseOnBlur(autoClose);
        } catch (e) { /* ignore */ }
      });

      // Restore last game version before loading area mods
      try {
        const lastIsPoe2 = await invoke<boolean>("get_last_game_is_poe2");
        setCurrentGameIsPoe2(lastIsPoe2);
      } catch (e) { /* ignore, keep default */ }

      // Initial load of area mods (will refresh on startup-notification when filters are ready)
      loadAreaMods();
      // Trade filter definitions (disk/bundled copy now; refreshed after startup)
      loadFilterDefs();
      loadSavedSearches();

    } catch (e) {
      console.error("Failed to initialize:", e);
    }

    // ESC key closes the window when focused (but not when settings panel is open)
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !showSettings() && !windowPinned()) {
        e.preventDefault();
        invoke("hide_window").catch((err) => console.error('Failed to hide on ESC:', err));
      }
    };
    document.addEventListener("keydown", handleKeyDown);

    onCleanup(() => {
      document.removeEventListener("keydown", handleKeyDown);
    });
  });

  // Cleanup
  onCleanup(() => {
    unlistenClickThrough?.();
    unlistenItemCopied?.();
    unlistenClickedOutside?.();
    unlistenOpenSettings?.();
    unlistenOpenLive?.();
    unlistenReveal?.();
    unlistenStartGuide?.();
    unlistenOpenGuides?.();
    unlistenResizeEnded?.();
    unlistenOpenCurrency?.();
    unlistenOpenNewLeagues?.();
    unlistenGameDataRefreshed?.();
    unlistenCloudflare?.();
    unlistenSearchCheck?.();
    unlistenSearchAccount?.();
    unlistenWindowMove?.();
    unlistenWindowResize?.();
    unlistenStartupNotification?.();
    unlistenAreaModsUpdated?.();
    unlistenLeaguesUpdated?.();
    unlistenMapMarksChanged?.();
    unlistenMapQuickChecked?.();
    unlistenFocusChanged?.();
    unlistenRateLimit?.();
    unlistenPurchaseResult?.();
    unlistenTradeAuthStatus?.();
    unlistenTradeDiag?.();
    unlistenLiveSearch?.();
    unlistenPricingUpdate?.();
    unlistenPricingStatus?.();
    unlistenSignalSummary?.();
    if (blurTimeout) clearTimeout(blurTimeout);
    if (purchaseTimeout) clearTimeout(purchaseTimeout);
    if (savePositionTimeout) clearTimeout(savePositionTimeout);
    if (saveSizeTimeout) clearTimeout(saveSizeTimeout);
  });

  // Check if any mod of a given kind is currently enabled
  const hasEnabledModOfKind = (item: ItemData, kind: string): boolean => {
    return item.all_mods.some((m, i) => m.mod_kind === kind && enabledMods().has(i));
  };

  // Handle item copied event
  /** The copied text of the last item looked up (any hotkey): a quick check of
   *  the same item again searches afresh (runQuickCheck) */
  let lastLookupText = "";

  /** A currency / exchange item's lookup: the Currency view on its row, window shown */
  const openCurrencyLookup = (item: ItemData) => {
    setCurrentView('currency');
    setCurrencyItem(item);
    focusCurrency(item.type_line);
    invoke("show_without_focus").catch(e => console.error("Failed to show window:", e));
  };

  const handleItemCopied = async (payload: ItemCopiedPayload) => {
    const { clipboard_text: _clipboard_text, game_version, hotkey, item } = payload;
    const isPoe2 = game_version === 1;
    const isMapCheckMode = hotkey === "ctrl+x" || hotkey === "mapcheck";

    // Close settings panel when a new item is looked up
    setShowSettings(false);

    // Mapcheck mode validation
    if (isMapCheckMode) {
      // PoE2 tablets too: the Mods view's Tablets tab shows their wanted mods
      if (!item || (!item.flag.map && !item.flag.waystones && !(item.flag.tablet && isPoe2))) {
        return;
      }
    }

    // A currency / exchange item in the game already shown only opens the
    // Currency view: the Trade tab keeps its item, filters and results, and its
    // searches carry on (user, Dec 12 2026: a currency check used to load the
    // currency into Trade and reset the search there). After a game switch the
    // Trade tab's item belongs to the other game, so that case takes the full
    // path below. See fixed-app-and-ui.md "Currency Lookup Reset the Trade Tab".
    if (!isMapCheckMode && item && isPoe2 === currentGameIsPoe2() && isCurrencyLookup(item)) {
      lastLookupText = item.raw_text ?? "";
      openCurrencyLookup(item);
      return;
    }

    // This lookup supersedes any older one still awaiting IPC: the older handler
    // bails at its next await, and in-flight searches / load-more / browser opens
    // for the previous item drop their responses (they may be minutes away when
    // queued in the Rust rate limiter).
    const gen = ++itemGen;
    const stale = () => gen !== itemGen;
    invalidateTradeRequests();
    // A quick check of the item that was just checked (the same copied text)
    // means "refresh": it searches again instead of reusing the recent search
    // (user, Dec 5 2026: fast-selling items need new results on demand)
    const checkedAgain = !!item?.raw_text && item.raw_text === lastLookupText;
    lastLookupText = item?.raw_text ?? "";

    // Reload leagues if game changed (also refetches the new game's pricing + map-mod pool)
    if (isPoe2 !== currentGameIsPoe2()) {
      await loadLeagues(isPoe2, true);
      if (stale()) return;
    }

    // Activate trade view (even for blank hotkey press)
    if (!isMapCheckMode) setTradeViewActivated(true);

    // Update state
    setParsedItem(item);
    setMapCheckMode(isMapCheckMode);
    // Uniques: poe.ninja's price straight away, before the filter setup below
    lookupUniquePrice(isMapCheckMode ? null : item);

    // Auto-route currency and divination card items to currency view
    // Exception: temples (Chronicle of Atzoatl) go to trade view for individual pricing
    // (Only after a game switch here: see the early return above.)
    if (item && isCurrencyLookup(item) && !isMapCheckMode) {
      // The price is all a currency check needs: show it now instead of after
      // the trade-filter setup below. Showing again at the end is harmless.
      openCurrencyLookup(item);
    } else {
      setCurrentView(isMapCheckMode ? 'mods' : 'trade');
      setCurrencyItem(null);
    }
    // Ensure area mods are loaded for mapcheck view
    if (isMapCheckMode && areaMods().length === 0) {
      loadAreaMods();
    }
    setActiveTradeTab('filters');
    setTradeUrl(null);

    // Reset trade results / pagination for the new item right away (before any
    // await) so the previous item's results are never shown against this one.
    setTradeResults([]);
    setTotalResults(0);
    setAllResultIds([]);
    setLoadedCount(0);
    setHasSearched(false);
    setHasSearchedResults(false);
    setFiltersChanged(false);
    setSearchInfo(null);
    setSearchError(null);
    setExpandedResultId(null);

    // Settings → Search: needed before the mods are chosen (which rare tiers,
    // starting minimums, life / resistance totals); fetched alongside searchability
    const defaultsPromise = invoke<SearchDefaults>("get_search_defaults")
      .then(d => ({ ok: true as const, defaults: d }))
      .catch(e => ({ ok: false as const, error: e }));

    // Check which mods are searchable in the trade API filter database
    let searchability: boolean[] = [];
    if (item && item.all_mods.length > 0) {
      try {
        searchability = await invoke<boolean[]>("check_mod_searchability", { item });
      } catch (e) {
        console.error("Failed to check mod searchability:", e);
        // Default all to searchable if check fails
        searchability = item.all_mods.map(() => true);
      }
      if (stale()) return;
      setModSearchability(searchability);
      invoke<boolean[]>("check_mod_value_kinds", { item })
        .then(v => { if (!stale()) setModValued(v); })
        .catch(e => { console.error("Failed to check mod value kinds:", e); setModValued([]); });
    } else {
      setModSearchability([]);
      setModValued([]);
    }

    // Compute unique-kind flags: mods inherent to a unique item
    // Includes: unique-kind mods (except foulborn/mutated)
    // Also includes: implicits on non-corrupted, non-synthesised uniques (base implicit is always present)
    let uniqueFlags: boolean[] = [];
    if (item && item.flag.unique && item.all_mods.length > 0) {
      uniqueFlags = item.all_mods.map(mod =>
        (mod.mod_kind === 'unique' && !mod.affix_flag.mutated) ||
        (mod.mod_kind === 'implicit' && !item.flag.corrupted && !item.flag.synthesised)
      );
      setUniqueKindMods(uniqueFlags);
    } else {
      setUniqueKindMods([]);
    }

    const defaultsResult = await defaultsPromise;
    if (stale()) return;

    // Smart defaults: enable mods based on rarity, tier, mod properties and the
    // Settings → Search choices
    let pseudoDefaults: Partial<Record<PseudoKey, number>> = {};
    if (item && item.all_mods.length > 0) {
      const smart = computeSmartDefaults(
        item,
        searchability,
        smartOptionsFrom(defaultsResult.ok ? defaultsResult.defaults : null),
      );
      setEnabledMods(smart.enabledIndices);
      setModAdjustments(smart.defaultAdjustments);
      setComparedMods(smart.compareIndices);
      pseudoDefaults = smart.pseudo;
    } else {
      setEnabledMods(new Set<number>());
      setModAdjustments(new Map());
      setComparedMods(new Set<number>());
    }

    // Reset additional stat filters and search field on new item
    setAdditionalFilters(reconcile([]));
    setItemParseKey(k => k + 1);

    // Initialize stat filters from item values
    if (item) {
      setStatFilters(initStatFiltersFromItem(item));
      // "Life and Resistances: totals": the rows that replace life / res lines start on
      const pseudo = pseudoFiltersFromItem(item);
      for (const [key, min] of Object.entries(pseudoDefaults) as [PseudoKey, number][]) {
        pseudo[key] = { ...pseudo[key], enabled: true, min };
      }
      setPseudoFilters(pseudo);
    } else {
      setStatFilters(createDefaultStatFilters());
      setPseudoFilters(emptyPseudoFilters());
    }
    resetFilterSelections(item);
    setStatGroups([]);
    setMainStatGroup(defaultMainGroup());
    setEditingSaved(null);
    setEditingLive(null);

    // The remaining lookups are independent IPC calls — run them concurrently,
    // then apply each result only if this lookup is still the current one.
    const templePromise: Promise<{ id: string; text: string; category: string }[] | null> =
      item && item.flag.temple && item.temple_rooms && item.temple_rooms.length > 0
        ? invoke<{ id: string; text: string; category: string }[]>(
            "resolve_temple_rooms", { rooms: item.temple_rooms, isPoe2 }
          ).catch(e => { console.error("Failed to resolve temple rooms:", e); return null; })
        : Promise.resolve(null);
    const tiersPromise = item ? fetchModTiers(item) : Promise.resolve(new Map<number, ModHighlightTierType>());
    if (item) recordUnknownAreaLines(item);

    // Auto-populate temple room filters for Chronicle of Atzoatl
    const resolved = await templePromise;
    if (stale()) return;
    if (resolved && resolved.length > 0) {
      setAdditionalFilters(reconcile(
        resolved.map(r => ({ id: r.id, text: r.text, category: r.category, enabled: true, min: null, max: null, option: "1" }))
      ));
    }

    // Reset search toggles to defaults, then auto-set detected item properties to "true"
    if (defaultsResult.ok) {
      const defaults = defaultsResult.defaults;
      setSearchDefaults(defaults);
      const toggles = { ...defaultTriStateToggles };

      // Auto-set detected item properties to "true" (user can cycle to "any" or "false")
      if (item) {
        if (item.flag.corrupted) toggles.corrupted = "true";
        if (item.flag.mirrored) toggles.mirrored = "true";
        if (item.flag.fractured) toggles.fractured = "true";
        if (item.flag.split) toggles.split = "true";

        if (item.flag.veiled) toggles.veiled = "true";
        if (item.flag.foulborn) toggles.foulborn = "true";
        if (item.flag.foreseeing) toggles.foreseeing = "true";
        if (item.flag.foil_variant) toggles.foil = "true";
        if (item.flag.alternate_art) toggles.alternate_art = "true";
        if (item.flag.transfigured) toggles.transfigured = "true";
        if (item.flag.vaal_gem) toggles.vaal_gem = "true";
        if (item.flag.crucible) toggles.crucible = "true";
        if (item.flag.scourged) toggles.scourged = "true";
        // Imbued gems: sent as the generic gem_imbued filter (initialSelections), shown in its dropdown
        // Only set influence chips to "yes" if at least one mod of that type is enabled
        if (item.flag.searing_exarch && hasEnabledModOfKind(item, 'searingexarch')) toggles.searing = "true";
        if (item.flag.eater_of_worlds && hasEnabledModOfKind(item, 'eaterofworlds')) toggles.tangled = "true";
        if (!item.flag.identified) toggles.identified = "false";
        // Settings → Search: Include Category / Base Type / Rarity
        const includeCategory = defaults.include_category !== false;
        const includeRarity = defaults.include_rarity !== false;

        // Pre-populate category/base type/rarity from item.
        // mapItemClassToCategory only returns ids valid for this game's trade API.
        if (!item.flag.unique && includeCategory) {
          toggles.category_value = mapItemClassToCategory(item.item_class, item.is_poe2);
        }
        // Base type: Settings → Search "Base Type" (always / normal & magic only /
        // never); maps and waystones always (utils/searchDefaults.ts). Until Dec 2
        // 2026 rares and jewels never got it, whatever "Include Base Type" said.
        toggles.base_type_value = defaultBaseType(item, defaults.base_type_mode);
        toggles.rarity_value = !includeRarity ? "any"
          : item.flag.unique ? "any"
          : item.flag.rare    ? "rare"
          : item.flag.magic   ? "magic"
          : item.flag.normal  ? "normal"
          : "any";
        // Influence flags (PoE1) — set from item flag directly
        if (item.flag.shaper) toggles.shaper = "true";
        if (item.flag.elder) toggles.elder = "true";
        if (item.flag.crusader) toggles.crusader = "true";
        if (item.flag.redeemer) toggles.redeemer = "true";
        if (item.flag.hunter) toggles.hunter = "true";
        if (item.flag.warlord) toggles.warlord = "true";
        // "Search Fractured as Fractured" off: every fractured mod is searched as
        // Explicit (below), so the item-level "Fractured: Yes" must go too, as when
        // the mods are switched by hand (toggleFracturedAsExplicit). Otherwise the
        // search still only returned fractured items, not the wider search promised.
        if (defaults.search_fractured_as_fractured === false) toggles.fractured = "any";
      }

      setSearchToggles(toggles);
      setInfluenceOff(false);

      // Fractured / desecrated mods searched as Explicit from the start (Settings →
      // Search: "Search Fractured as Fractured" / "Search Desecrated as Desecrated"
      // off). Unrevealed mods have no stat, so they're left out.
      const asExplicit = new Set<number>();
      if (item) {
        for (let i = 0; i < item.all_mods.length; i++) {
          const f = item.all_mods[i].affix_flag;
          if (f.fractured && defaults.search_fractured_as_fractured === false) asExplicit.add(i);
          if (f.desecrated && !f.veiled && defaults.search_desecrated_as_desecrated === false) asExplicit.add(i);
        }
      }
      setFracturedAsExplicit(asExplicit);
    } else {
      console.error('Failed to load search defaults:', defaultsResult.error);
      setSearchToggles({ ...defaultTriStateToggles });
      setInfluenceOff(false);
      setFracturedAsExplicit(new Set<number>());
    }

    // Mod highlight tiers for waystones/maps
    const tiers = await tiersPromise;
    if (stale()) return;
    setModTiers(tiers);

    // Quick price check (Ctrl+Shift+D): search right away with the defaults set
    // up above, exactly as if Search were pressed. The Filters tab keeps them.
    if (hotkey === "quickcheck" && currentView() === 'trade') {
      const blocker = quickCheckBlocker(item);
      if (blocker) {
        showToast({ title: "Choose the filters for this search", message: blocker, type: "warning" });
      } else {
        setActiveTradeTab('results');
        void runQuickCheck(checkedAgain);
      }
    }

    // Show window
    try {
      await invoke("show_without_focus");
    } catch (e) {
      console.error("Failed to show window:", e);
    }
  };

  /** Why a quick price check shouldn't search on its own (null = go ahead):
   *  nothing was copied, or the defaults leave nothing item-specific to search
   *  for (e.g. a rare whose mods are all unsearchable or unselected, without a
   *  base type), so it would only list every rare of the category. */
  const quickCheckBlocker = (item: ItemData | null): string | null => {
    if (!item) return "No item was copied. Hover over an item in the game and press the key again.";
    if (item.flag.unique || item.flag.gem) return null;
    const specific =
      enabledMods().size > 0 ||
      !!searchToggles().base_type_value ||
      Object.values(statFilters()).some(f => f.enabled) ||
      buildPseudoFilters().length > 0 ||
      additionalFilters.some(f => f.enabled);
    return specific
      ? null
      : "Nothing specific to this item is selected by default (no mods or base type), so a search would list every item of its kind. Pick what matters on the Filters tab and press Search.";
  };

  /** The quick price check's search. Nothing listed: back to the Filters tab
   *  to loosen them, rather than an empty list. */
  /** `fresh`: the same item was checked again, which asks for new results
   *  (a real search) instead of reusing an identical recent one */
  const runQuickCheck = async (fresh = false) => {
    const gen = tradeGen;
    const total = await handleSearch({ quick: !fresh, fromHotkey: true });
    if (total === 0 && gen === tradeGen && activeTradeTab() === 'results') {
      setActiveTradeTab('filters');
      showToast({
        title: "No listings found",
        message: "Nothing listed matches the default filters. Loosen them (lower minimums, fewer mods) and press Search.",
        type: "warning",
      });
    }
  };

  /** A checked map/waystone's own mod lines go to the backend, which remembers
   *  the ones the mod pool doesn't know yet (new league mods before RePoE has
   *  them), so they appear in the pool list and the stash regex. Augmented
   *  property lines (Pack Size, …), implicits and enchants are not pool mods. */
  const recordUnknownAreaLines = (item: ItemData) => {
    if (!item.flag.waystones && !item.flag.map) return;
    const lines = item.all_mods
      .filter(m => !m.affix_flag.augmented && !m.affix_flag.implicit && !m.affix_flag.enchant && !m.affix_flag.rune)
      .map(m => m.parsed_text || m.raw_text)
      .filter(t => t && t.trim().length > 0);
    if (lines.length === 0) return;
    invoke<boolean>("record_area_mod_lines", { lines, isPoe2: item.is_poe2 })
      .then(changed => { if (changed && item.is_poe2 === currentGameIsPoe2()) loadAreaMods(); })
      .catch(e => console.error("Failed to record map mod lines:", e));
  };

  /** Fetch highlight tiers for every mod of a waystone/map (empty map otherwise).
   *  All get_mod_tier calls run concurrently instead of one IPC round-trip per mod. */
  const fetchModTiers = async (item: ItemData): Promise<Map<number, ModHighlightTierType>> => {
    const newTiers = new Map<number, ModHighlightTierType>();
    if (!item.flag.waystones && !item.flag.map) return newTiers;

    const isPoe1Map = item.flag.map && !item.is_poe2;
    const tiers = await Promise.all(item.all_mods.map(async (mod, i) => {
      try {
        return await invoke<number>("get_mod_tier", {
          statId: "",
          modText: mod.parsed_text || mod.raw_text,
          isPoe1Map: isPoe1Map,
        });
      } catch (e) {
        console.error(`Failed to get tier for mod ${i}:`, e);
        return ModHighlightTier.None;
      }
    }));
    tiers.forEach((tier, i) => {
      if (tier !== ModHighlightTier.None) newTiers.set(i, tier as ModHighlightTierType);
    });
    return newTiers;
  };

  // Reload mod tiers for an item, applying them only if it is still the parsed item
  const loadModTiers = async (item: ItemData) => {
    const tiers = await fetchModTiers(item);
    if (parsedItem() !== item) return;
    setModTiers(tiers);
  };

  // Fractured / desecrated / crafted (PoE2) mod toggle: switch between searching
  // in the mod's own category and Explicit (the stat from any source). The set's
  // name predates desecrated and crafted (Dec 3 2026); the backend treats them alike.
  const toggleFracturedAsExplicit = (index: number) => {
    setFracturedAsExplicit(prev => {
      const newSet = new Set(prev);
      if (newSet.has(index)) {
        newSet.delete(index);
      } else {
        newSet.add(index);
      }
      return newSet;
    });

    // When a fractured badge is disabled, reset the header chip to "any"
    // if all fractured mods are now disabled (mirrors searing/eater behavior)
    const item = parsedItem();
    if (item && item.all_mods[index]?.affix_flag?.fractured && fracturedAsExplicit().has(index)) {
      const allFracturedDisabled = item.all_mods.every(
        (m, i) => !m.affix_flag?.fractured || fracturedAsExplicit().has(i)
      );
      if (allFracturedDisabled) setSearchToggles(prev => ({ ...prev, fractured: "any" }));
    }

    setFiltersChanged(true);
  };

  // Mod actions
  /** Set several mod indices to the same enabled state in one update. A hybrid mod's
   *  primary + continuation lines move together this way, so they can't drift apart
   *  (toggling each index separately left a line stuck on when their states differed). */
  const setModsEnabled = (indices: number[], enabled: boolean) => {
    setEnabledMods(prev => {
      const newSet = new Set(prev);
      for (const index of indices) {
        if (enabled) newSet.add(index);
        else newSet.delete(index);
      }
      return newSet;
    });

    // When an eldritch influence mod is disabled, reset the influence chip to "any"
    // if all mods of that influence type are now disabled.
    const item = parsedItem();
    if (item && !enabled) {
      const disabledMods = indices.map(i => item.all_mods[i]);
      if (disabledMods.some(m => m?.mod_kind === 'searingexarch')) {
        const allSearingDisabled = item.all_mods.every(
          (m, i) => m.mod_kind !== 'searingexarch' || !enabledMods().has(i)
        );
        if (allSearingDisabled) setSearchToggles(prev => ({ ...prev, searing: "any" }));
      }
      if (disabledMods.some(m => m?.mod_kind === 'eaterofworlds')) {
        const allEaterDisabled = item.all_mods.every(
          (m, i) => m.mod_kind !== 'eaterofworlds' || !enabledMods().has(i)
        );
        if (allEaterDisabled) setSearchToggles(prev => ({ ...prev, tangled: "any" }));
      }
      // When a fractured mod is disabled, switch its chip to the disabled state
      // and reset the header chip to "any" if all fractured mods are now disabled
      const fracturedIndices = indices.filter(i => item.all_mods[i]?.affix_flag?.fractured);
      if (fracturedIndices.length > 0) {
        setFracturedAsExplicit(prev => {
          const s = new Set(prev);
          fracturedIndices.forEach(i => s.add(i));
          return s;
        });
        const allFracturedDisabled = item.all_mods.every(
          (m, i) => !m.affix_flag?.fractured || fracturedAsExplicit().has(i)
        );
        if (allFracturedDisabled) setSearchToggles(prev => ({ ...prev, fractured: "any" }));
      }
    }

    setFiltersChanged(true);
  };

  const toggleAllMods = () => {
    const item = parsedItem();
    if (!item) return;

    const searchable = modSearchability();

    // Collect indices of mods that can be bulk-enabled (not unsearchable)
    const enableableIndices: number[] = [];
    for (let i = 0; i < item.all_mods.length; i++) {
      if (searchable[i] !== false) {
        enableableIndices.push(i);
      }
    }

    const allEnableableEnabled = enableableIndices.every(i => enabledMods().has(i));
    if (allEnableableEnabled) {
      setEnabledMods(new Set<number>());
      // Reset influence chips when all mods are disabled
      if (item.flag.searing_exarch) setSearchToggles(prev => ({ ...prev, searing: "any" }));
      if (item.flag.eater_of_worlds) setSearchToggles(prev => ({ ...prev, tangled: "any" }));
      // Switch all fractured chips to disabled state
      const fracturedIndices = item.all_mods.reduce((set, mod, i) => {
        if (mod.affix_flag?.fractured) set.add(i);
        return set;
      }, new Set<number>());
      if (fracturedIndices.size > 0) {
        setFracturedAsExplicit(fracturedIndices);
        setSearchToggles(prev => ({ ...prev, fractured: "any" }));
      }
    } else {
      setEnabledMods(new Set(enableableIndices));
    }
    setFiltersChanged(true);
  };

  /** The user's min/max edits as sent to the backend. A max with no min keeps
   *  the line's own value as the min (an empty Min box means "this item's value",
   *  as its placeholder shows), instead of dropping the minimum. */
  const modAdjustmentsForSend = (): ModAdjustment[] => {
    const out: ModAdjustment[] = [];
    const item = parsedItem();
    modAdjustments().forEach((adj, modIndex) => {
      if (adj.min === undefined && adj.max === undefined) return;
      const own = item?.all_mods[modIndex]?.values[0];
      const min = adj.min ?? (adj.max !== undefined && own !== undefined ? own : null);
      out.push({ mod_index: modIndex, min, max: adj.max ?? null });
    });
    return out;
  };

  const updateModAdjustment = (index: number, field: 'min' | 'max', value: string) => {
    setModAdjustments(prev => {
      const newMap = new Map(prev);
      const current = newMap.get(index) || {};
      const numValue = value === '' ? undefined : parseFloat(value);
      if (!isNaN(numValue as number) || value === '') {
        newMap.set(index, { ...current, [field]: numValue });
      }
      return newMap;
    });
    setFiltersChanged(true);
  };

  const cycleTier = async (index: number) => {
    const item = parsedItem();
    if (!item || (!item.flag.waystones && !item.flag.map)) return;

    const isPoe1Map = item.flag.map && !item.is_poe2;
    const currentTier = modTiers().get(index) ?? ModHighlightTier.None;
    const nextTier = ((currentTier + 1) % 4) as ModHighlightTierType;

    const mod = item.all_mods[index];
    const modText = mod.parsed_text || mod.raw_text;

    try {
      await invoke("set_mod_tier", {
        statId: "",
        modText: modText,
        tier: nextTier,
        isPoe1Map: isPoe1Map,
      });
      // A new item was looked up meanwhile — index refers to the old item's mods
      if (parsedItem() !== item) return;
      noteGuideEvent("mods.marked");
      noteGuideEvent(`mods.marked.${nextTier}`);

      setModTiers(prev => {
        const newMap = new Map(prev);
        if (nextTier === ModHighlightTier.None) {
          newMap.delete(index);
        } else {
          newMap.set(index, nextTier);
        }
        return newMap;
      });

      // Sync: reload area mods so the pool reflects the new tier
      loadAreaMods();
    } catch (e) {
      console.error("Failed to save mod tier:", e);
    }
  };

  // Area mod pool actions
  const loadAreaMods = async () => {
    try {
      const isPoe2 = currentGameIsPoe2();
      const [mods, tablets] = await Promise.all([
        invoke<AreaModEntry[]>("get_area_mods", { isPoe2 }),
        isPoe2
          ? invoke<TabletModList>("get_tablet_mods", { isPoe2 }).catch(e => { console.error("Failed to load tablet mods:", e); return null; })
          : Promise.resolve(null),
      ]);
      // Game switched while loading — don't show the other game's mod pool
      if (isPoe2 !== currentGameIsPoe2()) return;
      setAreaMods(mods);
      setTabletMods(tablets);
    } catch (e) {
      console.error("Failed to load area mods:", e);
    }
  };

  /** Mark / unmark a PoE2 tablet mod as wanted (Mods view → Tablets) */
  const toggleTabletMod = async (mod: TabletModEntry) => {
    const marked = !mod.marked;
    try {
      await invoke("set_tablet_mod_marked", { id: mod.id, text: mod.text, marked });
      setTabletMods(prev => prev && {
        ...prev,
        mods: prev.mods.map(m => (m.id === mod.id ? { ...m, marked } : m)),
      });
      if (marked) noteGuideEvent("tablets.marked");
    } catch (e) {
      console.error("Failed to save tablet mod mark:", e);
    }
  };

  const cycleAreaModTier = async (statId: string, text: string, newTier: number) => {
    try {
      const isPoe2 = currentGameIsPoe2();
      const isPoe1Map = !isPoe2;
      await invoke("set_mod_tier", {
        statId,
        modText: text,
        tier: newTier,
        isPoe1Map,
      });
      if (isPoe2 !== currentGameIsPoe2()) return;
      noteGuideEvent("mods.marked");
      noteGuideEvent(`mods.marked.${newTier}`); // 1 Good, 2 Warning, 3 Dangerous, 0 none
      // Update local state
      setAreaMods(prev =>
        prev.map(m => m.stat_id === statId ? { ...m, tier: newTier } : m)
      );

      // Sync: reload item mod tiers so the item list reflects the new tier
      const item = parsedItem();
      if (item && (item.flag.waystones || item.flag.map)) {
        loadModTiers(item);
      }
    } catch (e) {
      console.error("Failed to save area mod tier:", e);
    }
  };

  // Additional stat filter actions
  const addAdditionalFilter = (result: FilterSearchResult, query?: string) => {
    if (additionalFilters.some(f => f.id === result.id)) return; // no duplicates
    setAdditionalFilters(additionalFilters.length, { id: result.id, text: result.text, category: result.category, enabled: true, min: null, max: null, ...(query ? { query } : {}) });
    setFiltersChanged(true);
  };

  /** Change an added stat to another in its place (its text clicked, as on the
   *  trade site). Its min / max go: they were for the old stat. When the new
   *  stat is already in the list, the old row just goes. */
  const replaceAdditionalFilter = (oldId: string, result: FilterSearchResult, query: string) => {
    const idx = additionalFilters.findIndex(f => f.id === oldId);
    if (idx === -1) return;
    if (additionalFilters.some(f => f.id === result.id)) {
      removeAdditionalFilter(oldId);
      return;
    }
    const old = additionalFilters[idx];
    setAdditionalFilters(idx, reconcile({
      id: result.id, text: result.text, category: result.category, enabled: old.enabled,
      min: null, max: null, ...(query ? { query } : {}),
    }));
    setFiltersChanged(true);
  };

  const removeAdditionalFilter = (id: string) => {
    setAdditionalFilters(reconcile(additionalFilters.filter(f => f.id !== id)));
    setFiltersChanged(true);
  };

  const toggleAdditionalFilter = (id: string) => {
    const idx = additionalFilters.findIndex(f => f.id === id);
    if (idx !== -1) setAdditionalFilters(idx, 'enabled', (v: boolean) => !v);
    setFiltersChanged(true);
  };

  const toggleAllAdditionalFilters = () => {
    const allEnabled = additionalFilters.every(f => f.enabled);
    for (let i = 0; i < additionalFilters.length; i++) {
      setAdditionalFilters(i, 'enabled', !allEnabled);
    }
    setFiltersChanged(true);
  };

  const updateAdditionalFilterMin = (id: string, value: string) => {
    const num = value === '' ? null : Number(value);
    const idx = additionalFilters.findIndex(f => f.id === id);
    if (idx !== -1) setAdditionalFilters(idx, 'min', num);
    setFiltersChanged(true);
  };

  const updateAdditionalFilterMax = (id: string, value: string) => {
    const num = value === '' ? null : Number(value);
    const idx = additionalFilters.findIndex(f => f.id === id);
    if (idx !== -1) setAdditionalFilters(idx, 'max', num);
    setFiltersChanged(true);
  };

  const searchFilters = async (query: string): Promise<FilterSearchResult[]> => {
    try {
      return await invoke<FilterSearchResult[]>("search_filters", {
        query,
        isPoe2: activeIsPoe2(),
      });
    } catch {
      return [];
    }
  };

  // Armour/weapon (equipment_filters) stats — only meaningful within an item category
  const EQUIPMENT_STAT_FIELDS: ReadonlySet<keyof StatFilters> = new Set<keyof StatFilters>([
    'armour', 'energy_shield', 'evasion', 'ward', 'spirit', 'block',
    'physical_dps', 'elemental_dps', 'total_dps', 'crit_chance', 'attack_speed', 'sockets',
  ]);

  // Stat filter actions
  const toggleStatFilter = (field: keyof StatFilters) => {
    const enabling = !statFilters()[field].enabled;
    setStatFilters(prev => ({
      ...prev,
      [field]: { ...prev[field], enabled: !prev[field].enabled },
    }));
    // Enabling an armour/weapon stat with no category set: add the item's category.
    // "ES >= 232" otherwise matches every item type, and the PoE2 trade site doesn't
    // display equipment filters on a loaded search without a category. Visible in the
    // Category chip, so the user can still clear it.
    if (enabling && EQUIPMENT_STAT_FIELDS.has(field) && !searchToggles().category_value) {
      const item = parsedItem();
      const category = item ? mapItemClassToCategory(item.item_class, item.is_poe2) : "";
      if (category) {
        setSearchToggles(prev => ({ ...prev, category_value: category }));
      }
    }
    setFiltersChanged(true);
  };

  const updateStatMin = (field: keyof StatFilters, value: string) => {
    const numValue = value === '' ? null : parseFloat(value);
    if (numValue === null || !isNaN(numValue)) {
      setStatFilters(prev => ({
        ...prev,
        [field]: { ...prev[field], min: numValue },
      }));
      setFiltersChanged(true);
    }
  };

  const updateStatMax = (field: keyof StatFilters, value: string) => {
    const numValue = value === '' ? null : parseFloat(value);
    if (numValue === null || !isNaN(numValue)) {
      setStatFilters(prev => ({
        ...prev,
        [field]: { ...prev[field], max: numValue },
      }));
      setFiltersChanged(true);
    }
  };

  // Category / base type / rarity handlers
  const handleSetCategory = (value: string) => {
    setSearchToggles(prev => ({ ...prev, category_value: value, base_type_value: "" }));
    setFilterSelections(s => ({ ...s, name: null })); // a picked unique belongs to the old category
    setFiltersChanged(true);
  };
  /** "Search Items": unique → name + base; base → base only; null → clear both */
  const handleSelectItem = (r: ItemSearchResult | null) => {
    setSearchToggles(prev => ({ ...prev, base_type_value: r?.type ?? "" }));
    setFilterSelections(s => ({ ...s, name: r?.name ?? null }));
    setFiltersChanged(true);
  };
  const handleCycleRarity = (direction: 1 | -1) => {
    const seq = ["any", "normal", "magic", "rare", "unique", "uniquefoil", "nonunique"] as const;
    const cur = searchToggles().rarity_value;
    const idx = seq.indexOf(cur as typeof seq[number]);
    const next = seq[(idx + direction + seq.length) % seq.length];
    setSearchToggles(prev => ({ ...prev, rarity_value: next }));
    setFiltersChanged(true);
  };
  const handleSearchItems = async (query: string, categoryFilter: string): Promise<ItemSearchResult[]> => {
    try {
      const results = await invoke<ItemSearchResult[]>("search_items", {
        query,
        categoryFilter,
        isPoe2: activeIsPoe2(),
      });
      return results;
    } catch (e) {
      console.error("[handleSearchItems] invoke failed:", e);
      return [];
    }
  };

  // Tri-state cycle for misc filters: "any" → "true" → "false" → "any"
  const cycleFilterState = (field: string) => {
    setSearchToggles(prev => {
      const current = (prev as unknown as Record<string, string>)[field] ?? "any";
      const next = current === "any" ? "true" : current === "true" ? "false" : "any";
      return { ...prev, [field]: next };
    });
    setFiltersChanged(true);
  };

  // Set a tri-state toggle directly (filter dropdowns): "any" | "true" | "false"
  const setFilterState = (field: string, value: string) => {
    setSearchToggles(prev => ({ ...prev, [field]: value }));
    setFiltersChanged(true);
  };
  const handleSetRarity = (value: string) => {
    setSearchToggles(prev => ({ ...prev, rarity_value: value || "any" }));
    setFiltersChanged(true);
  };

  // Binary toggle for imbued gem built-in support: "any" ↔ support name
  const toggleImbuedSupport = () => {
    const item = parsedItem();
    if (!item?.built_in_support) return;
    setSearchToggles(prev => ({
      ...prev,
      built_in_support: prev.built_in_support === "any" ? item.built_in_support ?? "any" : "any",
    }));
    setFiltersChanged(true);
  };

  /** Arguments of search_trade / build_trade_query for the current editor state. */
  const searchArgs = () => {
    const item = parsedItem();
    const sf = statFilters();
    const isPoe2 = activeIsPoe2();
    const league = formatLeagueForApi();
    const enabledModIndices = Array.from(enabledMods()).sort((a, b) => a - b);
    const adjustmentsArray = modAdjustmentsForSend();
    const hasStatFilters = Object.values(sf).some(f => f.enabled);
    const enabledAdditionalMapped = [
      ...additionalFilters.filter(f => f.enabled).map(f => ({ id: f.id, min: f.min, max: f.max, option: f.option ?? null })),
      ...buildPseudoFilters(),
    ];
    const fracturedOverrides = Array.from(fracturedAsExplicit()).sort((a, b) => a - b);
    return {
      item: item ?? null,
      isPoe2,
      league,
      enabledModIndices,
      modAdjustments: adjustmentsArray,
      additionalFilters: enabledAdditionalMapped.length > 0 ? enabledAdditionalMapped : null,
      statFilters: hasStatFilters ? typedStatFiltersForSend(sf, isPoe2) : null,
      searchToggles: searchTogglesForSend(),
      fracturedAsExplicitIndices: fracturedOverrides.length > 0 ? fracturedOverrides : null,
      filterSelections: toApiSelections(filterSelections()),
      statGroups: toApiStatGroups(statGroups()),
      mainStatGroup: toApiMainGroup(mainStatGroup()),
      compareModIndices: compareModIndicesForSend(),
    };
  };

  /** Clear the previous search's results before a new search starts. */
  const resetResultsForSearch = () => {
    setResultSort(PRICE_SORT);
    setIsSearching(true);
    setSearchError(null);
    setTradeResults([]);
    setTotalResults(0);
    // First search of the session: check the trade-site login in parallel with
    // the search, so "Purchase now" is ready when the results appear
    if (isTradeAuthed() === null) triggerAuthCheck();
    // Reset pagination state
    setAllResultIds([]);
    setLoadedCount(0);
    setSearchInfo(null);
    // Reset results interaction state
    setExpandedResultId(null);
    setStarredItems(new Map());

  };

  /** Show a search's results: pagination info, first page, Results tab.
   *  Shared by handleSearch and saved searches. */
  const applySearchResult = async (searchResult: SearchResult, league: string, isPoe2: boolean, stale: () => boolean) => {
    setTotalResults(searchResult.total);
    setResultColumns(searchResult.columns ?? []);
    // Store search info and ALL result IDs for pagination
    setSearchInfo({
      queryId: searchResult.query_id,
      total: searchResult.total,
      tradeUrl: searchResult.trade_url,
      query: searchResult.query,
      searchedAt: searchResult.searched_at,
      freshAfter: searchResult.fresh_after,
    });
    setAllResultIds(searchResult.result_ids);
    setHasSearched(true);
    setHasSearchedResults(true);
    setFiltersChanged(false);
    setTradeUrl(searchResult.trade_url);

    // Fetch first batch of results (10 items)
    if (searchResult.result_ids.length > 0) {
      const firstBatch = searchResult.result_ids.slice(0, 10);
      const results = await invoke<TradeResultItem[]>("fetch_results", {
        queryId: searchResult.query_id,
        resultIds: firstBatch,
        league,
        isPoe2,
      });
      if (stale()) return;
      setTradeResults(results);
      setLoadedCount(results.length);
    }

    // Auto-switch to results tab after successful search
    setActiveTradeTab('results');

    // Trigger auth check in background (for Purchase Now button)
    triggerAuthCheck();
  };

  /** A result column header (or Price, null) was clicked: re-run the shown
   *  search sorted by it (1 search), so the order covers every listing, not just
   *  the loaded page. The current results stay until the new page arrives. */
  const sortResults = async (col: ResultColumn | null) => {
    const next = nextSort(resultSort(), col);
    await runSort(next);
  };

  const runSort = async (next: ResultSort) => {
    if (sortingKey() || !searchInfo()) return;
    const gen = tradeGen;
    const stale = () => gen !== tradeGen;
    const isPoe2 = activeIsPoe2();
    setSortingKey(next.key);
    setSearchError(null);
    try {
      const league = formatLeagueForApi();
      // Columns found on the listings (a unique's rolls) aren't in the search:
      // they go in first, as a count group with min 0 (it doesn't narrow)
      const compareIds = shownColumns().filter((c) => c.fromListings).map((c) => c.id);
      const res = await invoke<SearchResult>("resort_last_search", {
        sortKey: next.key, direction: next.dir, isPoe2, league,
        compareIds: compareIds.length > 0 ? compareIds : null,
      });
      if (stale()) return;
      setExpandedResultId(null);
      setResultSort(next);
      await applySearchResult(res, league, isPoe2, stale);
    } catch (e) {
      console.error("Sorting the results failed:", e);
      if (!stale()) {
        const queued = resumeAfterCheck(e, () => { if (!stale()) void runSort(next); });
        if (!queued) showToast({ title: "Couldn't sort the results", message: String(e), type: "error" });
      }
    } finally {
      setSortingKey(null);
    }
  };

  // ---- Saved searches (stored as GGG queries; see utils/savedSearches.ts) ----
  const [savedSearches, setSavedSearches] = createSignal<SavedSearch[]>([]);
  /** The saved search loaded in the editor (Save offers to update it) */
  const [editingSaved, setEditingSaved] = createSignal<{ id: string; name: string; group: string } | null>(null);
  /** Group last saved into: the default for the next save (session) */
  const [lastSaveGroup, setLastSaveGroup] = createSignal("");
  const savedSearchGroups = () =>
    [...new Set(savedSearches().map(s => s.group).filter(g => g))].sort((a, b) => a.localeCompare(b, undefined, { sensitivity: "base" }));
  /** The user's order of the groups (dragged in the Saved view) */
  const [savedGroupOrder, setSavedGroupOrder] = createSignal<string[]>([]);
  const loadSavedSearches = async () => {
    try {
      const [list, order] = await Promise.all([
        invoke<SavedSearch[]>("list_saved_searches"),
        invoke<string[]>("get_saved_search_group_order"),
      ]);
      setSavedSearches(list);
      setSavedGroupOrder(order);
    } catch (e) {
      console.error("Failed to load saved searches:", e);
    }
  };
  /** Store a new order of the groups (shown at once; the stored one replaces it) */
  const reorderSavedSearchGroups = async (order: string[]) => {
    setSavedGroupOrder(order);
    try {
      const stored = await invoke<string[]>("set_saved_search_group_order", { order });
      // Only when the backend changed it: an equal new list would redraw the groups mid-slide
      if (stored.length !== order.length || stored.some((g, i) => g !== order[i])) setSavedGroupOrder(stored);
    } catch (e) {
      showToast({ title: "Group order not saved", message: String(e), type: "error" });
      await loadSavedSearches();
    }
  };
  /** A listing price in the game's base unit (PoE2: exalted, PoE1: chaos) from the
   *  live currency rates, for comparing listings priced in different currencies.
   *  null when the price already is in the base unit or a rate is missing. */
  const priceInBase = (amount: number, currency: string): { value: number; unit: string } | null => {
    const isPoe2 = activeIsPoe2();
    const baseName = isPoe2 ? "Exalted Orb" : "Chaos Orb";
    const name = CURRENCY_NAMES[currency.toLowerCase()];
    if (!name || name === baseName) return null;
    const chaosValue = (n: string) =>
      n === "Chaos Orb" ? 1 : pricingStore.items.find(i => i.name === n)?.chaos_value ?? 0;
    const c = chaosValue(name);
    const b = chaosValue(baseName);
    if (!(c > 0 && b > 0)) return null;
    return { value: (amount * c) / b, unit: isPoe2 ? "ex" : "c" };
  };

  // ---- Live search -------------------------------------------------------
  const [isStartingLive, setIsStartingLive] = createSignal(false);
  /** The live search whose filters are in the editor (Edit in the Live tab) */
  const [editingLive, setEditingLive] = createSignal<LiveSearchInfo | null>(null);

  /** Edit: load a live search's filters into the Trade editor; "Update live
   *  search" there applies them to it */
  /** A live listing's funnel: its mods (and item states) into the live search's
   *  own filters, to narrow it (user, Dec 11 2026): the live search is loaded
   *  into the Trade filters as Edit does, unless it's already there (then its
   *  edits so far are kept), then the listing's mods are added. "Update live
   *  search" in the tab bar applies the narrower search to the running one. */
  const addLiveListingModsToFilters = async (result: TradeResultItem, s: LiveSearchInfo) => {
    if (editingLive()?.id !== s.id) await editLiveSearch(s);
    if (editingLive()?.id !== s.id) return; // loading it failed (already said)
    setCurrentView('trade');
    await addListingModsToFilters(result);
  };

  const editLiveSearch = async (s: LiveSearchInfo) => {
    try {
      const st = await loadQueryIntoEditor({ query: s.query as Record<string, unknown>, is_poe2: s.is_poe2 });
      setEditingLive(s);
      setCurrentView('trade');
      setActiveTradeTab('filters');
      if (st.unmapped.length > 0) {
        showToast({
          title: "Some parts can't be edited",
          message: `${st.unmapped.join(", ")}: updating the live search drops them.`,
          type: "warning",
        });
      }
    } catch (e) {
      showToast({ title: "Couldn't load the live search", message: String(e), type: "error" });
    }
  };

  /** Start a live search and show the Live tab (also checks the trade login,
   *  which the live search and its Purchase buttons need). */
  const beginLive = async (args: Parameters<typeof startLiveSearch>[0]) => {
    if (isStartingLive()) return;
    setIsStartingLive(true);
    try {
      if (isTradeAuthed() !== true) void triggerAuthCheck();
      await startLiveSearch(args);
      noteGuideEvent("live.started");
      setCurrentView('live');
    } catch (e) {
      // Cloudflare check: started (and shown) as soon as it's passed
      if (!resumeAfterCheck(e, () => void beginLive(args))) {
        showToast({ title: "Couldn't start the live search", message: String(e), type: "error" });
      }
    } finally {
      setIsStartingLive(false);
    }
  };

  /** Live search with the Trade tab's current filters (exactly what Search would send) */
  const goLiveWithCurrentSearch = async () => {
    const live = editingLive();
    if (live) return applyLiveEdit(live);
    try {
      const args = searchArgs();
      const query = await invoke<unknown>("build_trade_query", args);
      const ed = editingSaved();
      // Named after what the query really searches (the item's base type is
      // only in it when "Base type" is on), unless it's a saved search
      const name = ed?.name ?? queryTitle(query, args.isPoe2) ?? defaultSaveName();
      await beginLive({ name, query, isPoe2: args.isPoe2, league: args.league, savedSearchId: ed?.id ?? null });
    } catch (e) {
      showToast({ title: "Couldn't start the live search", message: String(e), type: "error" });
    }
  };

  /** Update live search: the edited filters replace the live search's query */
  const applyLiveEdit = async (live: LiveSearchInfo) => {
    if (isStartingLive()) return;
    setIsStartingLive(true);
    try {
      const args = searchArgs();
      const query = await invoke<unknown>("build_trade_query", args);
      // A saved search keeps its name; otherwise it's named after the new query
      const name = live.saved_search_id ? live.name : queryTitle(query, args.isPoe2) ?? live.name;
      await updateLiveSearch(live, name, query);
      setEditingLive(null);
      setCurrentView('live');
    } catch (e) {
      if (!resumeAfterCheck(e, () => void applyLiveEdit(live))) {
        showToast({ title: "Couldn't update the live search", message: String(e), type: "error" });
      }
    } finally {
      setIsStartingLive(false);
    }
  };

  /** Live search for a saved search, in the selected league of its game */
  const goLiveWithSavedSearch = async (s: SavedSearch) => {
    try {
      let league: string;
      if (s.is_poe2 === activeIsPoe2()) {
        league = formatLeagueForApi();
      } else {
        const name = (await invoke<string | null>("get_selected_league", { isPoe2: s.is_poe2 })) || "Standard";
        league = s.is_poe2 ? `poe2/${name}` : name;
      }
      await beginLive({ name: s.name, query: s.query, isPoe2: s.is_poe2, league, savedSearchId: s.id });
    } catch (e) {
      showToast({ title: "Couldn't start the live search", message: String(e), type: "error" });
    }
  };

  // The Live tab on screen clears its unseen badge; its Purchase buttons need the login status
  createEffect(() => {
    const visible = currentView() === 'live' && !showSettings();
    setLiveViewVisible(visible);
    if (visible && isTradeAuthed() === null) void triggerAuthCheck();
  });

  const defaultSaveName = () => {
    const item = parsedItem();
    // A rare's name is random: name searches after the base type ("Breach Ring");
    // only uniques are named after the item
    const itemName = item
      ? (item.rarity?.toLowerCase() === "unique" ? item.name || item.type_line : item.type_line || item.name)
      : "";
    return itemName || filterSelections().name || searchToggles().base_type_value || "Search";
  };

  /** Save the editor's search (exactly what Search would send). Returns an error or null. */
  const saveCurrentSearch = async (name: string, group: string, asNew: boolean): Promise<string | null> => {
    try {
      const args = searchArgs();
      const query = await invoke<Record<string, unknown>>("build_trade_query", args);
      const editing = editingSaved();
      const saved = await invoke<SavedSearch>("save_search", {
        search: {
          id: asNew || !editing ? "" : editing.id,
          name,
          group,
          is_poe2: args.isPoe2,
          league: selectedLeague(),
          query,
          created_at: 0,
          updated_at: 0,
        },
      });
      setEditingSaved({ id: saved.id, name: saved.name, group: saved.group });
      setEditDirty(false);
      setLastSaveGroup(saved.group);
      await loadSavedSearches();
      noteGuideEvent("trade.saved");
      showToast({ title: "Search saved", message: saved.group ? `${saved.group} › ${saved.name}` : saved.name, type: "success", duration: 2500 });
      return null;
    } catch (e) {
      return String(e);
    }
  };

  /** Load a stored query into the Trade editor (manual mode, no item). */
  const loadQueryIntoEditor = async (s: { query: Record<string, unknown>; is_poe2: boolean }) => {
    if (currentGameIsPoe2() !== s.is_poe2) await loadLeagues(s.is_poe2, true);
    handleClear();
    let texts = new Map<string, FilterSearchResult>();
    const ids = queryStatIds(s.query);
    if (ids.length > 0) {
      try {
        const r = await invoke<FilterSearchResult[]>("get_stat_texts", { ids, isPoe2: s.is_poe2 });
        texts = new Map(r.map(x => [x.id, x]));
      } catch (e) {
        console.error("Failed to look up stat texts:", e);
      }
    }
    const st = queryToEditorState(s.query, s.is_poe2, texts);
    setSearchToggles(prev => ({ ...prev, ...st.toggles, base_type_value: st.baseType }));
    setInfluenceOff(false);
    setStatFilters(prev => {
      const next = { ...prev };
      for (const [k, v] of Object.entries(st.stats)) if (v) next[k as keyof StatFilters] = v;
      return next;
    });
    setFilterSelections(prev => ({ status: st.status ?? prev.status, name: st.name, groups: st.selections }));
    setAdditionalFilters(reconcile(st.additional));
    setStatGroups(st.groups);
    setMainStatGroup(st.mainGroup);
    setFiltersChanged(false);
    setEditDirty(false);
    return st;
  };

  const editSavedSearch = async (s: SavedSearch) => {
    const st = await loadQueryIntoEditor(s);
    setEditingSaved({ id: s.id, name: s.name, group: s.group });
    setCurrentView('trade');
    setActiveTradeTab('filters');
    if (st.unmapped.length > 0) {
      showToast({
        title: "Some parts can't be edited",
        message: `${st.unmapped.join(", ")}: Run keeps them, saving changes drops them.`,
        type: "warning",
      });
    }
  };

  /** Run a saved search exactly as stored (its filters are shown in the editor too). */
  const runSavedSearch = async (s: SavedSearch) => {
    noteGuideEvent("saved.run");
    await loadQueryIntoEditor(s);
    setEditingSaved({ id: s.id, name: s.name, group: s.group });
    setCurrentView('trade');
    const gen = tradeGen;
    const seq = ++searchSeq;
    const stale = () => gen !== tradeGen;
    resetResultsForSearch();
    try {
      const league = formatLeagueForApi();
      const res = await invoke<SearchResult>("search_trade_query", { query: s.query, isPoe2: s.is_poe2, league });
      if (stale()) return;
      await applySearchResult(res, league, s.is_poe2, stale);
    } catch (e) {
      console.error("Saved search failed:", e);
      if (!stale()) {
        const queued = resumeAfterCheck(e, () => { if (!stale()) void runSavedSearch(s); });
        setSearchError(queued ? "Waiting for the pathofexile.com browser check (see the banner); the search runs once it is passed." : String(e));
      }
    } finally {
      if (seq === searchSeq) setIsSearching(false);
    }
  };

  const renameSavedSearch = async (s: SavedSearch, name: string) => {
    const n = name.trim();
    if (!n || n === s.name) return;
    try {
      await invoke("save_search", { search: { ...s, name: n } });
      if (editingSaved()?.id === s.id) setEditingSaved({ id: s.id, name: n, group: s.group });
      await loadSavedSearches();
    } catch (e) {
      showToast({ title: "Rename failed", message: String(e), type: "error" });
    }
  };

  const moveSavedSearch = async (s: SavedSearch, group: string) => {
    try {
      const saved = await invoke<SavedSearch>("save_search", { search: { ...s, group } });
      if (editingSaved()?.id === s.id) setEditingSaved({ id: s.id, name: s.name, group: saved.group });
      await loadSavedSearches();
    } catch (e) {
      showToast({ title: "Move failed", message: String(e), type: "error" });
    }
  };

  const renameSavedSearchGroup = async (from: string, to: string) => {
    try {
      await invoke("rename_saved_search_group", { from, to });
      const ed = editingSaved();
      if (ed && ed.group.toLowerCase() === from.toLowerCase()) setEditingSaved({ ...ed, group: to });
      if (lastSaveGroup().toLowerCase() === from.toLowerCase()) setLastSaveGroup(to);
      await loadSavedSearches();
    } catch (e) {
      showToast({ title: "Group change failed", message: String(e), type: "error" });
    }
  };

  const duplicateSavedSearch = async (s: SavedSearch) => {
    try {
      await invoke("save_search", { search: { ...s, id: "", name: `${s.name} (copy)`.slice(0, 100) } });
      await loadSavedSearches();
    } catch (e) {
      showToast({ title: "Duplicate failed", message: String(e), type: "error" });
    }
  };

  const deleteSavedSearch = async (s: SavedSearch) => {
    try {
      await invoke("delete_saved_search", { id: s.id });
      if (editingSaved()?.id === s.id) setEditingSaved(null);
      await loadSavedSearches();
    } catch (e) {
      showToast({ title: "Delete failed", message: String(e), type: "error" });
    }
  };

  /** Import a trade-site link as a saved search. Returns an error or null. */
  const importSavedSearch = async (url: string): Promise<string | null> => {
    try {
      const d = await invoke<DecodedTradeUrl>("decode_trade_url", { url });
      const q = d.query;
      const name = (typeof q.name === "string" && q.name)
        || (typeof q.type === "string" && q.type)
        || `Imported search (${d.is_poe2 ? "PoE2" : "PoE1"})`;
      const saved = await invoke<SavedSearch>("save_search", {
        search: { id: "", name, group: "", is_poe2: d.is_poe2, league: d.league, query: q, created_at: 0, updated_at: 0 },
      });
      await loadSavedSearches();
      showToast({ title: "Search imported", message: saved.name, type: "success", duration: 2500 });
      return null;
    } catch (e) {
      return String(e);
    }
  };

  // Search trade (without opening browser)
  /** Run the editor's search and show the results. `quick`: a quick price
   *  check (Ctrl+Shift+D), which may reuse an identical search from the last
   *  few minutes. Resolves to the number of listings found, or null when the
   *  search failed, was superseded or didn't run. */
  const handleSearch = async (opts?: { quick?: boolean; fromHotkey?: boolean }): Promise<number | null> => {
    const item = parsedItem();
    const sf = statFilters();
    const enabledAdditional = additionalFilters.filter(f => f.enabled);

    // Allow search when: item is loaded, tradeView activated, OR additional filters exist, OR stat filters are enabled
    if (!item && !tradeViewActivated() && enabledAdditional.length === 0 && !Object.values(sf).some(f => f.enabled)) return null;

    // Captured so a response that lands after a new lookup / league change is dropped
    const gen = tradeGen;
    const seq = ++searchSeq;
    const stale = () => gen !== tradeGen;

    resetResultsForSearch();

    try {
      const args = searchArgs();
      const searchResult = await invoke<SearchResult>("search_trade", {
        ...args,
        ticket: tradeTicket,
        reuseRecent: opts?.quick === true,
        // A quick check: repeats of one search wait longer each time (a click
        // on Search / Search again may repeat every 30 s)
        fromHotkey: opts?.fromHotkey === true,
      });
      // The search may have waited minutes in the rate limiter: if the user looked
      // up another item / changed league meanwhile, drop it (no tab auto-switch).
      if (stale()) return null;
      await applySearchResult(searchResult, args.league, args.isPoe2, stale);
      return stale() ? null : searchResult.total;
    } catch (e) {
      console.error("Trade search failed:", e);
      if (!stale()) {
        const queued = resumeAfterCheck(e, () => { if (!stale()) void handleSearch(opts); });
        setSearchError(queued ? "Waiting for the pathofexile.com browser check (see the banner); the search runs once it is passed." : String(e));
      }
      return null;
    } finally {
      if (seq === searchSeq) setIsSearching(false);
    }
  };

  // Clear all filter state for a fresh manual search
  const handleClear = () => {
    // Supersede any in-flight lookup and drop pending trade responses
    itemGen++;
    invalidateTradeRequests();
    setParsedItem(null);
    setTradeViewActivated(true);
    setAdditionalFilters(reconcile([]));
    setStatFilters(createDefaultStatFilters());
    setPseudoFilters(emptyPseudoFilters());
    setSearchToggles({ ...defaultTriStateToggles });
    setInfluenceOff(false);
    resetFilterSelections(null);
    setStatGroups([]);
    setMainStatGroup(defaultMainGroup());
    setEditingSaved(null);
    setEditingLive(null);
    setEnabledMods(new Set<number>());
    setModAdjustments(new Map());
    setComparedMods(new Set<number>());
    setFracturedAsExplicit(new Set<number>());
    setTradeResults([]);
    setTotalResults(0);
    setAllResultIds([]);
    setLoadedCount(0);
    setHasSearched(false);
    setHasSearchedResults(false);
    setFiltersChanged(false);
    setSearchInfo(null);
    setSearchError(null);
    setTradeUrl(null);
    setItemParseKey(k => k + 1);
  };

  /** The empty Trade view's "New search": the editor, blank, on its Filters
   *  tab, for a search built by hand without an item (outside the game). */
  const startNewSearch = () => {
    handleClear();
    setActiveTradeTab('filters');
  };

  /** A currency price check: select it and narrow the table to its category
   *  (Essences, Runes, …), so it's compared with its peers and the table stays
   *  small. Before prices have loaded, the category is applied when they arrive. */
  /**
   * A lookup that belongs in the Currency view: the parser's currency /
   * divination card flags, or (Dec 5 2026, user: "verify no other currency
   * items run into the lineage gem issue") an item poe.ninja prices on its
   * EXCHANGE for this game (`details_id`: not its item lists, which are gear
   * like PoE1 corpses and maps), by its exact name. Whatever its Item Class
   * or Rarity line says, so a class the parser doesn't know (PoE2 Reliquary /
   * Pinnacle Keys, Breachstones, Wombgifts; whatever a new league adds) still
   * gets its price. Never gear, maps, waystones, tablets or temples: those are
   * valued by their mods.
   */
  const isCurrencyLookup = (item: ItemData): boolean => {
    const f = item.flag;
    if (f.temple || f.map || f.waystones || f.tablet) return false;
    if (f.currency || f.divination_card) return true;
    // A rare / magic item's name is random or its base (a logbook rolls
    // mods); a unique may match (PoE2's named Reliquary Keys), and no unique
    // gear shares a name with an exchange item
    if (f.rare || f.magic) return false;
    if (pricingStore.isPoe2 == null || pricingStore.isPoe2 !== item.is_poe2) return false;
    const name = (item.type_line || item.name || "").toLowerCase();
    return !!name && pricingStore.items.some((p) => p.details_id && p.name.toLowerCase() === name);
  };

  const focusCurrency = (name: string) => {
    const lower = name.toLowerCase();
    const found = pricingStore.items.find(i => i.name.toLowerCase() === lower);
    highlightCurrency(found ? found.name : name);
    if (found) {
      // A category of only unpriced rows isn't in the dropdown: show it under All
      setSelectedCategory(pricingStore.categories.includes(found.category) ? found.category : "All");
      pendingCurrencyFocus = null;
    } else {
      pendingCurrencyFocus = pricingStore.items.length === 0 ? name : null;
    }
    setCurrencyFocusSeq(n => n + 1);
  };

  /** Apply a pricing snapshot to the store */
  const applyPricingSnapshot = (snapshot: PricingSnapshot) => {
    void evaluateAlerts(snapshot, hourlyPriceHistory());
    setPricingStore(reconcile({
      items: snapshot.items,
      categories: snapshot.categories,
      highTierName: snapshot.high_tier_currency_name,
      errorMessage: snapshot.error_message,
      dataTimestamp: snapshot.data_timestamp,
      dataSource: snapshot.data_source,
      fetchTime: snapshot.fetch_time,
      isPoe2: snapshot.is_poe2 ?? (snapshot.high_tier_currency_name !== "Divine Orb"),
    }));
    captureHourlySnapshot(snapshot.items, snapshot.fetch_time);
    // A currency checked before prices had loaded: apply its category now
    if (pendingCurrencyFocus && highlightedCurrency() === pendingCurrencyFocus) {
      focusCurrency(pendingCurrencyFocus);
    }
  };

  // Fetch currency pricing from poe.ninja.
  // force=true is the manual refresh (clears the table and bypasses the cache).
  // Each fetch takes a new pricingGen; a response is dropped if a newer fetch or a
  // league/game change happened meanwhile (it would be for the wrong league/game).
  const loadPricing = async (force: boolean) => {
    const g = ++pricingGen;
    const stale = () => g !== pricingGen;
    if (force) setPricingStore('items', []); // Clear table so the loading spinner shows
    setIsPricingLoading(true);
    setPricingLoadingStatus(force ? "Refreshing currency data..." : "Loading currency data from poe.ninja...");
    const league = selectedLeague();
    const isPoe2 = currentGameIsPoe2();
    // Unique prices load alongside (startup, league / game change), so the first
    // unique price check doesn't wait for poe.ninja. Runs in the background.
    invoke("prefetch_unique_prices", { league, isPoe2 }).catch(() => {});
    try {
      const snapshot = await invoke<PricingSnapshot>("fetch_currency_pricing", force
        ? { league, isPoe2, force: true }
        : { league, isPoe2 });
      if (stale()) return;
      applyPricingSnapshot(snapshot);
      // Update converter "to" currency based on game
      setConverterTo(isPoe2 ? "Exalted Orb" : "Divine Orb");
    } catch (e) {
      console.error(force ? "Failed to refresh pricing:" : "Failed to fetch pricing:", e);
      if (stale()) return;
      setPricingStore('errorMessage', String(e));
    } finally {
      if (!stale()) setIsPricingLoading(false);
    }
  };

  const fetchPricing = () => loadPricing(false);

  // Manual refresh — clears cache and fetches fresh data from poe.ninja
  const refreshPricing = () => loadPricing(true);

  // Currency converter
  const handleConvert = async () => {
    // Drop the result if the league/game changed while converting
    const league = selectedLeague();
    const isPoe2 = currentGameIsPoe2();
    const stale = () => league !== selectedLeague() || isPoe2 !== currentGameIsPoe2();
    try {
      const result = await invoke<number | null>("convert_currency", {
        fromCurrency: converterFrom(),
        toCurrency: converterTo(),
        amount: converterAmount(),
        league,
        isPoe2,
      });
      if (stale()) return;
      setConverterResult(result);
    } catch (e) {
      console.error("Currency conversion failed:", e);
      if (stale()) return;
      setConverterResult(null);
    }
  };

  // Swap converter currencies
  const swapConverterCurrencies = () => {
    const from = converterFrom();
    const to = converterTo();
    setConverterFrom(to);
    setConverterTo(from);
  };

  // Auto-convert whenever converter inputs change (skip initial run to avoid
  // triggering a poe.ninja pricing fetch on startup before the user interacts)
  let converterInitialized = false;
  createEffect(() => {
    const amount = converterAmount();
    const from = converterFrom();
    const to = converterTo();
    if (!converterInitialized) {
      converterInitialized = true;
      return;
    }
    if (amount > 0 && from && to && from !== to) {
      untrack(() => handleConvert()); // untrack to avoid re-firing on league/game changes
    }
  });

  const toggleCurrencyFavorite = async (name: string) => {
    try {
      const updated = await invoke<string[]>("toggle_currency_favorite", {
        name,
        isPoe2: currentGameIsPoe2(),
      });
      setCurrencyFavorites(new Set(updated));
    } catch (e) {
      console.error("Failed to toggle currency favorite:", e);
    }
  };

  // Navigation
  const handleNavChange = (view: ViewType) => {
    if (view === 'settings') {
      setShowSettings(true);
    } else {
      // The rail stays visible in Settings: picking a view leaves Settings
      setShowSettings(false);
      setMapCheckMode(false);
      setCurrentView(view);
    }
  };

  // Results interaction handlers
  const toggleStarItem = (id: string) => {
    setStarredItems(prev => {
      const next = new Map(prev);
      if (next.has(id)) {
        next.delete(id);
      } else {
        if (next.size >= 5) return prev; // Max 5 starred items
        const item = tradeResults().find(r => r.id === id);
        if (item) next.set(id, item);
      }
      return next;
    });
  };

  const clearStarredItems = () => {
    setStarredItems(new Map());
  };

  const toggleExpandResult = (id: string) => {
    setExpandedResultId(prev => prev === id ? null : id);
  };

  // ---- Guided tours (Help → Guides; utils/guides.ts, src/guides) ----------
  // What the guides may ask of the app. Registered before onMount, which can
  // start Getting Started.
  registerGuideHost({
    isPoe2: () => currentGameIsPoe2(),
    setGame: (isPoe2) => loadLeagues(isPoe2, true),
    openView: (view) => {
      setShowSettings(false);
      setMapCheckMode(false);
      setCurrentView(view);
    },
    openSettings: (section) => {
      // Cleared first: SettingsPanel only follows a change, and the user may
      // have moved to another section since the guide last opened this one
      setSettingsSection(undefined);
      setSettingsSection(section);
      setShowSettings(true);
    },
    openTradeFilters: () => {
      setShowSettings(false);
      setMapCheckMode(false);
      setCurrentView('trade');
      setActiveTradeTab('filters');
    },
    itemKind: () => {
      const item = parsedItem();
      if (!item) return "none";
      if (mapCheckMode()) return "map";
      if (isCurrencyLookup(item)) return "currency";
      return "trade";
    },
    isExampleItem: () => exampleItem(),
    loadExampleItem: async () => {
      try {
        const payload = await invoke<ItemCopiedPayload>("get_example_item", { isPoe2: currentGameIsPoe2() });
        setExampleItem(true);
        await handleItemCopied(payload);
      } catch (e) {
        showToast({ title: "Couldn't load the example item", message: String(e), type: "error" });
      }
    },
    searchDone: () => hasSearched() && !isSearching(),
    resultCount: () => totalResults(),
    tradeAuthed: () => isTradeAuthed() === true,
    openTradeLogin,
    checkTradeAuth: () => void triggerAuthCheck(false),
    leagueName: () => leagues().find((l) => l.id === selectedLeague())?.text ?? selectedLeague(),
    leagues: () => leagues().map((l) => ({ id: l.id, text: l.text })),
    selectedLeague: () => selectedLeague(),
    setLeague: (id) => void handleLeagueChange(id),
    pinned: () => windowPinned(),
    setPinned: (pinned) => {
      if (pinned !== windowPinned()) void toggleWindowPinned();
    },
    textScale: () => textScalePct(),
    setTextScale: (percent) => {
      setTextScalePct(percent);
      document.documentElement.style.setProperty('--text-scale', String(percent / 100));
      invoke("set_text_scale", { scale: percent }).catch((e) => console.error("Failed to save text size:", e));
    },
    transparency: () => transparencyPct(),
    setTransparency: (percent) => {
      const v = clampTransparency(percent);
      setTransparencyPct(v);
      applyTransparency(v);
      invoke("set_ui_transparency", { transparency: v }).catch((e) => console.error("Failed to save transparency:", e));
    },
    itemName: () => {
      const item = parsedItem();
      if (!item) return "";
      const name = item.name?.trim() ?? "";
      const base = item.type_line?.trim() ?? "";
      return name && base && name !== base ? `${name}, ${base}` : name || base;
    },
    priceSummary: () => {
      if (!isCheapestFirst(resultSort())) return null;
      const base = activeIsPoe2() ? "exalted" : "chaos";
      const p = summarizePrices(tradeResults(), (amount, currency) =>
        currency === base ? amount : priceInBase(amount, currency)?.value ?? null);
      if (!p) return null;
      const fmt = (x: { amount: number; currency: string }) =>
        `${formatSummaryAmount(x.amount)} ${getCurrencyAbbrev(x.currency)}`;
      return { cheapest: fmt(p.cheapest), typical: p.typical ? fmt(p.typical) : null };
    },
    currentView: () => (showSettings() ? 'settings' : mapCheckMode() ? 'mods' : currentView()),
    tradeTab: () => activeTradeTab(),
    openTradeTab: (tab) => {
      setShowSettings(false);
      setMapCheckMode(false);
      setCurrentView('trade');
      setActiveTradeTab(tab);
    },
    starredCount: () => starredItems().size,
    savedCount: () => savedSearches().length,
    highlightedCurrency: () => highlightedCurrency(),
    openCurrency: (tab) => {
      setShowSettings(false);
      setMapCheckMode(false);
      setCurrentView('currency');
      requestCurrencyTab(tab ?? 'prices');
      // Steps point into the detail panel (chart, alert, watchlist): unfold it
      if (highlightedCurrency()) setCurrencyDetailOpen(true);
    },
    openMods: (section) => {
      setShowSettings(false);
      setCurrentView('mods');
      if (areaMods().length === 0) void loadAreaMods();
      if (section) requestModsSection(section);
    },
    areaMarks: () => {
      const c = { good: 0, warning: 0, dangerous: 0 };
      for (const m of areaMods()) {
        if (m.tier === 1) c.good++;
        else if (m.tier === 2) c.warning++;
        else if (m.tier === 3) c.dangerous++;
      }
      return c;
    },
    hasTablets: () => (tabletMods()?.mods.length ?? 0) > 0,
    tabletMarks: () => tabletMods()?.mods.filter((m) => m.marked).length ?? 0,
    checkedMapKind: () => {
      const item = parsedItem();
      if (!item) return null;
      if (item.flag.tablet) return 'tablet';
      return item.flag.map || item.flag.waystones ? 'map' : null;
    },
    theme: () => currentTheme(),
    setTheme: (id) => void chooseTheme(id, setCurrentTheme),
  });
  // Text size / transparency may have changed in Settings since startup: the
  // guides' choices show the saved values
  createEffect(on(() => activeGuide()?.index, (i) => {
    if (i == null) return;
    invoke<number>("get_text_scale").then(setTextScalePct).catch(() => {});
    invoke<number>("get_ui_transparency").then((t) => setTransparencyPct(clampTransparency(t))).catch(() => {});
  }));
  // Solid while a guide is open: its text and highlights must read over the game
  createEffect(() => setGuiding(guideActive()));
  // A docked guide bar changes the content height: keep the native webview aligned
  createEffect(on(guideDocked, () => {
    requestAnimationFrame(() => void resizeTradeWebview());
  }, { defer: true }));

  // Render
  return (
    <div class="app-shell">
      {/* Resize handles on every edge and corner. The window has no frame or
          shadow, and Windows' own sizing only worked from the top, so the backend
          follows the cursor itself (start_window_resize, Dec 3 2026). The top
          ones also override -webkit-app-region: drag on the window chrome. */}
      <Show when={!windowMaximized()}>
        <For each={RESIZE_HANDLES}>
          {(edge) => (
            <div
              class={`resize-handle resize-handle--${edge}`}
              aria-hidden="true"
              onMouseDown={(e) => {
                if (e.button !== 0) return;
                e.preventDefault(); // no text selection while dragging
                document.documentElement.dataset.resizing = edge;
                setResizing(true);
                invoke("start_window_resize", { edge }).catch((err) => {
                  delete document.documentElement.dataset.resizing;
                  setResizing(false);
                  console.error("Window resize failed:", err);
                });
              }}
            />
          )}
        </For>
      </Show>

      {/* Window Chrome */}
      <WindowChrome
        title="Agora"
        exchangeRate={exchangeRateText()}
        divineBreakdown={divineBreakdown()}
        exchangeRateTimestamp={pricingStore.fetchTime}
        isPricingLoading={isPricingLoading()}
        leagues={leagues()}
        selectedLeague={selectedLeague()}
        onLeagueChange={handleLeagueChange}
        onCloseClick={() => invoke("hide_window")}
        pinned={windowPinned()}
        onPinClick={toggleWindowPinned}
        maximized={windowMaximized()}
        onMaximizeClick={toggleWindowMaximized}
        onRatesPopup={setRatesPopupOpen}
        updateVersion={availableUpdate()?.version ?? null}
        onUpdateClick={openUpdates}
      />

      {/* Cloudflare browser check (see openCloudflareCheck) */}
      <Show when={cfState() === 'needed'}>
        <div class="cf-banner" role="alert">
          <span class="cf-banner__text">
            pathofexile.com wants a quick browser check before Agora can continue (Cloudflare, not GGG's rate limit).
            Trade requests are paused until it's done.
          </span>
          <button class="cf-banner__btn" onClick={openCloudflareCheck}>Open the check</button>
        </div>
      </Show>
      <Show when={cfState() === 'active' && cfJustPassed()}>
        <div class="cf-banner cf-banner--ok" role="status">
          <span class="cf-banner__text">
            Check passed. Agora sends trade requests through the browser view until Cloudflare stops checking.
          </span>
          <button class="cf-banner__btn" aria-label="Dismiss" onClick={() => setCfJustPassed(false)}>OK</button>
        </div>
      </Show>

      {/* Browser check for searches (see applySearchCheck) */}
      <Show when={searchCheckOpen()}>
        <SearchCheckDialog onClose={() => setSearchCheckOpen(false)} />
      </Show>
      <Show when={cfState() !== 'needed' && searchCheckBanner()}>
        <div class="cf-banner" role={searchCheck() === 'paused' ? "alert" : "status"}>
          <span class="cf-banner__text">
            {searchCheck() === 'paused'
              ? "Searches are paused, because Cloudflare blocks Agora after 30 unverified requests. Pass its browser check to carry on."
              : "Pass Cloudflare's browser check so Agora can search up to GGG's posted limits. Until then it stops at 28 requests in 15 minutes."}
          </span>
          <button class="cf-banner__btn" onClick={() => setSearchCheckOpen(true)}>Open the check</button>
          <Show when={searchCheck() === 'needed'}>
            <button class="cf-banner__btn cf-banner__btn--quiet" onClick={() => setSearchCheckLater(true)}>Later</button>
          </Show>
        </div>
      </Show>

      {/* Searches as the user's account, or signed out (see chooseSearchAccount) */}
      <Show when={searchAccountBanner()}>
        <div class="cf-banner cf-banner--ok" role="status">
          <span class="cf-banner__text">
            Search with your Path of Exile account? (Recommended)
            <InfoTip label="Search limits signed in and signed out" sections={SEARCH_ACCOUNT_TIP} />
          </span>
          <button class="cf-banner__btn" onClick={() => void chooseSearchAccount(true)}>Use my account</button>
          <button class="cf-banner__btn cf-banner__btn--quiet" onClick={() => void chooseSearchAccount(false)}>Search signed out</button>
        </div>
      </Show>

      {/* New leagues found at startup (see answerNewLeagues): pick one, or stay */}
      <Show when={newLeagues().length > 0}>
        <div class="cf-banner cf-banner--ok league-banner" role="status">
          <span class="cf-banner__text">
            {newLeagues().length === 1 ? "A new league is" : "New leagues are"} available for {currentGameIsPoe2() ? "PoE2" : "PoE1"}.
            Choose one to search and price in it.
          </span>
          <div class="league-banner__choices">
            <For each={newLeagues()}>
              {(l) => (
                <button type="button" class="cf-banner__btn" onClick={() => void answerNewLeagues(l.id)}>
                  {l.text}
                </button>
              )}
            </For>
            <button type="button" class="cf-banner__btn cf-banner__btn--quiet" onClick={() => void answerNewLeagues(null)}>
              Stay in {leagues().find((l) => l.id === selectedLeague())?.text ?? selectedLeague()}
            </button>
          </div>
        </div>
      </Show>

      {/* Main Content: the navigation rail is always visible (also in Settings) */}
        <div class="app-shell__main">
          {/* Navigation Rail */}
          <Navigation
            currentView={showSettings() ? 'settings' : currentView()}
            onViewChange={handleNavChange}
            disabledItems={new Set<ViewType>()}
            hiddenItems={hiddenNavItems()}
            counts={{ live: liveUnseen(), currency: unseenAlertCount() }}
          />

          {/* View Content */}
          <div class="app-shell__content">
            {/* Settings Panel: shown in the content area, next to the rail */}
            <Show when={showSettings()}>
              <SettingsPanel
                onClose={() => setShowSettings(false)}
                currentTheme={currentTheme()}
                onThemeChange={(id) => void chooseTheme(id, setCurrentTheme)}
                onDescriptiveAffixLabelsChange={setDescriptiveAffixLabels}
                initialSection={settingsSection()}
                onUpdateAvailableChange={setAvailableUpdate}
                onSearchDefaultsChange={applySearchDefaults}
                searchAccount={searchAccount()}
                onSearchAccountChange={(on) => void chooseSearchAccount(on)}
              />
            </Show>
            {/* Views stay mounted (hidden) while Settings is open, so they keep
                their state and scroll position */}
            <div class="app-shell__view" classList={{ 'app-shell__view--hidden': showSettings() }}>
              {/* Trade View */}
              <Show when={currentView() === 'trade' && !mapCheckMode()}>
                <TradeView
                  item={parsedItem()}
                  tradeViewActivated={tradeViewActivated()}
                  uniquePrice={uniquePrice()}
                  uniquePriceLoading={uniquePriceLoading()}
                  uniquePriceError={uniquePriceError()}
                  isPoe2={currentGameIsPoe2()}
                  onClear={handleClear}
                  onNewSearch={startNewSearch}
                  activeTab={activeTradeTab()}
                  onTabChange={handleTradeTabChange}
                  enabledMods={enabledMods()}
                  modAdjustments={modAdjustments()}
                  modTiers={modTiers()}
                  fracturedAsExplicit={fracturedAsExplicit()}
                  modSearchability={modSearchability()}
                  modValued={modValued()}
                  uniqueKindMods={uniqueKindMods()}
                  additionalFilters={additionalFilters}
                  additionalFilterResetKey={itemParseKey()}
                  onAddAdditionalFilter={addAdditionalFilter}
                  onRemoveAdditionalFilter={removeAdditionalFilter}
                  onReplaceAdditionalFilter={replaceAdditionalFilter}
                  onToggleAdditionalFilter={toggleAdditionalFilter}
                  onToggleAllAdditionalFilters={toggleAllAdditionalFilters}
                  onUpdateAdditionalMin={updateAdditionalFilterMin}
                  onUpdateAdditionalMax={updateAdditionalFilterMax}
                  onSearchFilters={searchFilters}
                  statFilters={statFilters()}
                  isSearching={isSearching()}
                  searchError={searchError()}
                  tradeResults={tradeResults()}
                  resultColumns={shownColumns()}
                  onShowResult={(id) => {
                    // Straight to the Search tab (no re-search), the listing
                    // expanded, then scrolled to the top once its details have rendered
                    setActiveTradeTab('results');
                    setExpandedResultId(id);
                    requestAnimationFrame(() => requestAnimationFrame(() => showResultCard(id, true)));
                  }}
                  resultSort={resultSort()}
                  onSortResults={sortResults}
                  sortingKey={sortingKey()}
                  totalResults={totalResults()}
                  onSetModsEnabled={setModsEnabled}
                  onToggleAllMods={toggleAllMods}
                  onUpdateAdjustment={updateModAdjustment}
                  onCycleTier={cycleTier}
                  onToggleFracturedAsExplicit={toggleFracturedAsExplicit}
                  onToggleStatFilter={toggleStatFilter}
                  pseudoFilters={pseudoFilters()}
                  onTogglePseudo={togglePseudoFilter}
                  onUpdatePseudoMin={(k, v) => updatePseudoBound(k, 'min', v)}
                  onUpdateStatMin={updateStatMin}
                  onUpdateStatMax={updateStatMax}
                  searchToggles={searchToggles()}
                  onSetCategory={handleSetCategory}
                  onSelectItem={handleSelectItem}
                  onCycleRarity={handleCycleRarity}
                  onSearchItems={handleSearchItems}
                  onCycleFilterState={cycleFilterState}
                  influenceOff={influenceOff()}
                  onInfluenceOffChange={setInfluenceOff}
                  onSetFilterState={setFilterState}
                  onSetRarity={handleSetRarity}
                  filterDefs={filterDefs()}
                  filterSelections={filterSelections()}
                  onFilterSelectionsChange={updateFilterSelections}
                  showAllFilters={showAllFilters()}
                  onShowAllFiltersChange={setShowAllFilters}
                  statGroups={statGroups()}
                  onStatGroupsChange={updateStatGroups}
                  mainStatGroup={mainStatGroup()}
                  onMainStatGroupChange={updateMainStatGroup}
                  priceInBase={priceInBase}
                  defaultSaveName={defaultSaveName()}
                  defaultSaveGroup={lastSaveGroup()}
                  savedSearchGroups={savedSearchGroups()}
                  editingSaved={editingSaved()}
                  onSaveSearch={saveCurrentSearch}
                  onGoLive={goLiveWithCurrentSearch}
                  isStartingLive={isStartingLive()}
                  editingLiveName={editingLive()?.name ?? null}
                  onCancelLiveEdit={() => setEditingLive(null)}
                  onToggleImbuedSupport={toggleImbuedSupport}
                  hasSearched={hasSearched()}
                  loadedCount={loadedCount()}
                  searchInfo={searchInfo()}
                  onSearchAgain={() => void handleSearch()}
                  allResultIds={allResultIds()}
                  isLoadingMore={isLoadingMore()}
                  onLoadMore={loadMoreResults}
                  starredItems={starredItems()}
                  onToggleStar={toggleStarItem}
                  onClearStarred={clearStarredItems}
                  expandedResultId={expandedResultId()}
                  onToggleExpand={toggleExpandResult}
                  descriptiveAffixLabels={descriptiveAffixLabels()}
                  searchByTier={searchByTier()}
                  onToggleSearchByTier={() => setSearchByTier(prev => !prev)}
                  browserContainerRef={(el: HTMLDivElement) => { browserContainerEl = el; }}
                  browserCovered={ratesPopupOpen()}
                  isRateLimited={isRateLimited()}
                  isRateWaiting={isRateWaiting()}
                  rateLimitCountdown={rateLimitCountdown()}
                  rateWaitCountdown={rateWaitCountdown()}
                  onPurchaseClick={handlePurchaseClick}
                  onRefreshListing={handleRefreshListing}
                  onAddModsToFilters={addListingModsToFilters}
                  purchaseStates={purchaseStates()}
                  isTradeAuthed={isTradeAuthed()}
                  isExampleItem={exampleItem()}
                />
              </Show>

              {/* Mods View (Map Check) */}
              {/* Help: report a problem (GitHub issues), logs */}
              <Show when={currentView() === 'help' && !mapCheckMode()}>
                <HelpView
                  isPoe2={activeIsPoe2()}
                  league={selectedLeague()}
                  itemText={parsedItem()?.raw_text}
                  itemName={parsedItem()?.name || parsedItem()?.type_line}
                />
              </Show>

              <Show when={currentView() === 'mods' || mapCheckMode()}>
                <ModsView
                  item={parsedItem()}
                  modTiers={modTiers()}
                  onCycleTier={cycleTier}
                  descriptiveAffixLabels={descriptiveAffixLabels()}
                  areaMods={areaMods()}
                  onCycleAreaModTier={cycleAreaModTier}
                  tabletMods={tabletMods()}
                  onToggleTabletMod={toggleTabletMod}
                />
              </Show>

              {/* Currency View: kept mounted once opened (see currencyViewMounted) */}
              <Show when={currencyViewMounted()}>
                <div class="view-keepalive" classList={{ 'view-keepalive--hidden': currentView() !== 'currency' }}>
                  <CurrencyView
                    focusSeq={currencyFocusSeq()}
                    currencyItem={currencyItem()}
                    pricingItems={filteredPricingItems()}
                    allPricingItems={pricingStore.items}
                    pricingCategories={pricingStore.categories}
                    selectedCategory={selectedCategory()}
                    onCategoryChange={setSelectedCategory}
                    highTierName={pricingStore.highTierName}
                    isPricingLoading={isPricingLoading()}
                    pricingLoadingStatus={pricingLoadingStatus()}
                    pricingError={pricingStore.errorMessage}
                    pricingDataTimestamp={pricingStore.dataTimestamp}
                    pricingDataSource={pricingStore.dataSource}
                    pricingFetchTime={pricingStore.fetchTime}
                    onFetchPricing={fetchPricing}
                    onRefreshPricing={refreshPricing}
                    highlightedCurrency={highlightedCurrency()}
                    onHighlightCurrency={highlightCurrency}
                    detailOpen={currencyDetailOpen()}
                    onDetailOpenChange={setCurrencyDetailOpen}
                    hourlyPriceHistory={hourlyPriceHistory()}
                    converterAmount={converterAmount()}
                    converterFrom={converterFrom()}
                    converterTo={converterTo()}
                    converterResult={converterResult()}
                    onConverterAmountChange={setConverterAmount}
                    onConverterFromChange={setConverterFrom}
                    onConverterToChange={setConverterTo}
                    onSwapCurrencies={swapConverterCurrencies}
                    currencyFavorites={currencyFavorites()}
                    onToggleFavorite={toggleCurrencyFavorite}
                    isPoe2={currentGameIsPoe2()}
                    league={selectedLeague()}
                  />
                </div>
              </Show>

              {/* Live searches */}
              <Show when={currentView() === 'live'}>
                <LiveView
                  onPurchaseClick={handlePurchaseClick}
                  onEdit={editLiveSearch}
                  onAddModsToFilters={addLiveListingModsToFilters}
                  purchaseStates={purchaseStates()}
                  isTradeAuthed={isTradeAuthed()}
                  priceInBase={priceInBase}
                />
              </Show>

              {/* Saved Searches */}
              <Show when={currentView() === 'searches'}>
                <SearchesView
                  searches={savedSearches()}
                  isPoe2={currentGameIsPoe2()}
                  editingId={editingSaved()?.id ?? null}
                  editingDirty={editDirty()}
                  onOpenEditor={() => { setCurrentView('trade'); setActiveTradeTab('filters'); }}
                  onRun={runSavedSearch}
                  onLive={goLiveWithSavedSearch}
                  onEdit={editSavedSearch}
                  onRename={renameSavedSearch}
                  onMove={moveSavedSearch}
                  onRenameGroup={renameSavedSearchGroup}
                  groupOrder={savedGroupOrder()}
                  onReorderGroups={reorderSavedSearchGroups}
                  onDuplicate={duplicateSavedSearch}
                  onDelete={deleteSavedSearch}
                  onImport={importSavedSearch}
                />
              </Show>

              {/* Stash View */}
              <Show when={currentView() === 'stash'}>
                <StashView league={selectedLeague()} isPoe2={currentGameIsPoe2()} onOpenTradeSite={openTradeLogin} />
              </Show>
            </div>
          </div>
        </div>

      {/* Guided tours: a box over the page, or a bar docked here (in the
          page's flow, so the content above shrinks for it) */}
      <GuideLayer />

      {/* Toast Container */}
      <ToastContainer />

      {/* Instant in-game style tooltips for every [data-tip] element */}
      <TooltipLayer />
    </div>
  );
}

export default AppRefactored;
