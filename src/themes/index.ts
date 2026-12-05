/**
 * Theme System
 * Registry of the themes and how one is applied.
 *
 * The themes are listed in ./registry.ts; a theme's colours are all in
 * styles/tokens.css (the default's in :root, every theme's under
 * [data-theme="<id>"]). Applying a theme only sets `data-theme` on <html>, and
 * the native controls' colour scheme from the theme's --scheme token. Until
 * Dec 4 2026 the theme objects here also set the --color-* / --poe-* names
 * inline, and a PostCSS step derived light versions of literal colours; both
 * are gone.
 *
 * The choice is saved in AgoraTauri.json (`set_theme`) and mirrored in
 * localStorage, which is read synchronously before the first render
 * (`applySavedThemeEarly`), so a light-theme user never sees a dark flash.
 */

import { createSignal } from 'solid-js';
import type { ThemeEntry } from '../types';
import { DEFAULT_THEME, THEMES, type ThemeId } from './registry';

export { DEFAULT_THEME };
const STORAGE_KEY = 'agora.theme';

// Available themes for UI selection (the registry's order)
export const availableThemes: readonly ThemeEntry[] = THEMES;

export function isThemeId(id: unknown): id is ThemeId {
  return typeof id === 'string' && availableThemes.some((t) => t.id === id);
}

/** The theme on screen, for code that draws its own colours (charts) */
const [activeThemeId, setActiveThemeId] = createSignal<ThemeId>(DEFAULT_THEME);
export { activeThemeId };

/** Apply a theme: switches the stylesheets' token values */
export function applyThemeById(id: ThemeId): void {
  const root = document.documentElement;
  root.dataset.theme = id;
  // Native controls (select menus, date pickers) follow the theme's --scheme.
  // Set on <html> only for a light theme: a dark one keeps the browser default
  // there (the app shell sets its own), as before themes existed.
  const scheme = getComputedStyle(root).getPropertyValue('--scheme').trim();
  root.style.colorScheme = scheme === 'light' ? 'light' : '';
  setActiveThemeId(id);
}

/**
 * Runs a theme change as a cross-fade (the user picked a theme): the browser
 * snapshots the old look, `update` applies the new theme, and the two fade into
 * each other (View Transitions; timing in base.css, `::view-transition-*`).
 * Instant where that isn't available, and with reduced motion.
 */
export function fadeThemeChange(update: () => void): void {
  const doc = document as Document & { startViewTransition?: (cb: () => void) => unknown };
  const reduced = window.matchMedia?.('(prefers-reduced-motion: reduce)').matches;
  if (typeof doc.startViewTransition !== 'function' || reduced) {
    update();
    return;
  }
  doc.startViewTransition(update);
}

/** The theme last chosen on this machine (localStorage mirror of the config) */
export function savedThemeId(): ThemeId {
  try {
    const id = localStorage.getItem(STORAGE_KEY);
    return isThemeId(id) ? id : DEFAULT_THEME;
  } catch {
    return DEFAULT_THEME;
  }
}

/** Call before the first render: applies the last theme without waiting for IPC */
export function applySavedThemeEarly(): ThemeId {
  const id = savedThemeId();
  applyThemeById(id);
  try {
    localStorage.removeItem('agora.style'); // the Modern prototype's switch (Dec 4 2026), gone
  } catch {
    // nothing to clean up
  }
  return id;
}

/** Remember the theme locally (the config is saved by the caller via set_theme) */
export function rememberTheme(id: ThemeId): void {
  try {
    localStorage.setItem(STORAGE_KEY, id);
  } catch {
    // Storage unavailable: the config still has it
  }
}
