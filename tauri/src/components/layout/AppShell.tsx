/**
 * AppShell - Main application layout wrapper
 * Combines WindowChrome, Navigation, and content area
 * NOTE: This component is not currently used by AppRefactored.tsx
 */

import { JSX, Show } from "solid-js";
import { WindowChrome } from "./WindowChrome";
import { Navigation } from "./Navigation";
import type { ViewType } from "../../types";

interface AppShellProps {
  currentView: ViewType;
  onViewChange: (view: ViewType) => void;
  showNavigation?: boolean;
  children: JSX.Element;
}

export function AppShell(props: AppShellProps) {
  // Don't show navigation when in settings
  const showNav = () => props.showNavigation !== false && props.currentView !== 'settings';

  return (
    <div class="app-shell">
      <WindowChrome
        title="Agora"
        onCloseClick={() => {}}
      />
      <div class="app-shell__body">
        <Show when={showNav()}>
          <Navigation
            currentView={props.currentView}
            onViewChange={props.onViewChange}
          />
        </Show>
        <main class="app-shell__content">
          {props.children}
        </main>
      </div>
    </div>
  );
}
