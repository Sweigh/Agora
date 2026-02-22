/**
 * Navigation - Modern icon rail with labels
 * Provides navigation between main views
 */

import { For, Show } from "solid-js";
import type { ViewType } from "../../types";

interface NavItem {
  id: ViewType;
  label: string;
  icon: string;
  shortcut?: string;
  disabled?: boolean;
}

// Main navigation items
const navItems: NavItem[] = [
  { id: 'trade', label: 'Trade', icon: '🔍', shortcut: '1' },
  { id: 'mods', label: 'Mods', icon: '🗺️', shortcut: '2' },
  { id: 'currency', label: 'Currency', icon: '💰', shortcut: '3', disabled: true },
  { id: 'history', label: 'History', icon: '📜', shortcut: '4', disabled: true },
];

// Settings item (separate, at bottom)
const settingsItem: NavItem = { id: 'settings', label: 'Settings', icon: '⚙️', shortcut: 'O' };

interface NavigationProps {
  currentView: ViewType;
  onViewChange: (view: ViewType) => void;
  collapsed?: boolean;
  disabledItems?: Set<ViewType>;
}

export function Navigation(props: NavigationProps) {
  return (
    <nav class="nav-rail" classList={{ 'nav-rail--collapsed': props.collapsed }}>
      {/* Main nav items */}
      <For each={navItems}>
        {(item) => {
          const isDisabled = () => item.disabled || props.disabledItems?.has(item.id);
          return (
          <button
            class="nav-item"
            classList={{
              'nav-item--active': props.currentView === item.id,
              'nav-item--disabled': isDisabled(),
            }}
            onClick={() => !isDisabled() && props.onViewChange(item.id)}
            title={item.disabled ? `${item.label} (Coming Soon)` : isDisabled() ? `${item.label} (Not applicable)` : `${item.label} (${item.shortcut})`}
            disabled={isDisabled()}
          >
            <span class="nav-item__icon">{item.icon}</span>
            <Show when={!props.collapsed}>
              <span class="nav-item__label">{item.label}</span>
            </Show>
            <Show when={item.disabled}>
              <span class="nav-item__badge">Soon</span>
            </Show>
          </button>
          );
        }}
      </For>

      {/* Spacer to push settings to bottom */}
      <div class="nav-rail__spacer" />

      {/* Settings button at bottom */}
      <button
        class="nav-item"
        classList={{
          'nav-item--active': props.currentView === settingsItem.id,
        }}
        onClick={() => props.onViewChange(settingsItem.id)}
        title={`${settingsItem.label} (${settingsItem.shortcut})`}
      >
        <span class="nav-item__icon">{settingsItem.icon}</span>
        <Show when={!props.collapsed}>
          <span class="nav-item__label">{settingsItem.label}</span>
        </Show>
      </button>
    </nav>
  );
}
