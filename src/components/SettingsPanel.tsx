import { createSignal, createEffect, on, For, Show, onMount, onCleanup } from 'solid-js';
import { invoke } from '@tauri-apps/api/core';
import { open } from '@tauri-apps/plugin-dialog';
import type { ThemeId } from '../types';
import type { UpdateInfo } from '../types/update';
import { availableThemes } from '../themes';
import { UpdatesSection } from './settings/UpdatesSection';
import { SettingRange, SettingRow, SettingsGroup } from './settings/SettingHelp';
import {
  DEFAULT_SEARCH_DEFAULTS, LIFE_RES_OPTIONS, LISTING_STATUS_OPTIONS, MIN_MODE_OPTIONS, RARE_TIER_OPTIONS,
  type BaseTypeMode, type SearchDefaults,
} from '../utils/searchDefaults';
import {
  applyTransparency, clampTransparency, setSolidOnHover, setSolidOnShow, setTransparencyPreview, UI_TRANSPARENCY_MAX,
} from '../utils/transparency';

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
}

const BASE_TYPE_OPTIONS: { id: BaseTypeMode; label: string }[] = [
  { id: 'always', label: 'All items' },
  { id: 'normal_magic', label: 'Normal & magic items' },
  { id: 'never', label: 'Never' },
];

// Format modifier + keycode to display string
function formatHotkey(modifier: number, keycode: number): string {
  if (keycode === 0) return 'Not set';

  const parts: string[] = [];
  if (modifier & 0x2) parts.push('Ctrl');
  if (modifier & 0x1) parts.push('Alt');
  if (modifier & 0x4) parts.push('Shift');
  parts.push(getKeyName(keycode));

  return parts.join('+');
}

// Get key name from virtual keycode
function getKeyName(keycode: number): string {
  const keyMap: Record<number, string> = {
    8: 'Backspace', 9: 'Tab', 13: 'Enter', 27: 'Escape', 32: 'Space',
    37: 'Left', 38: 'Up', 39: 'Right', 40: 'Down',
    46: 'Delete', 45: 'Insert', 36: 'Home', 35: 'End',
    33: 'PageUp', 34: 'PageDown',
    48: '0', 49: '1', 50: '2', 51: '3', 52: '4', 53: '5', 54: '6', 55: '7', 56: '8', 57: '9',
    65: 'A', 66: 'B', 67: 'C', 68: 'D', 69: 'E', 70: 'F', 71: 'G', 72: 'H', 73: 'I',
    74: 'J', 75: 'K', 76: 'L', 77: 'M', 78: 'N', 79: 'O', 80: 'P', 81: 'Q', 82: 'R',
    83: 'S', 84: 'T', 85: 'U', 86: 'V', 87: 'W', 88: 'X', 89: 'Y', 90: 'Z',
    112: 'F1', 113: 'F2', 114: 'F3', 115: 'F4', 116: 'F5', 117: 'F6',
    118: 'F7', 119: 'F8', 120: 'F9', 121: 'F10', 122: 'F11', 123: 'F12',
    186: ';', 187: '=', 188: ',', 189: '-', 190: '.', 191: '/', 192: '`',
    219: '[', 220: '\\', 221: ']', 222: "'",
  };
  return keyMap[keycode] || `Key${keycode}`;
}

/** Settings order: the price checks first, then the rest as configured (a
 *  hotkey added in a later version is appended to older configs). */
const HOTKEY_ORDER = ['run', 'quickcheck', 'mapcheck'];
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

// Get display label for fonction identifier
function getHotkeyLabel(fonction: string): string {
  const labels: Record<string, string> = {
    'run': 'Price Check',
    'quickcheck': 'Quick Price Check',
    'mapcheck': 'Map/Waystone Check',
    'config': 'Open Settings',
    'close': 'Close Window',
    'wiki': 'Open Wiki',
    'ninja': 'Open Ninja',
    'coe': 'Craft of Exile',
    'hideout': 'Hideout',
    'signal_summary': 'Signal Summary',
    'live': 'Open Live Searches',
  };
  return labels[fonction] || fonction;
}

