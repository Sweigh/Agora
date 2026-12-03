/**
 * StashView - Stash Tab Analyzer
 * PoE1: monitors stash tabs for identified rare items and flags those with high-tier mods.
 * Uses POESESSID cookie authentication with the character-window API.
 * PoE2: there is no stash API — renders Poe2StashView (account listings via trade search).
 */

import { createSignal, createEffect, on, onCleanup, For, Show } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import type { StashItem, StashTab, StashScanStatus, StashPreferences } from "../../types/stash";
import { ModTierBadge } from "./stashShared";
import { Poe2StashView } from "./Poe2StashView";

/**
 * PoE2 stash analytics is on the BACKLOG (Nov 30 2026): full listing scans hit
 * an undocumented GGG trade limit (429 + Retry-After 600, no X-Rate-Limit
 * headers) twice in two attempts, blocking price checks for 10 min each time.
 * The view and backend are kept intact — see CLAUDE.md "PoE2 Stash View".
 * Flip to true only once that limit is understood or GGG offers a PoE2 stash API.
 */
const POE2_STASH_ENABLED = false;

function Poe2StashBacklogNotice() {
  return (
    <div class="stash-view">
      <div class="poe2-note" style={{ padding: "16px" }}>
        PoE2 stash analytics is on hold. GGG has no PoE2 stash API, and scanning an account's trade
        listings ran into an unpublished trade rate limit that also blocked price checks for 10 minutes.
        It will return when the API supports it better. Price checks are not affected.
      </div>
    </div>
  );
}

interface StashViewProps {
  league: string;
  isPoe2: boolean;
}

function isJewelItem(item: StashItem): boolean {
  return item.base_type.toLowerCase().includes("jewel");
}

export function StashView(props: StashViewProps) {
  // PoE2 has no stash API: its view is built on the account's trade listings.
  // <Show> unmounts the PoE1 view (stopping its polling) when the game switches.
  return (
    <Show when={props.isPoe2} fallback={<Poe1StashView league={props.league} isPoe2={false} />}>
      <Show when={POE2_STASH_ENABLED} fallback={<Poe2StashBacklogNotice />}>
        <Poe2StashView league={props.league} />
      </Show>
    </Show>
  );
}

