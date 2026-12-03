/**
 * Navigation - Modern icon rail with labels
 * Provides navigation between main views
 */

import { For, Show, type JSX } from "solid-js";
import type { ViewType } from "../../types";
import logoMedallion from "../../assets/agora/logo-medallion@2x.png";

/** The Agora logo (round medallion) as the Settings button's icon */
const LogoIcon = () => <img class="nav-item__logo" src={logoMedallion} alt="" draggable={false} />;

interface NavItem {
  id: ViewType;
  label: string;
  icon: string | (() => JSX.Element);
  shortcut?: string;
  disabled?: boolean;
}

const StashIcon = () => (
  <svg width="20" height="20" viewBox="0 0 24 24" xmlns="http://www.w3.org/2000/svg">
    {/* Chest lid - dark wood with rounded top */}
    <path d="M3 10 L3 6.5 Q3 3 6 3 L18 3 Q21 3 21 6.5 L21 10 Z" fill="#6B3A2A" />
    <path d="M3 10 L3 6.5 Q3 3 6 3 L18 3 Q21 3 21 6.5 L21 10" fill="none" stroke="#4A2518" stroke-width="0.8" />
    {/* Lid wood grain highlight */}
    <path d="M5 5.5 Q12 4 19 5.5" fill="none" stroke="#8B5A3C" stroke-width="0.6" opacity="0.6" />
    {/* Gold lid trim band */}
    <rect x="2.5" y="9" width="19" height="2.5" rx="0.5" fill="#D4A03C" />
    <rect x="2.5" y="9" width="19" height="2.5" rx="0.5" fill="none" stroke="#B8860B" stroke-width="0.5" />
    {/* Chest body - rich wood */}
    <rect x="3" y="11.5" width="18" height="9.5" rx="1" fill="#7B4430" />
    <rect x="3" y="11.5" width="18" height="9.5" rx="1" fill="none" stroke="#4A2518" stroke-width="0.8" />
    {/* Body wood plank lines */}
    <line x1="4" y1="15" x2="20" y2="15" stroke="#5C3320" stroke-width="0.5" opacity="0.5" />
    <line x1="4" y1="18" x2="20" y2="18" stroke="#5C3320" stroke-width="0.5" opacity="0.5" />
    {/* Gold clasp plate */}
    <rect x="9.5" y="12.5" width="5" height="4" rx="0.8" fill="#D4A03C" />
    <rect x="9.5" y="12.5" width="5" height="4" rx="0.8" fill="none" stroke="#B8860B" stroke-width="0.5" />
    {/* Keyhole */}
    <circle cx="12" cy="13.8" r="0.9" fill="#2C1810" />
    <rect x="11.5" y="14.2" width="1" height="1.5" rx="0.2" fill="#2C1810" />
    {/* Gold corner studs */}
    <circle cx="5" cy="13" r="0.7" fill="#D4A03C" stroke="#B8860B" stroke-width="0.3" />
    <circle cx="19" cy="13" r="0.7" fill="#D4A03C" stroke="#B8860B" stroke-width="0.3" />
    <circle cx="5" cy="19.5" r="0.7" fill="#D4A03C" stroke="#B8860B" stroke-width="0.3" />
    <circle cx="19" cy="19.5" r="0.7" fill="#D4A03C" stroke="#B8860B" stroke-width="0.3" />
  </svg>
);

// Main navigation items
const navItems: NavItem[] = [
  // Search features first (Trade, Live, Searches), then Currency, Mods, Stash
  { id: 'trade', label: 'Trade', icon: '🔍', shortcut: '1' },
  { id: 'live', label: 'Live', icon: '⚡', shortcut: '2' },
  { id: 'searches', label: 'Saved', icon: '🔖', shortcut: '3' },
  { id: 'currency', label: 'Currency', icon: '💰', shortcut: '4' },
  { id: 'mods', label: 'Mods', icon: '🗺️', shortcut: '5' },
  { id: 'stash', label: 'Stash', icon: StashIcon, shortcut: '6' },
];

// Settings item (separate, at bottom)
const settingsItem: NavItem = { id: 'settings', label: 'Settings', icon: LogoIcon, shortcut: 'O' };

interface NavigationProps {
  currentView: ViewType;
  onViewChange: (view: ViewType) => void;
  collapsed?: boolean;
  disabledItems?: Set<ViewType>;
  /** items not shown at all (e.g. Stash in PoE2, which has no stash API) */
  hiddenItems?: Set<ViewType>;
  /** Count bubble per item (e.g. new live listings not seen yet) */
  counts?: Partial<Record<ViewType, number>>;
}

export function Navigation(props: NavigationProps) {
  return (
    <nav class="nav-rail" classList={{ 'nav-rail--collapsed': props.collapsed }}>
      {/* Main nav items */}
      <For each={navItems.filter(item => !props.hiddenItems?.has(item.id))}>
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
            <span class="nav-item__icon">
              {typeof item.icon === 'string' ? item.icon : item.icon()}
            </span>
            <Show when={!props.collapsed}>
              <span class="nav-item__label">{item.label}</span>
            </Show>
            <Show when={item.disabled}>
              <span class="nav-item__badge">Soon</span>
            </Show>
            <Show when={(props.counts?.[item.id] ?? 0) > 0}>
              <span class="nav-item__count" aria-label={`${props.counts![item.id]} new`}>
                {props.counts![item.id]! > 99 ? '99+' : props.counts![item.id]}
              </span>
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
        data-tip={`${settingsItem.label} (${settingsItem.shortcut})`}
      >
        <span class="nav-item__icon">{typeof settingsItem.icon === 'string' ? settingsItem.icon : settingsItem.icon()}</span>
        <Show when={!props.collapsed}>
          <span class="nav-item__label">{settingsItem.label}</span>
        </Show>
      </button>
    </nav>
  );
}
