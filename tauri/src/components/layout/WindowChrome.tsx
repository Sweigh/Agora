/**
 * WindowChrome - Draggable title bar with app controls
 * Displays title, settings button, and close button
 */

import { Show } from "solid-js";

interface WindowChromeProps {
  title: string;
  subtitle?: string;
  status?: string;
  onCloseClick: () => void;
}

export function WindowChrome(props: WindowChromeProps) {
  return (
    <div class="window-chrome">
      <div class="window-chrome__left">
        <span class="window-chrome__title">{props.title}</span>
        <Show when={props.subtitle}>
          <span class="window-chrome__subtitle">{props.subtitle}</span>
        </Show>
      </div>
      <div class="window-chrome__right">
        <Show when={props.status}>
          <span class="window-chrome__status">{props.status}</span>
        </Show>
        <button
          class="window-chrome__btn window-chrome__btn--close"
          onClick={props.onCloseClick}
          title="Close"
        >
          <svg class="w-4 h-4" fill="none" stroke="currentColor" viewBox="0 0 24 24">
            <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M6 18L18 6M6 6l12 12" />
          </svg>
        </button>
      </div>
    </div>
  );
}
