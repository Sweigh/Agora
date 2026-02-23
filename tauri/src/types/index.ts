/**
 * Type definitions index
 * Re-exports all types for convenient importing
 */

// Item types
export type {
  AffixFlag,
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
  StatFilter,
  StatFilters,
  SearchResult,
  TradeResultItem,
  ModWithTier,
  ItemProperty,
  ItemInfluences,
  PopupPosition,
  PinnedPopup,
  ExchangeResult,
  ExchangeListing,
  PricingSnapshot,
  PricingItem,
  CurrencyHistoryPoint,
  CurrencyEntry,
} from './trade';

// Config types
export type {
  HotkeyConfig,
  LeagueResult,
  ModHighlightTierType,
  TieredModConfig,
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

// View types for navigation
export type ViewType = 'trade' | 'mods' | 'currency' | 'history' | 'settings';
