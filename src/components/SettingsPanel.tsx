import { createSignal, createEffect, on, For, Show, onMount, onCleanup } from 'solid-js';
import { invoke } from '@tauri-apps/api/core';
import { open } from '@tauri-apps/plugin-dialog';
import type { ThemeId } from '../types';
import type { UpdateInfo } from '../types/update';
import { availableThemes } from '../themes';
import { UpdatesSection } from './settings/UpdatesSection';

// Settings section type
export type SettingsSection = 'hotkeys' | 'display' | 'paths' | 'search' | 'updates';

// Search defaults - which parameters to include in trade searches by default
interface SearchDefaults {
  include_category: boolean;
  include_base_type: boolean;
  include_rarity: boolean;
  search_fractured_as_fractured: boolean;
}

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
}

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

// Get display label for fonction identifier
function getHotkeyLabel(fonction: string): string {
  const labels: Record<string, string> = {
    'run': 'Price Check',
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
    'run': 'Price checks the item under the cursor',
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

// Helper to apply opacity CSS variables
function applyOpacityCSS(backgroundOpacity: number, textOpacity: number) {
  document.documentElement.style.setProperty('--opacity-background', String(backgroundOpacity / 100));
  document.documentElement.style.setProperty('--opacity-text', String(textOpacity / 100));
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
  // Display settings - separate background and text opacity
  const [backgroundOpacity, setBackgroundOpacity] = createSignal(100);
  const [textOpacity, setTextOpacity] = createSignal(100);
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
  const [searchDefaults, setSearchDefaults] = createSignal<SearchDefaults>({
    include_category: true,
    include_base_type: true,
    include_rarity: true,
    search_fractured_as_fractured: true,
  });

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
      setHotkeys(hks);
    } catch (e) {
      console.error('Failed to load hotkeys:', e);
    }

    // Load background opacity
    try {
      const savedBgOpacity = await invoke<number>('get_background_opacity');
      setBackgroundOpacity(savedBgOpacity);
    } catch (e) {
      console.error('Failed to load background opacity:', e);
    }

    // Load text opacity
    try {
      const savedTextOpacity = await invoke<number>('get_text_opacity');
      setTextOpacity(savedTextOpacity);
    } catch (e) {
      console.error('Failed to load text opacity:', e);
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

    // Apply loaded opacity to CSS
    applyOpacityCSS(backgroundOpacity(), textOpacity());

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

  // Update background opacity setting
  const updateBackgroundOpacity = async (value: number) => {
    setBackgroundOpacity(value);
    applyOpacityCSS(value, textOpacity());
    try {
      await invoke('set_background_opacity', { opacity: value });
    } catch (e) {
      console.error('Failed to save background opacity:', e);
    }
  };

  // Update text opacity setting
  const updateTextOpacity = async (value: number) => {
    setTextOpacity(value);
    applyOpacityCSS(backgroundOpacity(), value);
    try {
      await invoke('set_text_opacity', { opacity: value });
    } catch (e) {
      console.error('Failed to save text opacity:', e);
    }
  };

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
    } catch (e) {
      console.error('Failed to save search defaults:', e);
    }
  };

  return (
    <div class="settings-panel flex flex-col flex-1 h-full overflow-hidden">
      {/* Header with back button and title */}
      <div class="settings-header">
        <button onClick={props.onClose} class="settings-back-btn">
          <svg class="w-4 h-4" fill="none" stroke="currentColor" viewBox="0 0 24 24">
            <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M15 19l-7-7 7-7" />
          </svg>
          <span>Back</span>
        </button>
        <h2 class="settings-title">Settings</h2>
      </div>

      {/* Horizontal Tabs */}
      <div class="settings-tabs">
        <button
          class={`settings-tab ${activeSection() === 'hotkeys' ? 'active' : ''}`}
          onClick={() => setActiveSection('hotkeys')}
        >
          Hotkeys
        </button>
        <button
          class={`settings-tab ${activeSection() === 'display' ? 'active' : ''}`}
          onClick={() => setActiveSection('display')}
        >
          Display
        </button>
        <button
          class={`settings-tab ${activeSection() === 'paths' ? 'active' : ''}`}
          onClick={() => setActiveSection('paths')}
        >
          Game Paths
        </button>
        <button
          class={`settings-tab ${activeSection() === 'search' ? 'active' : ''}`}
          onClick={() => setActiveSection('search')}
        >
          Search
        </button>
        <button
          class={`settings-tab ${activeSection() === 'updates' ? 'active' : ''}`}
          onClick={() => setActiveSection('updates')}
        >
          Updates
        </button>
      </div>

      {/* Content Area */}
      <div class="settings-content flex-1 p-4 overflow-auto">
          <Show when={activeSection() === 'updates'}>
            <UpdatesSection onAvailableChange={props.onUpdateAvailableChange} />
          </Show>
          <Show when={activeSection() === 'hotkeys'}>
            <div>
              <h3 class="settings-section-title">Keyboard Shortcuts</h3>
              <p class="settings-section-desc">
                Click on a hotkey field and press the desired key combination to set it.
                Changes apply immediately.
              </p>

              <Show when={hotkeyError()}>
                <p class="text-sm mb-2 px-2 py-1 rounded border border-poe-border text-poe-text" style={{ "white-space": "pre-line", color: "#e57373" }}>
                  {hotkeyError()}
                </p>
              </Show>

              <div class="space-y-1">
                <For each={hotkeys()}>
                  {(hotkey) => {
                    const isCapturing = () => capturingHotkey() === hotkey.fonction;

                    return (
                      <div class="hotkey-row flex items-center gap-3 py-2 px-2 rounded hover:bg-poe-hover">
                        {/* Enable checkbox */}
                        <label class="toggle-switch">
                          <input
                            type="checkbox"
                            checked={hotkey.enabled}
                            onChange={(e) => updateHotkey(hotkey.fonction, { enabled: e.currentTarget.checked })}
                          />
                          <span class="toggle-slider"></span>
                        </label>

                        {/* Label and description */}
                        <div class="flex-1 min-w-0">
                          <span class="text-sm text-poe-text block">{getHotkeyLabel(hotkey.fonction)}</span>
                          <span class="text-xs text-poe-muted block truncate">{getHotkeyDescription(hotkey.fonction)}</span>
                        </div>

                        {/* Hotkey capture field */}
                        <input
                          type="text"
                          readonly
                          class={`hotkey-input w-28 px-2 py-1 bg-poe-bg-dark border rounded text-center text-sm cursor-pointer
                                  ${isCapturing() ? 'border-poe-accent' : 'border-poe-border'}
                                  ${!hotkey.enabled ? 'opacity-50' : ''}`}
                          value={isCapturing() ? 'Press key...' : formatHotkey(hotkey.modifier, hotkey.keycode)}
                          onFocus={() => setCapturingHotkey(hotkey.fonction)}
                          onBlur={(_e) => {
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

                        {/* Clear button */}
                        <Show when={hotkey.keycode !== 0 && hotkey.enabled}>
                          <button
                            onClick={() => clearHotkey(hotkey.fonction)}
                            class="text-poe-muted hover:text-red-400 text-xs p-1"
                            aria-label="Clear hotkey" data-tip="Clear hotkey"
                          >
                            ✕
                          </button>
                        </Show>
                      </div>
                    );
                  }}
                </For>
              </div>

              {/* Saving indicator */}
              <Show when={isSaving()}>
                <p class="text-poe-muted text-xs mt-4">Saving...</p>
              </Show>

              {/* Info box */}
              <div class="settings-info-box">
                <h4 class="settings-info-box__title">About Hotkeys</h4>
                <ul class="settings-info-box__list">
                  <li>• Hotkeys work globally when PoE is the active window</li>
                  <li>• The app sends Ctrl+Alt+C before parsing the item</li>
                  <li>• ESC closes the window (when visible)</li>
                  <li>• Changes apply immediately after setting</li>
                </ul>
              </div>
            </div>
          </Show>

          {/* Display Section */}
          <Show when={activeSection() === 'display'}>
            <div>
              <h3 class="settings-section-title">Display Settings</h3>

              {/* Background Opacity slider */}
              <div class="mb-6">
                <div class="flex items-center justify-between mb-2">
                  <label class="text-sm text-poe-text">Background Opacity</label>
                  <span class="text-sm text-poe-muted">{Math.round(backgroundOpacity())}%</span>
                </div>
                <input
                  type="range"
                  min="10"
                  max="100"
                  step="5"
                  value={backgroundOpacity()}
                  onInput={(e) => updateBackgroundOpacity(parseInt(e.currentTarget.value))}
                  class="w-full"
                />
                <div class="flex justify-between text-xs text-poe-muted mt-1">
                  <span>10%</span>
                  <span>100%</span>
                </div>
                <p class="text-xs text-poe-muted mt-1">
                  Affects panels, containers, and backgrounds
                </p>
              </div>

              {/* Text Opacity slider */}
              <div class="mb-6">
                <div class="flex items-center justify-between mb-2">
                  <label class="text-sm text-poe-text">Text Opacity</label>
                  <span class="text-sm text-poe-muted">{Math.round(textOpacity())}%</span>
                </div>
                <input
                  type="range"
                  min="30"
                  max="100"
                  step="5"
                  value={textOpacity()}
                  onInput={(e) => updateTextOpacity(parseInt(e.currentTarget.value))}
                  class="w-full"
                />
                <div class="flex justify-between text-xs text-poe-muted mt-1">
                  <span>30%</span>
                  <span>100%</span>
                </div>
                <p class="text-xs text-poe-muted mt-1">
                  Affects all text, labels, and icons
                </p>
              </div>

              {/* Text Size slider */}
              <div class="mb-6">
                <div class="flex items-center justify-between mb-2">
                  <label class="text-sm text-poe-text">Text Size</label>
                  <span class="text-sm text-poe-muted">
                    {Math.round(textScale())}%
                    <Show when={textScale() !== 100}>
                      <button
                        class="ml-2 p-0 bg-transparent border-0 cursor-pointer text-xs text-poe-accent-text hover:underline"
                        onClick={() => saveTextScale(100)}
                        data-tip="Reset to 100%"
                      >
                        Reset
                      </button>
                    </Show>
                  </span>
                </div>
                <input
                  type="range"
                  min="80"
                  max="150"
                  step="5"
                  value={textScale()}
                  onInput={(e) => previewTextScale(parseInt(e.currentTarget.value))}
                  onChange={(e) => saveTextScale(parseInt(e.currentTarget.value))}
                  class="w-full"
                />
                <div class="flex justify-between text-xs text-poe-muted mt-1">
                  <span>80%</span>
                  <span>150%</span>
                </div>
                <p class="text-xs text-poe-muted mt-1">
                  Scales all text; spacing and layout stay the same
                </p>
              </div>

              {/* Start with Windows */}
              <div class="mb-6">
                <div class="flex items-center justify-between">
                  <div>
                    <label class="text-sm text-poe-text block">Start with Windows</label>
                    <p class="text-xs text-poe-muted mt-1">
                      Starts Agora quietly in the tray when you sign in, so hotkeys, live searches and price alerts are ready
                    </p>
                  </div>
                  <label class="toggle-switch">
                    <input
                      type="checkbox"
                      checked={autostart()}
                      aria-label="Start with Windows"
                      onChange={(e) => updateAutostart(e.currentTarget.checked)}
                    />
                    <span class="toggle-slider"></span>
                  </label>
                </div>
                <Show when={autostartError()}>
                  <p class="text-xs mt-1" style={{ color: "#fca5a5" }} role="alert">{autostartError()}</p>
                </Show>
              </div>

              {/* Auto-close on focus loss */}
              <div class="mb-6">
                <div class="flex items-center justify-between">
                  <div>
                    <label class="text-sm text-poe-text block">Close on Focus Loss</label>
                    <p class="text-xs text-poe-muted mt-1">
                      Automatically close the overlay when you click back to the game
                    </p>
                  </div>
                  <label class="toggle-switch">
                    <input
                      type="checkbox"
                      checked={autoCloseOnBlur()}
                      onChange={(e) => updateAutoCloseOnBlur(e.currentTarget.checked)}
                    />
                    <span class="toggle-slider"></span>
                  </label>
                </div>
              </div>

              {/* Descriptive Affix Labels */}
              <div class="mb-6">
                <div class="flex items-center justify-between">
                  <div>
                    <label class="text-sm text-poe-text block">Descriptive Affix Labels</label>
                    <p class="text-xs text-poe-muted mt-1">
                      Show full affix names (T5 Prefix, Implicit) instead of abbreviated (P5, Imp)
                    </p>
                  </div>
                  <label class="toggle-switch">
                    <input
                      type="checkbox"
                      checked={descriptiveAffixLabels()}
                      onChange={(e) => updateDescriptiveAffixLabels(e.currentTarget.checked)}
                    />
                    <span class="toggle-slider"></span>
                  </label>
                </div>
              </div>

              {/* Theme Selector */}
              <div class="mb-6">
                <div class="flex items-center justify-between mb-2">
                  <label class="text-sm text-poe-text">Theme</label>
                </div>
                <div class="space-y-2">
                  <For each={availableThemes}>
                    {(theme) => (
                      <label
                        class={`flex items-center gap-3 p-3 rounded border cursor-pointer transition-colors
                          ${props.currentTheme === theme.id
                            ? 'border-poe-accent bg-poe-accent/10'
                            : 'border-poe-border bg-poe-bg-dark hover:border-poe-border-light'}`}
                      >
                        <input
                          type="radio"
                          name="theme"
                          checked={props.currentTheme === theme.id}
                          onChange={() => props.onThemeChange?.(theme.id)}
                          class="accent-poe-accent"
                        />
                        <div>
                          <span class="text-sm text-poe-text block">{theme.name}</span>
                          <span class="text-xs text-poe-muted block">{theme.description}</span>
                        </div>
                      </label>
                    )}
                  </For>
                </div>
                <p class="text-xs text-poe-muted mt-2">
                  More themes coming soon!
                </p>
              </div>

              {/* Info box */}
              <div class="settings-info-box">
                <h4 class="settings-info-box__title">About Display</h4>
                <ul class="settings-info-box__list">
                  <li>• Background opacity lets you see the game through the overlay</li>
                  <li>• Text opacity controls readability - keep higher for better visibility</li>
                  <li>• Text opacity stops at 30% so text stays readable</li>
                  <li>• Theme changes apply immediately</li>
                </ul>
              </div>
            </div>
          </Show>

          {/* Game Paths Section */}
          <Show when={activeSection() === 'paths'}>
            <div>
              <h3 class="settings-section-title">Game Installation Paths</h3>
              <p class="settings-section-desc">
                Set paths to your PoE installations to enable automatic game data updates.
                The app will regenerate Bases/Mods/Words from game files when updates are detected.
              </p>

              {/* PoE2 Install Path */}
              <div class="mb-6">
                <div class="flex items-center justify-between mb-2">
                  <label class="text-sm text-poe-text">Path of Exile 2</label>
                  <Show when={poe2PathValid() !== null}>
                    <span class={`text-xs ${poe2PathValid() ? 'text-green-400' : 'text-red-400'}`}>
                      {poe2PathValid() ? '✓ Valid' : '✗ Invalid'}
                    </span>
                  </Show>
                </div>
                <div class="flex gap-2">
                  <input
                    type="text"
                    class="flex-1 px-3 py-2 bg-poe-bg-dark border border-poe-border rounded text-sm text-poe-text placeholder-poe-muted"
                    placeholder="C:\Program Files (x86)\Steam\steamapps\common\Path of Exile 2"
                    value={poe2Path()}
                    onInput={(e) => updatePoe2Path(e.currentTarget.value)}
                  />
                  <button
                    onClick={browsePoe2Path}
                    class="px-3 py-2 bg-poe-accent/20 hover:bg-poe-accent/30 border border-poe-accent/50 rounded text-sm text-poe-accent-text transition-colors"
                  >
                    Browse
                  </button>
                  <Show when={poe2Path()}>
                    <button
                      onClick={clearPoe2Path}
                      class="px-2 py-2 text-poe-muted hover:text-red-400 transition-colors"
                      aria-label="Clear path" data-tip="Clear path"
                    >
                      ✕
                    </button>
                  </Show>
                </div>
                <Show when={poe2PathValid() === false && poe2Path()}>
                  <p class="text-xs text-red-400 mt-1">
                    No game executable or Content.ggpk found in this directory
                  </p>
                </Show>
              </div>

              {/* PoE1 Install Path */}
              <div class="mb-6">
                <div class="flex items-center justify-between mb-2">
                  <label class="text-sm text-poe-text">Path of Exile 1</label>
                  <Show when={poe1PathValid() !== null}>
                    <span class={`text-xs ${poe1PathValid() ? 'text-green-400' : 'text-red-400'}`}>
                      {poe1PathValid() ? '✓ Valid' : '✗ Invalid'}
                    </span>
                  </Show>
                </div>
                <div class="flex gap-2">
                  <input
                    type="text"
                    class="flex-1 px-3 py-2 bg-poe-bg-dark border border-poe-border rounded text-sm text-poe-text placeholder-poe-muted"
                    placeholder="C:\Program Files (x86)\Steam\steamapps\common\Path of Exile"
                    value={poe1Path()}
                    onInput={(e) => updatePoe1Path(e.currentTarget.value)}
                  />
                  <button
                    onClick={browsePoe1Path}
                    class="px-3 py-2 bg-poe-accent/20 hover:bg-poe-accent/30 border border-poe-accent/50 rounded text-sm text-poe-accent-text transition-colors"
                  >
                    Browse
                  </button>
                  <Show when={poe1Path()}>
                    <button
                      onClick={clearPoe1Path}
                      class="px-2 py-2 text-poe-muted hover:text-red-400 transition-colors"
                      aria-label="Clear path" data-tip="Clear path"
                    >
                      ✕
                    </button>
                  </Show>
                </div>
                <Show when={poe1PathValid() === false && poe1Path()}>
                  <p class="text-xs text-red-400 mt-1">
                    No game executable or Content.ggpk found in this directory
                  </p>
                </Show>
              </div>

              {/* Info box */}
              <div class="settings-info-box">
                <h4 class="settings-info-box__title">About Game Data Updates</h4>
                <ul class="settings-info-box__list">
                  <li>• Agora regenerates Bases, Mods, and Words JSON from your game files</li>
                  <li>• Updates happen automatically on startup when game version changes</li>
                  <li>• Updates are skipped if the game client is currently running</li>
                  <li>• Requires Agora.Json.exe to be bundled with the application</li>
                  <li>• Works with both standalone (.ggpk) and Steam/Epic (Bundles2) installations</li>
                </ul>
              </div>
            </div>
          </Show>

          {/* Search Defaults Section */}
          <Show when={activeSection() === 'search'}>
            <div>
              <h3 class="settings-section-title">Search Defaults</h3>
              <p class="settings-section-desc">
                Configure which parameters are included in trade searches by default.
                You can override these settings per-search in the item view.
              </p>

              <div class="space-y-4 mt-4">
                {/* Include Category */}
                <div class="flex items-center justify-between py-2 px-2 rounded hover:bg-poe-hover">
                  <div class="flex-1">
                    <span class="text-sm text-poe-text block">Include Category</span>
                    <span class="text-xs text-poe-muted block">
                      Filter by item category (e.g., Rings, Body Armours)
                    </span>
                  </div>
                  <label class="toggle-switch">
                    <input
                      type="checkbox"
                      checked={searchDefaults().include_category}
                      onChange={(e) => updateSearchDefaults({
                        include_category: e.currentTarget.checked
                      })}
                    />
                    <span class="toggle-slider"></span>
                  </label>
                </div>

                {/* Include Base Type */}
                <div class="flex items-center justify-between py-2 px-2 rounded hover:bg-poe-hover">
                  <div class="flex-1">
                    <span class="text-sm text-poe-text block">Include Base Type</span>
                    <span class="text-xs text-poe-muted block">
                      Filter by specific base type (e.g., Breach Ring, Astral Plate)
                    </span>
                  </div>
                  <label class="toggle-switch">
                    <input
                      type="checkbox"
                      checked={searchDefaults().include_base_type}
                      onChange={(e) => updateSearchDefaults({
                        include_base_type: e.currentTarget.checked
                      })}
                    />
                    <span class="toggle-slider"></span>
                  </label>
                </div>

                {/* Include Rarity */}
                <div class="flex items-center justify-between py-2 px-2 rounded hover:bg-poe-hover">
                  <div class="flex-1">
                    <span class="text-sm text-poe-text block">Include Rarity</span>
                    <span class="text-xs text-poe-muted block">
                      Filter by rarity (Rare, Magic, Normal)
                    </span>
                  </div>
                  <label class="toggle-switch">
                    <input
                      type="checkbox"
                      checked={searchDefaults().include_rarity}
                      onChange={(e) => updateSearchDefaults({
                        include_rarity: e.currentTarget.checked
                      })}
                    />
                    <span class="toggle-slider"></span>
                  </label>
                </div>

                {/* Search Fractured as Fractured */}
                <div class="flex items-center justify-between py-2 px-2 rounded hover:bg-poe-hover">
                  <div class="flex-1">
                    <span class="text-sm text-poe-text block">Search Fractured as Fractured</span>
                    <span class="text-xs text-poe-muted block">
                      When enabled, fractured mods default to the Fractured trade category.
                      When disabled, they default to Explicit (wider results).
                      Override per-mod by clicking the Frac/Exp badge.
                    </span>
                  </div>
                  <label class="toggle-switch">
                    <input
                      type="checkbox"
                      checked={searchDefaults().search_fractured_as_fractured}
                      onChange={(e) => updateSearchDefaults({
                        search_fractured_as_fractured: e.currentTarget.checked
                      })}
                    />
                    <span class="toggle-slider"></span>
                  </label>
                </div>
              </div>

              {/* Info box */}
              <div class="settings-info-box">
                <h4 class="settings-info-box__title">About Search Parameters</h4>
                <ul class="settings-info-box__list">
                  <li>• <strong>Category:</strong> Broad item type (Rings, Helmets, Weapons)</li>
                  <li>• <strong>Base Type:</strong> Specific base item (Breach Ring, Astral Plate)</li>
                  <li>• <strong>Rarity:</strong> Item rarity (Normal, Magic, Rare)</li>
                  <li>• <strong>Fractured:</strong> Whether fractured mods use "Fractured" or "Explicit" trade category</li>
                  <li>• Unique items always search by name (toggles don't apply)</li>
                  <li>• Per-search toggles override these defaults</li>
                </ul>
              </div>
            </div>
          </Show>
        </div>
    </div>
  );
}
