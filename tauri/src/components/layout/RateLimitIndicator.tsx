/**
 * RateLimitIndicator - Compact rate limit status display for window chrome
 *
 * Shows mini usage bars for Search (S) and Fetch (F) endpoints,
 * color-coded by usage level. During emergency stop, shows a
 * pulsing countdown badge.
 *
 * Updates in real-time via Tauri "rate-limit-status" events.
 */

import { createSignal, onMount, onCleanup, Show } from "solid-js";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

interface RateLimitStatus {
  search_usage_percent: number;
  search_usage_level: string;
  search_requests_used: number;
  search_requests_max: number;
  fetch_usage_percent: number;
  fetch_usage_level: string;
  fetch_requests_used: number;
  fetch_requests_max: number;
  is_blocked: boolean;
  blocked_until_secs: number;
  emergency_stop: boolean;
}

const levelColor = (level: string): string => {
  switch (level) {
    case "safe": return "var(--color-success, #30a030)";
    case "warning": return "var(--poe-tier-warning, #a0a030)";
    case "high": return "#cc7030";
    case "critical": return "var(--color-error, #cc3030)";
    default: return "var(--color-text-muted)";
  }
};

const levelDescription = (level: string): string => {
  switch (level) {
    case "safe": return "OK";
    case "warning": return "Moderate";
    case "high": return "High - requests may be delayed";
    case "critical": return "At limit - requests will be delayed";
    default: return "";
  }
};

const buildBarTooltip = (label: string, used: number, max: number, pct: number, level: string): string => {
  const desc = levelDescription(level);
  return `${label} API usage: ${used}/${max} requests (${Math.round(pct)}%)\nStatus: ${desc}`;
};

export function RateLimitIndicator() {
  const [status, setStatus] = createSignal<RateLimitStatus | null>(null);
  let unlisten: UnlistenFn | null = null;

  onMount(async () => {
    unlisten = await listen<RateLimitStatus>("rate-limit-status", (event) => {
      setStatus(event.payload);
    });
  });

  onCleanup(() => {
    unlisten?.();
  });

  return (
    <Show when={status()}>
      {(s) => (
        <div
          class="rate-limit-indicator"
          style={{ "-webkit-app-region": "no-drag" }}
        >
          <Show when={s().emergency_stop} fallback={
            <>
              <span class="rate-limit-indicator__prefix">API</span>
              {/* Search bar */}
              <div
                class="rate-limit-indicator__bar"
                title={buildBarTooltip("Search", s().search_requests_used, s().search_requests_max, s().search_usage_percent, s().search_usage_level)}
              >
                <span class="rate-limit-indicator__label">S</span>
                <div class="rate-limit-indicator__track">
                  <div
                    class="rate-limit-indicator__fill"
                    style={{
                      width: `${Math.min(s().search_usage_percent, 100)}%`,
                      background: levelColor(s().search_usage_level),
                    }}
                  />
                </div>
              </div>
              {/* Fetch bar */}
              <div
                class="rate-limit-indicator__bar"
                title={buildBarTooltip("Fetch", s().fetch_requests_used, s().fetch_requests_max, s().fetch_usage_percent, s().fetch_usage_level)}
              >
                <span class="rate-limit-indicator__label">F</span>
                <div class="rate-limit-indicator__track">
                  <div
                    class="rate-limit-indicator__fill"
                    style={{
                      width: `${Math.min(s().fetch_usage_percent, 100)}%`,
                      background: levelColor(s().fetch_usage_level),
                    }}
                  />
                </div>
              </div>
            </>
          }>
            {/* Emergency stop - blocked badge with countdown */}
            <div
              class="rate-limit-indicator__blocked"
              title={`API rate limit exceeded - all requests blocked for ${Math.ceil(s().blocked_until_secs)}s\nSearches and result fetches will resume automatically.`}
            >
              <span class="rate-limit-indicator__blocked-icon">!</span>
              <span class="rate-limit-indicator__blocked-label">API</span>
              <span class="rate-limit-indicator__countdown">
                {Math.ceil(s().blocked_until_secs)}s
              </span>
            </div>
          </Show>
        </div>
      )}
    </Show>
  );
}
