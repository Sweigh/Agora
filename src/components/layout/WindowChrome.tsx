/**
 * WindowChrome - Draggable title bar with app controls
 * Three-column layout: [rate limit indicator] [centered title] [league dropdown + close button]
 */

import { Show, For } from "solid-js";
import type { LeagueResult } from "../../types";
import { RateLimitIndicator } from "./RateLimitIndicator";

interface WindowChromeProps {
  title: string;
  /** one row per rate, stacked vertically */
  exchangeRate?: string[] | null;
  /** value of 1 Divine per column (PoE2: ex + c, PoE1: c): hover shows 0.1–1.0 div */
  divineBreakdown?: { perDivine: number; unit: string }[] | null;
  exchangeRateTimestamp?: string | null;
  isPricingLoading?: boolean;
  leagues?: LeagueResult[];
  selectedLeague?: string;
  onLeagueChange?: (league: string) => void;
  onCloseClick: () => void;
  /** Title-bar pin: keep the window open (e.g. on a second monitor) */
  pinned?: boolean;
  onPinClick?: () => void;
  /** The rate breakdown popup opened/closed (hover). The native trade webview
   *  is drawn above all HTML, so the app hides it while the popup is open. */
  onRatesPopup?: (open: boolean) => void;
  /** Maximize / restore (the window has no native frame, so it needs its own button) */
  maximized?: boolean;
  onMaximizeClick?: () => void;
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

/** 0.1, 0.2, … 1.0 divine */
const DIVINE_FRACTIONS = Array.from({ length: 10 }, (_, i) => (i + 1) / 10);

/** Same rounding as the header rates: whole numbers from 100 up, else 1 decimal */
const formatAmount = (v: number): string => (v >= 100 ? Math.round(v).toString() : v.toFixed(1));

export function WindowChrome(props: WindowChromeProps) {
  return (
    <div class="window-chrome">
      <div class="window-chrome__left">
        <RateLimitIndicator />
        <Show when={props.exchangeRate && props.exchangeRate.length > 0} fallback={
          <Show when={props.isPricingLoading}>
            <span class="window-chrome__loading-rate">Loading rates...</span>
          </Show>
        }>
          <div
            class="window-chrome__exchange-rate"
            onMouseEnter={() => props.onRatesPopup?.(true)}
            onMouseLeave={() => props.onRatesPopup?.(false)}
          >
            {/* One grid row per rate: "1 div" | "=" | "411 ex", so the "=" signs
                line up in their own column with equal space on both sides */}
            <div class="window-chrome__exchange-rate-lines">
              <For each={props.exchangeRate!}>
                {(line) => {
                  const [left, right] = line.includes(" = ") ? line.split(" = ", 2) : [line, ""];
                  return (
                    <>
                      <span class="window-chrome__rate-lhs">{left}</span>
                      <span class="window-chrome__rate-eq" aria-hidden={!right}>{right ? "=" : ""}</span>
                      <span class="window-chrome__rate-rhs">{right}</span>
                    </>
                  );
                }}
              </For>
            </div>
            {/* Hover popup: 0.1–1.0 div in each unit, then when the rates are
                from (the "as of" time used to sit beside the rates) */}
            <Show when={props.divineBreakdown || formatTimestamp(props.exchangeRateTimestamp)}>
              <div
                class="window-chrome__rate-breakdown"
                role="tooltip"
                style={{ "grid-template-columns": `repeat(${(props.divineBreakdown?.length ?? 0) + 1}, auto)` }}
              >
                <Show when={props.divineBreakdown}>
                  {(b) => (
                    <For each={DIVINE_FRACTIONS}>
                      {(f) => (
                        <>
                          <span class="window-chrome__rate-breakdown-div">{f.toFixed(1)} div</span>
                          <For each={b()}>
                            {(col) => (
                              <span class="window-chrome__rate-breakdown-value">
                                {formatAmount(col.perDivine * f)} {col.unit}
                              </span>
                            )}
                          </For>
                        </>
                      )}
                    </For>
                  )}
                </Show>
                <Show when={formatTimestamp(props.exchangeRateTimestamp)}>
                  {(ts) => (
                    <span
                      class="window-chrome__rate-breakdown-asof"
                      classList={{ "window-chrome__rate-breakdown-asof--alone": !props.divineBreakdown }}
                    >
                      Rates {ts()}
                    </span>
                  )}
                </Show>
              </div>
            </Show>
          </div>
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
            data-tip={`Agora ${props.updateVersion} is available - click to update`}
          >
            Update {props.updateVersion}
          </button>
        </Show>
        <Show when={props.leagues && props.leagues!.length > 0}>
          <div class="window-chrome__league" style={{ "-webkit-app-region": "no-drag" }} data-guide="chrome.league">
            <select
              class="window-chrome__league-select"
              aria-label="League"
              value={props.selectedLeague}
              onChange={(e) => props.onLeagueChange?.(e.currentTarget.value)}
            >
              <For each={props.leagues}>
                {(league) => (
                  <option value={league.id} selected={league.id === props.selectedLeague}>{league.text}</option>
                )}
              </For>
            </select>
          </div>
        </Show>
        <Show when={props.onPinClick}>
          <button
            class="window-chrome__btn window-chrome__btn--pin"
            data-guide="chrome.pin"
            classList={{ 'window-chrome__btn--pinned': props.pinned }}
            onClick={() => props.onPinClick!()}
            aria-pressed={!!props.pinned}
            aria-label={props.pinned ? "Unpin window" : "Pin window"}
            data-tip={props.pinned
              ? "Pinned: stays open (clicking elsewhere and Escape don't close it). Click to unpin."
              : "Pin: keep Agora open, e.g. on a second monitor"}
          >
            <svg class="w-4 h-4" viewBox="0 0 24 24" fill={props.pinned ? "currentColor" : "none"} stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
              <path d="M9 3h6l-1 6 4 4H6l4-4-1-6z" />
              <path d="M12 13v8" />
            </svg>
          </button>
        </Show>
        <Show when={props.onMaximizeClick}>
          <button
            class="window-chrome__btn"
            onClick={() => props.onMaximizeClick!()}
            aria-label={props.maximized ? "Restore window size" : "Maximize window"}
            data-tip={props.maximized ? "Restore down" : "Maximize"}
          >
            <Show
              when={props.maximized}
              fallback={
                <svg class="w-4 h-4" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">
                  <rect x="5" y="5" width="14" height="14" rx="1" />
                </svg>
              }
            >
              <svg class="w-4 h-4" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">
                <rect x="4" y="8" width="12" height="12" rx="1" />
                <path d="M8 8V5a1 1 0 0 1 1-1h10a1 1 0 0 1 1 1v10a1 1 0 0 1-1 1h-3" />
              </svg>
            </Show>
          </button>
        </Show>
        <button
          class="window-chrome__btn window-chrome__btn--close"
          onClick={props.onCloseClick}
          aria-label="Close"
          data-tip="Close"
        >
          <svg class="w-4 h-4" fill="none" stroke="currentColor" viewBox="0 0 24 24">
            <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M6 18L18 6M6 6l12 12" />
          </svg>
        </button>
      </div>
    </div>
  );
}
