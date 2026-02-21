import { createSignal, onMount, onCleanup, Show, For } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import { listen, UnlistenFn } from "@tauri-apps/api/event";
import "./App.css";
import { SettingsPanel } from "./components/SettingsPanel";
import { ToastContainer, showToast } from "./components/Toast";

// Types matching Rust parser structures
interface ItemModifier {
  raw_text: string;
  parsed_text: string;
  affix_flag: {
    crafted: boolean;
    enchant: boolean;
    implicit: boolean;
    fractured: boolean;
    scourged: boolean;
    augmented: boolean;
    rune: boolean;
    desecrated: boolean;
    parsed_data: string;
  };
  tier_min: number | null;
  tier_max: number | null;
  values: number[];
  is_negative: boolean;
  is_unscalable: boolean;
}

interface ItemFlag {
  normal: boolean;
  magic: boolean;
  rare: boolean;
  unique: boolean;
  currency: boolean;
  gem: boolean;
  divination_card: boolean;
  identified: boolean;
  corrupted: boolean;
  mirrored: boolean;
  synthesised: boolean;
  weapon: boolean;
  armour: boolean;
  accessory: boolean;
  jewel: boolean;
  flask: boolean;
  map: boolean;
  waystones: boolean;
  shaper: boolean;
  elder: boolean;
  item_class: string;
}

// Pseudo-stats calculated from item mods
interface PseudoStats {
  total_life: number;
  total_resistance: number;
  total_energy_shield: number;
}

// Pseudo-mod filter settings for trade search
interface PseudoModFilters {
  total_life_enabled: boolean;
  total_life_min: number | null;
  total_life_max: number | null;
  total_resistance_enabled: boolean;
  total_resistance_min: number | null;
  total_resistance_max: number | null;
  total_energy_shield_enabled: boolean;
  total_energy_shield_min: number | null;
  total_energy_shield_max: number | null;
}

// Single stat filter for trade search
interface StatFilter {
  enabled: boolean;
  min: number | null;
  max: number | null;
}

// All stat filters for trade search (equipment_filters + misc_filters)
interface StatFilters {
  item_level: StatFilter;
  quality: StatFilter;
  armour: StatFilter;
  energy_shield: StatFilter;
  evasion: StatFilter;
  spirit: StatFilter;
  block: StatFilter;
  physical_dps: StatFilter;
  crit_chance: StatFilter;
  attack_speed: StatFilter;
  map_tier: StatFilter;
  area_level: StatFilter;
  // Waystone stats
  waystone_drop_chance: StatFilter;
  monster_pack_size: StatFilter;
  magic_monsters: StatFilter;
  rare_monsters: StatFilter;
  item_rarity_bonus: StatFilter;
}

// Stat filter field key type
type StatFilterField = keyof StatFilters;

interface ItemData {
  raw_text: string;
  is_poe2: boolean;
  item_class: string;
  rarity: string;
  name: string;
  type_line: string;
  flag: ItemFlag;
  item_level: number | null;
  quality: number | null;
  armour: number | null;
  energy_shield: number | null;
  evasion: number | null;
  ward: number | null;
  spirit: number | null;
  block: number | null;
  granted_skill: string | null;
  physical_damage: [number, number] | null;
  crit_chance: number | null;
  attack_speed: number | null;
  weapon_range: number | null;
  reload_time: number | null;
  map_tier: number | null;
  area_level: number | null;
  // Waystone-specific stats (PoE2)
  monster_pack_size: number | null;
  magic_monsters: number | null;
  rare_monsters: number | null;
  item_rarity_bonus: number | null;
  waystone_drop_chance: number | null;
  required_level: number | null;
  sockets: string | null;
  implicits: ItemModifier[];
  explicits: ItemModifier[];
  enchants: ItemModifier[];
  crafted: ItemModifier[];
  fractured: ItemModifier[];
  all_mods: ItemModifier[];
  // Calculated pseudo-stats (Total Life, Total Resistance, Total ES)
  pseudo_stats: PseudoStats | null;
}

// Payload from Rust item-copied event
interface ItemCopiedPayload {
  clipboard_text: string;
  game_version: number; // 0 = PoE1, 1 = PoE2
  hotkey: string;
  item: ItemData | null;
}

// League result from Rust
interface LeagueResult {
  id: string;
  text: string;
}

// User adjustment for a mod's min/max search values
interface ModAdjustment {
  mod_index: number;
  min: number | null;
  max: number | null;
}

// Search result from Rust (includes query info for fetching)
interface SearchResult {
  trade_url: string;
  query_id: string;
  result_ids: string[];
  total: number;
}

// Trade result item from fetch API
interface TradeResultItem {
  id: string;
  name: string;
  type_line: string;
  price_amount: number | null;
  price_currency: string | null;
  seller: string;
  listed_time: string;
  frame_type: number;
}

// Mod highlight tier (matches Rust ModHighlightTier)
const ModHighlightTier = {
  None: 0,
  Good: 1,
  Warning: 2,
  Dangerous: 3,
} as const;
type ModHighlightTierType = typeof ModHighlightTier[keyof typeof ModHighlightTier];

// Hotkey configuration (matches Rust HotkeyConfig)
interface HotkeyConfig {
  enabled: boolean;
  modifier: number;
  keycode: number;
  fonction: string;
  value?: string;
}

// Search toggles - which parameters to include in trade search
// (Category, Base Type, Rarity)
interface SearchToggles {
  include_category: boolean;
  include_base_type: boolean;
  include_rarity: boolean;
}

// App view type
type AppView = 'item' | 'settings';

// Tiered mod config from Rust
interface TieredModConfig {
  id: string;
  text: string;
  tier: ModHighlightTierType;
}

// Startup notification payload from Rust
interface StartupNotificationPayload {
  title: string;
  message: string;
  notification_type: 'success' | 'warning' | 'error';
}

