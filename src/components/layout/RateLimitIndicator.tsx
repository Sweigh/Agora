/**
 * RateLimitIndicator - Compact rate limit status display for window chrome
 *
 * Shows a single mini usage bar for the unified API rate limit,
 * color-coded by usage level. During emergency stop, shows a
 * pulsing countdown badge.
 *
 * Uses a single window because the PoE API applies one rate limit
 * across all trade endpoints (search + fetch share the same bucket).
 *
 * Updates in real-time via Tauri "rate-limit-status" events.
 *
 * Tooltips use the shared `data-tip` layer (TooltipLayer: a portal above
 * everything, updated in place as the countdown ticks). Until Dec 3 2026 they
 * were a CSS ::after on the header, drawn under the nav column (user report).
 */

import { createSignal, onMount, onCleanup, Show } from "solid-js";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

interface RuleSnapshot {
  current_usage: number;
  max_hits: number;
  window_seconds: number;
}

interface EndpointDetail {
  endpoint: string;
  rules: RuleSnapshot[];
}

interface RateLimitStatus {
  usage_percent: number;
  usage_level: string;
  requests_used: number;
  requests_max: number;
  is_blocked: boolean;
  blocked_until_secs: number;
  emergency_stop: boolean;
  is_waiting: boolean;
  wait_secs: number;
  endpoints: EndpointDetail[];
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

const formatWindow = (secs: number): string => {
  if (secs >= 60) return `${Math.round(secs / 60)}m`;
  return `${secs}s`;
};

/** Readable names of the limiter's endpoints */
const ENDPOINT_NAMES: Record<string, string> = {
  trade_search: "Searches",
  trade_fetch: "Result fetches",
  stash_fetch: "Stash",
  trade_history: "Sale history",
};

const buildRuleLines = (endpoints: EndpointDetail[]): string => {
  if (!endpoints || endpoints.length === 0) return "";
  return endpoints.map(ep => {
    const rules = ep.rules.map(r =>
      `${r.current_usage}/${r.max_hits} per ${formatWindow(r.window_seconds)}`
    ).join(", ");
    return `${ENDPOINT_NAMES[ep.endpoint] ?? ep.endpoint}: ${rules}`;
  }).join("\n");
};

const buildBarTooltip = (s: RateLimitStatus): string => {
  const desc = levelDescription(s.usage_level);
  let tip = `API usage: ${s.requests_used}/${s.requests_max} requests (${Math.round(s.usage_percent)}%) - ${desc}`;
  const rules = buildRuleLines(s.endpoints);
  if (rules) tip += `\n${rules}`;
  return tip;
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
            <Show when={s().is_waiting} fallback={
              <>
                {/* "API" centred above the bar (saves header width) */}
                <div
                  class="rate-limit-indicator__bar"
                  data-tip={buildBarTooltip(s())}
                >
                  <span class="rate-limit-indicator__prefix">API</span>
                  <div class="rate-limit-indicator__track">
                    <div
                      class="rate-limit-indicator__fill"
                      style={{
                        width: `${Math.min(s().usage_percent, 100)}%`,
                        background: levelColor(s().usage_level),
                      }}
                    />
                  </div>
                </div>
              </>
            }>
              {/* Waiting state - rate limiter is holding a request */}
              <div
                class="rate-limit-indicator__waiting"
                data-tip={`Rate limiter holding request - waiting ${Math.ceil(s().wait_secs)}s to avoid penalty${s().endpoints.length ? "\n" + buildRuleLines(s().endpoints) : ""}`}
              >
                <span class="rate-limit-indicator__waiting-label">API</span>
                <span class="rate-limit-indicator__countdown">
                  {Math.ceil(s().wait_secs)}s
                </span>
              </div>
            </Show>
          }>
            {/* Emergency stop - blocked badge with countdown */}
            <div
              class="rate-limit-indicator__blocked"
              data-tip={`API rate limit exceeded - all requests blocked for ${Math.ceil(s().blocked_until_secs)}s\nSearches and result fetches will resume automatically.${s().endpoints.length ? "\n" + buildRuleLines(s().endpoints) : ""}`}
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
