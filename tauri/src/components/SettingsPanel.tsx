import { createSignal, For, Show, onMount } from 'solid-js';
import { invoke } from '@tauri-apps/api/core';

// Settings section type
type SettingsSection = 'hotkeys' | 'display';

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
  };
  return labels[fonction] || fonction;
}

// Get description for fonction
function getHotkeyDescription(fonction: string): string {
  const descriptions: Record<string, string> = {
    'run': 'Opens price check for the item under cursor (Ctrl+C then parse)',
    'mapcheck': 'Shows dangerous mod highlighting for maps/waystones',
    'config': 'Opens the settings panel',
    'close': 'Hides the Agora overlay window',
  };
  return descriptions[fonction] || '';
}

// Helper to apply opacity CSS variables
function applyOpacityCSS(backgroundOpacity: number, textOpacity: number) {
  document.documentElement.style.setProperty('--opacity-background', String(backgroundOpacity / 100));
  document.documentElement.style.setProperty('--opacity-text', String(textOpacity / 100));
}

export function SettingsPanel(props: Props) {
  const [activeSection, setActiveSection] = createSignal<SettingsSection>('hotkeys');
  const [hotkeys, setHotkeys] = createSignal<HotkeyConfig[]>([]);
  const [capturingHotkey, setCapturingHotkey] = createSignal<string | null>(null);
  const [isSaving, setIsSaving] = createSignal(false);
  // Display settings - separate background and text opacity
  const [backgroundOpacity, setBackgroundOpacity] = createSignal(100);
  const [textOpacity, setTextOpacity] = createSignal(100);

  // Load settings on mount
  onMount(async () => {
    // Load hotkeys
    try {
      const hks = await invoke<HotkeyConfig[]>('get_hotkeys');
      console.log('Loaded hotkeys:', hks);
      setHotkeys(hks);
    } catch (e) {
      console.error('Failed to load hotkeys:', e);
    }

    // Load background opacity
    try {
      const savedBgOpacity = await invoke<number>('get_background_opacity');
      console.log('Loaded background opacity:', savedBgOpacity);
      setBackgroundOpacity(savedBgOpacity);
    } catch (e) {
      console.error('Failed to load background opacity:', e);
    }

    // Load text opacity
    try {
      const savedTextOpacity = await invoke<number>('get_text_opacity');
      console.log('Loaded text opacity:', savedTextOpacity);
      setTextOpacity(savedTextOpacity);
    } catch (e) {
      console.error('Failed to load text opacity:', e);
    }

    // Apply loaded opacity to CSS
    applyOpacityCSS(backgroundOpacity(), textOpacity());
  });

  // Update background opacity setting
  const updateBackgroundOpacity = async (value: number) => {
    setBackgroundOpacity(value);
    applyOpacityCSS(value, textOpacity());
    try {
      await invoke('set_background_opacity', { opacity: value });
      console.log('Saved background opacity:', value);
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
      console.log('Saved text opacity:', value);
    } catch (e) {
      console.error('Failed to save text opacity:', e);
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
    try {
      // Save the hotkey config
      await invoke('set_hotkey', {
        fonction: updated.fonction,
        enabled: updated.enabled,
        modifier: updated.modifier,
        keycode: updated.keycode,
      });
      console.log('Saved hotkey:', updated);

      // Apply hotkeys immediately (re-register all hotkeys)
      await invoke('apply_hotkeys');
      console.log('Applied hotkeys');
    } catch (e) {
      console.error('Failed to save/apply hotkey:', e);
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

  return (
    <div class="settings-panel flex flex-1 h-full overflow-hidden">
      {/* Vertical Navigation Sidebar */}
      <div class="settings-nav w-32 bg-black/30 border-r border-poe-border flex flex-col">
        <button
          class={`settings-nav-btn ${activeSection() === 'hotkeys' ? 'active' : ''}`}
          onClick={() => setActiveSection('hotkeys')}
        >
          Hotkeys
        </button>
        <button
          class={`settings-nav-btn ${activeSection() === 'display' ? 'active' : ''}`}
          onClick={() => setActiveSection('display')}
        >
          Display
        </button>
        {/* Future sections will go here */}
        {/* <button class="settings-nav-btn" onClick={() => setActiveSection('search')}>Search</button> */}
      </div>

      {/* Content Area */}
      <div class="settings-content flex-1 flex flex-col overflow-hidden">
        {/* Header */}
        <div class="flex items-center justify-between p-4 border-b border-poe-border">
          <h2 class="text-lg font-semibold text-poe-text">Settings</h2>
          <button
            onClick={props.onClose}
            class="text-poe-muted hover:text-poe-accent transition-colors text-sm"
          >
            ← Back to Item
          </button>
        </div>

        {/* Section Content */}
        <div class="flex-1 p-4 overflow-auto">
          <Show when={activeSection() === 'hotkeys'}>
            <div>
              <h3 class="text-poe-accent font-bold text-sm mb-4">Keyboard Shortcuts</h3>
              <p class="text-poe-muted text-xs mb-4">
                Click on a hotkey field and press the desired key combination to set it.
                Changes apply immediately.
              </p>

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
                          onBlur={() => setCapturingHotkey(null)}
                          onKeyDown={(e) => handleKeyDown(e, hotkey.fonction)}
                          disabled={!hotkey.enabled}
                        />

                        {/* Clear button */}
                        <Show when={hotkey.keycode !== 0 && hotkey.enabled}>
                          <button
                            onClick={() => clearHotkey(hotkey.fonction)}
                            class="text-poe-muted hover:text-red-400 text-xs p-1"
                            title="Clear hotkey"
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
              <div class="mt-6 p-3 rounded border border-poe-border bg-poe-bg-dark">
                <h4 class="text-poe-accent text-sm font-semibold mb-2">About Hotkeys</h4>
                <ul class="text-xs text-poe-muted space-y-1">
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
              <h3 class="text-poe-accent font-bold text-sm mb-4">Display Settings</h3>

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
                  min="10"
                  max="100"
                  step="5"
                  value={textOpacity()}
                  onInput={(e) => updateTextOpacity(parseInt(e.currentTarget.value))}
                  class="w-full"
                />
                <div class="flex justify-between text-xs text-poe-muted mt-1">
                  <span>10%</span>
                  <span>100%</span>
                </div>
                <p class="text-xs text-poe-muted mt-1">
                  Affects all text, labels, and icons
                </p>
              </div>

              {/* Info box */}
              <div class="mt-6 p-3 rounded border border-poe-border bg-poe-bg-dark">
                <h4 class="text-poe-accent text-sm font-semibold mb-2">About Opacity</h4>
                <ul class="text-xs text-poe-muted space-y-1">
                  <li>• Background opacity lets you see the game through the overlay</li>
                  <li>• Text opacity controls readability - keep higher for better visibility</li>
                  <li>• Minimum 10% to ensure elements remain usable</li>
                  <li>• Changes apply immediately via CSS</li>
                </ul>
              </div>
            </div>
          </Show>
        </div>
      </div>
    </div>
  );
}
