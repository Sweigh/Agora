/**
 * useTheme Hook
 * Provides theme management functionality for components
 */

import { createEffect, onMount } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import type { ThemeId } from "../types";
import { applyThemeById, availableThemes, DEFAULT_THEME, fadeThemeChange, isThemeId, rememberTheme } from "../themes";

/**
 * Initialize and apply theme on mount
 * Call this once at the app root. The theme is already on screen from
 * localStorage (index.tsx); the saved config wins if they differ (e.g. after
 * WebView2's storage was cleared).
 */
export function useThemeInit(currentTheme: () => ThemeId, setTheme: (id: ThemeId) => void) {
  onMount(async () => {
    try {
      const savedTheme = await invoke<string | null>("get_theme");
      const id: ThemeId = isThemeId(savedTheme) ? savedTheme : DEFAULT_THEME;
      if (id !== currentTheme()) setTheme(id);
      rememberTheme(id);
    } catch (e) {
      console.error("Failed to load saved theme:", e);
    }
  });

  // Apply theme whenever it changes
  createEffect(() => {
    applyThemeById(currentTheme());
  });
}

/**
 * The user picked a theme (Settings): cross-fade to it, remember, save.
 * (Startup and the config check above switch instantly: no fade on launch.)
 */
export async function chooseTheme(id: ThemeId, setTheme: (id: ThemeId) => void): Promise<void> {
  // Applied inside the transition's update, so the "before" snapshot is still
  // the old theme (the effect above then finds it already applied)
  fadeThemeChange(() => {
    applyThemeById(id);
    setTheme(id);
  });
  rememberTheme(id);
  try {
    await invoke("set_theme", { theme: id });
  } catch (e) {
    console.error("Failed to save theme:", e);
  }
}

/**
 * Get list of available themes for UI
 */
export function getAvailableThemes() {
  return availableThemes;
}
