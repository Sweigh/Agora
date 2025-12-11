import { createSignal, onMount, onCleanup, Show, For } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import { listen, UnlistenFn } from "@tauri-apps/api/event";
import "./App.css";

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
  // League selection
  const [leagues, setLeagues] = createSignal<LeagueResult[]>([]);
  const [selectedLeague, setSelectedLeague] = createSignal("Standard");
  const [currentGameIsPoe2, setCurrentGameIsPoe2] = createSignal(true);
  const [leagueDropdownOpen, setLeagueDropdownOpen] = createSignal(false);

  // Store unlisten functions for cleanup
  let unlistenClickThrough: UnlistenFn | null = null;
  let unlistenItemCopied: UnlistenFn | null = null;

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

  // Initialize on mount - listen for events from Rust
  onMount(async () => {
    try {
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

        // CTRL+X mapcheck mode - only show for maps/waystones
        const isMapCheckMode = hotkey === "ctrl+x";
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

        // Show the window without stealing focus
        try {
          await invoke("show_without_focus");
        } catch (e) {
          console.error("Failed to show window:", e);
        }
      });
    } catch (e) {
      console.error("Failed to initialize event listeners:", e);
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

  // Search trade API and open results in browser
  const handleSearchTrade = async () => {
    const item = parsedItem();
    if (!item) return;

    setIsSearching(true);
    setSearchError(null);

    try {
      // Format league for trade API
      // PoE2 uses "poe2/Standard" format, PoE1 uses "Standard" directly
      const league = item.is_poe2
        ? `poe2/${selectedLeague()}`
        : selectedLeague();

      // Convert enabled mods Set to sorted array for Rust
      const enabledModIndices = Array.from(enabledMods()).sort((a, b) => a - b);
      console.log("Enabled mod indices:", enabledModIndices);

      // Call Rust search_trade command with enabled mod indices
      const tradeUrl = await invoke<string>("search_trade", {
        item: item,
        league: league,
        enabledModIndices: enabledModIndices
      });

      console.log("Trade URL:", tradeUrl);

      // Open URL in default browser
      await invoke("open_url", { url: tradeUrl });

    } catch (e) {
      console.error("Trade search failed:", e);
      setSearchError(String(e));
    } finally {
      setIsSearching(false);
    }
  };

  return (
    <div class="app-container">
      {/* Window Chrome - draggable title bar */}
      <div class="window-chrome">
        <div class="flex items-center gap-2">
          <span class="text-poe-accent font-bold">Agora</span>
          <span class="text-xs text-poe-muted">Tauri Prototype</span>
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

      {/* Main Content - interactive area */}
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
                  <Show when={item().item_level}>
                  <div class="flex justify-between text-sm mb-1">
                    <span class="text-poe-muted">Item Level:</span>
                    <span class="text-poe-text">{item().item_level}</span>
                  </div>
                </Show>
                <Show when={item().quality}>
                  <div class="flex justify-between text-sm mb-1">
                    <span class="text-poe-muted">Quality:</span>
                    <span class="text-poe-text">+{item().quality}%</span>
                  </div>
                </Show>
                <Show when={item().armour}>
                  <div class="flex justify-between text-sm mb-1">
                    <span class="text-poe-muted">Armour:</span>
                    <span class="text-poe-text">{item().armour}</span>
                  </div>
                </Show>
                <Show when={item().energy_shield}>
                  <div class="flex justify-between text-sm mb-1">
                    <span class="text-poe-muted">Energy Shield:</span>
                    <span class="text-poe-text">{item().energy_shield}</span>
                  </div>
                </Show>
                <Show when={item().evasion}>
                  <div class="flex justify-between text-sm mb-1">
                    <span class="text-poe-muted">Evasion:</span>
                    <span class="text-poe-text">{item().evasion}</span>
                  </div>
                </Show>
                <Show when={item().spirit}>
                  <div class="flex justify-between text-sm mb-1">
                    <span class="text-poe-muted">Spirit:</span>
                    <span class="text-poe-text">{item().spirit}</span>
                  </div>
                </Show>
                <Show when={item().block}>
                  <div class="flex justify-between text-sm mb-1">
                    <span class="text-poe-muted">Block:</span>
                    <span class="text-poe-text">{item().block}%</span>
                  </div>
                </Show>
                <Show when={item().granted_skill}>
                  <div class="flex justify-between text-sm mb-1">
                    <span class="text-poe-muted">Grants Skill:</span>
                    <span class="text-poe-accent">{item().granted_skill}</span>
                  </div>
                </Show>
                <Show when={item().physical_damage}>
                  <div class="flex justify-between text-sm mb-1">
                    <span class="text-poe-muted">Physical Damage:</span>
                    <span class="text-poe-text">{item().physical_damage![0]}-{item().physical_damage![1]}</span>
                  </div>
                </Show>
                <Show when={item().crit_chance}>
                  <div class="flex justify-between text-sm mb-1">
                    <span class="text-poe-muted">Crit Chance:</span>
                    <span class="text-poe-text">{item().crit_chance}%</span>
                  </div>
                </Show>
                <Show when={item().attack_speed}>
                  <div class="flex justify-between text-sm mb-1">
                    <span class="text-poe-muted">Attack Speed:</span>
                    <span class="text-poe-text">{item().attack_speed}</span>
                  </div>
                </Show>
                <Show when={item().reload_time}>
                  <div class="flex justify-between text-sm mb-1">
                    <span class="text-poe-muted">Reload Time:</span>
                    <span class="text-poe-text">{item().reload_time}s</span>
                  </div>
                </Show>
                <Show when={item().map_tier}>
                  <div class="flex justify-between text-sm mb-1">
                    <span class="text-poe-muted">{item().is_poe2 ? 'Waystone' : 'Map'} Tier:</span>
                    <span class="text-poe-text">{item().map_tier}</span>
                  </div>
                </Show>
                  <Show when={item().area_level}>
                    <div class="flex justify-between text-sm mb-1">
                      <span class="text-poe-muted">Area Level:</span>
                      <span class="text-poe-text">{item().area_level}</span>
                    </div>
                  </Show>

                  {/* Waystone Stats - show for waystones */}
                  <Show when={item().flag.waystones}>
                    <Show when={item().waystone_drop_chance !== null}>
                      <div class="flex justify-between text-sm mb-1">
                        <span class="text-poe-muted">Drop Chance:</span>
                        <span class={item().waystone_drop_chance! >= 0 ? "text-green-400" : "text-red-400"}>
                          {item().waystone_drop_chance! >= 0 ? '+' : ''}{item().waystone_drop_chance}%
                        </span>
                      </div>
                    </Show>
                    <Show when={item().monster_pack_size !== null}>
                      <div class="flex justify-between text-sm mb-1">
                        <span class="text-poe-muted">Pack Size:</span>
                        <span class={item().monster_pack_size! >= 0 ? "text-green-400" : "text-red-400"}>
                          {item().monster_pack_size! >= 0 ? '+' : ''}{item().monster_pack_size}%
                        </span>
                      </div>
                    </Show>
                    <Show when={item().magic_monsters !== null}>
                      <div class="flex justify-between text-sm mb-1">
                        <span class="text-poe-muted">Magic Monsters:</span>
                        <span class={item().magic_monsters! >= 0 ? "text-green-400" : "text-red-400"}>
                          {item().magic_monsters! >= 0 ? '+' : ''}{item().magic_monsters}%
                        </span>
                      </div>
                    </Show>
                    <Show when={item().rare_monsters !== null}>
                      <div class="flex justify-between text-sm mb-1">
                        <span class="text-poe-muted">Rare Monsters:</span>
                        <span class={item().rare_monsters! >= 0 ? "text-green-400" : "text-red-400"}>
                          {item().rare_monsters! >= 0 ? '+' : ''}{item().rare_monsters}%
                        </span>
                      </div>
                    </Show>
                    <Show when={item().item_rarity_bonus !== null}>
                      <div class="flex justify-between text-sm mb-1">
                        <span class="text-poe-muted">Item Rarity:</span>
                        <span class={item().item_rarity_bonus! >= 0 ? "text-green-400" : "text-red-400"}>
                          {item().item_rarity_bonus! >= 0 ? '+' : ''}{item().item_rarity_bonus}%
                        </span>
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
                  </h3>
                  <For each={item().all_mods}>
                    {(mod, index) => {
                      const badge = getModTypeBadge(mod);
                      const enabled = () => isModEnabled(index());
                      return (
                        <div class={`flex items-center gap-2 py-1 px-2 rounded transition-opacity ${mod.is_negative ? 'bg-red-900/30' : 'bg-poe-hover'} ${!enabled() ? 'opacity-50' : ''}`}>
                          <span class={`tier-badge ${badge.class}`}>{badge.text}</span>
                          <span class={`flex-1 text-sm ${mod.is_negative ? 'text-red-400' : ''}`}>
                            {mod.parsed_text || mod.raw_text}
                          </span>
                          <Show when={mod.tier_min !== null && mod.tier_max !== null}>
                            <span class="text-xs text-poe-muted">
                              ({mod.tier_min}-{mod.tier_max})
                            </span>
                          </Show>
                          <label class="toggle-switch">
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
            <button
              class="flex-1 py-2 px-4 bg-poe-accent hover:bg-orange-600 text-white rounded font-bold disabled:opacity-50 disabled:cursor-not-allowed"
              onClick={handleSearchTrade}
              disabled={isSearching()}
            >
              {isSearching() ? 'Searching...' : 'Search Trade'}
            </button>
          </div>
        </div>
      </Show>
    </div>
  );
}

export default App;
