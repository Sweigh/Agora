/**
 * Configuration and settings type definitions
 * Matches Rust config_service structures
 */

/** Hotkey configuration (matches Rust HotkeyConfig) */
export interface HotkeyConfig {
  enabled: boolean;
  modifier: number;
  keycode: number;
  fonction: string;
  value?: string;
}

/** League result from API */
export interface LeagueResult {
  id: string;
  text: string;
}

/** Mod highlight tier levels */
export const ModHighlightTier = {
  None: 0,
  Good: 1,
  Warning: 2,
  Dangerous: 3,
} as const;

export type ModHighlightTierType = typeof ModHighlightTier[keyof typeof ModHighlightTier];

/** Tiered mod configuration from Rust */
export interface TieredModConfig {
  id: string;
  text: string;
  tier: ModHighlightTierType;
}

/** Area mod entry from Rust area_mod_service (matched against filter database) */
export interface AreaModEntry {
  stat_id: string;
  text: string;
  tier: number;
}

/** Startup notification payload from Rust */
export interface StartupNotificationPayload {
  title: string;
  message: string;
  notification_type: 'success' | 'warning' | 'error';
}
