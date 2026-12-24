import { createSignal, createEffect, on, For, Show, onMount, onCleanup } from 'solid-js';
import { invoke } from '@tauri-apps/api/core';
import { open } from '@tauri-apps/plugin-dialog';
import { SEARCH_ACCOUNT_TIP, type SearchAccount } from "../types/searchAccount";
import type { ThemeId } from '../types';
import type { UpdateInfo } from '../types/update';
import { availableThemes, DEFAULT_THEME } from '../themes';
import { UpdatesSection } from './settings/UpdatesSection';
import { SettingRange, SettingRow, SettingsGroup } from './settings/SettingHelp';
import {
  DEFAULT_SEARCH_DEFAULTS, LIFE_RES_OPTIONS, LISTING_STATUS_OPTIONS, MIN_MODE_OPTIONS, RARE_TIER_OPTIONS,
  type BaseTypeMode, type SearchDefaults,
} from '../utils/searchDefaults';
import {
  applyTransparency, clampTransparency, setSolidOnHover, setSolidOnShow, setTransparencyPreview, UI_TRANSPARENCY_MAX,
} from '../utils/transparency';
import { formatHotkey } from "../utils/hotkeys";

// Settings section type
export type SettingsSection = 'hotkeys' | 'display' | 'system' | 'search' | 'updates';


// Hotkey configuration (matches Rust HotkeyConfig)
interface HotkeyConfig {
  enabled: boolean;
  modifier: number;
  keycode: number;
  fonction: string;
  value?: string;
}

interface Props {
  onClose: () => void;
  currentTheme?: ThemeId;
  onThemeChange?: (theme: ThemeId) => void;
  onDescriptiveAffixLabelsChange?: (enabled: boolean) => void;
  /** section to open on (e.g. 'updates' from the header's Update pill) */
  initialSection?: SettingsSection;
  /** an update check found / cleared an update (keeps the header pill in sync) */
  onUpdateAvailableChange?: (info: UpdateInfo | null) => void;
  /** Settings → Search changed (the saved, repaired values) */
  onSearchDefaultsChange?: (defaults: SearchDefaults) => void;
  /** Searches as the user's account: their choice, and what GGG said last */
  searchAccount?: SearchAccount | null;
  onSearchAccountChange?: (useAccount: boolean) => void;
}

const BASE_TYPE_OPTIONS: { id: BaseTypeMode; label: string }[] = [
  { id: 'always', label: 'All items' },
  { id: 'normal_magic', label: 'Normal & magic items' },
  { id: 'never', label: 'Never' },
];

/** Settings order: the price checks first, then the rest as configured (a
 *  hotkey added in a later version is appended to older configs). */
const HOTKEY_ORDER = ['quickcheck', 'run', 'mapquickcheck', 'mapcheck'];
function sortHotkeys(hks: HotkeyConfig[]): HotkeyConfig[] {
  const rank = (f: string) => {
    const i = HOTKEY_ORDER.indexOf(f);
    return i < 0 ? HOTKEY_ORDER.length : i;
  };
  return hks
    .map((h, i) => ({ h, i }))
    .sort((a, b) => rank(a.h.fonction) - rank(b.h.fonction) || a.i - b.i)
    .map(({ h }) => h);
}

/** The hotkeys in groups, in this order (Dec 4 2026: one flat list of 11 was
 *  hard to scan). A hotkey not listed (added in a later version) goes in "More". */
const HOTKEY_GROUPS: { title: string; tip: string; fonctions: string[] }[] = [
  {
    title: 'Price Checks',
    tip: 'Hover over an item in the game and press the keys. Agora copies the item (it sends Ctrl+Alt+C) and reads it.',
    fonctions: ['quickcheck', 'run', 'mapquickcheck', 'mapcheck'],
  },
  {
    title: "Agora's Window",
    tip: 'Open or hide Agora. Hide Agora only works while Agora is open, so the game keeps that key the rest of the time.',
    fonctions: ['config', 'close', 'live'],
  },
  {
    title: 'Websites',
    tip: 'Open a website in your browser for the item under the cursor.',
    fonctions: ['wiki', 'ninja', 'coe'],
  },
  {
    title: 'More',
    tip: 'Other shortcuts.',
    fonctions: ['hideout', 'signal_summary'],
  },
];

/** The hotkeys of a group, in the group's order; "More" also takes any hotkey
 *  no group lists */
function hotkeysInGroup(all: HotkeyConfig[], group: (typeof HOTKEY_GROUPS)[number]): HotkeyConfig[] {
  const listed = new Set(HOTKEY_GROUPS.flatMap((g) => g.fonctions));
  const own = group.fonctions
    .map((f) => all.find((h) => h.fonction === f))
    .filter((h): h is HotkeyConfig => !!h);
  return group.title === 'More' ? [...own, ...all.filter((h) => !listed.has(h.fonction))] : own;
}

// Get display label for fonction identifier (names say what the key does,
// Dec 4 2026: "Open Ninja", "Hideout", "Signal Summary" didn't)
function getHotkeyLabel(fonction: string): string {
  const labels: Record<string, string> = {
    'run': 'Price Check',
    'quickcheck': 'Quick Price Check',
    'mapcheck': 'Map & Waystone Check',
    'mapquickcheck': 'Quick Map Check',
    'config': 'Open Settings',
    'close': 'Hide Agora',
    'wiki': 'Look Up on the Wiki',
    'ninja': 'Look Up on poe.ninja',
    'coe': 'Open in Craft of Exile',
    'hideout': 'Go to My Hideout',
    'signal_summary': 'Currency Signals Summary',
    'live': 'Open Live Searches',
  };
  return labels[fonction] || fonction;
}

/** Another hotkey with the same keys (the backend refuses two switched on) */
function clashWith(all: HotkeyConfig[], h: HotkeyConfig): HotkeyConfig | undefined {
  if (h.keycode === 0) return undefined;
  return all.find((o) => o.fonction !== h.fonction && o.keycode === h.keycode && o.modifier === h.modifier);
}

// Get description for fonction
function getHotkeyDescription(fonction: string): string {
  const descriptions: Record<string, string> = {
    'run': 'Price checks the item under the cursor: opens its search filters, Search runs it',
    'quickcheck': 'Price checks the item under the cursor and searches right away with the default filters. The Filters tab still shows what was searched, to adjust and search again.',
    'mapcheck': "Shows a map or waystone's mods in the colours of your marks (Mods view). Also works on PoE2 tablets.",
    'mapquickcheck': "Shows only the mods of the map, waystone or tablet under the cursor, in a small popup beside it, in the colours of your marks. Click a mod there to mark it. Closes when you click elsewhere or press the Hide Agora key.",
    'config': 'Opens Settings',
    'close': 'Hides Agora. Only while Agora is open, so the game keeps the key the rest of the time.',
    'wiki': 'Opens the PoE wiki page for the item under cursor',
    'ninja': 'Opens poe.ninja price page for the item under cursor',
    'coe': 'Opens Craft of Exile with the item data imported',
    'hideout': 'Sends /hideout command to the game chat',
    'signal_summary': 'Shows a summary of current currency buy/sell signals',
    'live': 'Shows Agora on the Live tab (new listings from your live searches)',
  };
  return descriptions[fonction] || '';
}

