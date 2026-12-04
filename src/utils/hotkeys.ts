/**
 * Hotkeys as people read them ("Ctrl+Shift+D"). Shared by Settings → Hotkeys
 * and the guides (which quote the user's own keys, not the defaults).
 * Modifier bits: Ctrl 0x2, Alt 0x1, Shift 0x4 (config_service HotkeyConfig).
 */

// Format modifier + keycode to display string
export function formatHotkey(modifier: number, keycode: number): string {
  if (keycode === 0) return 'Not set';

  const parts: string[] = [];
  if (modifier & 0x2) parts.push('Ctrl');
  if (modifier & 0x1) parts.push('Alt');
  if (modifier & 0x4) parts.push('Shift');
  parts.push(getKeyName(keycode));

  return parts.join('+');
}

// Get key name from virtual keycode
export function getKeyName(keycode: number): string {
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