function App() {
  const [isClickThrough, setIsClickThrough] = createSignal(true);
  const [status, setStatus] = createSignal("Click-through: ON");
  const [itemText, setItemText] = createSignal("");
  const [gameVersion, setGameVersion] = createSignal<number | null>(null);
  const [lastHotkey, setLastHotkey] = createSignal("");
  const [parsedItem, setParsedItem] = createSignal<ItemData | null>(null);
  const [showRawText, setShowRawText] = createSignal(false);
  const [mapCheckMode, setMapCheckMode] = createSignal(false); // CTRL+X mapcheck: mods only
  const [isSearching, setIsSearching] = createSignal(false);
  const [searchError, setSearchError] = createSignal<string | null>(null);
  // Track which mods are enabled for trade search (by index)
  // Default: all mods enabled
  const [enabledMods, setEnabledMods] = createSignal<Set<number>>(new Set());
  // Track user adjustments to mod min/max values
  const [modAdjustments, setModAdjustments] = createSignal<Map<number, {min?: number, max?: number}>>(new Map());
  // League selection
  const [leagues, setLeagues] = createSignal<LeagueResult[]>([]);
  const [selectedLeague, setSelectedLeague] = createSignal("Standard");
  const [currentGameIsPoe2, setCurrentGameIsPoe2] = createSignal(true);
  const [leagueDropdownOpen, setLeagueDropdownOpen] = createSignal(false);
  // Trade results display
  const [tradeResults, setTradeResults] = createSignal<TradeResultItem[]>([]);
  const [searchInfo, setSearchInfo] = createSignal<{ queryId: string; total: number; tradeUrl: string } | null>(null);
  // Pagination state for trade results
  const [allResultIds, setAllResultIds] = createSignal<string[]>([]);
  const [loadedCount, setLoadedCount] = createSignal(0);
  const [hasSearched, setHasSearched] = createSignal(false);
  const [isLoadingMore, setIsLoadingMore] = createSignal(false);
  // Mod tier highlighting for waystones/maps
  const [modTiers, setModTiers] = createSignal<Map<number, ModHighlightTierType>>(new Map());
  // Current view (item view or settings)
  const [currentView, setCurrentView] = createSignal<AppView>('item');
  // Pseudo-mod filter settings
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

  // Stat filter settings for trade search
  const [statFilters, setStatFilters] = createSignal<StatFilters>({
    item_level: { enabled: false, min: null, max: null },
    quality: { enabled: false, min: null, max: null },
    armour: { enabled: false, min: null, max: null },
    energy_shield: { enabled: false, min: null, max: null },
    evasion: { enabled: false, min: null, max: null },
    spirit: { enabled: false, min: null, max: null },
    block: { enabled: false, min: null, max: null },
    physical_dps: { enabled: false, min: null, max: null },
    crit_chance: { enabled: false, min: null, max: null },
    attack_speed: { enabled: false, min: null, max: null },
    map_tier: { enabled: false, min: null, max: null },
    area_level: { enabled: false, min: null, max: null },
    // Waystone stats
    waystone_drop_chance: { enabled: false, min: null, max: null },
    monster_pack_size: { enabled: false, min: null, max: null },
    magic_monsters: { enabled: false, min: null, max: null },
    rare_monsters: { enabled: false, min: null, max: null },
    item_rarity_bonus: { enabled: false, min: null, max: null },
  });

  // Search toggles for trade search (Category, Base Type, Rarity)
  const [searchToggles, setSearchToggles] = createSignal<SearchToggles>({
    include_category: true,
    include_base_type: true,
    include_rarity: true,
  });

  // Store unlisten functions for cleanup
  let unlistenClickThrough: UnlistenFn | null = null;
  let unlistenItemCopied: UnlistenFn | null = null;
  let unlistenOpenSettings: UnlistenFn | null = null;
  let unlistenWindowMove: UnlistenFn | null = null;
  let unlistenStartupNotification: UnlistenFn | null = null;
  let savePositionTimeout: ReturnType<typeof setTimeout> | null = null;

  // NOTE: ESC is handled in Rust with dynamic registration/unregistration.
  // When window is shown, ESC is registered globally. When hidden, ESC is unregistered
  // so the game receives ESC keypresses. See lib.rs register_esc_hotkey_internal().

  // Load leagues for a game version
  const loadLeagues = async (isPoe2: boolean) => {
    try {
      const leagueData = await invoke<LeagueResult[]>("get_leagues", { isPoe2 });
      console.log("Leagues loaded from backend:", leagueData);
      console.log("Number of leagues:", leagueData.length);
      setLeagues(leagueData);
      setCurrentGameIsPoe2(isPoe2);

      // Load saved league selection (or use first in list)
      const savedLeague = await invoke<string | null>("get_selected_league", { isPoe2 });
      if (savedLeague && leagueData.some(l => l.id === savedLeague)) {
        setSelectedLeague(savedLeague);
      } else if (leagueData.length > 0) {
        setSelectedLeague(leagueData[0].id);
      }
    } catch (e) {
      console.error("Failed to load leagues:", e);
      // Fallback to Standard
      setLeagues([{ id: "Standard", text: "Standard" }]);
      setSelectedLeague("Standard");
    }
  };

  // Handle league selection change
  const handleLeagueChange = async (newLeague: string) => {
    setSelectedLeague(newLeague);
    // Save to config
    try {
      await invoke("set_selected_league", { league: newLeague, isPoe2: currentGameIsPoe2() });
    } catch (e) {
      console.error("Failed to save league selection:", e);
    }
  };

  // Helper to apply opacity CSS variables
  const applyOpacityCSS = (backgroundOpacity: number, textOpacity: number) => {
    document.documentElement.style.setProperty('--opacity-background', String(backgroundOpacity / 100));
    document.documentElement.style.setProperty('--opacity-text', String(textOpacity / 100));
  };

  // Initialize on mount - listen for events from Rust
  onMount(async () => {
    try {
      // Load and apply opacity settings FIRST (before anything renders)
      try {
        const bgOpacity = await invoke<number>("get_background_opacity");
        const txtOpacity = await invoke<number>("get_text_opacity");
        console.log('Loaded opacity settings:', { background: bgOpacity, text: txtOpacity });
        applyOpacityCSS(bgOpacity, txtOpacity);
      } catch (e) {
        console.error('Failed to load opacity settings:', e);
        // Apply defaults
        applyOpacityCSS(100, 100);
      }

      // Load search defaults from config
      try {
        const defaults = await invoke<SearchToggles>("get_search_defaults");
        console.log('Loaded search defaults:', defaults);
        setSearchToggles(defaults);
      } catch (e) {
        console.error('Failed to load search defaults:', e);
      }

      // Load leagues for default game (PoE2)
      await loadLeagues(true);

      // Get initial state
      const state = await invoke<boolean>("get_click_through_state");
      setIsClickThrough(state);
      setStatus(state ? "Click-through: ON (passthrough)" : "Click-through: OFF (interactive)");

      // Listen for click-through state changes from Rust mouse tracker
      unlistenClickThrough = await listen<boolean>("click-through-changed", (event) => {
        const clickThroughEnabled = event.payload;
        setIsClickThrough(clickThroughEnabled);
        setStatus(clickThroughEnabled
          ? "Click-through: ON (passthrough)"
          : "Click-through: OFF (interactive)"
        );
      });

      // Listen for item-copied events from Rust hotkey handler
      unlistenItemCopied = await listen<ItemCopiedPayload>("item-copied", async (event) => {
        const { clipboard_text, game_version, hotkey, item } = event.payload;
        const isPoe2 = game_version === 1;
        console.log(`Item copied via ${hotkey}, game version: ${isPoe2 ? 'PoE2' : 'PoE1'}`);
        console.log('Parsed item:', item);

        // Mapcheck mode - only show for maps/waystones
        // Accept both old format ("ctrl+x") and new format ("mapcheck")
        const isMapCheckMode = hotkey === "ctrl+x" || hotkey === "mapcheck";
        if (isMapCheckMode) {
          // If no item or item is not a map/waystone, don't show anything
          if (!item || (!item.flag.map && !item.flag.waystones)) {
            console.log('Mapcheck mode: item is not a map/waystone, ignoring');
            return; // Silent return - don't show window
          }
        }

        // If game version changed, reload leagues
        if (isPoe2 !== currentGameIsPoe2()) {
          console.log(`Game version changed to ${isPoe2 ? 'PoE2' : 'PoE1'}, reloading leagues...`);
          await loadLeagues(isPoe2);
        }

        setItemText(clipboard_text);
        setGameVersion(game_version);
        setLastHotkey(hotkey);
        setParsedItem(item);
        setMapCheckMode(isMapCheckMode);

        // Enable all mods by default when a new item is loaded
        if (item && item.all_mods.length > 0) {
          const allEnabled = new Set<number>();
          for (let i = 0; i < item.all_mods.length; i++) {
            allEnabled.add(i);
          }
          setEnabledMods(allEnabled);
        } else {
          setEnabledMods(new Set());
        }
        // Reset mod adjustments for new item
        setModAdjustments(new Map());
        // Reset trade results and pagination for new item
        setTradeResults([]);
        setSearchInfo(null);
        setAllResultIds([]);
        setLoadedCount(0);
        setHasSearched(false);
        // Initialize pseudo-mod filters from item's pseudo_stats
        if (item && item.pseudo_stats) {
          setPseudoFilters({
            total_life_enabled: false,
            total_life_min: item.pseudo_stats.total_life > 0 ? Math.floor(item.pseudo_stats.total_life) : null,
            total_life_max: null,
            total_resistance_enabled: false,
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
        // Initialize stat filters from item values
        if (item) {
          initStatFiltersFromItem(item);
        }
        // Load mod tiers for waystone/map highlighting
        if (item) {
          loadModTiers(item);
        }

        // Reset search toggles to defaults when new item is loaded
        try {
          const defaults = await invoke<SearchToggles>("get_search_defaults");
          setSearchToggles(defaults);
        } catch (e) {
          console.error('Failed to load search defaults:', e);
          // Fall back to all enabled
          setSearchToggles({ include_category: true, include_base_type: true, include_rarity: true });
        }

        // Show the window without stealing focus
        try {
          await invoke("show_without_focus");
        } catch (e) {
          console.error("Failed to show window:", e);
        }
      });

      // Listen for open-settings events from Rust hotkey handler
      unlistenOpenSettings = await listen("open-settings", () => {
        console.log('Open settings hotkey pressed');
        setCurrentView('settings');
      });

      // Listen for window move events to save position (debounced)
      unlistenWindowMove = await listen("tauri://move", () => {
        // Debounce: clear any pending save and schedule a new one
        if (savePositionTimeout) {
          clearTimeout(savePositionTimeout);
        }
        savePositionTimeout = setTimeout(async () => {
          try {
            await invoke("save_window_position");
            console.log('Window position saved');
          } catch (e) {
            console.error('Failed to save window position:', e);
          }
        }, 500); // Save 500ms after movement stops
      });

      // Listen for startup notifications from Rust backend
      console.log('[App] Setting up startup-notification listener...');
      unlistenStartupNotification = await listen<StartupNotificationPayload>("startup-notification", (event) => {
        const { title, message, notification_type } = event.payload;
        console.log('[App] Startup notification received:', { title, message, notification_type });
        showToast({
          title,
          message,
          type: notification_type,
          duration: 5000,
        });
      });
      console.log('[App] Startup notification listener registered successfully');
    } catch (e) {
      console.error("[App] Failed to initialize event listeners:", e);
    }
  });

  // Cleanup listeners on unmount
  onCleanup(() => {
    if (unlistenClickThrough) {
      unlistenClickThrough();
    }
    if (unlistenItemCopied) {
      unlistenItemCopied();
    }
    if (unlistenOpenSettings) {
      unlistenOpenSettings();
    }
    if (unlistenWindowMove) {
      unlistenWindowMove();
    }
    if (unlistenStartupNotification) {
      unlistenStartupNotification();
    }
    if (savePositionTimeout) {
      clearTimeout(savePositionTimeout);
    }
  });

  // Helper to get rarity class for styling
  const getRarityClass = (rarity: string): string => {
    switch (rarity.toLowerCase()) {
      case 'unique': return 'rarity-unique';
      case 'rare': return 'rarity-rare';
      case 'magic': return 'rarity-magic';
      case 'currency': return 'text-poe-currency';
      case 'gem': return 'text-poe-gem';
      default: return 'text-poe-text';
    }
  };

  // Helper to get mod type badge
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

  // Toggle a mod's enabled state for trade search
  const toggleMod = (index: number) => {
    setEnabledMods(prev => {
      const newSet = new Set(prev);
      if (newSet.has(index)) {
        newSet.delete(index);
        // Clear the adjustment when disabling - reset to original value on re-enable
        setModAdjustments(prevAdj => {
          const newMap = new Map(prevAdj);
          newMap.delete(index);
          return newMap;
        });
      } else {
        newSet.add(index);
      }
      return newSet;
    });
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

  // Load mod tiers for a waystone/map item
  const loadModTiers = async (item: ItemData) => {
    // Only load tiers for waystones and maps
    if (!item.flag.waystones && !item.flag.map) {
      setModTiers(new Map());
      return;
    }

    const isPoe1Map = item.flag.map && !item.is_poe2;
    const newTiers = new Map<number, ModHighlightTierType>();

    // Load tier for each mod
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

    // Only allow cycling for waystones and maps
    if (!item.flag.waystones && !item.flag.map) return;

    const isPoe1Map = item.flag.map && !item.is_poe2;
    const currentTier = modTiers().get(index) ?? ModHighlightTier.None;

    // Cycle to next tier
    const nextTier = ((currentTier + 1) % 4) as ModHighlightTierType;

    const mod = item.all_mods[index];
    const modText = mod.parsed_text || mod.raw_text;

    // Save to backend
    try {
      await invoke("set_mod_tier", {
        statId: "",
        modText: modText,
        tier: nextTier,
        isPoe1Map: isPoe1Map,
      });

      // Update local state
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

  // Get tier icon for display
  const getTierIcon = (tier: ModHighlightTierType): string => {
    switch (tier) {
      case ModHighlightTier.Good: return "✓";
      case ModHighlightTier.Warning: return "!";
      case ModHighlightTier.Dangerous: return "✗";
      default: return "";
    }
  };

  // Get tier CSS class
  const getTierClass = (tier: ModHighlightTierType): string => {
    switch (tier) {
      case ModHighlightTier.Good: return "tier-good";
      case ModHighlightTier.Warning: return "tier-warning";
      case ModHighlightTier.Dangerous: return "tier-dangerous";
      default: return "";
    }
  };

  // Check if item is a waystone or map (show tier highlighting)
  const showTierHighlight = (): boolean => {
    const item = parsedItem();
    return item ? (item.flag.waystones || item.flag.map) : false;
  };

  // Check if item has any non-zero pseudo-stats (should show pseudo section)
  const hasPseudoStats = (): boolean => {
    const item = parsedItem();
    if (!item || !item.pseudo_stats) return false;
    return item.pseudo_stats.total_life > 0 ||
           item.pseudo_stats.total_resistance > 0 ||
           item.pseudo_stats.total_energy_shield > 0;
  };

  // Toggle a pseudo-mod filter
  const togglePseudoFilter = (field: 'total_life' | 'total_resistance' | 'total_energy_shield') => {
    setPseudoFilters(prev => ({
      ...prev,
      [`${field}_enabled`]: !prev[`${field}_enabled` as keyof PseudoModFilters],
    }));
  };

  // Update a pseudo-mod filter's min value
  const updatePseudoMin = (field: 'total_life' | 'total_resistance' | 'total_energy_shield', value: string) => {
    const numValue = value === '' ? null : parseFloat(value);
    if (numValue === null || !isNaN(numValue)) {
      setPseudoFilters(prev => ({
        ...prev,
        [`${field}_min`]: numValue,
      }));
    }
  };

  // Update a pseudo-mod filter's max value
  const updatePseudoMax = (field: 'total_life' | 'total_resistance' | 'total_energy_shield', value: string) => {
    const numValue = value === '' ? null : parseFloat(value);
    if (numValue === null || !isNaN(numValue)) {
      setPseudoFilters(prev => ({
        ...prev,
        [`${field}_max`]: numValue,
      }));
    }
  };

  // Toggle a stat filter's enabled state
  const toggleStatFilter = (field: StatFilterField) => {
    setStatFilters(prev => ({
      ...prev,
      [field]: { ...prev[field], enabled: !prev[field].enabled },
    }));
  };

  // Update a stat filter's min value
  const updateStatMin = (field: StatFilterField, value: string) => {
    const numValue = value === '' ? null : parseFloat(value);
    if (numValue === null || !isNaN(numValue)) {
      setStatFilters(prev => ({
        ...prev,
        [field]: { ...prev[field], min: numValue },
      }));
    }
  };

  // Update a stat filter's max value
  const updateStatMax = (field: StatFilterField, value: string) => {
    const numValue = value === '' ? null : parseFloat(value);
    if (numValue === null || !isNaN(numValue)) {
      setStatFilters(prev => ({
        ...prev,
        [field]: { ...prev[field], max: numValue },
      }));
    }
  };

  // Handle scroll wheel on stat filter input - increment/decrement value
  const handleStatWheel = (
    e: WheelEvent,
    field: StatFilterField,
    currentValue: number | null,
    increment: number = 1
  ) => {
    // Only work when filter is enabled
    if (!statFilters()[field].enabled) return;
    e.preventDefault();

    const delta = e.deltaY < 0 ? increment : -increment;
    const baseValue = statFilters()[field].min ?? currentValue ?? 0;
    const newValue = Math.max(0, baseValue + delta);
    updateStatMin(field, String(newValue));
  };

  // Initialize stat filters from item values
  const initStatFiltersFromItem = (item: ItemData) => {
    setStatFilters({
      item_level: { enabled: false, min: item.item_level, max: null },
      quality: { enabled: false, min: item.quality, max: null },
      armour: { enabled: false, min: item.armour, max: null },
      energy_shield: { enabled: false, min: item.energy_shield, max: null },
      evasion: { enabled: false, min: item.evasion, max: null },
      spirit: { enabled: false, min: item.spirit, max: null },
      block: { enabled: false, min: item.block, max: null },
      physical_dps: { enabled: false, min: null, max: null }, // Calculated separately
      crit_chance: { enabled: false, min: item.crit_chance, max: null },
      attack_speed: { enabled: false, min: item.attack_speed, max: null },
      map_tier: { enabled: false, min: item.map_tier, max: null },
      area_level: { enabled: false, min: item.area_level, max: null },
      // Waystone stats
      waystone_drop_chance: { enabled: false, min: item.waystone_drop_chance, max: null },
      monster_pack_size: { enabled: false, min: item.monster_pack_size, max: null },
      magic_monsters: { enabled: false, min: item.magic_monsters, max: null },
      rare_monsters: { enabled: false, min: item.rare_monsters, max: null },
      item_rarity_bonus: { enabled: false, min: item.item_rarity_bonus, max: null },
    });
  };

  // Check if any stat filters are enabled (for trade search)
  const hasStatFilters = (): boolean => {
    const sf = statFilters();
    return Object.values(sf).some(filter => filter.enabled);
  };

  // Format league for trade API
  const formatLeagueForApi = (): string => {
    const item = parsedItem();
    if (!item) return selectedLeague();
    return item.is_poe2 ? `poe2/${selectedLeague()}` : selectedLeague();
  };

  // Load more trade results (pagination)
  const loadMoreResults = async (count: number = 20) => {
    const ids = allResultIds();
    const currentCount = loadedCount();
    const info = searchInfo();

    if (!info?.queryId || currentCount >= ids.length) return;

    setIsLoadingMore(true);

    try {
      const league = formatLeagueForApi();
      // Get next batch of IDs (up to 'count' items)
      const nextIds = ids.slice(currentCount, currentCount + count);

      // Fetch in batches of 10 (API limit)
      const allNewResults: TradeResultItem[] = [];
      for (let i = 0; i < nextIds.length; i += 10) {
        const batch = nextIds.slice(i, i + 10);
        const results = await invoke<TradeResultItem[]>("fetch_results", {
          queryId: info.queryId,
          resultIds: batch,
          league: league,
          isPoe2: parsedItem()?.is_poe2 ?? true,
        });
        allNewResults.push(...results);
      }

      // Append to existing results
      setTradeResults(prev => [...prev, ...allNewResults]);
      setLoadedCount(currentCount + allNewResults.length);
    } catch (e) {
      console.error("Failed to load more results:", e);
    } finally {
      setIsLoadingMore(false);
    }
  };

  // Open trade URL in browser - always re-searches with current filter values
  // so that slider/toggle changes made after the initial search are reflected
  const handleOpenBrowser = async () => {
    const item = parsedItem();
    if (!item) return;

    setIsSearching(true);
    try {
      const league = formatLeagueForApi();
      const enabledModIndices = Array.from(enabledMods()).sort((a, b) => a - b);
      const adjustmentsArray: ModAdjustment[] = [];
      modAdjustments().forEach((adj, modIndex) => {
        if (adj.min !== undefined || adj.max !== undefined) {
          adjustmentsArray.push({ mod_index: modIndex, min: adj.min ?? null, max: adj.max ?? null });
        }
      });
      const pf = pseudoFilters();
      const hasPseudo = pf.total_life_enabled || pf.total_resistance_enabled || pf.total_energy_shield_enabled;
      const sf = statFilters();
      const hasStats = hasStatFilters();

      const searchResult = await invoke<SearchResult>("search_trade", {
        item, league, enabledModIndices, modAdjustments: adjustmentsArray,
        pseudoFilters: hasPseudo ? pf : null,
        statFilters: hasStats ? sf : null,
        searchToggles: searchToggles(),
      });

      setSearchInfo({ queryId: searchResult.query_id, total: searchResult.total, tradeUrl: searchResult.trade_url });
      await invoke("open_url", { url: searchResult.trade_url });
    } catch (e) {
      console.error("Trade search for browser failed:", e);
      setSearchError(String(e));
    } finally {
      setIsSearching(false);
    }
  };

  // Search trade API (without opening browser)
  const handleSearchTrade = async () => {
    const item = parsedItem();
    if (!item) return;

    setIsSearching(true);
    setSearchError(null);
    setTradeResults([]);
    setSearchInfo(null);
    setAllResultIds([]);
    setLoadedCount(0);

    try {
      const league = formatLeagueForApi();

      // Convert enabled mods Set to sorted array for Rust
      const enabledModIndices = Array.from(enabledMods()).sort((a, b) => a - b);
      console.log("Enabled mod indices:", enabledModIndices);

      // Convert adjustments map to array for Rust
      const adjustmentsArray: ModAdjustment[] = [];
      modAdjustments().forEach((adj, modIndex) => {
        if (adj.min !== undefined || adj.max !== undefined) {
          adjustmentsArray.push({
            mod_index: modIndex,
            min: adj.min ?? null,
            max: adj.max ?? null,
          });
        }
      });
      console.log("Mod adjustments:", adjustmentsArray);

      // Build pseudo filters if any are enabled
      const pf = pseudoFilters();
      const hasPseudo = pf.total_life_enabled || pf.total_resistance_enabled || pf.total_energy_shield_enabled;
      console.log("Pseudo filters:", pf, "Has pseudo:", hasPseudo);

      // Build stat filters if any are enabled
      const sf = statFilters();
      const hasStats = hasStatFilters();
      console.log("Stat filters:", sf, "Has stats:", hasStats);

      // Call Rust search_trade command
      const searchResult = await invoke<SearchResult>("search_trade", {
        item: item,
        league: league,
        enabledModIndices: enabledModIndices,
        modAdjustments: adjustmentsArray,
        pseudoFilters: hasPseudo ? pf : null,
        statFilters: hasStats ? sf : null,
        searchToggles: searchToggles(),
      });

      console.log("Trade URL:", searchResult.trade_url);
      console.log("Query ID:", searchResult.query_id);
      console.log("Total results:", searchResult.total);
      console.log("Result IDs count:", searchResult.result_ids.length);

      // Store search info and ALL result IDs for pagination
      setSearchInfo({ queryId: searchResult.query_id, total: searchResult.total, tradeUrl: searchResult.trade_url });
      setAllResultIds(searchResult.result_ids);
      setHasSearched(true);

      // Fetch first batch of results (10 items)
      if (searchResult.result_ids.length > 0) {
        const firstBatch = searchResult.result_ids.slice(0, 10);
        const results = await invoke<TradeResultItem[]>("fetch_results", {
          queryId: searchResult.query_id,
          resultIds: firstBatch,
          league: league,
          isPoe2: item.is_poe2,
        });
        console.log("Fetched results:", results);
        setTradeResults(results);
        setLoadedCount(results.length);
      }

      // NOTE: Browser is NOT opened here - user clicks "Browser" button separately

    } catch (e) {
      console.error("Trade search failed:", e);
      setSearchError(String(e));
    } finally {
      setIsSearching(false);
    }
  };

  // Format price for display
  const formatPrice = (price: number): string => {
    if (price >= 1000) return `${(price / 1000).toFixed(1)}k`;
    if (price >= 100) return price.toFixed(0);
    if (price >= 10) return price.toFixed(1);
    return price.toFixed(2);
  };

  // Get currency abbreviation
  const getCurrencyAbbrev = (currency: string): string => {
    const abbrevs: Record<string, string> = {
      'chaos': 'c',
      'divine': 'div',
      'exalted': 'ex',
      'mirror': 'mir',
      'vaal': 'vaal',
      'alchemy': 'alch',
      'regal': 'regal',
      'annulment': 'ann',
      'chance': 'chance',
    };
    return abbrevs[currency.toLowerCase()] || currency.slice(0, 4);
  };

  // Get frame type class for item name coloring
  const getFrameTypeClass = (frameType: number): string => {
    switch (frameType) {
      case 3: return 'rarity-unique';
      case 2: return 'rarity-rare';
      case 1: return 'rarity-magic';
      default: return 'rarity-normal';
    }
  };

  return (
    <div class="app-container">
      {/* Window Chrome - draggable title bar */}
      <div class="window-chrome">
        <div class="flex items-center gap-2">
          <span class="text-poe-accent font-bold">Agora</span>
          <span class="text-xs text-poe-muted">Tauri</span>
          {/* Settings gear button */}
          <button
            class="w-6 h-6 flex items-center justify-center hover:bg-poe-hover rounded text-poe-muted hover:text-poe-accent transition-colors"
            onClick={() => setCurrentView(currentView() === 'settings' ? 'item' : 'settings')}
            title="Settings"
          >
            ⚙
          </button>
        </div>
        <div class="flex items-center gap-2">
          <span class="text-xs text-poe-muted">{status()}</span>
          <button
            class="w-6 h-6 flex items-center justify-center hover:bg-red-600 rounded text-poe-text"
            onClick={() => invoke("hide_window")}
          >
            ×
          </button>
        </div>
      </div>

      {/* Settings Panel */}
      <Show when={currentView() === 'settings'}>
        <SettingsPanel onClose={() => setCurrentView('item')} />
      </Show>

      {/* Item View - Main Content */}
      <Show when={currentView() === 'item'}>
        <div class="flex-1 p-4 overflow-auto">
          <Show when={parsedItem()} fallback={
          /* Placeholder when no item is loaded */
          <div class="text-center text-poe-muted py-8">
            <p class="text-lg mb-2">No item loaded</p>
            <p class="text-sm">Press CTRL+D in PoE to lookup an item</p>
            <p class="text-sm">Press CTRL+X for map/waystone check</p>
          </div>
        }>
          {(item) => (
            <>
              {/* Item Header - hidden in mapcheck mode */}
              <Show when={!mapCheckMode()}>
                <div class="mb-4">
                  <div class="flex items-center gap-2 mb-2 flex-wrap">
                    <span class={`rarity-chip ${item().rarity.toLowerCase()}`}>{item().rarity}</span>
                    <Show when={item().flag.corrupted}>
                      <span class="text-xs text-poe-corrupted">Corrupted</span>
                    </Show>
                    <Show when={item().flag.mirrored}>
                      <span class="text-xs text-poe-accent">Mirrored</span>
                    </Show>
                    <Show when={item().flag.synthesised}>
                      <span class="text-xs text-blue-400">Synthesised</span>
                    </Show>
                    <Show when={item().flag.shaper}>
                      <span class="text-xs text-blue-300">Shaper</span>
                    </Show>
                    <Show when={item().flag.elder}>
                      <span class="text-xs text-purple-400">Elder</span>
                    </Show>
                  </div>
                  <h2 class={`text-xl font-bold ${getRarityClass(item().rarity)}`}>
                    {item().name || item().type_line}
                  </h2>
                  <Show when={item().name && item().type_line !== item().name}>
                    <p class="text-poe-muted text-sm">{item().type_line}</p>
                  </Show>
                  <p class="text-poe-muted text-xs mt-1">{item().item_class}</p>

                  {/* Search Parameter Toggles - Category, Base Type, Rarity */}
                  <div class="search-toggles">
                    {/* Category Toggle - only show if item has a category */}
                    <Show when={item().item_class}>
                      <label class="search-toggle">
                        <input
                          type="checkbox"
                          checked={searchToggles().include_category}
                          onChange={() => setSearchToggles(prev => ({
                            ...prev,
                            include_category: !prev.include_category
                          }))}
                        />
                        <span class="search-toggle__label">Category</span>
                        <span class="search-toggle__value">{item().item_class}</span>
                      </label>
                    </Show>

                    {/* Base Type Toggle - only show for non-unique items with type_line */}
                    <Show when={!item().flag.unique && item().type_line}>
                      <label class="search-toggle">
                        <input
                          type="checkbox"
                          checked={searchToggles().include_base_type}
                          onChange={() => setSearchToggles(prev => ({
                            ...prev,
                            include_base_type: !prev.include_base_type
                          }))}
                        />
                        <span class="search-toggle__label">Base</span>
                        <span class="search-toggle__value">{item().type_line}</span>
                      </label>
                    </Show>

                    {/* Rarity Toggle - only show for non-unique items */}
                    <Show when={!item().flag.unique && item().rarity !== 'Unique'}>
                      <label class="search-toggle">
                        <input
                          type="checkbox"
                          checked={searchToggles().include_rarity}
                          onChange={() => setSearchToggles(prev => ({
                            ...prev,
                            include_rarity: !prev.include_rarity
                          }))}
                        />
                        <span class="search-toggle__label">Rarity</span>
                        <span class="search-toggle__value">{item().rarity}</span>
                      </label>
                    </Show>
                  </div>
                </div>
              </Show>

              {/* Mapcheck mode: minimal header with tier and waystone stats */}
              <Show when={mapCheckMode()}>
                <div class="mb-4">
                  <div class="flex items-center gap-2 mb-2">
                    <span class="text-poe-accent font-bold">Mapcheck:</span>
                    <span class="text-poe-text">{item().name || item().type_line}</span>
                    <Show when={item().map_tier}>
                      <span class="text-poe-muted">(T{item().map_tier})</span>
                    </Show>
                  </div>
                  {/* Waystone stats in mapcheck mode */}
                  <Show when={item().flag.waystones}>
                    <div class="flex flex-wrap gap-3 text-xs">
                      <Show when={item().waystone_drop_chance !== null}>
                        <span class={item().waystone_drop_chance! >= 0 ? "text-green-400" : "text-red-400"}>
                          Drop: {item().waystone_drop_chance! >= 0 ? '+' : ''}{item().waystone_drop_chance}%
                        </span>
                      </Show>
                      <Show when={item().monster_pack_size !== null}>
                        <span class={item().monster_pack_size! >= 0 ? "text-green-400" : "text-red-400"}>
                          Pack: {item().monster_pack_size! >= 0 ? '+' : ''}{item().monster_pack_size}%
                        </span>
                      </Show>
                      <Show when={item().magic_monsters !== null}>
                        <span class={item().magic_monsters! >= 0 ? "text-green-400" : "text-red-400"}>
                          Magic: {item().magic_monsters! >= 0 ? '+' : ''}{item().magic_monsters}%
                        </span>
                      </Show>
                      <Show when={item().rare_monsters !== null}>
                        <span class={item().rare_monsters! >= 0 ? "text-green-400" : "text-red-400"}>
                          Rare: {item().rare_monsters! >= 0 ? '+' : ''}{item().rare_monsters}%
                        </span>
                      </Show>
                      <Show when={item().item_rarity_bonus !== null}>
                        <span class={item().item_rarity_bonus! >= 0 ? "text-green-400" : "text-red-400"}>
                          Rarity: {item().item_rarity_bonus! >= 0 ? '+' : ''}{item().item_rarity_bonus}%
                        </span>
                      </Show>
                    </div>
                  </Show>
                </div>
              </Show>

              {/* Item Stats - hidden in mapcheck mode */}
              <Show when={!mapCheckMode()}>
                <div class="bg-poe-bg-dark rounded p-3 mb-4 border border-poe-border">
                  {/* Item Level - toggleable */}
                  <Show when={item().item_level}>
                    <div class={`stat-row ${!statFilters().item_level.enabled ? 'stat-row--disabled' : ''}`}>
                      <span class="stat-row__label">Item Level</span>
                      <div class="stat-row__controls">
                        <input
                          type="number"
                          class="stat-row__input"
                          placeholder={String(item().item_level)}
                          value={statFilters().item_level.min ?? ''}
                          onInput={(e) => updateStatMin('item_level', e.currentTarget.value)}
                          onWheel={(e) => handleStatWheel(e, 'item_level', item().item_level)}
                          disabled={!statFilters().item_level.enabled}
                        />
                        <label class="toggle-switch toggle-switch--small">
                          <input
                            type="checkbox"
                            checked={statFilters().item_level.enabled}
                            onChange={() => toggleStatFilter('item_level')}
                          />
                          <span class="toggle-slider"></span>
                        </label>
                      </div>
                    </div>
                  </Show>

                  {/* Quality - toggleable */}
                  <Show when={item().quality}>
                    <div class={`stat-row ${!statFilters().quality.enabled ? 'stat-row--disabled' : ''}`}>
                      <span class="stat-row__label">Quality</span>
                      <div class="stat-row__controls">
                        <input
                          type="number"
                          class="stat-row__input"
                          placeholder={`+${item().quality}%`}
                          value={statFilters().quality.min ?? ''}
                          onInput={(e) => updateStatMin('quality', e.currentTarget.value)}
                          onWheel={(e) => handleStatWheel(e, 'quality', item().quality)}
                          disabled={!statFilters().quality.enabled}
                        />
                        <label class="toggle-switch toggle-switch--small">
                          <input
                            type="checkbox"
                            checked={statFilters().quality.enabled}
                            onChange={() => toggleStatFilter('quality')}
                          />
                          <span class="toggle-slider"></span>
                        </label>
                      </div>
                    </div>
                  </Show>

                  {/* Armour - toggleable */}
                  <Show when={item().armour}>
                    <div class={`stat-row ${!statFilters().armour.enabled ? 'stat-row--disabled' : ''}`}>
                      <span class="stat-row__label">Armour</span>
                      <div class="stat-row__controls">
                        <input
                          type="number"
                          class="stat-row__input"
                          placeholder={String(item().armour)}
                          value={statFilters().armour.min ?? ''}
                          onInput={(e) => updateStatMin('armour', e.currentTarget.value)}
                          onWheel={(e) => handleStatWheel(e, 'armour', item().armour)}
                          disabled={!statFilters().armour.enabled}
                        />
                        <label class="toggle-switch toggle-switch--small">
                          <input
                            type="checkbox"
                            checked={statFilters().armour.enabled}
                            onChange={() => toggleStatFilter('armour')}
                          />
                          <span class="toggle-slider"></span>
                        </label>
                      </div>
                    </div>
                  </Show>

                  {/* Energy Shield - toggleable */}
                  <Show when={item().energy_shield}>
                    <div class={`stat-row ${!statFilters().energy_shield.enabled ? 'stat-row--disabled' : ''}`}>
                      <span class="stat-row__label">Energy Shield</span>
                      <div class="stat-row__controls">
                        <input
                          type="number"
                          class="stat-row__input"
                          placeholder={String(item().energy_shield)}
                          value={statFilters().energy_shield.min ?? ''}
                          onInput={(e) => updateStatMin('energy_shield', e.currentTarget.value)}
                          onWheel={(e) => handleStatWheel(e, 'energy_shield', item().energy_shield)}
                          disabled={!statFilters().energy_shield.enabled}
                        />
                        <label class="toggle-switch toggle-switch--small">
                          <input
                            type="checkbox"
                            checked={statFilters().energy_shield.enabled}
                            onChange={() => toggleStatFilter('energy_shield')}
                          />
                          <span class="toggle-slider"></span>
                        </label>
                      </div>
                    </div>
                  </Show>

                  {/* Evasion - toggleable */}
                  <Show when={item().evasion}>
                    <div class={`stat-row ${!statFilters().evasion.enabled ? 'stat-row--disabled' : ''}`}>
                      <span class="stat-row__label">Evasion</span>
                      <div class="stat-row__controls">
                        <input
                          type="number"
                          class="stat-row__input"
                          placeholder={String(item().evasion)}
                          value={statFilters().evasion.min ?? ''}
                          onInput={(e) => updateStatMin('evasion', e.currentTarget.value)}
                          onWheel={(e) => handleStatWheel(e, 'evasion', item().evasion)}
                          disabled={!statFilters().evasion.enabled}
                        />
                        <label class="toggle-switch toggle-switch--small">
                          <input
                            type="checkbox"
                            checked={statFilters().evasion.enabled}
                            onChange={() => toggleStatFilter('evasion')}
                          />
                          <span class="toggle-slider"></span>
                        </label>
                      </div>
                    </div>
                  </Show>

                  {/* Spirit - toggleable */}
                  <Show when={item().spirit}>
                    <div class={`stat-row ${!statFilters().spirit.enabled ? 'stat-row--disabled' : ''}`}>
                      <span class="stat-row__label">Spirit</span>
                      <div class="stat-row__controls">
                        <input
                          type="number"
                          class="stat-row__input"
                          placeholder={String(item().spirit)}
                          value={statFilters().spirit.min ?? ''}
                          onInput={(e) => updateStatMin('spirit', e.currentTarget.value)}
                          onWheel={(e) => handleStatWheel(e, 'spirit', item().spirit)}
                          disabled={!statFilters().spirit.enabled}
                        />
                        <label class="toggle-switch toggle-switch--small">
                          <input
                            type="checkbox"
                            checked={statFilters().spirit.enabled}
                            onChange={() => toggleStatFilter('spirit')}
                          />
                          <span class="toggle-slider"></span>
                        </label>
                      </div>
                    </div>
                  </Show>

                  {/* Block - toggleable */}
                  <Show when={item().block}>
                    <div class={`stat-row ${!statFilters().block.enabled ? 'stat-row--disabled' : ''}`}>
                      <span class="stat-row__label">Block</span>
                      <div class="stat-row__controls">
                        <input
                          type="number"
                          class="stat-row__input"
                          placeholder={`${item().block}%`}
                          value={statFilters().block.min ?? ''}
                          onInput={(e) => updateStatMin('block', e.currentTarget.value)}
                          onWheel={(e) => handleStatWheel(e, 'block', item().block)}
                          disabled={!statFilters().block.enabled}
                        />
                        <label class="toggle-switch toggle-switch--small">
                          <input
                            type="checkbox"
                            checked={statFilters().block.enabled}
                            onChange={() => toggleStatFilter('block')}
                          />
                          <span class="toggle-slider"></span>
                        </label>
                      </div>
                    </div>
                  </Show>

                  {/* Granted Skill - display only */}
                  <Show when={item().granted_skill}>
                    <div class="stat-row">
                      <span class="stat-row__label">Grants Skill</span>
                      <span class="text-poe-accent text-sm">{item().granted_skill}</span>
                    </div>
                  </Show>

                  {/* Physical Damage - display only (could be extended later) */}
                  <Show when={item().physical_damage}>
                    <div class="stat-row">
                      <span class="stat-row__label">Physical Damage</span>
                      <span class="stat-row__value">{item().physical_damage![0]}-{item().physical_damage![1]}</span>
                    </div>
                  </Show>

                  {/* Crit Chance - toggleable */}
                  <Show when={item().crit_chance}>
                    <div class={`stat-row ${!statFilters().crit_chance.enabled ? 'stat-row--disabled' : ''}`}>
                      <span class="stat-row__label">Crit Chance</span>
                      <div class="stat-row__controls">
                        <input
                          type="number"
                          class="stat-row__input"
                          placeholder={`${item().crit_chance}%`}
                          value={statFilters().crit_chance.min ?? ''}
                          onInput={(e) => updateStatMin('crit_chance', e.currentTarget.value)}
                          onWheel={(e) => handleStatWheel(e, 'crit_chance', item().crit_chance, 0.5)}
                          disabled={!statFilters().crit_chance.enabled}
                        />
                        <label class="toggle-switch toggle-switch--small">
                          <input
                            type="checkbox"
                            checked={statFilters().crit_chance.enabled}
                            onChange={() => toggleStatFilter('crit_chance')}
                          />
                          <span class="toggle-slider"></span>
                        </label>
                      </div>
                    </div>
                  </Show>

                  {/* Attack Speed - toggleable */}
                  <Show when={item().attack_speed}>
                    <div class={`stat-row ${!statFilters().attack_speed.enabled ? 'stat-row--disabled' : ''}`}>
                      <span class="stat-row__label">Attack Speed</span>
                      <div class="stat-row__controls">
                        <input
                          type="number"
                          class="stat-row__input"
                          placeholder={String(item().attack_speed)}
                          value={statFilters().attack_speed.min ?? ''}
                          onInput={(e) => updateStatMin('attack_speed', e.currentTarget.value)}
                          onWheel={(e) => handleStatWheel(e, 'attack_speed', item().attack_speed, 0.05)}
                          disabled={!statFilters().attack_speed.enabled}
                          step="0.01"
                        />
                        <label class="toggle-switch toggle-switch--small">
                          <input
                            type="checkbox"
                            checked={statFilters().attack_speed.enabled}
                            onChange={() => toggleStatFilter('attack_speed')}
                          />
                          <span class="toggle-slider"></span>
                        </label>
                      </div>
                    </div>
                  </Show>

                  {/* Reload Time - display only */}
                  <Show when={item().reload_time}>
                    <div class="stat-row">
                      <span class="stat-row__label">Reload Time</span>
                      <span class="stat-row__value">{item().reload_time}s</span>
                    </div>
                  </Show>

                  {/* Map/Waystone Tier - toggleable */}
                  <Show when={item().map_tier}>
                    <div class={`stat-row ${!statFilters().map_tier.enabled ? 'stat-row--disabled' : ''}`}>
                      <span class="stat-row__label">{item().is_poe2 ? 'Waystone' : 'Map'} Tier</span>
                      <div class="stat-row__controls">
                        <input
                          type="number"
                          class="stat-row__input"
                          placeholder={String(item().map_tier)}
                          value={statFilters().map_tier.min ?? ''}
                          onInput={(e) => updateStatMin('map_tier', e.currentTarget.value)}
                          onWheel={(e) => handleStatWheel(e, 'map_tier', item().map_tier)}
                          disabled={!statFilters().map_tier.enabled}
                        />
                        <label class="toggle-switch toggle-switch--small">
                          <input
                            type="checkbox"
                            checked={statFilters().map_tier.enabled}
                            onChange={() => toggleStatFilter('map_tier')}
                          />
                          <span class="toggle-slider"></span>
                        </label>
                      </div>
                    </div>
                  </Show>

                  {/* Area Level - toggleable */}
                  <Show when={item().area_level}>
                    <div class={`stat-row ${!statFilters().area_level.enabled ? 'stat-row--disabled' : ''}`}>
                      <span class="stat-row__label">Area Level</span>
                      <div class="stat-row__controls">
                        <input
                          type="number"
                          class="stat-row__input"
                          placeholder={String(item().area_level)}
                          value={statFilters().area_level.min ?? ''}
                          onInput={(e) => updateStatMin('area_level', e.currentTarget.value)}
                          onWheel={(e) => handleStatWheel(e, 'area_level', item().area_level)}
                          disabled={!statFilters().area_level.enabled}
                        />
                        <label class="toggle-switch toggle-switch--small">
                          <input
                            type="checkbox"
                            checked={statFilters().area_level.enabled}
                            onChange={() => toggleStatFilter('area_level')}
                          />
                          <span class="toggle-slider"></span>
                        </label>
                      </div>
                    </div>
                  </Show>

                  {/* Waystone Stats - toggleable for trade search */}
                  <Show when={item().flag.waystones}>
                    <Show when={item().waystone_drop_chance !== null}>
                      <div class={`stat-row ${!statFilters().waystone_drop_chance.enabled ? 'stat-row--disabled' : ''}`}>
                        <span class="stat-row__label">Drop Chance</span>
                        <div class="stat-row__controls">
                          <input
                            type="number"
                            class="stat-row__input"
                            placeholder={String(item().waystone_drop_chance)}
                            value={statFilters().waystone_drop_chance.min ?? ''}
                            onInput={(e) => updateStatMin('waystone_drop_chance', e.currentTarget.value)}
                            onWheel={(e) => handleStatWheel(e, 'waystone_drop_chance', item().waystone_drop_chance)}
                            disabled={!statFilters().waystone_drop_chance.enabled}
                          />
                          <label class="toggle-switch toggle-switch--small">
                            <input
                              type="checkbox"
                              checked={statFilters().waystone_drop_chance.enabled}
                              onChange={() => toggleStatFilter('waystone_drop_chance')}
                            />
                            <span class="toggle-slider"></span>
                          </label>
                        </div>
                      </div>
                    </Show>
                    <Show when={item().monster_pack_size !== null}>
                      <div class={`stat-row ${!statFilters().monster_pack_size.enabled ? 'stat-row--disabled' : ''}`}>
                        <span class="stat-row__label">Pack Size</span>
                        <div class="stat-row__controls">
                          <input
                            type="number"
                            class="stat-row__input"
                            placeholder={String(item().monster_pack_size)}
                            value={statFilters().monster_pack_size.min ?? ''}
                            onInput={(e) => updateStatMin('monster_pack_size', e.currentTarget.value)}
                            onWheel={(e) => handleStatWheel(e, 'monster_pack_size', item().monster_pack_size)}
                            disabled={!statFilters().monster_pack_size.enabled}
                          />
                          <label class="toggle-switch toggle-switch--small">
                            <input
                              type="checkbox"
                              checked={statFilters().monster_pack_size.enabled}
                              onChange={() => toggleStatFilter('monster_pack_size')}
                            />
                            <span class="toggle-slider"></span>
                          </label>
                        </div>
                      </div>
                    </Show>
                    <Show when={item().magic_monsters !== null}>
                      <div class={`stat-row ${!statFilters().magic_monsters.enabled ? 'stat-row--disabled' : ''}`}>
                        <span class="stat-row__label">Magic Monsters</span>
                        <div class="stat-row__controls">
                          <input
                            type="number"
                            class="stat-row__input"
                            placeholder={String(item().magic_monsters)}
                            value={statFilters().magic_monsters.min ?? ''}
                            onInput={(e) => updateStatMin('magic_monsters', e.currentTarget.value)}
                            onWheel={(e) => handleStatWheel(e, 'magic_monsters', item().magic_monsters)}
                            disabled={!statFilters().magic_monsters.enabled}
                          />
                          <label class="toggle-switch toggle-switch--small">
                            <input
                              type="checkbox"
                              checked={statFilters().magic_monsters.enabled}
                              onChange={() => toggleStatFilter('magic_monsters')}
                            />
                            <span class="toggle-slider"></span>
                          </label>
                        </div>
                      </div>
                    </Show>
                    <Show when={item().rare_monsters !== null}>
                      <div class={`stat-row ${!statFilters().rare_monsters.enabled ? 'stat-row--disabled' : ''}`}>
                        <span class="stat-row__label">Rare Monsters</span>
                        <div class="stat-row__controls">
                          <input
                            type="number"
                            class="stat-row__input"
                            placeholder={String(item().rare_monsters)}
                            value={statFilters().rare_monsters.min ?? ''}
                            onInput={(e) => updateStatMin('rare_monsters', e.currentTarget.value)}
                            onWheel={(e) => handleStatWheel(e, 'rare_monsters', item().rare_monsters)}
                            disabled={!statFilters().rare_monsters.enabled}
                          />
                          <label class="toggle-switch toggle-switch--small">
                            <input
                              type="checkbox"
                              checked={statFilters().rare_monsters.enabled}
                              onChange={() => toggleStatFilter('rare_monsters')}
                            />
                            <span class="toggle-slider"></span>
                          </label>
                        </div>
                      </div>
                    </Show>
                    <Show when={item().item_rarity_bonus !== null}>
                      <div class={`stat-row ${!statFilters().item_rarity_bonus.enabled ? 'stat-row--disabled' : ''}`}>
                        <span class="stat-row__label">Item Rarity</span>
                        <div class="stat-row__controls">
                          <input
                            type="number"
                            class="stat-row__input"
                            placeholder={String(item().item_rarity_bonus)}
                            value={statFilters().item_rarity_bonus.min ?? ''}
                            onInput={(e) => updateStatMin('item_rarity_bonus', e.currentTarget.value)}
                            onWheel={(e) => handleStatWheel(e, 'item_rarity_bonus', item().item_rarity_bonus)}
                            disabled={!statFilters().item_rarity_bonus.enabled}
                          />
                          <label class="toggle-switch toggle-switch--small">
                            <input
                              type="checkbox"
                              checked={statFilters().item_rarity_bonus.enabled}
                              onChange={() => toggleStatFilter('item_rarity_bonus')}
                            />
                            <span class="toggle-slider"></span>
                          </label>
                        </div>
                      </div>
                    </Show>
                  </Show>
                </div>
              </Show>

              {/* Mod List */}
              <Show when={item().all_mods.length > 0}>
                <div class="space-y-2 mb-4">
                  <h3 class="text-poe-accent font-bold text-sm">
                    Modifiers ({enabledMods().size}/{item().all_mods.length} enabled)
                    <Show when={showTierHighlight()}>
                      <span class="text-poe-muted text-xs font-normal ml-2">
                        (Click to cycle tier)
                      </span>
                    </Show>
                  </h3>
                  <For each={item().all_mods}>
                    {(mod, index) => {
                      const badge = getModTypeBadge(mod);
                      const enabled = () => isModEnabled(index());
                      const adjustment = () => modAdjustments().get(index());
                      const tier = () => modTiers().get(index()) ?? ModHighlightTier.None;
                      const canHighlight = showTierHighlight();

                      return (
                        <div
                          class={`flex items-center gap-2 py-1 px-2 rounded transition-opacity
                            ${mod.is_negative ? 'bg-red-900/30' : 'bg-poe-hover'}
                            ${!enabled() ? 'opacity-50' : ''}
                            ${canHighlight ? getTierClass(tier()) : ''}
                            ${canHighlight ? 'cursor-pointer' : ''}`}
                          onClick={() => canHighlight && cycleTier(index())}
                          title={canHighlight ? "Click to cycle highlight tier" : undefined}
                        >
                          {/* Tier icon for waystones/maps */}
                          <Show when={canHighlight && tier() !== ModHighlightTier.None}>
                            <span class={`tier-icon ${getTierClass(tier())}`}>
                              {getTierIcon(tier())}
                            </span>
                          </Show>
                          <span class={`tier-badge ${badge.class}`}>{badge.text}</span>
                          <span class={`flex-1 text-sm ${mod.is_negative ? 'text-red-400' : ''}`}>
                            {mod.parsed_text || mod.raw_text}
                          </span>
                          <Show when={mod.tier_min !== null && mod.tier_max !== null}>
                            <span class="text-xs text-poe-muted">
                              ({mod.tier_min}-{mod.tier_max})
                            </span>
                          </Show>
                          {/* Min/Max inputs for mods with numeric values */}
                          <Show when={enabled() && mod.values.length > 0}>
                            <div class="flex items-center gap-1" onClick={(e) => e.stopPropagation()}>
                              <input
                                type="number"
                                class="mod-value-input"
                                placeholder={mod.values[0]?.toString() ?? ''}
                                value={adjustment()?.min ?? ''}
                                onInput={(e) => updateModAdjustment(index(), 'min', e.currentTarget.value)}
                                title="Min value for search"
                              />
                              <Show when={mod.values.length > 1}>
                                <span class="text-poe-muted text-xs">-</span>
                                <input
                                  type="number"
                                  class="mod-value-input"
                                  placeholder={mod.values[1]?.toString() ?? ''}
                                  value={adjustment()?.max ?? ''}
                                  onInput={(e) => updateModAdjustment(index(), 'max', e.currentTarget.value)}
                                  title="Max value for search"
                                />
                              </Show>
                            </div>
                          </Show>
                          <label class="toggle-switch" onClick={(e) => e.stopPropagation()}>
                            <input
                              type="checkbox"
                              checked={enabled()}
                              onChange={() => toggleMod(index())}
                            />
                            <span class="toggle-slider"></span>
                          </label>
                        </div>
                      );
                    }}
                  </For>
                </div>
              </Show>

              {/* Pseudo-Mods Section - Hidden for unique items, jewels, waystones, maps, and mapcheck mode */}
              <Show when={hasPseudoStats() && !mapCheckMode() && !item().flag.unique && !item().flag.jewel && !item().flag.waystones && !item().flag.map}>
                <div class="space-y-2 mb-4">
                  <h3 class="text-poe-accent font-bold text-sm">Pseudo Stats</h3>

                  {/* Total Life */}
                  <Show when={item().pseudo_stats && item().pseudo_stats!.total_life > 0}>
                    <div class={`flex items-center gap-2 py-1 px-2 rounded bg-poe-hover ${!pseudoFilters().total_life_enabled ? 'opacity-50' : ''}`}>
                      <span class="tier-badge tier-pseudo">Pseudo</span>
                      <span class="flex-1 text-sm">Total Life</span>
                      <div class="flex items-center gap-1">
                        <input
                          type="number"
                          class="mod-value-input"
                          placeholder={Math.floor(item().pseudo_stats!.total_life).toString()}
                          value={pseudoFilters().total_life_min ?? ''}
                          onInput={(e) => updatePseudoMin('total_life', e.currentTarget.value)}
                          title="Min Total Life"
                        />
                        <span class="text-poe-muted text-xs">-</span>
                        <input
                          type="number"
                          class="mod-value-input"
                          placeholder=""
                          value={pseudoFilters().total_life_max ?? ''}
                          onInput={(e) => updatePseudoMax('total_life', e.currentTarget.value)}
                          title="Max Total Life"
                        />
                      </div>
                      <label class="toggle-switch">
                        <input
                          type="checkbox"
                          checked={pseudoFilters().total_life_enabled}
                          onChange={() => togglePseudoFilter('total_life')}
                        />
                        <span class="toggle-slider"></span>
                      </label>
                    </div>
                  </Show>

                  {/* Total Resistance */}
                  <Show when={item().pseudo_stats && item().pseudo_stats!.total_resistance > 0}>
                    <div class={`flex items-center gap-2 py-1 px-2 rounded bg-poe-hover ${!pseudoFilters().total_resistance_enabled ? 'opacity-50' : ''}`}>
                      <span class="tier-badge tier-pseudo">Pseudo</span>
                      <span class="flex-1 text-sm">Total Resistance</span>
                      <div class="flex items-center gap-1">
                        <input
                          type="number"
                          class="mod-value-input"
                          placeholder={item().pseudo_stats!.total_resistance.toString()}
                          value={pseudoFilters().total_resistance_min ?? ''}
                          onInput={(e) => updatePseudoMin('total_resistance', e.currentTarget.value)}
                          title="Min Total Resistance"
                        />
                        <span class="text-poe-muted text-xs">-</span>
                        <input
                          type="number"
                          class="mod-value-input"
                          placeholder=""
                          value={pseudoFilters().total_resistance_max ?? ''}
                          onInput={(e) => updatePseudoMax('total_resistance', e.currentTarget.value)}
                          title="Max Total Resistance"
                        />
                      </div>
                      <label class="toggle-switch">
                        <input
                          type="checkbox"
                          checked={pseudoFilters().total_resistance_enabled}
                          onChange={() => togglePseudoFilter('total_resistance')}
                        />
                        <span class="toggle-slider"></span>
                      </label>
                    </div>
                  </Show>

                  {/* Total Energy Shield */}
                  <Show when={item().pseudo_stats && item().pseudo_stats!.total_energy_shield > 0}>
                    <div class={`flex items-center gap-2 py-1 px-2 rounded bg-poe-hover ${!pseudoFilters().total_energy_shield_enabled ? 'opacity-50' : ''}`}>
                      <span class="tier-badge tier-pseudo">Pseudo</span>
                      <span class="flex-1 text-sm">Total Energy Shield</span>
                      <div class="flex items-center gap-1">
                        <input
                          type="number"
                          class="mod-value-input"
                          placeholder={item().pseudo_stats!.total_energy_shield.toString()}
                          value={pseudoFilters().total_energy_shield_min ?? ''}
                          onInput={(e) => updatePseudoMin('total_energy_shield', e.currentTarget.value)}
                          title="Min Total Energy Shield"
                        />
                        <span class="text-poe-muted text-xs">-</span>
                        <input
                          type="number"
                          class="mod-value-input"
                          placeholder=""
                          value={pseudoFilters().total_energy_shield_max ?? ''}
                          onInput={(e) => updatePseudoMax('total_energy_shield', e.currentTarget.value)}
                          title="Max Total Energy Shield"
                        />
                      </div>
                      <label class="toggle-switch">
                        <input
                          type="checkbox"
                          checked={pseudoFilters().total_energy_shield_enabled}
                          onChange={() => togglePseudoFilter('total_energy_shield')}
                        />
                        <span class="toggle-slider"></span>
                      </label>
                    </div>
                  </Show>
                </div>
              </Show>

              {/* Trade Results Display */}
              <Show when={tradeResults().length > 0}>
                <div class="trade-results mb-4">
                  <h3 class="text-poe-accent font-bold text-sm mb-2">
                    Results ({searchInfo()?.total ?? 0} total)
                  </h3>
                  <div class="space-y-1">
                    <For each={tradeResults()}>
                      {(result) => (
                        <div class="trade-result-row">
                          <span class={`result-name ${getFrameTypeClass(result.frame_type)}`}>
                            {result.name || result.type_line}
                          </span>
                          <span class="result-price">
                            <Show when={result.price_amount !== null} fallback={
                              <span class="text-poe-muted">No price</span>
                            }>
                              {formatPrice(result.price_amount!)} {getCurrencyAbbrev(result.price_currency!)}
                            </Show>
                          </span>
                        </div>
                      )}
                    </For>
                  </div>
                </div>
              </Show>

              {/* Toggle Raw Text */}
              <button
                class="text-xs text-poe-muted hover:text-poe-accent mb-2"
                onClick={() => setShowRawText(!showRawText())}
              >
                {showRawText() ? '▼ Hide' : '▶ Show'} Raw Clipboard Text
              </button>

              <Show when={showRawText()}>
                <div class="p-3 rounded border border-poe-border bg-poe-bg-dark">
                  <div class="flex justify-between items-center mb-2">
                    <h3 class="text-poe-accent font-bold text-sm">Raw Clipboard ({lastHotkey().toUpperCase()})</h3>
                    <span class="text-xs text-poe-muted">
                      {gameVersion() === 0 ? 'PoE1' : 'PoE2'}
                    </span>
                  </div>
                  <pre class="text-xs text-poe-text whitespace-pre-wrap font-mono bg-black/30 p-2 rounded max-h-48 overflow-auto">
                    {itemText()}
                  </pre>
                </div>
              </Show>
            </>
          )}
        </Show>

        {/* Status indicator */}
        <Show when={!parsedItem()}>
          <div class="mt-6 p-3 rounded border border-poe-border bg-poe-bg-dark">
            <h3 class="text-poe-accent font-bold mb-2">Ghost Window Status</h3>
            <p class="text-sm text-poe-text mb-2">
              {isClickThrough()
                ? "Click-through ENABLED - Mouse events pass through to game"
                : "Click-through DISABLED - Window captures mouse events"}
            </p>
            <p class="text-xs text-poe-muted">
              Move your mouse in/out of this window to see the state change.
            </p>
            <p class="text-xs text-poe-muted mt-2">
              <span class="text-poe-accent">Hotkeys:</span> CTRL+D (item lookup), CTRL+X (map check), ESC (hide)
            </p>
          </div>
        </Show>
      </div>

      {/* Footer - hidden in mapcheck mode */}
      <Show when={parsedItem() && !mapCheckMode()}>
        <div class="p-3 border-t border-poe-border bg-poe-bg-dark">
          <Show when={searchError()}>
            <div class="text-red-400 text-xs mb-2 p-2 bg-red-900/30 rounded">
              {searchError()}
            </div>
          </Show>
          {/* League selector and Search button */}
          <div class="flex gap-2 items-center">
            {/* Custom dropdown (native select doesn't work well in WebView2 overlays) */}
            <div class="league-dropdown relative flex-shrink-0">
              <button
                type="button"
                class="league-dropdown-button"
                onClick={() => setLeagueDropdownOpen(!leagueDropdownOpen())}
              >
                <span>{leagues().find(l => l.id === selectedLeague())?.text || selectedLeague()}</span>
                <svg class="league-dropdown-arrow" viewBox="0 0 12 12" fill="currentColor">
                  <path d="M6 8L2 4h8z" />
                </svg>
              </button>
              <Show when={leagueDropdownOpen()}>
                <div class="league-dropdown-menu">
                  <For each={leagues()}>
                    {(league) => (
                      <button
                        type="button"
                        class={`league-dropdown-option ${league.id === selectedLeague() ? 'selected' : ''}`}
                        onClick={() => {
                          handleLeagueChange(league.id);
                          setLeagueDropdownOpen(false);
                        }}
                      >
                        {league.text}
                      </button>
                    )}
                  </For>
                </div>
              </Show>
            </div>
            {/* Main action button - Search Trade or Browser */}
            <button
              class="flex-1 py-2 px-4 bg-poe-accent hover:bg-orange-600 text-white rounded font-bold disabled:opacity-50 disabled:cursor-not-allowed"
              onClick={() => hasSearched() ? handleOpenBrowser() : handleSearchTrade()}
              disabled={isSearching()}
            >
              {isSearching() ? 'Searching...' : hasSearched() ? 'Browser' : 'Search Trade'}
            </button>
          </div>
          {/* Load More button - shown after search when there are more results */}
          <Show when={hasSearched() && loadedCount() < (searchInfo()?.total ?? 0) && loadedCount() < allResultIds().length}>
            <button
              class="w-full mt-2 py-1.5 px-3 bg-poe-bg-light hover:bg-poe-hover text-poe-text rounded text-sm disabled:opacity-50 disabled:cursor-not-allowed border border-poe-border"
              onClick={() => loadMoreResults(20)}
              disabled={isLoadingMore()}
            >
              {isLoadingMore() ? 'Loading...' : `Load More (${loadedCount()}/${Math.min(searchInfo()?.total ?? 0, allResultIds().length)})`}
            </button>
          </Show>
        </div>
      </Show>
      </Show>

      {/* Toast notification container */}
      <ToastContainer />
    </div>
  );
}

export default App;
