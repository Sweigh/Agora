/**
 * AppContext - Manages global application state
 * Handles views, leagues, trade search, theme, and window state
 */

import { createContext, useContext, createSignal, Accessor, Setter, JSX } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import type {
  ViewType,
  LeagueResult,
  TradeResultItem,
  SearchResult,
  ModAdjustment,
  PseudoModFilters,
  ItemData,
  ThemeId,
} from "../types";

interface AppContextValue {
  // View state
  currentView: Accessor<ViewType>;
  setCurrentView: Setter<ViewType>;

  // League state
  leagues: Accessor<LeagueResult[]>;
  selectedLeague: Accessor<string>;
  currentGameIsPoe2: Accessor<boolean>;
  loadLeagues: (isPoe2: boolean) => Promise<void>;
  handleLeagueChange: (league: string) => Promise<void>;

  // Trade search state
  tradeResults: Accessor<TradeResultItem[]>;
  searchInfo: Accessor<{ queryId: string; total: number } | null>;
  isSearching: Accessor<boolean>;
  searchError: Accessor<string | null>;
  handleSearchTrade: (
    item: ItemData,
    enabledMods: Set<number>,
    modAdjustments: Map<number, { min?: number; max?: number }>,
    pseudoFilters: PseudoModFilters
  ) => Promise<void>;
  clearTradeResults: () => void;

  // Click-through state
  isClickThrough: Accessor<boolean>;
  setIsClickThrough: Setter<boolean>;
  status: Accessor<string>;
  setStatus: Setter<string>;

  // Theme state
  currentTheme: Accessor<ThemeId>;
  setTheme: (theme: ThemeId) => Promise<void>;

  // Helpers
  formatPrice: (price: number) => string;
  getCurrencyAbbrev: (currency: string) => string;
  getFrameTypeClass: (frameType: number) => string;
  getRarityClass: (rarity: string) => string;
}

const AppContext = createContext<AppContextValue>();