function Poe1StashView(props: StashViewProps) {
  // Session state
  const [hasSession, setHasSession] = createSignal(false);
  const [accountName, setAccountName] = createSignal("");
  const [sessionInput, setSessionInput] = createSignal("");
  const [accountInput, setAccountInput] = createSignal("");
  const [sessionError, setSessionError] = createSignal<string | null>(null);

  // UI state
  const [tabs, setTabs] = createSignal<StashTab[]>([]);
  const [monitoredTabs, setMonitoredTabs] = createSignal<Set<string>>(new Set());
  const [isPolling, setIsPolling] = createSignal(false);
  const [isScanning, setIsScanning] = createSignal(false);
  const [minScore, setMinScore] = createSignal(2);
  const [viewMode, setViewMode] = createSignal<"all" | "by-tab">("all");
  const [itemFilter, setItemFilter] = createSignal<"equipment" | "jewels">("equipment");
  const [jewelSearch, setJewelSearch] = createSignal("");
  const [items, setItems] = createSignal<StashItem[]>([]);
  const [scanStatus, setScanStatus] = createSignal<StashScanStatus>({
    last_scan_time: null,
    items_analyzed: 0,
    items_flagged: 0,
    is_scanning: false,
    next_scan_secs: 0,
  });
  const [error, setError] = createSignal<string | null>(null);
  const [tabsLoading, setTabsLoading] = createSignal(false);

  // Polling timer
  let pollIntervalId: ReturnType<typeof setInterval> | null = null;
  const POLL_INTERVAL_MS = 5 * 60 * 1000; // 5 minutes

  // Debounced preference save
  let prefsSaveTimeout: ReturnType<typeof setTimeout> | null = null;
  const savePrefsDebounced = () => {
    if (prefsSaveTimeout) clearTimeout(prefsSaveTimeout);
    prefsSaveTimeout = setTimeout(async () => {
      try {
        await invoke("save_stash_preferences", {
          monitoredTabs: Array.from(monitoredTabs()),
          minScore: minScore(),
          viewMode: viewMode(),
          autoPoll: isPolling(),
          itemFilter: itemFilter(),
        });
      } catch (e) {
        console.error("[Stash] Failed to save preferences:", e);
      }
    }, 500);
  };

  // Start auto-polling (extracted for reuse on restore).
  // scanNow=false starts the interval without an immediate full scan (used when
  // restoring on mount with cached items, so re-opening the view doesn't rescan).
  const startPolling = (scanNow: boolean = true) => {
    if (pollIntervalId) clearInterval(pollIntervalId);
    setIsPolling(true);
    if (scanNow) scanTabs();
    pollIntervalId = setInterval(() => {
      if (!isScanning()) {
        scanTabs();
      }
    }, POLL_INTERVAL_MS);
  };

  // Check session on mount
  createEffect(async () => {
    try {
      const [exists, account] = await invoke<[boolean, string | null]>("get_poe_session");
      setHasSession(exists);
      if (account) setAccountName(account);
    } catch (e) {
      console.error("[Stash] Failed to check session:", e);
    }
  });

  // Restore cached items and preferences on mount
  createEffect(async () => {
    if (!hasSession()) return;
    try {
      // Restore preferences
      const prefs = await invoke<StashPreferences>("get_stash_preferences");
      if (prefs.monitored_tabs.length > 0) setMonitoredTabs(new Set(prefs.monitored_tabs));
      if (prefs.min_score !== null) setMinScore(prefs.min_score);
      if (prefs.view_mode === "all" || prefs.view_mode === "by-tab") setViewMode(prefs.view_mode);
      if (prefs.item_filter === "equipment" || prefs.item_filter === "jewels") setItemFilter(prefs.item_filter);

      // Restore cached items from backend (in-memory or disk)
      const cached = await invoke<StashItem[]>("load_stash_cache", { league: props.league });
      if (cached.length > 0) {
        setItems(cached);
        const score = prefs.min_score ?? 2;
        setScanStatus((prev) => ({
          ...prev,
          items_analyzed: cached.length,
          items_flagged: cached.filter((i) => i.tier_score >= score).length,
          last_scan_time: "restored",
        }));
      }

      // Reload tab list if we had monitored tabs
      if (prefs.monitored_tabs.length > 0) {
        await loadTabs();
      }

      // Restart auto-polling if it was enabled. Skip the immediate scan when we
      // already restored cached items — the next interval tick will refresh them.
      if (prefs.auto_poll) {
        startPolling(cached.length === 0);
      }
    } catch (e) {
      console.error("[Stash] Failed to restore state:", e);
    }
  });

  // League changed while the view is open: the tab list, items and scan status all
  // belong to the old league. Reset them and reload for the new league. The effects
  // above don't track props.league (it's only read after an await), so this is explicit.
  createEffect(on(() => props.league, async (league) => {
    setTabs([]);
    setItems([]);
    setError(null);
    setScanStatus({
      last_scan_time: null,
      items_analyzed: 0,
      items_flagged: 0,
      is_scanning: false,
      next_scan_secs: 0,
    });
    if (!hasSession()) return;
    try {
      // Make sure the backend's in-memory cache (league-agnostic) no longer holds
      // the old league's items before restoring from disk for the new league.
      await invoke("clear_stash_cache");
      if (league !== props.league) return;
      const cached = await invoke<StashItem[]>("load_stash_cache", { league });
      if (league !== props.league) return;
      if (cached.length > 0) {
        setItems(cached);
        setScanStatus((prev) => ({
          ...prev,
          items_analyzed: cached.length,
          items_flagged: cached.filter((i) => i.tier_score >= minScore()).length,
          last_scan_time: "restored",
        }));
      }
      if (monitoredTabs().size > 0) {
        await loadTabs();
      }
    } catch (e) {
      console.error("[Stash] Failed to reload for new league:", e);
    }
  }, { defer: true }));

  onCleanup(() => {
    if (pollIntervalId) clearInterval(pollIntervalId);
    if (prefsSaveTimeout) clearTimeout(prefsSaveTimeout);
  });

  // Save session credentials
  const saveSession = async () => {
    const sid = sessionInput().trim();
    const acct = accountInput().trim();
    if (!sid || !acct) {
      setSessionError("Both POESESSID and account name are required.");
      return;
    }
    try {
      await invoke("set_poe_session", { sessionId: sid, accountName: acct });
      setHasSession(true);
      setAccountName(acct);
      setSessionInput("");
      setSessionError(null);
    } catch (e) {
      setSessionError(`Failed to save session: ${e}`);
    }
  };

  // Disconnect session
  const disconnectSession = async () => {
    try {
      await invoke("clear_poe_session");
      setHasSession(false);
      setAccountName("");
      setTabs([]);
      setItems([]);
      setMonitoredTabs(new Set<string>());
      if (pollIntervalId) {
        clearInterval(pollIntervalId);
        pollIntervalId = null;
      }
      setIsPolling(false);
    } catch (e) {
      console.error("[Stash] Failed to clear session:", e);
    }
  };

  // Load stash tab list
  const loadTabs = async () => {
    setTabsLoading(true);
    setError(null);
    try {
      const league = props.league;
      const tabList = await invoke<StashTab[]>("fetch_stash_tabs", { league });
      if (league !== props.league) return; // league changed meanwhile — the reload handles it
      setTabs(tabList);
      console.log(`[Stash] Loaded ${tabList.length} stash tabs`);
    } catch (e) {
      setError(`${e}`);
    } finally {
      setTabsLoading(false);
    }
  };

  // Scan all monitored tabs
  const scanTabs = async () => {
    const selectedIds = Array.from(monitoredTabs());
    if (selectedIds.length === 0) {
      setError("No tabs selected for monitoring");
      return;
    }

    setIsScanning(true);
    setError(null);
    setScanStatus((prev) => ({
      ...prev,
      is_scanning: true,
      items_analyzed: 0,
    }));

    let totalNew = 0;
    // A league change mid-scan makes the remaining tabs (and the result) belong to
    // the old league — stop and let the league-change reload take over.
    const league = props.league;
    const leagueChanged = () => league !== props.league;

    for (const tabId of selectedIds) {
      if (leagueChanged()) break;
      const tab = tabs().find((t) => t.id === tabId);
      if (!tab) continue;

      try {
        const newItems = await invoke<StashItem[]>("fetch_stash_tab_items", {
          league,
          tabIndex: tab.index,
          tabId: tab.id,
          tabName: tab.name,
          isPoe2: props.isPoe2,
        });
        totalNew += newItems.length;
        if (newItems.length > 0) {
          console.log(`[Stash] ${newItems.length} new items in "${tab.name}"`);
        }
      } catch (e) {
        console.error(`[Stash] Error scanning "${tab.name}":`, e);
        setError(`Error scanning "${tab.name}": ${e}`);
        // Stop on rate limit (backend emergency stop is active; further requests
        // would fail or extend the penalty) or an invalid session. The poll
        // interval keeps running and the next tick retries once the limiter clears.
        const msg = String(e);
        if (msg.startsWith("Rate limited") || msg.startsWith("Session expired")) {
          break;
        }
      }

      // Rate limit: 500ms between requests
      await new Promise((r) => setTimeout(r, 500));
    }

    if (leagueChanged()) {
      setIsScanning(false);
      return;
    }

    // Refresh all cached items
    try {
      const allItems = await invoke<StashItem[]>("get_stash_cached_items", { minScore: 0 });
      setItems(allItems);

      const flagged = allItems.filter((i) => i.tier_score >= minScore()).length;
      setScanStatus({
        last_scan_time: new Date().toLocaleTimeString(),
        items_analyzed: allItems.length,
        items_flagged: flagged,
        is_scanning: false,
        next_scan_secs: 0,
      });
    } catch (e) {
      console.error("[Stash] Failed to refresh cache:", e);
    }

    setIsScanning(false);
  };

  // Toggle auto-polling
  const togglePolling = () => {
    if (isPolling()) {
      if (pollIntervalId) {
        clearInterval(pollIntervalId);
        pollIntervalId = null;
      }
      setIsPolling(false);
    } else {
      startPolling();
    }
    savePrefsDebounced();
  };

  const toggleTab = (tabId: string) => {
    const current = new Set(monitoredTabs());
    if (current.has(tabId)) {
      current.delete(tabId);
    } else {
      current.add(tabId);
    }
    setMonitoredTabs(current);
    savePrefsDebounced();
  };

  const updateMinScore = (score: number) => {
    setMinScore(score);
    savePrefsDebounced();
  };

  const updateViewMode = (mode: "all" | "by-tab") => {
    setViewMode(mode);
    savePrefsDebounced();
  };

  const updateItemFilter = (filter: "equipment" | "jewels") => {
    setItemFilter(filter);
    savePrefsDebounced();
  };

  const parseSearchTerms = (search: string): string[] =>
    search.split(/\s+/).filter((t) => t.length > 0);

  const itemMatchesAllTerms = (item: StashItem, terms: string[]): boolean => {
    const allMods = item.explicit_mods.map((m) => m.toLowerCase()).join("\n");
    return terms.every((term) => allMods.includes(term));
  };

  const countTermHits = (item: StashItem, terms: string[]): number => {
    if (terms.length === 0) return 0;
    return item.explicit_mods.filter((mod) => {
      const lower = mod.toLowerCase();
      return terms.some((term) => lower.includes(term));
    }).length;
  };

  const flaggedItems = () => {
    if (itemFilter() === "jewels") {
      const terms = parseSearchTerms(jewelSearch().toLowerCase().trim());
      return items()
        .filter((item) => isJewelItem(item))
        .filter((item) => {
          if (terms.length === 0) return true;
          return itemMatchesAllTerms(item, terms);
        })
        .sort((a, b) => {
          const diff = countTermHits(b, terms) - countTermHits(a, terms);
          return diff !== 0 ? diff : b.ilvl - a.ilvl;
        });
    }
    return items()
      .filter((item) => !isJewelItem(item) && item.tier_score >= minScore())
      .sort((a, b) => b.tier_score - a.tier_score);
  };

  const itemsByTab = () => {
    const grouped: Record<string, StashItem[]> = {};
    const isJewels = itemFilter() === "jewels";
    const terms = parseSearchTerms(jewelSearch().toLowerCase().trim());
    for (const item of items()) {
      if (isJewels) {
        if (!isJewelItem(item)) continue;
        if (terms.length > 0 && !itemMatchesAllTerms(item, terms)) continue;
      } else {
        if (isJewelItem(item)) continue;
        if (item.tier_score < minScore()) continue;
      }
      if (!grouped[item.tab_id]) grouped[item.tab_id] = [];
      grouped[item.tab_id].push(item);
    }
    for (const key in grouped) {
      if (isJewels) {
        grouped[key].sort((a, b) => {
          const diff = countTermHits(b, terms) - countTermHits(a, terms);
          return diff !== 0 ? diff : b.ilvl - a.ilvl;
        });
      } else {
        grouped[key].sort((a, b) => b.tier_score - a.tier_score);
      }
    }
    return grouped;
  };

  return (
    <div class="stash-view">
      {/* Session Setup (shown when not connected) */}
      <Show when={!hasSession()}>
        <div class="stash-session">
          <div class="stash-session__title">Connect to PoE Account</div>
          <div class="stash-session__hint">
            Enter your POESESSID cookie and account name to access stash tabs.
            Find POESESSID in your browser's cookies for pathofexile.com.
          </div>
          <div class="stash-session__fields">
            <div class="stash-session__field">
              <label class="stash-session__label">Account Name</label>
              <input
                class="stash-session__input"
                type="text"
                placeholder="Your PoE account name"
                value={accountInput()}
                onInput={(e) => setAccountInput(e.currentTarget.value)}
              />
            </div>
            <div class="stash-session__field">
              <label class="stash-session__label">POESESSID</label>
              <input
                class="stash-session__input"
                type="password"
                placeholder="Paste your POESESSID cookie value"
                value={sessionInput()}
                onInput={(e) => setSessionInput(e.currentTarget.value)}
                onKeyDown={(e) => { if (e.key === "Enter") saveSession(); }}
              />
            </div>
            <button class="stash-session__btn" onClick={saveSession}>
              Connect
            </button>
          </div>
          <Show when={sessionError()}>
            <div class="stash-session__error">{sessionError()}</div>
          </Show>
        </div>
      </Show>

      {/* Main UI (shown when connected) */}
      <Show when={hasSession()}>
        {/* Config Bar */}
        <div class="stash-config">
          <div class="stash-config__tabs">
            <span class="stash-config__label">Monitor:</span>
            <Show when={tabs().length > 0} fallback={
              <button
                class="stash-config__tab-btn"
                onClick={loadTabs}
                disabled={tabsLoading()}
              >
                {tabsLoading() ? "Loading..." : "Load Tabs"}
              </button>
            }>
              <For each={tabs()}>
                {(tab) => (
                  <button
                    class="stash-config__tab-btn"
                    classList={{ "stash-config__tab-btn--active": monitoredTabs().has(tab.id) }}
                    onClick={() => toggleTab(tab.id)}
                    data-tip={tab.tab_type}
                  >
                    {tab.name}
                  </button>
                )}
              </For>
              <button
                class="stash-config__tab-btn"
                onClick={loadTabs}
                disabled={tabsLoading()}
                title="Refresh tab list"
                style={{ "font-size": "calc(10px * var(--text-scale))", color: "var(--color-text-muted)" }}
              >
                ↻
              </button>
            </Show>
          </div>
          <div class="stash-config__controls">
            <button
              class="stash-config__poll-btn"
              onClick={scanTabs}
              disabled={isScanning() || monitoredTabs().size === 0}
            >
              {isScanning() ? "Scanning..." : "Scan Once"}
            </button>
            <button
              class="stash-config__poll-btn"
              classList={{ "stash-config__poll-btn--active": isPolling() }}
              onClick={togglePolling}
              disabled={monitoredTabs().size === 0}
            >
              {isPolling() ? "Stop Auto" : "Auto Scan"}
            </button>
            <button
              class="stash-config__disconnect-btn"
              onClick={disconnectSession}
              data-tip={`Connected as ${accountName()}`}
            >
              Disconnect
            </button>
          </div>
        </div>

        {/* Error Display */}
        <Show when={error()}>
          <div class="stash-status" style={{ color: "rgba(239, 68, 68, 0.9)" }}>
            {error()}
          </div>
        </Show>

        {/* Status Bar */}
        <div class="stash-status">
          <Show when={scanStatus().last_scan_time} fallback={
            <span class="stash-status__text">
              {tabs().length > 0
                ? `${tabs().length} tabs loaded — select tabs and scan`
                : `Connected as ${accountName()} — load tabs to begin`}
            </span>
          }>
            <span class="stash-status__text">
              Last scan: {scanStatus().last_scan_time} |{" "}
              {items().length} items |{" "}
              {itemFilter() === "jewels"
                ? `${flaggedItems().length} jewels${jewelSearch() ? " matching" : ""}`
                : `${flaggedItems().length} flagged`}
            </span>
            <Show when={isPolling()}>
              <span class="stash-status__next">Auto-scanning every 5m</span>
            </Show>
          </Show>
        </div>

        {/* Category Filter + View Mode Toggle + Context Filter */}
        <div class="stash-toolbar">
          <div class="stash-toolbar__left">
            <div class="stash-toolbar__category">
              <button
                class="stash-toolbar__mode-btn"
                classList={{ "stash-toolbar__mode-btn--active": itemFilter() === "equipment" }}
                onClick={() => updateItemFilter("equipment")}
              >
                Equipment
              </button>
              <button
                class="stash-toolbar__mode-btn"
                classList={{ "stash-toolbar__mode-btn--active": itemFilter() === "jewels" }}
                onClick={() => updateItemFilter("jewels")}
              >
                Jewels
              </button>
            </div>
            <div class="stash-toolbar__modes">
              <button
                class="stash-toolbar__mode-btn"
                classList={{ "stash-toolbar__mode-btn--active": viewMode() === "all" }}
                onClick={() => updateViewMode("all")}
              >
                All
              </button>
              <button
                class="stash-toolbar__mode-btn"
                classList={{ "stash-toolbar__mode-btn--active": viewMode() === "by-tab" }}
                onClick={() => updateViewMode("by-tab")}
              >
                By Tab
              </button>
            </div>
          </div>
          <div class="stash-toolbar__filter">
            <Show when={itemFilter() === "equipment"} fallback={
              <input
                class="stash-toolbar__search"
                type="text"
                placeholder="Search jewel mods..."
                value={jewelSearch()}
                onInput={(e) => setJewelSearch(e.currentTarget.value)}
              />
            }>
              <label class="stash-toolbar__label">Min T1/T2:</label>
              <select
                class="stash-toolbar__select"
                aria-label="Minimum T1/T2 mods"
                value={minScore()}
                onChange={(e) => updateMinScore(parseInt(e.currentTarget.value))}
              >
                <option value="1">1+</option>
                <option value="2">2+</option>
                <option value="3">3+</option>
                <option value="4">4+</option>
              </select>
            </Show>
          </div>
        </div>

        {/* Item List */}
        <div class="stash-items">
          <Show when={viewMode() === "all"} fallback={
            <For each={Object.entries(itemsByTab())}>
              {([tabId, tabItems]) => {
                const tabName = tabs().find((t) => t.id === tabId)?.name ?? tabId;
                return (
                  <div class="stash-tab-group">
                    <div class="stash-tab-group__header">{tabName}</div>
                    <For each={tabItems}>
                      {(item) => <StashItemRow item={item} search={itemFilter() === "jewels" ? jewelSearch() : undefined} />}
                    </For>
                  </div>
                );
              }}
            </For>
          }>
            <Show when={flaggedItems().length > 0} fallback={
              <div class="stash-empty">
                <p class="stash-empty__text">
                  {items().length > 0
                    ? itemFilter() === "jewels"
                      ? jewelSearch() ? "No jewels match your search." : "No jewels found."
                      : "No items match the current filter."
                    : "No items scanned yet."}
                </p>
                <p class="stash-empty__hint">
                  {items().length > 0
                    ? itemFilter() === "jewels"
                      ? jewelSearch() ? "Try a different keyword." : "Scan tabs that contain jewels."
                      : "Try lowering the minimum tier score."
                    : "Select stash tabs and click Scan to begin."}
                </p>
              </div>
            }>
              <For each={flaggedItems()}>
                {(item) => <StashItemRow item={item} search={itemFilter() === "jewels" ? jewelSearch() : undefined} />}
              </For>
            </Show>
          </Show>
        </div>
      </Show>
    </div>
  );
}

