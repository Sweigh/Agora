/**
 * Theme system type definitions
 * Supports multiple themes with consistent PoE color accuracy
 */

/** Theme color configuration */
export interface ThemeColors {
  // Background layers (dark to light)
  bgDeepest: string;
  bgDark: string;
  bgPanel: string;
  bgElevated: string;
  bgHover: string;
  bgActive: string;

  // Border colors
  borderDark: string;
  border: string;
  borderLight: string;
  borderAccent: string;

  // Text colors
  textPrimary: string;
  textSecondary: string;
  textMuted: string;

  // Accent colors (brand identity)
  accent: string;
  accentLight: string;
  accentBright: string;

  // Semantic colors (consistent across themes)
  success: string;
  warning: string;
  error: string;
}

/** PoE-specific colors (fixed for game accuracy) */
export interface PoeColors {
  // Item rarities
  rarityUnique: string;
  rarityRare: string;
  rarityMagic: string;
  rarityNormal: string;
  rarityCurrency: string;
  rarityGem: string;
  rarityDivination: string;

  // Mod types
  corrupted: string;
  crafted: string;
  fractured: string;
  implicit: string;
  enchant: string;
  scourge: string;
  desecrated: string;

  // Tier badge colors
  tierPrefix: string;
  tierSuffix: string;
  tierImplicit: string;

  // Tier highlighting (maps/waystones)
  tierDangerous: string;
  tierWarning: string;
  tierGood: string;
}

/** Complete theme definition */
export interface Theme {
  id: string;
  name: string;
  colors: ThemeColors;
  poe: PoeColors;
}

/** Available theme IDs */
export type ThemeId = 'agora-dark' | 'agora-light' | 'exile-classic' | 'wraeclast';

/** Theme registry entry */
export interface ThemeEntry {
  id: ThemeId;
  name: string;
  description: string;
}
