/**
 * Theme System
 * Registry of all available themes and theme management utilities
 */

import type { Theme, ThemeId, ThemeEntry } from '../types';
import { agoraDark } from './agora-dark';

// Theme registry
const themes: Record<ThemeId, Theme> = {
  'agora-dark': agoraDark,
  // Future themes will be added here:
  // 'agora-light': agoraLight,
  // 'exile-classic': exileClassic,
  // 'wraeclast': wraeclast,
} as Record<ThemeId, Theme>;

// Available themes for UI selection
export const availableThemes: ThemeEntry[] = [
  { id: 'agora-dark', name: 'Agora Dark', description: 'Default dark theme with gold accents' },
  // { id: 'agora-light', name: 'Agora Light', description: 'Light mode variant' },
  // { id: 'exile-classic', name: 'Exile Classic', description: 'PoE1 nostalgia theme' },
  // { id: 'wraeclast', name: 'Wraeclast', description: 'Darker, more atmospheric' },
];

/**
 * Get a theme by ID
 */
export function getTheme(id: ThemeId): Theme {
  return themes[id] || themes['agora-dark'];
}

/**
 * Convert camelCase to kebab-case for CSS variables
 */
function toKebabCase(str: string): string {
  return str.replace(/([a-z])([A-Z])/g, '$1-$2').toLowerCase();
}

/**
 * Apply a theme by setting CSS custom properties
 */
export function applyTheme(theme: Theme): void {
  const root = document.documentElement;

  // Apply theme colors
  Object.entries(theme.colors).forEach(([key, value]) => {
    root.style.setProperty(`--color-${toKebabCase(key)}`, value);
  });

  // Apply PoE colors (consistent across themes for game accuracy)
  Object.entries(theme.poe).forEach(([key, value]) => {
    root.style.setProperty(`--poe-${toKebabCase(key)}`, value);
  });

  // Store current theme ID as data attribute
  root.dataset.theme = theme.id;
}

/**
 * Apply theme by ID
 */
export function applyThemeById(id: ThemeId): void {
  const theme = getTheme(id);
  applyTheme(theme);
}

/**
 * Get the currently applied theme ID
 */
export function getCurrentThemeId(): ThemeId | null {
  return (document.documentElement.dataset.theme as ThemeId) || null;
}

// Re-export theme definitions
export { agoraDark };
