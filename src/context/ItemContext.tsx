/**
 * ItemContext - Manages item-specific state
 * Handles parsed item data, mod selection, adjustments, and tier highlighting
 */

import { createContext, useContext, createSignal, Accessor, JSX, createMemo } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import type {
  ItemData,
  ItemModifier,
  PseudoModFilters,
  ModHighlightTierType,
} from "../types";
import { ModHighlightTier } from "../types";

// Pseudo-mod field type for cleaner function signatures
export type PseudoField = 'total_life' | 'total_resistance' | 'total_energy_shield';

interface ItemContextValue {
  // State accessors
  parsedItem: Accessor<ItemData | null>;
  enabledMods: Accessor<Set<number>>;
  modAdjustments: Accessor<Map<number, { min?: number; max?: number }>>;
  modTiers: Accessor<Map<number, ModHighlightTierType>>;
  pseudoFilters: Accessor<PseudoModFilters>;
  mapCheckMode: Accessor<boolean>;

  // Actions
  setParsedItem: (item: ItemData | null) => void;
  setMapCheckMode: (mode: boolean) => void;
  toggleMod: (index: number) => void;
  toggleAllMods: () => void;
  enableAllMods: () => void;
  updateModAdjustment: (index: number, field: 'min' | 'max', value: string) => void;
  cycleTier: (index: number) => Promise<void>;
  loadModTiers: (item: ItemData) => Promise<void>;
  togglePseudoFilter: (field: PseudoField) => void;
  updatePseudoMin: (field: PseudoField, value: string) => void;
  updatePseudoMax: (field: PseudoField, value: string) => void;
  initPseudoFilters: (item: ItemData) => void;
  resetForNewItem: (item: ItemData | null) => void;

  // Computed helpers
  isModEnabled: (index: number) => boolean;
  showTierHighlight: Accessor<boolean>;
  hasPseudoStats: Accessor<boolean>;
  getTierIcon: (tier: ModHighlightTierType) => string;
  getTierClass: (tier: ModHighlightTierType) => string;
  getModTypeBadge: (mod: ItemModifier) => { text: string; class: string };
}

const ItemContext = createContext<ItemContextValue>();