// Get description for fonction
function getHotkeyDescription(fonction: string): string {
  const descriptions: Record<string, string> = {
    'run': 'Price checks the item under the cursor: opens its search filters, Search runs it',
    'quickcheck': 'Price checks the item under the cursor and searches right away with the default filters. The Filters tab still shows what was searched, to adjust and search again.',
    'mapcheck': 'Shows dangerous mod highlighting for maps/waystones',
    'config': 'Opens the settings panel',
    'close': 'Hides the Agora overlay window',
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

  // Text size: preview while dragging, save once on release (no file write per step)
  const previewTextScale = (value: number) => {
    setTextScale(value);
    applyTextScaleCSS(value);
  };
  const saveTextScale = async (value: number) => {
    previewTextScale(value);
    try {
      await invoke('set_text_scale', { scale: value });
    } catch (e) {
      console.error('Failed to save text size:', e);
    }
  };

  // Update auto-close on blur setting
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
      setHotkeyError(String(e));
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

  // One on/off switch, the same everywhere
  const Toggle = (p: { id?: string; checked: boolean; label?: string; onChange: (v: boolean) => void }) => (
    <label class="toggle-switch">
      <input
        id={p.id}
        type="checkbox"
        checked={p.checked}
        aria-label={p.label}
        onChange={(e) => p.onChange(e.currentTarget.checked)}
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
  const PathRow = (p: {
    game: string;
    id: string;
    placeholder: string;
    path: string;
    valid: boolean | null;
    onInput: (v: string) => void;
    onBrowse: () => void;
    onClear: () => void;
  }) => (
    <SettingRow
      label={p.game}
      for={p.id}
      status={
        <Show when={p.valid !== null}>
          <span class={`settings-status ${p.valid ? 'settings-status--ok' : 'settings-status--bad'}`}>
            {p.valid ? '✓ Valid' : '✗ Invalid'}
          </span>
        </Show>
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
              onInput={(e) => p.onInput(e.currentTarget.value)}
            />
            <button type="button" class="settings-btn" onClick={p.onBrowse}>Browse</button>
            <span class="settings-icon-slot">
              <Show when={p.path}>
                <button type="button" class="settings-icon-btn" onClick={p.onClear} aria-label={`Clear the ${p.game} path`} data-tip="Clear path">
                  ✕
                </button>
              </Show>
            </span>
          </div>
          <Show when={p.valid === false && p.path}>
            <p class="settings-error">No game executable or Content.ggpk found in this folder</p>
          </Show>
        </>
      }
    />
  );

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
            <SettingsGroup title="Keyboard Shortcuts" tip={[
              {
                title: "Setting a hotkey",
                text: "Click a hotkey field and press the key combination you want. Changes apply immediately.",
              },
              {
                title: "About hotkeys",
                items: [
                  "Hotkeys work globally when PoE is the active window",
                  "Agora sends Ctrl+Alt+C to copy the item before reading it",
                  "Escape closes the window while it's open",
                ],
              },
            ]}>
              <For each={hotkeys()}>
                {(hotkey) => {
                  const isCapturing = () => capturingHotkey() === hotkey.fonction;
                  const name = () => getHotkeyLabel(hotkey.fonction);
                  return (
                    <SettingRow
                      label={name()}
                      tip={getHotkeyDescription(hotkey.fonction) || undefined}
                      lead={
                        <Toggle
                          checked={hotkey.enabled}
                          label={`${name()} on / off`}
                          onChange={(v) => updateHotkey(hotkey.fonction, { enabled: v })}
                        />
                      }
                    >
                      <input
                        type="text"
                        readonly
                        class="hotkey-input"
                        classList={{ 'hotkey-input--capturing': isCapturing() }}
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
                        disabled={!hotkey.enabled}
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
                tip="Agora turns solid when you point at it to read or click, and fades back when the mouse returns to the game. Only matters when Transparency is above Solid. While you point at the Transparency slider, Agora shows its value so you can judge it."
              >
                <Toggle id="settings-solid-on-hover" checked={solidOnHover()} onChange={updateSolidOnHover} />
              </SettingRow>
              <SettingRow
                label="Solid Until You Click Elsewhere"
                for="settings-solid-on-show"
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
                />
              </SettingRow>
              <SettingRow
                label="Descriptive Affix Labels"
                for="settings-affix-labels"
                tip="Shows full affix names (T5 Prefix, Implicit) instead of abbreviations (P5, Imp)."
              >
                <Toggle id="settings-affix-labels" checked={descriptiveAffixLabels()} onChange={updateDescriptiveAffixLabels} />
              </SettingRow>
            </SettingsGroup>

            <SettingsGroup title="Theme">
              <SettingRow
                label="Theme"
                for="settings-theme"
                tip="Theme changes apply immediately. More themes are coming."
              >
                <select
                  id="settings-theme"
                  class="tf-input tf-input--select settings-select"
                  onChange={(e) => props.onThemeChange?.(e.currentTarget.value as ThemeId)}
                >
                  <For each={availableThemes}>
                    {(theme) => (
                      <option value={theme.id} selected={props.currentTheme === theme.id} title={theme.description}>
                        {theme.name}
                      </option>
                    )}
                  </For>
                </select>
              </SettingRow>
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
                label="Close on Focus Loss"
                for="settings-close-on-blur"
                tip="Closes Agora automatically when you click back into the game (not while the window is pinned)."
              >
                <Toggle id="settings-close-on-blur" checked={autoCloseOnBlur()} onChange={updateAutoCloseOnBlur} />
              </SettingRow>
            </SettingsGroup>

            <SettingsGroup title="Game Installation Paths" tip={[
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
                label="Search Fractured as Fractured"
                for="settings-search-fractured-as-fractured"
                tip="On: fractured mods default to the Fractured trade category. Off: they default to Explicit (wider results). Override per mod by clicking its Frac/Exp badge."
              >
                <Toggle
                  id="settings-search-fractured-as-fractured"
                  checked={searchDefaults().search_fractured_as_fractured}
                  onChange={(v) => updateSearchDefaults({ search_fractured_as_fractured: v })}
                />
              </SettingRow>
              <SettingRow
                label="Search Desecrated as Desecrated"
                for="settings-search-desecrated-as-desecrated"
                tip="Path of Exile 2. On: desecrated mods default to the Desecrated trade category, so only items with that mod desecrated match. Off: they default to Explicit, the stat from any source (wider results). Override per mod by clicking its Desecrated badge."
              >
                <Toggle
                  id="settings-search-desecrated-as-desecrated"
                  checked={searchDefaults().search_desecrated_as_desecrated}
                  onChange={(v) => updateSearchDefaults({ search_desecrated_as_desecrated: v })}
                />
              </SettingRow>
            </SettingsGroup>

            <SettingsGroup title="Mods" tip={[
              { text: "Which of an item's mods a price check starts with, and their minimums. Applies from the next price check (Ctrl+D and the quick check Ctrl+Shift+D); each search can still change them in the Filters tab." },
              {
                title: "Always, whatever is set here",
                items: [
                  "Fractured and essence mods on rares are searched",
                  "Implicits of corrupted rares are searched",
                  "A minimum is never stricter than the item's own roll",
                  "Unique items search by name, with up to 3 of their varying mods",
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
                label="Best Mods When None Qualify"
                for="settings-rare-fallback"
                tip="A rare with no mod of those tiers starts with its 3 best-tier mods instead. Off: it starts with no mods selected, and the quick check (Ctrl+Shift+D) asks you to pick them."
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
          </Show>
        </div>
      </div>
    </div>
  );
}