// Text size: every font size in src/styles is multiplied by --text-scale
function applyTextScaleCSS(percent: number) {
  document.documentElement.style.setProperty('--text-scale', String(percent / 100));
}

export function SettingsPanel(props: Props) {
  const [activeSection, setActiveSection] = createSignal<SettingsSection>(props.initialSection ?? 'hotkeys');
  // Already open and the header's Update pill is clicked -> jump to Updates
  createEffect(on(() => props.initialSection, (s) => { if (s) setActiveSection(s); }, { defer: true }));
  const [hotkeys, setHotkeys] = createSignal<HotkeyConfig[]>([]);
  const [capturingHotkey, setCapturingHotkey] = createSignal<string | null>(null);
  const [isSaving, setIsSaving] = createSignal(false);
  // Hotkey save/registration problems from the backend: duplicate combo
  // (set_hotkey rejects it) or a combo another app owns (apply_hotkeys reports it)
  const [hotkeyError, setHotkeyError] = createSignal<string | null>(null);
  /** A message on one hotkey's row (its keys clash, or saving it failed) */
  const [rowError, setRowError] = createSignal<{ fonction: string; text: string } | null>(null);
  // Display settings. Transparency: percent, 0 = solid (utils/transparency.ts)
  const [transparency, setTransparency] = createSignal(0);
  const [solidOnHover, setSolidOnHoverSignal] = createSignal(true);
  const [solidOnShow, setSolidOnShowSignal] = createSignal(true);
  const [textScale, setTextScale] = createSignal(100);
  const [autoCloseOnBlur, setAutoCloseOnBlur] = createSignal(true);
  const [descriptiveAffixLabels, setDescriptiveAffixLabels] = createSignal(false);
  // Start with Windows (in the tray): price alerts only run while Agora runs
  const [autostart, setAutostart] = createSignal(false);
  const [autostartError, setAutostartError] = createSignal<string | null>(null);
  invoke<boolean>("get_autostart").then(setAutostart).catch(() => {});
  const updateAutostart = async (enabled: boolean) => {
    setAutostartError(null);
    try {
      setAutostart(await invoke<boolean>("set_autostart", { enabled }));
    } catch (err) {
      setAutostartError(String(err));
      invoke<boolean>("get_autostart").then(setAutostart).catch(() => {});
    }
  };
  // Game install paths
  const [poe1Path, setPoe1Path] = createSignal<string>('');
  const [poe2Path, setPoe2Path] = createSignal<string>('');
  const [poe1PathValid, setPoe1PathValid] = createSignal<boolean | null>(null);
  const [poe2PathValid, setPoe2PathValid] = createSignal<boolean | null>(null);
  // Search defaults
  const [searchDefaults, setSearchDefaults] = createSignal<SearchDefaults>({ ...DEFAULT_SEARCH_DEFAULTS });

  // Suspend/resume global hotkeys when entering/exiting capture mode
  // Global hotkeys (RegisterHotKey) intercept keys at OS level before they reach the webview,
  // so we must temporarily unregister them during capture to let key events through
  // Uses on() with defer: true to skip the initial run on mount (capturingHotkey starts as null)
  // Without defer, mounting the settings panel triggers an unnecessary apply_hotkeys cycle
  // that can race with window hide/show operations and leave the close hotkey unregistered
  createEffect(on(capturingHotkey, (capturing) => {
    if (capturing !== null) {
      invoke('suspend_hotkeys').catch(e => console.error('Failed to suspend hotkeys:', e));
    } else {
      invoke('apply_hotkeys').catch(e => console.error('Failed to resume hotkeys:', e));
    }
  }, { defer: true }));

  // Restore hotkeys when settings panel unmounts IF they were suspended.
  // This handles the case where the user closes settings while in capture mode -
  // the createEffect would be disposed before it can call apply_hotkeys.
  // Only calls apply_hotkeys if capturingHotkey is non-null (hotkeys were suspended).
  // Without this guard, every unmount triggers an unnecessary apply_hotkeys cycle.
  onCleanup(() => {
    if (capturingHotkey() !== null) {
      invoke('apply_hotkeys').catch(e => console.error('Failed to restore hotkeys on cleanup:', e));
    }
  });

  // Load settings on mount
  onMount(async () => {
    // Load hotkeys
    try {
      const hks = await invoke<HotkeyConfig[]>('get_hotkeys');
      setHotkeys(sortHotkeys(hks));
    } catch (e) {
      console.error('Failed to load hotkeys:', e);
    }

    // Load transparency (already applied at startup by AppRefactored)
    try {
      setTransparency(clampTransparency(await invoke<number>('get_ui_transparency')));
      setSolidOnHoverSignal(await invoke<boolean>('get_ui_solid_on_hover'));
      setSolidOnShowSignal(await invoke<boolean>('get_ui_solid_on_show'));
    } catch (e) {
      console.error('Failed to load transparency:', e);
    }

    // Load text size
    try {
      const savedScale = await invoke<number>('get_text_scale');
      setTextScale(savedScale);
      applyTextScaleCSS(savedScale);
    } catch (e) {
      console.error('Failed to load text size:', e);
    }

    // Load auto-close on blur setting
    try {
      const autoClose = await invoke<boolean>('get_auto_close_on_blur');
      setAutoCloseOnBlur(autoClose);
    } catch (e) {
      console.error('Failed to load auto-close setting:', e);
    }

    // Load descriptive affix labels setting
    try {
      const descriptive = await invoke<boolean>('get_descriptive_affix_labels');
      setDescriptiveAffixLabels(descriptive);
    } catch (e) {
      console.error('Failed to load descriptive affix labels setting:', e);
    }

    // Load game install paths
    try {
      const savedPoe1Path = await invoke<string | null>('get_poe1_install_path');
      if (savedPoe1Path) {
        setPoe1Path(savedPoe1Path);
        // Validate the path
        const valid = await invoke<boolean>('validate_install_path', { path: savedPoe1Path, isPoe2: false });
        setPoe1PathValid(valid);
      }
    } catch (e) {
      console.error('Failed to load PoE1 install path:', e);
    }

    try {
      const savedPoe2Path = await invoke<string | null>('get_poe2_install_path');
      if (savedPoe2Path) {
        setPoe2Path(savedPoe2Path);
        // Validate the path
        const valid = await invoke<boolean>('validate_install_path', { path: savedPoe2Path, isPoe2: true });
        setPoe2PathValid(valid);
      }
    } catch (e) {
      console.error('Failed to load PoE2 install path:', e);
    }

    // Load search defaults
    try {
      const defaults = await invoke<SearchDefaults>('get_search_defaults');
      setSearchDefaults(defaults);
    } catch (e) {
      console.error('Failed to load search defaults:', e);
    }
  });

  // Transparency: preview while dragging, save once on release (no file write per step)
  const previewTransparency = (value: number) => {
    const v = clampTransparency(value);
    setTransparency(v);
    applyTransparency(v);
  };
  const saveTransparency = async (value: number) => {
    previewTransparency(value);
    try {
      await invoke('set_ui_transparency', { transparency: transparency() });
    } catch (e) {
      console.error('Failed to save transparency:', e);
    }
  };
  const updateSolidOnShow = async (enabled: boolean) => {
    setSolidOnShowSignal(enabled);
    setSolidOnShow(enabled);
    try {
      await invoke('set_ui_solid_on_show', { enabled });
    } catch (e) {
      console.error('Failed to save solid-on-show setting:', e);
    }
  };
  const updateSolidOnHover = async (enabled: boolean) => {
    setSolidOnHoverSignal(enabled);
    setSolidOnHover(enabled);
    try {
      await invoke('set_ui_solid_on_hover', { enabled });
    } catch (e) {
      console.error('Failed to save solid-on-hover setting:', e);
    }
  };
  // The mouse is over Agora while the slider is used, so "solid on hover" would
  // hide the result: show the real transparency while the slider is pointed at,
  // dragged (the pointer may leave its row) or focused from the keyboard.
  let sliderHovered = false;
  let sliderDragging = false;
  let sliderKeyboardFocus = false;
  const syncTransparencyPreview = () =>
    setTransparencyPreview(sliderHovered || sliderDragging || sliderKeyboardFocus);
  const endSliderDrag = () => {
    sliderDragging = false;
    syncTransparencyPreview();
  };
  onCleanup(() => {
    window.removeEventListener('pointerup', endSliderDrag);
    window.removeEventListener('pointercancel', endSliderDrag);
    setTransparencyPreview(false);
  });

  // Text size. While the slider is dragged with the mouse, only its value and a
  // sample line follow; the window changes size on release. Applying it live
  // resized and moved the slider under the cursor (its width, the readout and
  // the page all scale with the text), so the browser read a new value from the
  // moved track, applied that, and so on: it jittered and seemed stuck (user
  // report, Dec 4 2026). The keyboard still applies each step at once.
  const [textDragging, setTextDragging] = createSignal(false);
  const endTextDrag = () => {
    window.removeEventListener('pointerup', endTextDrag);
    window.removeEventListener('pointercancel', endTextDrag);
    if (!textDragging()) return;
    setTextDragging(false);
    // The value it was let go at (a release without a change fires no "change")
    applyTextScaleCSS(textScale());
  };
  onCleanup(endTextDrag);
  const startTextDrag = () => {
    setTextDragging(true);
    window.addEventListener('pointerup', endTextDrag);
    window.addEventListener('pointercancel', endTextDrag);
  };
  const previewTextScale = (value: number) => {
    setTextScale(value);
    if (!textDragging()) applyTextScaleCSS(value);
  };
  const saveTextScale = async (value: number) => {
    setTextScale(value);
    if (!textDragging()) applyTextScaleCSS(value);
    try {
      await invoke('set_text_scale', { scale: value });
    } catch (e) {
      console.error('Failed to save text size:', e);
    }
  };

  // Update auto-close on blur setting
  const [verifiedSearches, setVerifiedSearches] = createSignal(true);
  invoke<boolean>("get_verified_searches").then(setVerifiedSearches).catch(() => {});
  const updateVerifiedSearches = async (enabled: boolean) => {
    setVerifiedSearches(enabled);
    try {
      await invoke('set_verified_searches', { enabled });
    } catch (e) {
      console.error('Failed to save the verified searches setting:', e);
    }
  };

  const updateAutoCloseOnBlur = async (enabled: boolean) => {
    setAutoCloseOnBlur(enabled);
    try {
      await invoke('set_auto_close_on_blur', { enabled });
    } catch (e) {
      console.error('Failed to save auto-close setting:', e);
    }
  };

  const updateDescriptiveAffixLabels = async (enabled: boolean) => {
    setDescriptiveAffixLabels(enabled);
    props.onDescriptiveAffixLabelsChange?.(enabled);
    try {
      await invoke('set_descriptive_affix_labels', { enabled });
    } catch (e) {
      console.error('Failed to save descriptive affix labels setting:', e);
    }
  };

  // Handle key capture for hotkey input
  const handleKeyDown = (e: KeyboardEvent, fonction: string) => {
    if (capturingHotkey() !== fonction) return;
    e.preventDefault();
    e.stopPropagation();

    // Don't capture modifier-only keys
    const modifierOnlyKeys = [16, 17, 18, 91, 93]; // Shift, Ctrl, Alt, Win
    if (modifierOnlyKeys.includes(e.keyCode)) return;

    const modifier = (e.ctrlKey ? 0x2 : 0) | (e.altKey ? 0x1 : 0) | (e.shiftKey ? 0x4 : 0);
    const keycode = e.keyCode;

    updateHotkey(fonction, { modifier, keycode });
    setCapturingHotkey(null);
  };

  // Update a hotkey configuration
  const updateHotkey = async (fonction: string, updates: Partial<HotkeyConfig>) => {
    // Find current hotkey
    const current = hotkeys().find(h => h.fonction === fonction);
    if (!current) return;

    // Create updated hotkey
    const updated: HotkeyConfig = {
      ...current,
      ...updates,
    };

    // Update local state immediately
    setHotkeys(prev => prev.map(h => h.fonction === fonction ? updated : h));

    // Save to backend and apply immediately
    setIsSaving(true);
    setHotkeyError(null);
    setRowError(null);
    try {
      // Save the hotkey config (rejects a combo already used by another hotkey)
      await invoke('set_hotkey', {
        fonction: updated.fonction,
        enabled: updated.enabled,
        modifier: updated.modifier,
        keycode: updated.keycode,
      });

      // Apply hotkeys immediately (re-register all hotkeys); returns
      // "function: reason" for any that couldn't be registered
      const failures = await invoke<string[]>('apply_hotkeys');
      if (failures.length > 0) setHotkeyError(failures.join('\n'));
    } catch (e) {
      console.error('Failed to save/apply hotkey:', e);
      // On the hotkey's own row, with the other hotkey's name (the backend
      // names it by its id, e.g. 'quickcheck')
      setRowError({ fonction, text: String(e).replace(/'([a-z_]+)'/, (_, f: string) => getHotkeyLabel(f)) });
      // Revert on error
      setHotkeys(prev => prev.map(h => h.fonction === fonction ? current : h));
    } finally {
      setIsSaving(false);
    }
  };

  // Clear a hotkey
  const clearHotkey = (fonction: string) => {
    updateHotkey(fonction, { modifier: 0, keycode: 0 });
  };

  // Browse for PoE1 install path
  const browsePoe1Path = async () => {
    try {
      const selected = await open({
        directory: true,
        multiple: false,
        title: 'Select PoE1 Installation Folder',
      });
      if (selected && typeof selected === 'string') {
        await updatePoe1Path(selected);
      }
    } catch (e) {
      console.error('Failed to browse for PoE1 path:', e);
    }
  };

  // Browse for PoE2 install path
  const browsePoe2Path = async () => {
    try {
      const selected = await open({
        directory: true,
        multiple: false,
        title: 'Select PoE2 Installation Folder',
      });
      if (selected && typeof selected === 'string') {
        await updatePoe2Path(selected);
      }
    } catch (e) {
      console.error('Failed to browse for PoE2 path:', e);
    }
  };

  // Update PoE1 install path
  const updatePoe1Path = async (path: string) => {
    setPoe1Path(path);
    setPoe1PathValid(null); // Reset validation while checking

    if (!path) {
      await invoke('set_poe1_install_path', { path: null });
      setPoe1PathValid(null);
      return;
    }

    try {
      // Validate the path
      const valid = await invoke<boolean>('validate_install_path', { path, isPoe2: false });
      setPoe1PathValid(valid);

      // Save regardless of validation (user might be mid-setup)
      await invoke('set_poe1_install_path', { path });
    } catch (e) {
      console.error('Failed to save PoE1 install path:', e);
      setPoe1PathValid(false);
    }
  };

  // Update PoE2 install path
  const updatePoe2Path = async (path: string) => {
    setPoe2Path(path);
    setPoe2PathValid(null); // Reset validation while checking

    if (!path) {
      await invoke('set_poe2_install_path', { path: null });
      setPoe2PathValid(null);
      return;
    }

    try {
      // Validate the path
      const valid = await invoke<boolean>('validate_install_path', { path, isPoe2: true });
      setPoe2PathValid(valid);

      // Save regardless of validation (user might be mid-setup)
      await invoke('set_poe2_install_path', { path });
    } catch (e) {
      console.error('Failed to save PoE2 install path:', e);
      setPoe2PathValid(false);
    }
  };

  // Clear a path
  const clearPoe1Path = async () => {
    await updatePoe1Path('');
  };

  const clearPoe2Path = async () => {
    await updatePoe2Path('');
  };

  // Update search defaults
  const updateSearchDefaults = async (updates: Partial<SearchDefaults>) => {
    const newDefaults = { ...searchDefaults(), ...updates };
    setSearchDefaults(newDefaults);
    try {
      await invoke('set_search_defaults', { defaults: newDefaults });
      // The backend repairs values and keeps the legacy on/off in step
      const saved = await invoke<SearchDefaults>('get_search_defaults');
      setSearchDefaults(saved);
      props.onSearchDefaultsChange?.(saved);
    } catch (e) {
      console.error('Failed to save search defaults:', e);
    }
  };

  /** Two (or a few) choices side by side, one chosen */
  const Segmented = <T,>(p: { label: string; options: { value: T; label: string }[]; value: T; onChange: (v: T) => void }) => (
    <div class="settings-seg" role="radiogroup" aria-label={p.label}>
      <For each={p.options}>
        {(o) => (
          <button
            type="button"
            role="radio"
            aria-checked={p.value === o.value}
            class="settings-seg__btn"
            classList={{ 'settings-seg__btn--on': p.value === o.value }}
            onClick={() => p.onChange(o.value)}
          >
            {o.label}
          </button>
        )}
      </For>
    </div>
  );
  const [confirmRestore, setConfirmRestore] = createSignal(false);

  // One on/off switch, the same everywhere
  // (`refuse`: the change isn't allowed right now; the switch goes straight
  // back, since the browser has already flipped it)
  const Toggle = (p: { id?: string; checked: boolean; label?: string; onChange: (v: boolean) => void; refuse?: (v: boolean) => boolean }) => (
    <label class="toggle-switch">
      <input
        id={p.id}
        type="checkbox"
        checked={p.checked}
        aria-label={p.label}
        onChange={(e) => {
          const el = e.currentTarget;
          if (p.refuse?.(el.checked)) {
            el.checked = p.checked;
            return;
          }
          p.onChange(el.checked);
        }}
      />
      <span class="toggle-slider"></span>
    </label>
  );

  const TABS: { id: SettingsSection; label: string }[] = [
    { id: 'hotkeys', label: 'Hotkeys' },
    { id: 'display', label: 'Display' },
    { id: 'system', label: 'System' },
    { id: 'search', label: 'Search' },
    { id: 'updates', label: 'Updates' },
  ];

  /** One game's install path: name + status, then the path field */
  /** Settings → System → Find: the game folder in the usual places */
  const findInstallPath = async (isPoe2: boolean): Promise<boolean> => {
    try {
      const found = await invoke<string | null>('detect_install_path', { isPoe2 });
      if (!found) return false;
      if (isPoe2) await updatePoe2Path(found);
      else await updatePoe1Path(found);
      return true;
    } catch (e) {
      console.error('Failed to look for the game folder:', e);
      return false;
    }
  };
  // Pinned: "Hide When You Click the Game" doesn't apply (System tab)
  const [pinnedNow, setPinnedNow] = createSignal(false);
  invoke<boolean>('get_window_pinned').then(setPinnedNow).catch(() => {});
  // Re-read on opening Display / System: the title bar's pin can change it
  // while Settings is open
  createEffect(on(activeSection, (s) => {
    if (s === 'display' || s === 'system') invoke<boolean>('get_window_pinned').then(setPinnedNow).catch(() => {});
  }, { defer: true }));
  /** Agora hides on a click in the game (unpinned, "Hide When You Click the
   *  Game" on), so it's solid for as long as it's seen: Transparency only
   *  shows while pinned (it's held solid after a check, then the click that
   *  ends the hold hides it) */
  const hidesOnGameClick = () => !pinnedNow() && autoCloseOnBlur();

  /** A game folder: found / not a game folder / not set, Browse, Find (the
   *  usual places, as at startup), and a reminder that the game files are read
   *  at the next start */
  const PathRow = (p: {
    game: string;
    id: string;
    placeholder: string;
    path: string;
    valid: boolean | null;
    onInput: (v: string) => void;
    onBrowse: () => void;
    onClear: () => void;
    /** Looks in the usual places; true when it found and set the folder */
    onFind: () => Promise<boolean>;
  }) => {
    const [finding, setFinding] = createSignal(false);
    const [notFound, setNotFound] = createSignal(false);
    const [changed, setChanged] = createSignal(false);
    const touched = <A extends unknown[]>(f: (...a: A) => unknown) => (...a: A) => {
      setChanged(true);
      setNotFound(false);
      f(...a);
    };
    const find = async () => {
      setFinding(true);
      setNotFound(false);
      try {
        const found = await p.onFind();
        if (found) setChanged(true);
        else setNotFound(true);
      } finally {
        setFinding(false);
      }
    };
    return (
      <SettingRow
        label={p.game}
        for={p.id}
        status={
          <span
            class={`settings-status ${p.valid === true ? 'settings-status--ok' : p.valid === false && p.path ? 'settings-status--bad' : 'settings-status--none'}`}
          >
            {p.valid === true ? '✓ Found' : p.valid === false && p.path ? '✗ Not a game folder' : p.path ? 'Checking…' : 'Not set'}
          </span>
        }
        note={
          <>
            <div class="settings-path">
              <input
                id={p.id}
                type="text"
                class="tf-input tf-input--text settings-path__input"
                placeholder={p.placeholder}
                value={p.path}
                onInput={(e) => touched(p.onInput)(e.currentTarget.value)}
              />
              <Show when={p.valid !== true}>
                <button type="button" class="settings-btn" onClick={find} disabled={finding()} data-tip="Look in the usual places (Steam, the standalone and Epic installs)">
                  {finding() ? 'Looking…' : 'Find'}
                </button>
              </Show>
              <button type="button" class="settings-btn" onClick={touched(p.onBrowse)}>Browse</button>
              <span class="settings-icon-slot">
                <Show when={p.path}>
                  <button type="button" class="settings-icon-btn" onClick={touched(p.onClear)} aria-label={`Clear the ${p.game} folder`} data-tip="Clear">
                    ✕
                  </button>
                </Show>
              </span>
            </div>
            <Show when={notFound()}>
              <p class="settings-hint">Not found in the usual places. Use Browse to pick the folder the game is installed in.</p>
            </Show>
            <Show when={p.valid === false && p.path}>
              <p class="settings-error">No Path of Exile game files here (Content.ggpk, or a Bundles2 folder for Steam and Epic).</p>
            </Show>
            <Show when={changed() && p.valid === true}>
              <p class="settings-hint">Agora reads the game files the next time it starts.</p>
            </Show>
          </>
        }
      />
    );
  };

  return (
    <div class="settings-panel flex flex-col flex-1 h-full overflow-hidden">
      {/* Header with back button and title */}
      <div class="settings-header">
        <button onClick={props.onClose} class="settings-back-btn">
          <svg class="w-4 h-4" fill="none" stroke="currentColor" viewBox="0 0 24 24" aria-hidden="true">
            <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M15 19l-7-7 7-7" />
          </svg>
          <span>Back</span>
        </button>
        <h2 class="settings-title">Settings</h2>
      </div>

      {/* Tabs */}
      <div class="settings-tabs" role="tablist" aria-label="Settings sections">
        <For each={TABS}>
          {(t) => (
            <button
              type="button"
              role="tab"
              aria-selected={activeSection() === t.id}
              class={`settings-tab ${activeSection() === t.id ? 'active' : ''}`}
              onClick={() => setActiveSection(t.id)}
            >
              {t.label}
            </button>
          )}
        </For>
      </div>

      {/* Content: one column of groups, kept to a readable width so each
          control stays near its name in a wide window */}
      <div class="settings-content flex-1 overflow-auto" role="tabpanel">
        <div class="settings-page">
          <Show when={activeSection() === 'updates'}>
            <UpdatesSection onAvailableChange={props.onUpdateAvailableChange} />
          </Show>

          {/* ---------------- Hotkeys ---------------- */}
          <Show when={activeSection() === 'hotkeys'}>
            <Show when={hotkeyError()}>
              <p class="settings-alert" role="alert">{hotkeyError()}</p>
            </Show>
            {/* Groups (Dec 4 2026, was one list of 11). The wrapper is what
                Getting Started's hotkeys step frames. */}
            <div class="hotkey-groups" data-guide="settings.hotkeys">
              <For each={HOTKEY_GROUPS}>
                {(group, gi) => (
                  <SettingsGroup
                    title={group.title}
                    tip={gi() === 0
                      ? [
                          { text: group.tip },
                          {
                            title: "Setting a hotkey",
                            text: "Click a key box and press the keys you want. Changes apply at once. The switch turns a hotkey off without forgetting its keys.",
                          },
                        ]
                      : [{ text: group.tip }]}
                  >
                    <For each={hotkeysInGroup(hotkeys(), group)}>
                      {(hotkey) => {
                        const isCapturing = () => capturingHotkey() === hotkey.fonction;
                        const name = () => getHotkeyLabel(hotkey.fonction);
                        /** Another hotkey, switched on, with the same keys */
                        const clash = () => {
                          const other = clashWith(hotkeys(), hotkey);
                          return other && other.enabled && !hotkey.enabled ? other : undefined;
                        };
                        const error = () => (rowError()?.fonction === hotkey.fonction ? rowError()!.text : null);
                        /** Switching on with the same keys as a hotkey that's on: refused here,
                         *  with the reason on this row (the backend would refuse it too) */
                        const refuseOn = (on: boolean) => {
                          const other = clash();
                          if (!on || !other) return false;
                          setRowError({
                            fonction: hotkey.fonction,
                            text: `${getHotkeyLabel(other.fonction)} uses these keys. Pick other keys first: click the key box and press them.`,
                          });
                          return true;
                        };
                        return (
                          <SettingRow
                            label={name()}
                            tip={getHotkeyDescription(hotkey.fonction) || undefined}
                            lead={
                              <Toggle
                                checked={hotkey.enabled}
                                label={`${name()} on / off`}
                                refuse={refuseOn}
                                onChange={(on) => void updateHotkey(hotkey.fonction, { enabled: on })}
                              />
                            }
                            note={error() || clash()
                              ? (
                                <span class="hotkey-note" role={error() ? "alert" : undefined}>
                                  {error() ?? `Same keys as ${getHotkeyLabel(clash()!.fonction)}: pick other keys before switching this on.`}
                                </span>
                              )
                              : undefined}
                          >
                            <input
                              type="text"
                              readonly
                              class="hotkey-input"
                              classList={{
                                'hotkey-input--capturing': isCapturing(),
                                'hotkey-input--clash': !!clash(),
                              }}
                              aria-label={`${name()} hotkey`}
                              value={isCapturing() ? 'Press keys…' : formatHotkey(hotkey.modifier, hotkey.keycode)}
                              onFocus={() => setCapturingHotkey(hotkey.fonction)}
                              onBlur={() => {
                                // Delay clearing so keydown can process first
                                // (ESC triggers blur before keydown finishes in some browsers)
                                setTimeout(() => {
                                  if (capturingHotkey() === hotkey.fonction) {
                                    setCapturingHotkey(null);
                                  }
                                }, 50);
                              }}
                              onKeyDown={(e) => handleKeyDown(e, hotkey.fonction)}
                            />
                            {/* The slot is kept when there's nothing to clear, so every
                                key field lines up */}
                            <span class="settings-icon-slot">
                              <Show when={hotkey.keycode !== 0 && hotkey.enabled}>
                                <button
                                  type="button"
                                  onClick={() => clearHotkey(hotkey.fonction)}
                                  class="settings-icon-btn"
                                  aria-label={`Clear the ${name()} hotkey`}
                                  data-tip="Clear hotkey"
                                >
                                  ✕
                                </button>
                              </Show>
                            </span>
                          </SettingRow>
                        );
                      }}
                    </For>
                  </SettingsGroup>
                )}
              </For>
            </div>
            <Show when={isSaving()}>
              <p class="settings-hint" role="status">Saving…</p>
            </Show>
          </Show>

          {/* ---------------- Display ---------------- */}
          <Show when={activeSection() === 'display'}>
            <SettingsGroup title="Overlay">
              <SettingRow
                label="Transparency"
                for="settings-transparency"
                class={hidesOnGameClick() ? "settings-row--idle" : undefined}
                note={hidesOnGameClick()
                  ? <span class="settings-hint">Only while pinned: Agora hides when you click the game (Settings → System)</span>
                  : undefined}
                tip={`Lets the game show through Agora. Slide left to make it more transparent, up to ${UI_TRANSPARENCY_MAX}% so it never disappears completely. Everything fades together: panels, text and icons. The Trade Site tab stays solid.`}
              >
                {/* Like PoE's map transparency: the bar is full when solid and
                    sliding left makes Agora more transparent, so the slider's
                    value is the opacity (100 - transparency), 1% steps. While
                    it's pointed at, dragged or keyboard-focused, the real
                    transparency shows even with "solid on hover". */}
                <div
                  class="settings-range-preview"
                  onPointerEnter={() => { sliderHovered = true; syncTransparencyPreview(); }}
                  onPointerLeave={() => { sliderHovered = false; syncTransparencyPreview(); }}
                >
                  <SettingRange
                    id="settings-transparency"
                    min={100 - UI_TRANSPARENCY_MAX}
                    max={100}
                    step={1}
                    value={100 - transparency()}
                    display={transparency() === 0 ? 'Solid' : `${Math.round(transparency())}% transparent`}
                    onInput={(v) => previewTransparency(100 - v)}
                    onChange={(v) => saveTransparency(100 - v)}
                    onReset={transparency() !== 0 ? () => saveTransparency(0) : undefined}
                    resetTip="Make Agora solid again"
                    inputProps={{
                      onPointerDown: () => {
                        sliderDragging = true;
                        syncTransparencyPreview();
                        window.addEventListener('pointerup', endSliderDrag, { once: true });
                        window.addEventListener('pointercancel', endSliderDrag, { once: true });
                      },
                      onFocus: (e) => {
                        sliderKeyboardFocus = e.currentTarget.matches(':focus-visible');
                        syncTransparencyPreview();
                      },
                      onBlur: () => { sliderKeyboardFocus = false; syncTransparencyPreview(); },
                    }}
                  />
                </div>
              </SettingRow>
              <SettingRow
                label="Solid While the Mouse Is Over Agora"
                for="settings-solid-on-hover"
                class={transparency() === 0 ? "settings-row--sub settings-row--idle" : "settings-row--sub"}
                status={transparency() === 0 ? <span class="settings-hint">When Agora is see-through</span> : undefined}
                tip="Agora turns solid when you point at it to read or click, and fades back when the mouse returns to the game. Only matters when Transparency is above Solid. While you point at the Transparency slider, Agora shows its value so you can judge it."
              >
                <Toggle id="settings-solid-on-hover" checked={solidOnHover()} onChange={updateSolidOnHover} />
              </SettingRow>
              <SettingRow
                label="Solid Until You Click Elsewhere"
                for="settings-solid-on-show"
                class={transparency() === 0 ? "settings-row--sub settings-row--idle" : "settings-row--sub"}
                status={transparency() === 0 ? <span class="settings-hint">When Agora is see-through</span> : undefined}
                tip="When a price check, map check or another shortcut shows something in Agora, it turns solid and stays solid, wherever the mouse is, until you click outside it (back in the game, for example). Then Agora hides or fades as usual. Only matters when Transparency is above Solid."
              >
                <Toggle id="settings-solid-on-show" checked={solidOnShow()} onChange={updateSolidOnShow} />
              </SettingRow>
            </SettingsGroup>

            <SettingsGroup title="Text">
              <SettingRow
                label="Text Size"
                for="settings-text-scale"
                tip="Scales all text from 80% to 150%; spacing and layout stay the same."
              >
                <SettingRange
                  id="settings-text-scale"
                  min={80}
                  max={150}
                  step={5}
                  value={textScale()}
                  display={`${Math.round(textScale())}%`}
                  onInput={previewTextScale}
                  onChange={saveTextScale}
                  onReset={textScale() !== 100 ? () => saveTextScale(100) : undefined}
                  resetTip="Reset to 100%"
                  inputProps={{ onPointerDown: startTextDrag }}
                />
              </SettingRow>
              {/* While dragging: the size it'll be, without moving the slider */}
              <Show when={textDragging()}>
                <p
                  class="settings-text-sample"
                  aria-hidden="true"
                  style={{ "font-size": `${(13 * textScale()) / 100}px` }}
                >
                  Price check, search, compare: text at {Math.round(textScale())}%
                </p>
              </Show>
              <SettingRow
                label="Descriptive Affix Labels"
                for="settings-affix-labels"
                tip="Shows full affix names (T5 Prefix, Implicit) instead of abbreviations (P5, Imp)."
                status={<span class="settings-example" aria-label={`Labels now read like ${descriptiveAffixLabels() ? "T5 Prefix" : "P5"}`}>{descriptiveAffixLabels() ? "T5 Prefix" : "P5"}</span>}
              >
                <Toggle id="settings-affix-labels" checked={descriptiveAffixLabels()} onChange={updateDescriptiveAffixLabels} />
              </SettingRow>
            </SettingsGroup>

            <SettingsGroup title="Theme" tip={[{ text: "Applies at once and is remembered. Every theme keeps the same layout, game colours and contrast rules." }]}>
              <div class="settings-themes" role="radiogroup" aria-label="Theme">
                <For each={availableThemes}>
                  {(theme) => {
                    const on = () => (props.currentTheme ?? DEFAULT_THEME) === theme.id;
                    return (
                      <button
                        type="button"
                        role="radio"
                        aria-checked={on()}
                        class="settings-theme"
                        classList={{ 'settings-theme--on': on() }}
                        onClick={() => props.onThemeChange?.(theme.id as ThemeId)}
                      >
                        <span class="settings-theme__swatch" data-theme={theme.id} aria-hidden="true">
                          <span /><span /><span />
                        </span>
                        <span class="settings-theme__text">
                          <span class="settings-theme__name">
                            {theme.name}
                            <Show when={on()}><span class="settings-theme__check"> ✓</span></Show>
                          </span>
                          <span class="settings-theme__desc">{theme.description}</span>
                        </span>
                      </button>
                    );
                  }}
                </For>
              </div>
            </SettingsGroup>
          </Show>

          {/* ---------------- System ---------------- */}
          <Show when={activeSection() === 'system'}>
            <SettingsGroup title="Window">
              <SettingRow
                label="Start with Windows"
                for="settings-autostart"
                tip="Starts Agora quietly in the tray when you sign in, so hotkeys, live searches and price alerts are ready."
                note={autostartError() ? <p class="settings-error" role="alert">{autostartError()}</p> : undefined}
              >
                <Toggle id="settings-autostart" checked={autostart()} onChange={updateAutostart} />
              </SettingRow>
              <SettingRow
                label="Verified Searches"
                for="settings-verified-searches"
                tip="Searches run in a separate browser view that has passed Cloudflare's check, up to GGG's posted limits. Off: Agora searches directly and stops at 28 requests (searches and result pages) in 15 minutes, because Cloudflare blocks it for 10 minutes after 30."
              >
                <Toggle id="settings-verified-searches" checked={verifiedSearches()} onChange={updateVerifiedSearches} />
              </SettingRow>
              <SettingRow
                label="Search With Your Account (Recommended)"
                for="settings-search-account"
                class={verifiedSearches() ? "settings-row--sub" : "settings-row--sub settings-row--idle"}
                tip={SEARCH_ACCOUNT_TIP}
                note={props.searchAccount?.choice && props.searchAccount.signed_in === false
                  ? "Searches are signed out right now: log in on the Trade Site tab."
                  : props.searchAccount?.choice === false && props.searchAccount.signed_in
                    ? "GGG still sees your searches as your account's. Agora tries to sign them out after each search."
                    : undefined}
              >
                <Toggle
                  id="settings-search-account"
                  checked={props.searchAccount?.choice ?? props.searchAccount?.signed_in ?? false}
                  onChange={(on) => props.onSearchAccountChange?.(on)}
                />
              </SettingRow>
              <SettingRow
                label="Hide When You Click the Game"
                for="settings-close-on-blur"
                tip="Agora hides when you click back into the game, and comes back with your next price check. Not while it's pinned (the pin in the title bar keeps it open)."
                class={pinnedNow() ? "settings-row--idle" : undefined}
                status={pinnedNow() ? <span class="settings-hint">Pinned: Agora stays open</span> : undefined}
              >
                <Toggle id="settings-close-on-blur" checked={autoCloseOnBlur()} onChange={updateAutoCloseOnBlur} />
              </SettingRow>
            </SettingsGroup>

            <SettingsGroup title="Game Folders" guide="settings.game-paths" tip={[
              {
                title: "Why set these",
                text: "Agora reads item bases, mods and words from your game files, so its data stays current after every patch.",
              },
              {
                title: "About game data updates",
                items: [
                  "Updates run automatically at startup when the game files have changed",
                  "They're skipped while the game is running",
                  "Works with standalone (Content.ggpk) and Steam / Epic (Bundles2) installs",
                ],
              },
            ]}>
              <PathRow
                game="Path of Exile 1"
                id="settings-poe1-path"
                placeholder="C:\Program Files (x86)\Steam\steamapps\common\Path of Exile"
                path={poe1Path()}
                valid={poe1PathValid()}
                onInput={updatePoe1Path}
                onBrowse={browsePoe1Path}
                onClear={clearPoe1Path}
                onFind={() => findInstallPath(false)}
              />
              <PathRow
                game="Path of Exile 2"
                id="settings-poe2-path"
                placeholder="C:\Program Files (x86)\Steam\steamapps\common\Path of Exile 2"
                path={poe2Path()}
                valid={poe2PathValid()}
                onInput={updatePoe2Path}
                onBrowse={browsePoe2Path}
                onClear={clearPoe2Path}
                onFind={() => findInstallPath(true)}
              />
            </SettingsGroup>
          </Show>

          {/* ---------------- Search ---------------- */}
          <Show when={activeSection() === 'search'}>
            <SettingsGroup title="Listings" tip={[
              { text: "How a price check's trade search starts. Each search can still change these in the Filters tab." },
            ]}>
              <SettingRow
                label="Listing Type"
                for="settings-listing-status"
                tip="Which listings a search shows, as the trade site's Listing filter. Changing it for one search lasts until Agora closes; this is where each session starts."
              >
                <select
                  id="settings-listing-status"
                  class="tf-input tf-input--select settings-select"
                  onChange={(e) => updateSearchDefaults({ listing_status: e.currentTarget.value })}
                >
                  <For each={LISTING_STATUS_OPTIONS}>
                    {(o) => <option value={o.id} selected={o.id === searchDefaults().listing_status}>{o.label}</option>}
                  </For>
                </select>
              </SettingRow>
              <SettingRow
                label="One Listing per Seller"
                for="settings-collapse-by-account"
                tip="Shows each seller's cheapest matching listing only (the trade site's Collapse Listings by Account), so one seller with many copies can't fill the results. Buying still finds the exact listing."
              >
                <Toggle
                  id="settings-collapse-by-account"
                  checked={searchDefaults().collapse_by_account}
                  onChange={(v) => updateSearchDefaults({ collapse_by_account: v })}
                />
              </SettingRow>
            </SettingsGroup>

            <SettingsGroup title="Item Filters" tip={[
              {
                items: [
                  "Unique items always search by name (Category, Base Type and Rarity don't apply)",
                  "Maps and waystones always search by their base",
                ],
              },
            ]}>
              <SettingRow
                label="Include Category"
                for="settings-include-category"
                tip="Filters by item category (e.g. Rings, Body Armours)."
              >
                <Toggle
                  id="settings-include-category"
                  checked={searchDefaults().include_category}
                  onChange={(v) => updateSearchDefaults({ include_category: v })}
                />
              </SettingRow>
              <SettingRow
                label="Base Type"
                for="settings-base-type-mode"
                tip={[
                  { text: "Which items search by their exact base (e.g. Breach Ring, Astral Plate)." },
                  {
                    items: [
                      "All items: rares too, for when the base matters (a ring's implicit, an armour's defences)",
                      "Normal & magic items: rares and jewels search without it, since their mods set the price",
                      "Never: no item does",
                    ],
                  },
                ]}
              >
                <select
                  id="settings-base-type-mode"
                  class="tf-input tf-input--select settings-select"
                  onChange={(e) => updateSearchDefaults({ base_type_mode: e.currentTarget.value as BaseTypeMode })}
                >
                  <For each={BASE_TYPE_OPTIONS}>
                    {(o) => <option value={o.id} selected={o.id === searchDefaults().base_type_mode}>{o.label}</option>}
                  </For>
                </select>
              </SettingRow>
              <SettingRow
                label="Include Rarity"
                for="settings-include-rarity"
                tip="Filters by rarity (Normal, Magic, Rare)."
              >
                <Toggle
                  id="settings-include-rarity"
                  checked={searchDefaults().include_rarity}
                  onChange={(v) => updateSearchDefaults({ include_rarity: v })}
                />
              </SettingRow>
              <SettingRow
                label="Fractured Mods"
                tip="How a fractured mod is searched at first. Fractured only: items with that mod fractured. Any source: the stat from any mod (wider results). Switch it per mod by clicking its Frac / Exp badge."
              >
                <Segmented
                  label="Fractured Mods"
                  options={[
                    { value: true, label: "Fractured only" },
                    { value: false, label: "Any source" },
                  ]}
                  value={searchDefaults().search_fractured_as_fractured}
                  onChange={(v) => updateSearchDefaults({ search_fractured_as_fractured: v })}
                />
              </SettingRow>
              <SettingRow
                label="Desecrated Mods"
                tip="Path of Exile 2. How a revealed desecrated mod is searched at first. Desecrated only: items with that mod desecrated. Any source: the stat from any mod (wider results). Switch it per mod by clicking its Desecrated badge."
                status={<span class="settings-tag">PoE2</span>}
              >
                <Segmented
                  label="Desecrated Mods"
                  options={[
                    { value: true, label: "Desecrated only" },
                    { value: false, label: "Any source" },
                  ]}
                  value={searchDefaults().search_desecrated_as_desecrated}
                  onChange={(v) => updateSearchDefaults({ search_desecrated_as_desecrated: v })}
                />
              </SettingRow>
            </SettingsGroup>

            <SettingsGroup title="Mods" tip={[
              { text: "Which of an item's mods a price check starts with, and their minimums. Applies from the next price check (both the quick check and the one that opens the filters); each search can still change them in the Filters tab." },
              {
                title: "Always, whatever is set here",
                items: [
                  "Fractured and essence mods on rares are searched",
                  "Implicits of corrupted rares are searched",
                  "A minimum is never stricter than the item's own roll",
                  "Unique items search by name (their rolls: see Uniques below)",
                ],
              },
            ]}>
              <SettingRow
                label="Rare Mods"
                for="settings-rare-max-tier"
                tip={[
                  { text: "Which of a rare item's prefixes and suffixes start enabled, by tier (T1 = the best rolls)." },
                  {
                    items: [
                      "T1 only: the narrowest search, for items whose value is in a few top mods",
                      "T1–T2: the default",
                      "T1–T3: a wider comparison, more mods have to match",
                    ],
                  },
                ]}
              >
                <select
                  id="settings-rare-max-tier"
                  class="tf-input tf-input--select settings-select"
                  onChange={(e) => updateSearchDefaults({ rare_max_tier: Number(e.currentTarget.value) })}
                >
                  <For each={RARE_TIER_OPTIONS}>
                    {(o) => <option value={o.id} selected={o.id === searchDefaults().rare_max_tier}>{o.label}</option>}
                  </For>
                </select>
              </SettingRow>
              <SettingRow
                label="Use the 3 Best Mods When None Qualify"
                for="settings-rare-fallback"
                tip="A rare with no mod of those tiers starts with its 3 best-tier mods instead. Off: it starts with no mods selected, and the quick price check asks you to pick them."
              >
                <Toggle
                  id="settings-rare-fallback"
                  checked={searchDefaults().rare_best_mods_fallback}
                  onChange={(v) => updateSearchDefaults({ rare_best_mods_fallback: v })}
                />
              </SettingRow>
              <SettingRow
                label="Starting Minimum"
                for="settings-min-mode"
                tip={[
                  { text: "The minimum each enabled mod is searched with (rares, magic items, flasks and jewels)." },
                  {
                    items: [
                      "Bottom of the mod's tier: compares with items of the same tier (a 95 life roll in the 90–99 tier searches 90+)",
                      "The item's own roll: items at least as good as this one (95+)",
                      "A percentage below its roll: a little room, as many players set by hand (10% below 95 = 85+)",
                    ],
                  },
                ]}
              >
                <select
                  id="settings-min-mode"
                  class="tf-input tf-input--select settings-select"
                  onChange={(e) => updateSearchDefaults({ min_mode: e.currentTarget.value as SearchDefaults['min_mode'] })}
                >
                  <For each={MIN_MODE_OPTIONS}>
                    {(o) => <option value={o.id} selected={o.id === searchDefaults().min_mode}>{o.label}</option>}
                  </For>
                </select>
              </SettingRow>
              <Show when={searchDefaults().min_mode === 'below_own'}>
                <SettingRow
                  class="settings-row--sub"
                  label="Below the Roll By"
                  for="settings-min-below-pct"
                  tip="How far below the item's own roll the minimum starts. Rounded down, so whole numbers stay whole. Mods with two numbers (Adds 10 to 20) use their average, as the trade site does."
                >
                  <SettingRange
                    id="settings-min-below-pct"
                    min={1}
                    max={50}
                    step={1}
                    value={searchDefaults().min_below_pct}
                    display={`${Math.round(searchDefaults().min_below_pct)}%`}
                    onInput={(v) => setSearchDefaults({ ...searchDefaults(), min_below_pct: v })}
                    onChange={(v) => updateSearchDefaults({ min_below_pct: v })}
                    onReset={searchDefaults().min_below_pct !== 10 ? () => updateSearchDefaults({ min_below_pct: 10 }) : undefined}
                    resetTip="Reset to 10%"
                  />
                </SettingRow>
              </Show>
              <SettingRow
                label="Life and Resistances"
                for="settings-life-res-mode"
                tip={[
                  { text: "How enabled life and resistance mods are searched." },
                  {
                    items: [
                      "Each mod: every line on its own, as on the item",
                      "Totals: the trade site's total life and total resistance instead, which is what buyers compare. The total counts every source on the item (Strength for life, mods that weren't enabled), so it can be stricter than the lines. Fractured lines and lines of a two-line mod stay as they are.",
                    ],
                  },
                ]}
              >
                <select
                  id="settings-life-res-mode"
                  class="tf-input tf-input--select settings-select"
                  onChange={(e) => updateSearchDefaults({ life_res_mode: e.currentTarget.value as SearchDefaults['life_res_mode'] })}
                >
                  <For each={LIFE_RES_OPTIONS}>
                    {(o) => <option value={o.id} selected={o.id === searchDefaults().life_res_mode}>{o.label}</option>}
                  </For>
                </select>
              </SettingRow>
            </SettingsGroup>

            {/* Uniques: how their rolls are searched (Dec 5 2026, after
                comparing with Awakened PoE Trade and Exiled Exchange 2) */}
            <SettingsGroup title="Uniques" tip={[
              { text: "How a unique's rolls are searched. A unique always searches by name; every roll is shown as a result column either way, so you can compare and sort by it." },
            ]}>
              <SettingRow
                label="Filter Every Roll"
                for="settings-unique-filter-all"
                tip={[
                  { text: "Off: a unique's rolls are filtered when it has 3 or fewer of them; with more, none are (each must be at least yours, so few listings would be left, mostly better-rolled ones). On: every roll is filtered." },
                ]}
              >
                <Toggle
                  id="settings-unique-filter-all"
                  checked={searchDefaults().unique_filter_all_rolls}
                  onChange={(v) => updateSearchDefaults({ unique_filter_all_rolls: v })}
                />
              </SettingRow>
              <SettingRow
                label="Roll Tolerance"
                for="settings-unique-tolerance"
                tip={[
                  { text: "How far below your roll a filtered roll's minimum starts, as a share of the roll's whole range, so copies rolled almost as well count too. 10% of Strength 40–50 is 1: a 44 searches 43+. 0% = exactly your roll. A perfect roll is always searched exactly." },
                ]}
              >
                <SettingRange
                  id="settings-unique-tolerance"
                  min={0}
                  max={50}
                  step={1}
                  value={searchDefaults().unique_roll_tolerance}
                  display={searchDefaults().unique_roll_tolerance === 0 ? "Exact" : `${Math.round(searchDefaults().unique_roll_tolerance)}% of range`}
                  onInput={(v) => setSearchDefaults({ ...searchDefaults(), unique_roll_tolerance: v })}
                  onChange={(v) => updateSearchDefaults({ unique_roll_tolerance: v })}
                  onReset={searchDefaults().unique_roll_tolerance !== 10 ? () => updateSearchDefaults({ unique_roll_tolerance: 10 }) : undefined}
                  resetTip="Reset to 10%"
                />
              </SettingRow>
            </SettingsGroup>

            {/* Two steps: the first click asks, the second restores */}
            <div class="settings-restore">
              <Show
                when={confirmRestore()}
                fallback={
                  <button type="button" class="settings-btn" onClick={() => setConfirmRestore(true)}>
                    Restore the default search settings
                  </button>
                }
              >
                <span class="settings-hint">Every setting on this tab goes back to its default.</span>
                <button
                  type="button"
                  class="settings-btn settings-btn--primary"
                  onClick={() => { setConfirmRestore(false); void updateSearchDefaults({ ...DEFAULT_SEARCH_DEFAULTS }); }}
                >
                  Restore
                </button>
                <button type="button" class="settings-btn" onClick={() => setConfirmRestore(false)}>Cancel</button>
              </Show>
            </div>
          </Show>
        </div>
      </div>
    </div>
  );
}