export function ItemProvider(props: { children: JSX.Element }) {
  // Core state
  const [parsedItem, setParsedItem] = createSignal<ItemData | null>(null);
  const [enabledMods, setEnabledMods] = createSignal<Set<number>>(new Set());
  const [modAdjustments, setModAdjustments] = createSignal<Map<number, { min?: number; max?: number }>>(new Map());
  const [modTiers, setModTiers] = createSignal<Map<number, ModHighlightTierType>>(new Map());
  const [mapCheckMode, setMapCheckMode] = createSignal(false);
  const [pseudoFilters, setPseudoFilters] = createSignal<PseudoModFilters>({
    total_life_enabled: false,
    total_life_min: null,
    total_life_max: null,
    total_resistance_enabled: false,
    total_resistance_min: null,
    total_resistance_max: null,
    total_energy_shield_enabled: false,
    total_energy_shield_min: null,
    total_energy_shield_max: null,
  });

  // Toggle a single mod's enabled state
  const toggleMod = (index: number) => {
    setEnabledMods(prev => {
      const newSet = new Set(prev);
      if (newSet.has(index)) {
        newSet.delete(index);
      } else {
        newSet.add(index);
      }
      return newSet;
    });
  };

  // Toggle all mods on/off
  const toggleAllMods = () => {
    const item = parsedItem();
    if (!item) return;

    const currentEnabled = enabledMods();
    const allEnabled = currentEnabled.size === item.all_mods.length;

    if (allEnabled) {
      // Disable all
      setEnabledMods(new Set<number>());
    } else {
      // Enable all
      const allSet = new Set<number>();
      for (let i = 0; i < item.all_mods.length; i++) {
        allSet.add(i);
      }
      setEnabledMods(allSet);
    }
  };

  // Enable all mods
  const enableAllMods = () => {
    const item = parsedItem();
    if (!item) return;

    const allSet = new Set<number>();
    for (let i = 0; i < item.all_mods.length; i++) {
      allSet.add(i);
    }
    setEnabledMods(allSet);
  };

  // Check if a mod is enabled
  const isModEnabled = (index: number): boolean => {
    return enabledMods().has(index);
  };

  // Update a mod's min or max adjustment
  const updateModAdjustment = (index: number, field: 'min' | 'max', value: string) => {
    setModAdjustments(prev => {
      const newMap = new Map(prev);
      const current = newMap.get(index) || {};
      const numValue = value === '' ? undefined : parseFloat(value);
      if (!isNaN(numValue as number) || value === '') {
        newMap.set(index, { ...current, [field]: numValue });
      }
      return newMap;
    });
  };

  // Load mod tiers from backend
  const loadModTiers = async (item: ItemData) => {
    if (!item.flag.waystones && !item.flag.map) {
      setModTiers(new Map());
      return;
    }

    const isPoe1Map = item.flag.map && !item.is_poe2;
    const newTiers = new Map<number, ModHighlightTierType>();

    for (let i = 0; i < item.all_mods.length; i++) {
      const mod = item.all_mods[i];
      const modText = mod.parsed_text || mod.raw_text;

      try {
        const tier = await invoke<number>("get_mod_tier", {
          statId: "",
          modText: modText,
          isPoe1Map: isPoe1Map,
        });

        if (tier !== ModHighlightTier.None) {
          newTiers.set(i, tier as ModHighlightTierType);
        }
      } catch (e) {
        console.error(`Failed to get tier for mod ${i}:`, e);
      }
    }

    setModTiers(newTiers);
  };

  // Cycle mod tier: None -> Good -> Warning -> Dangerous -> None
  const cycleTier = async (index: number) => {
    const item = parsedItem();
    if (!item) return;

    if (!item.flag.waystones && !item.flag.map) return;

    const isPoe1Map = item.flag.map && !item.is_poe2;
    const currentTier = modTiers().get(index) ?? ModHighlightTier.None;
    const nextTier = ((currentTier + 1) % 4) as ModHighlightTierType;

    const mod = item.all_mods[index];
    const modText = mod.parsed_text || mod.raw_text;

    try {
      await invoke("set_mod_tier", {
        statId: "",
        modText: modText,
        tier: nextTier,
        isPoe1Map: isPoe1Map,
      });

      setModTiers(prev => {
        const newMap = new Map(prev);
        if (nextTier === ModHighlightTier.None) {
          newMap.delete(index);
        } else {
          newMap.set(index, nextTier);
        }
        return newMap;
      });
    } catch (e) {
      console.error("Failed to save mod tier:", e);
    }
  };

  // Pseudo-mod actions
  const togglePseudoFilter = (field: PseudoField) => {
    setPseudoFilters(prev => ({
      ...prev,
      [`${field}_enabled`]: !prev[`${field}_enabled` as keyof PseudoModFilters],
    }));
  };

  const updatePseudoMin = (field: PseudoField, value: string) => {
    const numValue = value === '' ? null : parseFloat(value);
    if (numValue === null || !isNaN(numValue)) {
      setPseudoFilters(prev => ({
        ...prev,
        [`${field}_min`]: numValue,
      }));
    }
  };

  const updatePseudoMax = (field: PseudoField, value: string) => {
    const numValue = value === '' ? null : parseFloat(value);
    if (numValue === null || !isNaN(numValue)) {
      setPseudoFilters(prev => ({
        ...prev,
        [`${field}_max`]: numValue,
      }));
    }
  };

  // Initialize pseudo filters from item
  const initPseudoFilters = (item: ItemData) => {
    if (item.pseudo_stats) {
      setPseudoFilters({
        total_life_enabled: item.pseudo_stats.total_life > 0,
        total_life_min: item.pseudo_stats.total_life > 0 ? Math.floor(item.pseudo_stats.total_life) : null,
        total_life_max: null,
        total_resistance_enabled: item.pseudo_stats.total_resistance > 0,
        total_resistance_min: item.pseudo_stats.total_resistance > 0 ? item.pseudo_stats.total_resistance : null,
        total_resistance_max: null,
        total_energy_shield_enabled: false,
        total_energy_shield_min: item.pseudo_stats.total_energy_shield > 0 ? item.pseudo_stats.total_energy_shield : null,
        total_energy_shield_max: null,
      });
    } else {
      setPseudoFilters({
        total_life_enabled: false,
        total_life_min: null,
        total_life_max: null,
        total_resistance_enabled: false,
        total_resistance_min: null,
        total_resistance_max: null,
        total_energy_shield_enabled: false,
        total_energy_shield_min: null,
        total_energy_shield_max: null,
      });
    }
  };

  // Reset state for a new item
  const resetForNewItem = (item: ItemData | null) => {
    setParsedItem(item);

    if (item && item.all_mods.length > 0) {
      const allEnabled = new Set<number>();
      for (let i = 0; i < item.all_mods.length; i++) {
        allEnabled.add(i);
      }
      setEnabledMods(allEnabled);
    } else {
      setEnabledMods(new Set<number>());
    }

    setModAdjustments(new Map());

    if (item) {
      initPseudoFilters(item);
      loadModTiers(item);
    } else {
      setModTiers(new Map());
    }
  };

  // Computed: Show tier highlighting
  const showTierHighlight = createMemo(() => {
    const item = parsedItem();
    return item ? (item.flag.waystones || item.flag.map) : false;
  });

  // Computed: Has pseudo stats
  const hasPseudoStats = createMemo(() => {
    const item = parsedItem();
    if (!item || !item.pseudo_stats) return false;
    return item.pseudo_stats.total_life > 0 ||
           item.pseudo_stats.total_resistance > 0 ||
           item.pseudo_stats.total_energy_shield > 0;
  });

  // Tier helpers
  const getTierIcon = (tier: ModHighlightTierType): string => {
    switch (tier) {
      case ModHighlightTier.Good: return "✓";
      case ModHighlightTier.Warning: return "!";
      case ModHighlightTier.Dangerous: return "✗";
      default: return "";
    }
  };

  const getTierClass = (tier: ModHighlightTierType): string => {
    switch (tier) {
      case ModHighlightTier.Good: return "tier-good";
      case ModHighlightTier.Warning: return "tier-warning";
      case ModHighlightTier.Dangerous: return "tier-dangerous";
      default: return "";
    }
  };

  // Get mod type badge info
  const getModTypeBadge = (mod: ItemModifier): { text: string; class: string } => {
    if (mod.affix_flag.implicit) return { text: 'Imp', class: 'tier-implicit' };
    if (mod.affix_flag.crafted) return { text: 'Craft', class: 'tier-crafted' };
    if (mod.affix_flag.enchant) return { text: 'Ench', class: 'tier-enchant' };
    if (mod.affix_flag.fractured) return { text: 'Frac', class: 'tier-fractured' };
    if (mod.affix_flag.scourged) return { text: 'Scourge', class: 'tier-scourge' };
    if (mod.affix_flag.augmented) return { text: 'Aug', class: 'tier-augmented' };
    if (mod.affix_flag.rune) return { text: 'Rune', class: 'tier-rune' };
    if (mod.affix_flag.desecrated) return { text: 'Desec', class: 'tier-desecrated' };
    return { text: 'Exp', class: 'tier-prefix' };
  };

  const value: ItemContextValue = {
    parsedItem,
    enabledMods,
    modAdjustments,
    modTiers,
    pseudoFilters,
    mapCheckMode,
    setParsedItem,
    setMapCheckMode,
    toggleMod,
    toggleAllMods,
    enableAllMods,
    updateModAdjustment,
    cycleTier,
    loadModTiers,
    togglePseudoFilter,
    updatePseudoMin,
    updatePseudoMax,
    initPseudoFilters,
    resetForNewItem,
    isModEnabled,
    showTierHighlight,
    hasPseudoStats,
    getTierIcon,
    getTierClass,
    getModTypeBadge,
  };

  return (
    <ItemContext.Provider value={value}>
      {props.children}
    </ItemContext.Provider>
  );
}

export function useItem() {
  const context = useContext(ItemContext);
  if (!context) {
    throw new Error("useItem must be used within an ItemProvider");
  }
  return context;
}
