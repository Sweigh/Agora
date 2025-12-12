/**
 * useTheme Hook
 * Provides theme management functionality for components
 */

import { createEffect, onMount } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import type { ThemeId } from "../types";
import { applyThemeById, availableThemes } from "../themes";

/**
 * Initialize and apply theme on mount
 * Call this once at the app root
 */
export function useThemeInit(currentTheme: () => ThemeId, setTheme: (id: ThemeId) => void) {
  // Load saved theme on mount
  onMount(async () => {
    try {
      const savedTheme = await invoke<string | null>("get_theme");
      if (savedTheme && availableThemes.some(t => t.id === savedTheme)) {
        setTheme(savedTheme as ThemeId);
      }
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
 * Get list of available themes for UI
 */
export function getAvailableThemes() {
  return availableThemes;
}
