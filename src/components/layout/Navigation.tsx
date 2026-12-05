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
  /** Line icon (LINE_ICONS) */
  icon: () => JSX.Element;
  shortcut?: string;
  disabled?: boolean;
}

/** Line icons: drawn for Agora, 24 px grid, currentColor (the item's colour:
    muted, brighter on hover, gold when selected). Settings keeps the medallion. */
const Line = (p: { children: JSX.Element }) => (
  <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7"
    stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">{p.children}</svg>
);
const LINE_ICONS = {
  trade: () => <Line><circle cx="10.5" cy="10.5" r="6.5" /><path d="M15.5 15.5 20.5 20.5" /></Line>,
  live: () => <Line><path d="M13.2 2.8 5.5 13.4h5.8l-.9 7.8 7.8-10.7h-5.9z" /></Line>,
  searches: () => <Line><path d="M7 3.5h10a1 1 0 0 1 1 1v16l-6-4.2-6 4.2v-16a1 1 0 0 1 1-1z" /></Line>,
  currency: () => <Line><ellipse cx="12" cy="6.5" rx="6.5" ry="2.6" /><path d="M5.5 6.5v5c0 1.4 2.9 2.6 6.5 2.6s6.5-1.2 6.5-2.6v-5" /><path d="M5.5 11.5v5.4c0 1.4 2.9 2.6 6.5 2.6s6.5-1.2 6.5-2.6v-5.4" /></Line>,
  mods: () => <Line><path d="M3.5 6.2 9 3.8l6 2.4 5.5-2.4v14l-5.5 2.4-6-2.4-5.5 2.4z" /><path d="M9 3.8v14M15 6.2v14" /></Line>,
  stash: () => <Line><rect x="3.5" y="8.5" width="17" height="11" rx="1.5" /><path d="M3.5 8.5 5.6 4.5h12.8l2.1 4M10 12.5h4" /></Line>,
  help: () => <Line><circle cx="12" cy="12" r="9" /><path d="M9.3 9.3a2.8 2.8 0 1 1 4.1 2.5c-.9.5-1.4 1-1.4 2v.5" /><path d="M12 17.2h.01" /></Line>,
} satisfies Partial<Record<ViewType, () => JSX.Element>>;

// Main navigation items
const navItems: NavItem[] = [
  // Search features first (Trade, Live, Searches), then Currency, Mods, Stash
  { id: 'trade', label: 'Trade', icon: LINE_ICONS.trade, shortcut: '1' },
  { id: 'live', label: 'Live', icon: LINE_ICONS.live, shortcut: '2' },
  { id: 'searches', label: 'Saved', icon: LINE_ICONS.searches, shortcut: '3' },
  { id: 'currency', label: 'Currency', icon: LINE_ICONS.currency, shortcut: '4' },
  { id: 'mods', label: 'Mods', icon: LINE_ICONS.mods, shortcut: '5' },
  { id: 'stash', label: 'Stash', icon: LINE_ICONS.stash, shortcut: '6' },
];

// Help and Settings (separate, at the bottom)
const helpItem: NavItem = { id: 'help', label: 'Help', icon: LINE_ICONS.help };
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
    <nav class="nav-rail" data-guide="nav" classList={{ 'nav-rail--collapsed': props.collapsed }}>
      {/* Main nav items */}
      <For each={navItems.filter(item => !props.hiddenItems?.has(item.id))}>
        {(item) => {
          const isDisabled = () => item.disabled || props.disabledItems?.has(item.id);
          return (
          <button
            class="nav-item"
            data-guide={`nav.${item.id}`}
            classList={{
              'nav-item--active': props.currentView === item.id,
              'nav-item--disabled': isDisabled(),
            }}
            onClick={() => !isDisabled() && props.onViewChange(item.id)}
            title={item.disabled ? `${item.label} (Coming Soon)` : isDisabled() ? `${item.label} (Not applicable)` : `${item.label} (${item.shortcut})`}
            disabled={isDisabled()}
          >
            <span class="nav-item__icon">{item.icon()}</span>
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

      {/* Spacer to push Help and Settings to the bottom */}
      <div class="nav-rail__spacer" />

      {/* Help: report a bug / suggest a feature, logs */}
      <button
        class="nav-item"
        data-guide="nav.help"
        classList={{ 'nav-item--active': props.currentView === helpItem.id }}
        onClick={() => props.onViewChange(helpItem.id)}
        data-tip="Help: guides, report a bug, suggest a feature"
      >
        <span class="nav-item__icon">{helpItem.icon()}</span>
        <Show when={!props.collapsed}>
          <span class="nav-item__label">{helpItem.label}</span>
        </Show>
      </button>

      {/* Settings button at bottom */}
      <button
        class="nav-item"
        data-guide="nav.settings"
        classList={{
          'nav-item--active': props.currentView === settingsItem.id,
        }}
        onClick={() => props.onViewChange(settingsItem.id)}
        data-tip={`${settingsItem.label} (${settingsItem.shortcut})`}
      >
        <span class="nav-item__icon">{settingsItem.icon()}</span>
        <Show when={!props.collapsed}>
          <span class="nav-item__label">{settingsItem.label}</span>
        </Show>
      </button>
    </nav>
  );
}
