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

const navItems: NavItem[] = [
  { id: 'trade', label: 'Trade', icon: '🔍', shortcut: '1' },
  { id: 'mods', label: 'Mods', icon: '🗺️', shortcut: '2' },
  { id: 'currency', label: 'Currency', icon: '💰', shortcut: '3', disabled: true },
  { id: 'history', label: 'History', icon: '📜', shortcut: '4', disabled: true },
];

interface NavigationProps {
  currentView: ViewType;
  onViewChange: (view: ViewType) => void;
  collapsed?: boolean;
}

export function Navigation(props: NavigationProps) {
  return (
    <nav class="nav-rail" classList={{ 'nav-rail--collapsed': props.collapsed }}>
      <For each={navItems}>
        {(item) => (
          <button
            class="nav-item"
            classList={{
              'nav-item--active': props.currentView === item.id,
              'nav-item--disabled': item.disabled,
            }}
            onClick={() => !item.disabled && props.onViewChange(item.id)}
            title={item.disabled ? `${item.label} (Coming Soon)` : `${item.label} (${item.shortcut})`}
            disabled={item.disabled}
          >
            <span class="nav-item__icon">{item.icon}</span>
            <Show when={!props.collapsed}>
              <span class="nav-item__label">{item.label}</span>
            </Show>
            <Show when={item.disabled}>
              <span class="nav-item__badge">Soon</span>
            </Show>
          </button>
        )}
      </For>
    </nav>
  );
}