export function AppProvider(props: { children: JSX.Element }) {
  // View state
  const [currentView, setCurrentView] = createSignal<ViewType>('trade');

  // League state
  const [leagues, setLeagues] = createSignal<LeagueResult[]>([]);
  const [selectedLeague, setSelectedLeague] = createSignal("Standard");
  const [currentGameIsPoe2, setCurrentGameIsPoe2] = createSignal(true);

  // Trade search state
  const [tradeResults, setTradeResults] = createSignal<TradeResultItem[]>([]);
  const [searchInfo, setSearchInfo] = createSignal<{ queryId: string; total: number } | null>(null);
  const [isSearching, setIsSearching] = createSignal(false);
  const [searchError, setSearchError] = createSignal<string | null>(null);

  // Click-through state
  const [isClickThrough, setIsClickThrough] = createSignal(true);
  const [status, setStatus] = createSignal("Click-through: ON");

  // Theme state
  const [currentTheme, setCurrentThemeSignal] = createSignal<ThemeId>('agora-dark');

  // Load leagues for a game version
  const loadLeagues = async (isPoe2: boolean) => {
    try {
      const leagueData = await invoke<LeagueResult[]>("get_leagues", { isPoe2 });
      console.log("Leagues loaded from backend:", leagueData);
      setLeagues(leagueData);
      setCurrentGameIsPoe2(isPoe2);

      // Load saved league selection (or use first in list)
      const savedLeague = await invoke<string | null>("get_selected_league", { isPoe2 });
      if (savedLeague && leagueData.some(l => l.id === savedLeague)) {
        setSelectedLeague(savedLeague);
      } else if (leagueData.length > 0) {
        setSelectedLeague(leagueData[0].id);
      }
    } catch (e) {
      console.error("Failed to load leagues:", e);
      // Fallback to Standard
      setLeagues([{ id: "Standard", text: "Standard" }]);
      setSelectedLeague("Standard");
    }
  };

  // Handle league selection change
  const handleLeagueChange = async (newLeague: string) => {
    setSelectedLeague(newLeague);
    try {
      await invoke("set_selected_league", { league: newLeague, isPoe2: currentGameIsPoe2() });
    } catch (e) {
      console.error("Failed to save league selection:", e);
    }
  };

  // Perform trade search
  const handleSearchTrade = async (
    item: ItemData,
    enabledMods: Set<number>,
    modAdjustments: Map<number, { min?: number; max?: number }>,
    pseudoFilters: PseudoModFilters
  ) => {
    setIsSearching(true);
    setSearchError(null);
    setTradeResults([]);
    setSearchInfo(null);

    try {
      // Format league for trade API
      const league = item.is_poe2
        ? `poe2/${selectedLeague()}`
        : selectedLeague();

      // Convert enabled mods Set to sorted array
      const enabledModIndices = Array.from(enabledMods).sort((a, b) => a - b);

      // Convert adjustments map to array
      const adjustmentsArray: ModAdjustment[] = [];
      modAdjustments.forEach((adj, modIndex) => {
        if (adj.min !== undefined || adj.max !== undefined) {
          adjustmentsArray.push({
            mod_index: modIndex,
            min: adj.min ?? null,
            max: adj.max ?? null,
          });
        }
      });

      // Check if any pseudo filters are enabled
      const hasPseudo = pseudoFilters.total_life_enabled ||
                        pseudoFilters.total_resistance_enabled ||
                        pseudoFilters.total_energy_shield_enabled;

      // Call Rust search_trade command
      const searchResult = await invoke<SearchResult>("search_trade", {
        item: item,
        league: league,
        enabledModIndices: enabledModIndices,
        modAdjustments: adjustmentsArray,
        pseudoFilters: hasPseudo ? pseudoFilters : null,
      });

      console.log("Trade URL:", searchResult.trade_url);
      setSearchInfo({ queryId: searchResult.query_id, total: searchResult.total });

      // Fetch first batch of results
      if (searchResult.result_ids.length > 0) {
        const results = await invoke<TradeResultItem[]>("fetch_results", {
          queryId: searchResult.query_id,
          resultIds: searchResult.result_ids.slice(0, 10),
          league: league,
          isPoe2: item.is_poe2,
        });
        setTradeResults(results);
      }

      // Open trade URL in embedded browser
      await invoke("open_trade_browser", { tradeUrl: searchResult.trade_url });

    } catch (e) {
      console.error("Trade search failed:", e);
      setSearchError(String(e));
    } finally {
      setIsSearching(false);
    }
  };

  const clearTradeResults = () => {
    setTradeResults([]);
    setSearchInfo(null);
    setSearchError(null);
  };

  // Set theme and persist
  const setTheme = async (theme: ThemeId) => {
    setCurrentThemeSignal(theme);
    try {
      await invoke("set_theme", { theme });
    } catch (e) {
      console.error("Failed to save theme:", e);
    }
  };

  // Helper functions
  const formatPrice = (price: number): string => {
    if (price >= 1000) return `${(price / 1000).toFixed(1)}k`;
    if (price >= 100) return price.toFixed(0);
    if (price >= 10) return price.toFixed(1);
    return price.toFixed(2);
  };

  const getCurrencyAbbrev = (currency: string): string => {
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
  };

  const getFrameTypeClass = (frameType: number): string => {
    switch (frameType) {
      case 3: return 'rarity-unique';
      case 2: return 'rarity-rare';
      case 1: return 'rarity-magic';
      default: return 'rarity-normal';
    }
  };

  const getRarityClass = (rarity: string): string => {
    switch (rarity.toLowerCase()) {
      case 'unique': return 'rarity-unique';
      case 'rare': return 'rarity-rare';
      case 'magic': return 'rarity-magic';
      case 'currency': return 'text-poe-currency';
      case 'gem': return 'text-poe-gem';
      default: return 'text-poe-text';
    }
  };

  const value: AppContextValue = {
    currentView,
    setCurrentView,
    leagues,
    selectedLeague,
    currentGameIsPoe2,
    loadLeagues,
    handleLeagueChange,
    tradeResults,
    searchInfo,
    isSearching,
    searchError,
    handleSearchTrade,
    clearTradeResults,
    isClickThrough,
    setIsClickThrough,
    status,
    setStatus,
    currentTheme,
    setTheme,
    formatPrice,
    getCurrencyAbbrev,
    getFrameTypeClass,
    getRarityClass,
  };

  return (
    <AppContext.Provider value={value}>
      {props.children}
    </AppContext.Provider>
  );
}

export function useApp() {
  const context = useContext(AppContext);
  if (!context) {
    throw new Error("useApp must be used within an AppProvider");
  }
  return context;
}
