/**
 * Type definitions index
 * Re-exports all types for convenient importing
 */

// Item types
export type {
  AffixFlag,
  TierRangeInfo,
  ItemModifier,
  ItemFlag,
  PseudoStats,
  DescriptionLine,
  ItemData,
  ItemCopiedPayload,
} from './item';

// Trade types
export type {
  ModAdjustment,
  PseudoKey,
  PseudoFilterState,
  StatFilter,
  StatFilters,
  SearchResult,
  ResultColumn,
  MatchedMod,
  ModDetail,
  TradeResultItem,
  ModWithTier,
  ItemProperty,
  ItemInfluences,
  PricingSnapshot,
  PricingItem,
  UniquePrice,
  UniquePriceLookup,
  CurrencyHistoryPoint,
  HistoryPairData,
  CurrencyHistoryResponse,
  HourlyPricePoint,
  ChartDataPoint,
  ItemDescription,
  PairRate,
  FilterSearchResult,
  AdditionalModFilter,
  LiveSearchInfo,
  LiveFeedEntry,
} from './trade';

// Config types
export type {
  HotkeyConfig,
  LeagueResult,
  ModHighlightTierType,
  TieredModConfig,
  AreaModEntry,
  TabletModEntry,
  TabletModList,
  StartupNotificationPayload,
} from './config';

export { ModHighlightTier } from './config';

// Theme types
export type {
  ThemeColors,
  PoeColors,
  Theme,
  ThemeId,
  ThemeEntry,
} from './theme';

// Stash types
export type {
  StashTab,
  StashItem,
  ModTierResult,
  StashScanStatus,
} from './stash';

// View types for navigation
export type ViewType = 'trade' | 'live' | 'mods' | 'currency' | 'searches' | 'stash' | 'help' | 'settings';
