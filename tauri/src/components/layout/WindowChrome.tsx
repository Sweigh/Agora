/**
 * WindowChrome - Draggable title bar with app controls
 * Displays title, settings button, and close button
 */

import { Show } from "solid-js";

interface WindowChromeProps {
  title: string;
  subtitle?: string;
  status?: string;
  onSettingsClick: () => void;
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
        <button
          class="window-chrome__btn"
          onClick={props.onSettingsClick}
          title="Settings"
        >
          <svg class="w-4 h-4" fill="none" stroke="currentColor" viewBox="0 0 24 24">
            <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2"
              d="M10.325 4.317c.426-1.756 2.924-1.756 3.35 0a1.724 1.724 0 002.573 1.066c1.543-.94 3.31.826 2.37 2.37a1.724 1.724 0 001.065 2.572c1.756.426 1.756 2.924 0 3.35a1.724 1.724 0 00-1.066 2.573c.94 1.543-.826 3.31-2.37 2.37a1.724 1.724 0 00-2.572 1.065c-.426 1.756-2.924 1.756-3.35 0a1.724 1.724 0 00-2.573-1.066c-1.543.94-3.31-.826-2.37-2.37a1.724 1.724 0 00-1.065-2.572c-1.756-.426-1.756-2.924 0-3.35a1.724 1.724 0 001.066-2.573c-.94-1.543.826-3.31 2.37-2.37.996.608 2.296.07 2.572-1.065z" />
            <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2"
              d="M15 12a3 3 0 11-6 0 3 3 0 016 0z" />
          </svg>
        </button>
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
