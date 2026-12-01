/**
 * WindowChrome - Draggable title bar with app controls
 * Three-column layout: [rate limit indicator] [centered title] [league dropdown + close button]
 */

import { Show, For } from "solid-js";
import type { LeagueResult } from "../../types";
import { RateLimitIndicator } from "./RateLimitIndicator";

interface WindowChromeProps {
  title: string;
  exchangeRate?: string | null;
  exchangeRateTimestamp?: string | null;
  isPricingLoading?: boolean;
  leagues?: LeagueResult[];
  selectedLeague?: string;
  onLeagueChange?: (league: string) => void;
  onCloseClick: () => void;
  /** version of an available update (shows the Update pill) */
  updateVersion?: string | null;
  onUpdateClick?: () => void;
}

const formatTimestamp = (raw: string | null | undefined): string | null => {
  if (!raw) return null;
  try {
    const d = new Date(raw.replace(' ', 'T'));
    if (isNaN(d.getTime())) return null;
    const time = d.toLocaleTimeString([], { hour: 'numeric', minute: '2-digit', second: '2-digit' });
    const tz = d.toLocaleTimeString([], { timeZoneName: 'short' }).split(' ').pop() ?? '';
    return `as of ${time} ${tz}`;
  } catch {
    return null;
  }
};

export function WindowChrome(props: WindowChromeProps) {
  return (
    <div class="window-chrome">
      <div class="window-chrome__left">
        <RateLimitIndicator />
        <Show when={props.exchangeRate} fallback={
          <Show when={props.isPricingLoading}>
            <span class="window-chrome__loading-rate">Loading rates...</span>
          </Show>
        }>
          <span class="window-chrome__exchange-rate">
            {props.exchangeRate}
            <Show when={formatTimestamp(props.exchangeRateTimestamp)}>
              {(ts) => <span class="window-chrome__exchange-rate-timestamp">{ts()}</span>}
            </Show>
          </span>
        </Show>
      </div>
      <div class="window-chrome__center">
        <span class="window-chrome__title">{props.title}</span>
      </div>
      <div class="window-chrome__right">
        <Show when={props.updateVersion}>
          <button
            class="window-chrome__update"
            style={{ "-webkit-app-region": "no-drag" }}
            onClick={() => props.onUpdateClick?.()}
            title={`Agora ${props.updateVersion} is available - click to update`}
          >
            Update {props.updateVersion}
          </button>
        </Show>
        <Show when={props.leagues && props.leagues!.length > 0}>
          <div class="window-chrome__league" style={{ "-webkit-app-region": "no-drag" }}>
            <select
              class="window-chrome__league-select"
              value={props.selectedLeague}
              onChange={(e) => props.onLeagueChange?.(e.currentTarget.value)}
            >
              <For each={props.leagues}>
                {(league) => (
                  <option value={league.id}>{league.text}</option>
                )}
              </For>
            </select>
          </div>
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
