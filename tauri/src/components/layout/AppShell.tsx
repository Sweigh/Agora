/**
 * AppShell - Main application layout wrapper
 * Combines WindowChrome, Navigation, and content area
 */

import { JSX, Show } from "solid-js";
import { WindowChrome } from "./WindowChrome";
import { Navigation } from "./Navigation";
import type { ViewType } from "../../types";

interface AppShellProps {
  currentView: ViewType;
  onViewChange: (view: ViewType) => void;
  status?: string;
  showNavigation?: boolean;
  children: JSX.Element;
}

export function AppShell(props: AppShellProps) {
  // Don't show navigation when in settings
  const showNav = () => props.showNavigation !== false && props.currentView !== 'settings';

  return (
    <div class="app-shell">
      <WindowChrome
        currentView={props.currentView}
        onViewChange={props.onViewChange}
        status={props.status}
      />
      <div class="app-shell__body">
        <Show when={showNav()}>
          <Navigation
            currentView={props.currentView}
            onNavigate={props.onViewChange}
          />
        </Show>
        <main class="app-shell__content">
          {props.children}
        </main>
      </div>
    </div>
  );
}
