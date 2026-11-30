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
  PseudoModFilters,
  PseudoKey,
  PseudoFilterState,
  StatFilter,
  StatFilters,
  SearchResult,
  TradeResultItem,
  ModWithTier,
  ItemProperty,
  ItemInfluences,
  PopupPosition,
  PinnedPopup,
  PricingSnapshot,
  PricingItem,
  CurrencyHistoryPoint,
  HistoryPairData,
  CurrencyHistoryResponse,
  HourlyPricePoint,
  ChartDataPoint,
  CurrencyEntry,
  FilterSearchResult,
  AdditionalModFilter,
} from './trade';

// Config types
export type {
  HotkeyConfig,
  LeagueResult,
  ModHighlightTierType,
  TieredModConfig,
  AreaModEntry,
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
export type ViewType = 'trade' | 'mods' | 'currency' | 'history' | 'stash' | 'settings';