function StashItemRow(props: { item: StashItem; search?: string }) {
  const isJewel = () => isJewelItem(props.item);
  const scoreClass = () => {
    if (isJewel()) return "";
    if (props.item.tier_score >= 3) return "stash-item--excellent";
    if (props.item.tier_score >= 2) return "stash-item--good";
    return "";
  };

  return (
    <div class={`stash-item ${scoreClass()}`}>
      <div class="stash-item__header">
        <span class="stash-item__name">{props.item.name}</span>
        <span class="stash-item__base">{props.item.type_line}</span>
        <span class="stash-item__ilvl">ilvl {props.item.ilvl}</span>
        <Show when={!isJewel() && props.item.tier_score > 0}>
          <span class="stash-item__score" data-tip="Number of T1/T2 mods">
            {props.item.tier_score} T1/T2
          </span>
        </Show>
      </div>
      <div class="stash-item__mods">
        <Show when={!isJewel()} fallback={
          <For each={props.item.explicit_mods}>
            {(mod) => {
              const matches = () => {
                if (!props.search) return false;
                const lower = mod.toLowerCase();
                return props.search.toLowerCase().split(/\s+/).filter((t) => t.length > 0).some((term) => lower.includes(term));
              };
              return (
                <div class={`stash-mod stash-mod--plain ${matches() ? "stash-mod--highlight" : ""}`}>
                  <span class="stash-mod__text">{mod}</span>
                </div>
              );
            }}
          </For>
        }>
          <For each={props.item.mod_tiers}>
            {(mod) => <ModTierBadge result={mod} />}
          </For>
        </Show>
      </div>
      <Show when={props.item.tab_name}>
        <div class="stash-item__tab">{props.item.tab_name}</div>
      </Show>
    </div>
  );
}
