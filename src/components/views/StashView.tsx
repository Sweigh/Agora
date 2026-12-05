/**
 * StashView - Stash Tab Analyzer
 * PoE1: monitors stash tabs for identified rare items and flags those with high-tier mods.
 * Reads the character-window API with the Trade Site login's POESESSID, else a
 * saved one (backend `poe_session` / `stash_service::stash_sessions`).
 * PoE2: there is no stash API — renders Poe2StashView (account listings via trade search).
 */

import { createSignal, createEffect, createMemo, on, onCleanup, For, Show } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import type { ModTierResult, StashItem, StashTab, StashScanStatus, StashPreferences } from "../../types/stash";
import { Poe2StashView } from "./Poe2StashView";
import { pressable } from "../../utils/a11y";
import { noteGuideEvent } from "../../utils/guides";
import { setStashStatus } from "../../utils/stashStatus";
import {
  SLOT_FILTERS, SLOT_LABELS, formatScore, maxAffixes, openAffixText, scoreTip, stashSearchFor, stashValue, tierLabel,
  type ScoredMod, type StashValue,
} from "../../utils/stashValue";

type StashSort = "value" | "ilvl" | "tab";
const readSort = (): StashSort => {
  const v = localStorage.getItem("agora.stash.sort");
  return v === "ilvl" || v === "tab" ? v : "value";
};
const readHidden = (): Set<string> => {
  try {
    const v = JSON.parse(localStorage.getItem("agora.stash.hidden") ?? "[]");
    return new Set(Array.isArray(v) ? v.filter((x) => typeof x === "string") : []);
  } catch {
    return new Set();
  }
};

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
  /** Opens the trade site's home page in the Trade Site tab, to sign in there */
  onOpenTradeSite?: () => void;
}

/** What the stash can read with (`get_poe_session_status`; never a session id) */
interface PoeSessionStatus {
  trade_site: boolean;
  saved: boolean;
  account: string | null;
}

/** An error meaning no session could read the stash (backend `session_error`) */
const isSessionError = (msg: string) => msg.includes("Session expired") || msg.includes("Not signed in");

function isJewelItem(item: StashItem): boolean {
  return item.base_type.toLowerCase().includes("jewel");
}

export function StashView(props: StashViewProps) {
  // PoE2 has no stash API: its view is built on the account's trade listings.
  // <Show> unmounts the PoE1 view (stopping its polling) when the game switches.
  return (
    <Show when={props.isPoe2} fallback={<Poe1StashView league={props.league} isPoe2={false} onOpenTradeSite={props.onOpenTradeSite} />}>
      <Show when={POE2_STASH_ENABLED} fallback={<Poe2StashBacklogNotice />}>
        <Poe2StashView league={props.league} />
      </Show>
    </Show>
  );
}

function Poe1StashView(props: StashViewProps) {
  // Session state. "Connected" = the account name is known; the session itself
  // is the Trade Site login (tradeSite) or a saved POESESSID (savedSession)
  const [hasSession, setHasSession] = createSignal(false);
  const [tradeSite, setTradeSite] = createSignal(false);
  const [savedSession, setSavedSession] = createSignal(false);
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

  // What the Stash guide needs to know (utils/stashStatus.ts)
  createEffect(() => {
    setStashStatus({
      connected: hasSession(),
      account: accountName(),
      tabs: tabs().length,
      chosen: monitoredTabs().size,
      items: items().length,
    });
  });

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

  // Which sessions exist, and the account (on mount, before loading tabs, and
  // when the window comes back: the user may have signed in on the Trade Site)
  const refreshSession = async () => {
    try {
      const s = await invoke<PoeSessionStatus>("get_poe_session_status");
      setTradeSite(s.trade_site);
      setSavedSession(s.saved);
      setHasSession(!!s.account);
      if (s.account) {
        setAccountName(s.account);
        if (!accountInput()) setAccountInput(s.account); // the update form starts with it
      }
    } catch (e) {
      console.error("[Stash] Failed to check session:", e);
    }
  };
  createEffect(() => { void refreshSession(); });
  const onFocus = () => void refreshSession();
  window.addEventListener("focus", onFocus);
  onCleanup(() => window.removeEventListener("focus", onFocus));

  /** The status line's "· using …" part */
  const sessionSourceText = () =>
    tradeSite() ? "using your Trade Site login"
      : savedSession() ? "using the saved POESESSID"
      : "not signed in: sign in on the Trade Site tab";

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

  // The update form while connected: opened by "Update session", and shown by
  // itself when pathofexile.com refuses the saved session (the backend's
  // "Session expired or invalid" error, also inside "Error scanning …")
  const [showSessionForm, setShowSessionForm] = createSignal(false);
  const sessionRefused = () => isSessionError(error() ?? "");
  const sessionFormOpen = () => hasSession() && (showSessionForm() || sessionRefused());

  const openSessionForm = () => {
    setAccountInput(accountName());
    setSessionInput("");
    setSessionError(null);
    setShowSessionForm(true);
  };
  const closeSessionForm = () => {
    setShowSessionForm(false);
    setSessionInput("");
    setSessionError(null);
  };

  // Save session credentials (connect, or update while connected)
  const saveSession = async () => {
    const sid = sessionInput().trim();
    const acct = accountInput().trim();
    if (!acct) {
      setSessionError("Enter your account name.");
      return;
    }
    const updating = hasSession();
    const retry = sessionRefused();
    try {
      await invoke("set_poe_session", { sessionId: sid, accountName: acct });
      setHasSession(true);
      setAccountName(acct);
      setSessionInput("");
      setSessionError(null);
      await refreshSession();
      if (updating) {
        setShowSessionForm(false);
        setError(null);
        // Refused before: redo what failed with the new session (the tab list,
        // else the scan of the chosen tabs)
        if (retry) {
          if (tabs().length === 0) await loadTabs();
          else if (monitoredTabs().size > 0 && !isScanning()) await scanTabs();
        }
      }
    } catch (e) {
      setSessionError(`Failed to save session: ${e}`);
    }
  };

  /** Account name + POESESSID fields; the first connect and the update share them */
  const SessionFields = (p: { submitLabel: string; onCancel?: () => void }) => (
    <>
      <div class="stash-session__fields">
        <div class="stash-session__field">
          <label class="stash-session__label" for="stash-account">Account Name</label>
          <input
            id="stash-account"
            class="stash-session__input"
            type="text"
            placeholder="Your PoE account name, e.g. Name#1234"
            value={accountInput()}
            onInput={(e) => setAccountInput(e.currentTarget.value)}
          />
        </div>
        <div class="stash-session__field">
          <label class="stash-session__label" for="stash-sessid">POESESSID</label>
          <input
            id="stash-sessid"
            class="stash-session__input"
            type="password"
            autocomplete="off"
            placeholder={tradeSite() ? "Optional: you're signed in on the Trade Site" : "Paste your POESESSID cookie value"}
            value={sessionInput()}
            onInput={(e) => setSessionInput(e.currentTarget.value)}
            onKeyDown={(e) => { if (e.key === "Enter") saveSession(); }}
          />
        </div>
        <div class="stash-session__actions">
          <button class="stash-session__btn" onClick={saveSession}>
            {p.submitLabel}
          </button>
          <Show when={p.onCancel}>
            <button class="stash-config__poll-btn" onClick={() => p.onCancel?.()}>
              Cancel
            </button>
          </Show>
        </div>
      </div>
      <Show when={sessionError()}>
        <div class="stash-session__error">{sessionError()}</div>
      </Show>
    </>
  );

  /** The two ways to give Agora a session (the same for both forms) */
  const SessionWays = () => (
    <>
      <div class="stash-session__way">
        <strong>Easiest:</strong>{" "}
        <Show
          when={tradeSite()}
          fallback={<>sign in on the Trade Site tab, then come back here. Agora reads your stash with that login.</>}
        >
          you're signed in on the Trade Site tab, and Agora uses that login first.
          If it's another account than the one above, sign in there with this one.
        </Show>
        <Show when={props.onOpenTradeSite}>
          {" "}
          <button class="stash-config__poll-btn stash-session__inline-btn" onClick={() => props.onOpenTradeSite?.()}>
            {tradeSite() ? "Open the Trade Site" : "Sign in on the Trade Site"}
          </button>
        </Show>
      </div>
      <div class="stash-session__hint">
        <strong>Or paste a POESESSID:</strong> sign in at pathofexile.com in your browser,
        press F12, open Application (Chrome, Edge) or Storage (Firefox) → Cookies →
        https://www.pathofexile.com, and copy the value of POESESSID. Agora keeps it in
        Windows Credential Manager and sends it only to pathofexile.com.
      </div>
    </>
  );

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
    await refreshSession(); // signed in on the Trade Site since?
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
        if (msg.startsWith("Rate limited") || isSessionError(msg)) {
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
      noteGuideEvent("stash.scanned");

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

  // ---- The list: filters, value score, sorting, hidden items ----

  const parseSearchTerms = (search: string): string[] =>
    search.toLowerCase().split(/\s+/).filter((t) => t.length > 0);
  const jewelTerms = createMemo(() => parseSearchTerms(jewelSearch().trim()));

  const itemMatchesAllTerms = (item: StashItem, terms: string[]): boolean => {
    const allMods = item.explicit_mods.map((m) => m.toLowerCase()).join("\n");
    return terms.every((term) => allMods.includes(term));
  };
  const countTermHits = (item: StashItem, terms: string[]): number =>
    terms.length === 0 ? 0 : item.explicit_mods.filter((mod) => terms.some((t) => mod.toLowerCase().includes(t))).length;

  /** Value score per item (`utils/stashValue.ts`) */
  const values = createMemo(() => {
    const m = new Map<string, StashValue>();
    for (const item of items()) m.set(item.id, stashValue(item));
    return m;
  });
  const valueOf = (item: StashItem) => values().get(item.id) ?? stashValue(item);

  const [slotFilter, setSlotFilter] = createSignal(localStorage.getItem("agora.stash.slot") ?? "all");
  const [sortBy, setSortBy] = createSignal<StashSort>(readSort());
  const chooseSlot = (id: string) => { setSlotFilter(id); localStorage.setItem("agora.stash.slot", id); };
  const chooseSort = (id: StashSort) => { setSortBy(id); localStorage.setItem("agora.stash.sort", id); };

  // "Not interested": hidden by item id until the user shows it again
  const [hiddenIds, setHiddenIds] = createSignal<Set<string>>(readHidden());
  const [showHidden, setShowHidden] = createSignal(false);
  const setHidden = (id: string, hidden: boolean) => {
    const next = new Set(hiddenIds());
    if (hidden) next.add(id); else next.delete(id);
    // Forget ids no longer in the stash, so the list can't grow forever
    const present = new Set(items().map((i) => i.id));
    const kept = [...next].filter((x) => present.has(x));
    setHiddenIds(new Set(kept));
    if (kept.length === 0) setShowHidden(false);
    localStorage.setItem("agora.stash.hidden", JSON.stringify(kept));
  };

  const [expanded, setExpanded] = createSignal<Set<string>>(new Set());
  const toggleExpanded = (id: string) => {
    const next = new Set(expanded());
    if (next.has(id)) next.delete(id); else next.add(id);
    setExpanded(next);
  };

  // "Find": copies a stash search for the item; the row says where to paste it
  const [copiedId, setCopiedId] = createSignal<string | null>(null);
  let copiedTimer: ReturnType<typeof setTimeout> | undefined;
  const findInStash = async (item: StashItem) => {
    try {
      await navigator.clipboard.writeText(stashSearchFor(item));
      setCopiedId(item.id);
      noteGuideEvent("stash.found");
      clearTimeout(copiedTimer);
      copiedTimer = setTimeout(() => setCopiedId(null), 4000);
    } catch (e) {
      setError(`Couldn't copy the search: ${e}`);
    }
  };
  onCleanup(() => clearTimeout(copiedTimer));

  const tabOrder = createMemo(() => new Map(tabs().map((t) => [t.id, t.index])));
  const tabNameOf = (item: StashItem) => tabs().find((t) => t.id === item.tab_id)?.name ?? item.tab_name;

  const isJewels = () => itemFilter() === "jewels";
  /** Items of the chosen category and slot, before the score and hidden filters */
  const inCategory = createMemo(() => {
    const slots = SLOT_FILTERS.find((f) => f.id === slotFilter())?.slots ?? [];
    return items().filter((item) => {
      if (isJewels()) return isJewelItem(item) && (jewelTerms().length === 0 || itemMatchesAllTerms(item, jewelTerms()));
      if (isJewelItem(item)) return false;
      return slots.length === 0 || slots.includes(item.slot ?? "");
    });
  });
  const hiddenCount = createMemo(() => inCategory().filter((i) => hiddenIds().has(i.id)).length);

  const listed = createMemo(() => {
    const out = inCategory().filter((item) => {
      if (!showHidden() && hiddenIds().has(item.id)) return false;
      return isJewels() || valueOf(item).score >= minScore();
    });
    const byValue = (a: StashItem, b: StashItem) => valueOf(b).score - valueOf(a).score;
    const sorters: Record<StashSort, (a: StashItem, b: StashItem) => number> = {
      value: (a, b) =>
        isJewels() && jewelTerms().length > 0
          ? countTermHits(b, jewelTerms()) - countTermHits(a, jewelTerms()) || byValue(a, b)
          : byValue(a, b),
      ilvl: (a, b) => b.ilvl - a.ilvl || byValue(a, b),
      tab: (a, b) => (tabOrder().get(a.tab_id) ?? 999) - (tabOrder().get(b.tab_id) ?? 999) || byValue(a, b),
    };
    return out.sort(sorters[sortBy()]);
  });

  const listedByTab = createMemo(() => {
    const groups = new Map<string, StashItem[]>();
    for (const item of listed()) {
      const list = groups.get(item.tab_id) ?? [];
      list.push(item);
      groups.set(item.tab_id, list);
    }
    return [...groups.entries()].sort(([a], [b]) => (tabOrder().get(a) ?? 999) - (tabOrder().get(b) ?? 999));
  });

  const renderRow = (item: StashItem) => (
    <StashItemRow
      item={item}
      value={valueOf(item)}
      jewel={isJewels()}
      terms={isJewels() ? jewelTerms() : []}
      tabName={tabNameOf(item)}
      hidden={hiddenIds().has(item.id)}
      expanded={expanded().has(item.id)}
      copied={copiedId() === item.id}
      onToggle={() => toggleExpanded(item.id)}
      onFind={() => void findInStash(item)}
      onHide={(h) => setHidden(item.id, h)}
    />
  );

  return (
    <div class="stash-view">
      {/* Session Setup (shown when not connected) */}
      <Show when={!hasSession()}>
        <div class="stash-session" data-guide="stash.connect">
          <div class="stash-session__title">Connect to PoE Account</div>
          <div class="stash-session__hint">
            Enter your account name (as on your pathofexile.com profile, with its #1234).
          </div>
          <SessionWays />
          <SessionFields submitLabel="Connect" />
        </div>
      </Show>

      {/* Main UI (shown when connected) */}
      <Show when={hasSession()}>
        {/* Config Bar */}
        <div class="stash-config">
          <div class="stash-config__tabs" data-guide="stash.tabs">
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
              data-guide="stash.scan"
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
              class="stash-config__poll-btn"
              onClick={() => (sessionFormOpen() ? closeSessionForm() : openSessionForm())}
              aria-expanded={sessionFormOpen()}
              data-tip="Change the account name, or the session Agora reads your stash with"
            >
              Update Session
            </button>
            <button
              class="stash-config__disconnect-btn"
              onClick={disconnectSession}
              data-tip={`Connected as ${accountName()}. Disconnect forgets the account name and the saved POESESSID (your Trade Site login stays).`}
            >
              Disconnect
            </button>
          </div>
        </div>

        {/* Error Display (a refused session is explained by the form below) */}
        <Show when={error() && !(sessionRefused() && sessionFormOpen())}>
          <div class="stash-status stash-status--error">
            {error()}
          </div>
        </Show>

        {/* Update the session: opened by the button, or by itself when the saved one is refused */}
        <Show when={sessionFormOpen()}>
          <div class="stash-session stash-session--update" data-guide="stash.connect">
            <div class="stash-session__title">Update your session</div>
            <div class="stash-session__hint">
              <Show
                when={sessionRefused()}
                fallback={<>Change the account name, or the session Agora reads your stash with.</>}
              >
                {error()} A session stops working when you sign out or in again, and only
                reads the stash of its own account: check the account name too.
              </Show>
            </div>
            <SessionWays />
            <SessionFields
              submitLabel={sessionRefused() ? "Save and Retry" : "Save"}
              onCancel={() => { closeSessionForm(); setError(null); }}
            />
          </div>
        </Show>

        {/* Status Bar */}
        <div class="stash-status">
          <Show when={scanStatus().last_scan_time} fallback={
            <span class="stash-status__text">
              {tabs().length > 0
                ? `${tabs().length} tabs loaded — select tabs and scan`
                : `Connected as ${accountName()} · ${sessionSourceText()} — load tabs to begin`}
            </span>
          }>
            <span class="stash-status__text">
              Last scan: {scanStatus().last_scan_time} · {items().length} items ·{" "}
              {isJewels()
                ? `${listed().length} jewels${jewelSearch() ? " matching" : ""}`
                : `${listed().length} shown`}
            </span>
            <Show when={isPolling()}>
              <span class="stash-status__next">Auto-scanning every 5m</span>
            </Show>
          </Show>
        </div>

        {/* Category, grouping, slot, sort, minimum value, hidden items */}
        <div class="stash-toolbar" data-guide="stash.toolbar">
          <div class="stash-toolbar__left">
            <div class="stash-toolbar__category" role="radiogroup" aria-label="Item kind" data-guide="stash.kind">
              <button
                class="stash-toolbar__mode-btn"
                classList={{ "stash-toolbar__mode-btn--active": !isJewels() }}
                role="radio"
                aria-checked={!isJewels()}
                onClick={() => updateItemFilter("equipment")}
              >
                Equipment
              </button>
              <button
                class="stash-toolbar__mode-btn"
                classList={{ "stash-toolbar__mode-btn--active": isJewels() }}
                role="radio"
                aria-checked={isJewels()}
                onClick={() => updateItemFilter("jewels")}
              >
                Jewels
              </button>
            </div>
            <div class="stash-toolbar__modes" role="radiogroup" aria-label="Grouping">
              <button
                class="stash-toolbar__mode-btn"
                classList={{ "stash-toolbar__mode-btn--active": viewMode() === "all" }}
                role="radio"
                aria-checked={viewMode() === "all"}
                onClick={() => updateViewMode("all")}
              >
                All
              </button>
              <button
                class="stash-toolbar__mode-btn"
                classList={{ "stash-toolbar__mode-btn--active": viewMode() === "by-tab" }}
                role="radio"
                aria-checked={viewMode() === "by-tab"}
                onClick={() => updateViewMode("by-tab")}
              >
                By Tab
              </button>
            </div>
          </div>
          <div class="stash-toolbar__filter">
            <Show when={!isJewels()} fallback={
              <input
                class="stash-toolbar__search"
                type="text"
                aria-label="Search jewel mods"
                placeholder="Search jewel mods…"
                value={jewelSearch()}
                onInput={(e) => setJewelSearch(e.currentTarget.value)}
              />
            }>
              <select
                class="stash-toolbar__select"
                data-guide="stash.slot"
                aria-label="Slot"
                onChange={(e) => chooseSlot(e.currentTarget.value)}
              >
                <For each={SLOT_FILTERS}>
                  {(f) => <option value={f.id} selected={slotFilter() === f.id}>{f.label}</option>}
                </For>
              </select>
              <label class="stash-toolbar__label" for="stash-min-value">Min value</label>
              <select
                id="stash-min-value"
                data-guide="stash.min"
                class="stash-toolbar__select"
                onChange={(e) => updateMinScore(parseInt(e.currentTarget.value))}
                data-tip="Hide items whose value score is lower (the score's tooltip on each row explains it)"
              >
                <option value="0" selected={minScore() <= 0}>Any</option>
                <option value="1" selected={minScore() === 1}>1+</option>
                <option value="2" selected={minScore() === 2}>2+</option>
                <option value="3" selected={minScore() >= 3}>3+</option>
              </select>
            </Show>
            <label class="stash-toolbar__label" for="stash-sort">Sort</label>
            <select
              id="stash-sort"
              class="stash-toolbar__select"
              onChange={(e) => chooseSort(e.currentTarget.value as "value" | "ilvl" | "tab")}
            >
              <option value="value" selected={sortBy() === "value"}>{isJewels() ? "Best match" : "Value"}</option>
              <option value="ilvl" selected={sortBy() === "ilvl"}>Item level</option>
              <option value="tab" selected={sortBy() === "tab"}>Tab</option>
            </select>
            <Show when={hiddenCount() > 0}>
              <button
                class="stash-toolbar__hidden-btn"
                classList={{ "stash-toolbar__hidden-btn--on": showHidden() }}
                aria-pressed={showHidden()}
                onClick={() => setShowHidden(!showHidden())}
                data-tip="Items you marked Not interested"
              >
                {showHidden() ? `Hide ${hiddenCount()} not interested` : `Show ${hiddenCount()} not interested`}
              </button>
            </Show>
          </div>
        </div>

        {/* Item List */}
        <div class="stash-items" data-guide="stash.list">
          <Show when={listed().length > 0} fallback={
            <div class="stash-empty">
              <p class="stash-empty__text">
                {items().length > 0
                  ? isJewels()
                    ? jewelSearch() ? "No jewels match your search." : "No jewels found."
                    : "No items match the current filters."
                  : "No items scanned yet."}
              </p>
              <p class="stash-empty__hint">
                {items().length > 0
                  ? isJewels()
                    ? jewelSearch() ? "Try a different keyword." : "Scan tabs that contain jewels."
                    : "Try another slot or a lower minimum value."
                  : "Select stash tabs and click Scan to begin."}
              </p>
            </div>
          }>
            <Show when={viewMode() === "all"} fallback={
              <For each={listedByTab()}>
                {([tabId, tabItems]) => (
                  <div class="stash-tab-group">
                    <div class="stash-tab-group__header">
                      {tabs().find((t) => t.id === tabId)?.name ?? tabItems[0]?.tab_name ?? tabId}
                      <span class="stash-tab-group__count">{tabItems.length}</span>
                    </div>
                    <div class="stash-rows">
                      <For each={tabItems}>{renderRow}</For>
                    </div>
                  </div>
                )}
              </For>
            }>
              <div class="stash-rows">
                <For each={listed()}>{renderRow}</For>
              </div>
            </Show>
          </Show>
        </div>
      </Show>
    </div>
  );
}

/** A mod's tier as a chip ("P1" / "S2" when the side is known), in Agora's
    one tier style (`tier-badge--t1 / -t2 / -t3plus`, as in trade results and
    the Filters tab) */
function TierChip(props: { mod: Pick<ModTierResult, "tier" | "affix"> }) {
  const cls = () =>
    props.mod.tier === 1 ? "tier-badge--t1" : props.mod.tier === 2 ? "tier-badge--t2" : "tier-badge--t3plus";
  const tip = () =>
    props.mod.tier === null
      ? "Tier unknown"
      : `${props.mod.affix === "prefix" ? "Prefix, " : props.mod.affix === "suffix" ? "Suffix, " : ""}tier ${props.mod.tier} (1 = best)`;
  return <span class={`tier-badge stash-tier ${cls()}`} data-tip={tip()}>{tierLabel(props.mod)}</span>;
}

/** One mod line of the expanded view: key mods stand out, minor ones recede */
function ModLine(props: { scored: ScoredMod; match?: boolean }) {
  const m = () => props.scored.mod;
  const strength = () =>
    props.match || props.scored.key ? "stash-line--key" : props.scored.weight < 0.25 ? "stash-line--minor" : "";
  return (
    <div class={`stash-line ${strength()}`}>
      <TierChip mod={m()} />
      <span class="stash-line__text">{m().mod_text}</span>
      <Show when={m().min !== null && m().max !== null}>
        <span class="stash-line__range">{m().min}–{m().max}</span>
      </Show>
    </div>
  );
}

interface StashItemRowProps {
  item: StashItem;
  value: StashValue;
  /** Jewels: no score; the search terms pick the mods to show */
  jewel: boolean;
  terms: string[];
  tabName: string;
  hidden: boolean;
  expanded: boolean;
  copied: boolean;
  onToggle: () => void;
  onFind: () => void;
  onHide: (hidden: boolean) => void;
}

/**
 * One stash item: a compact row (value score, name and base, slot, item level,
 * the mods that earned the score, the tab, Find / Not interested), expanded on
 * click to every mod with its tier and roll range.
 */
function StashItemRow(props: StashItemRowProps) {
  const matches = (text: string) => {
    const lower = text.toLowerCase();
    return props.terms.some((t) => lower.includes(t));
  };
  /** The mods shown on the row itself */
  const headline = (): ScoredMod[] =>
    props.jewel
      ? props.value.mods.filter((m) => props.terms.length > 0 && matches(m.mod.mod_text))
      : props.value.keyMods;
  const shown = () => headline().slice(0, 3);
  const more = () => headline().length - shown().length;
  const band = () => (props.value.score >= 3 ? "high" : props.value.score >= 2 ? "good" : "low");
  /** The expanded view's explicit mods: Prefixes / Suffixes when GGG gives the
      sides ("2 of 3"), else one Explicit group */
  const sideGroups = () => {
    const mods = props.value.mods;
    if (!mods.some((m) => m.mod.affix)) return [{ label: "Explicit", count: "", mods }];
    const max = maxAffixes(props.item.slot);
    const a = props.item.affixes;
    const groups = [
      { label: "Prefixes", count: a ? `${a.prefixes} of ${max}` : "", mods: mods.filter((m) => m.mod.affix === "prefix") },
      { label: "Suffixes", count: a ? `${a.suffixes} of ${max}` : "", mods: mods.filter((m) => m.mod.affix === "suffix") },
      { label: "Explicit", count: "", mods: mods.filter((m) => !m.mod.affix) },
    ];
    return groups.filter((g) => g.mods.length > 0 || g.count);
  };

  return (
    <div
      class={`stash-row${props.expanded ? " stash-row--open" : ""}${props.hidden ? " stash-row--hidden" : ""}`}
    >
      <div
        class="stash-row__main"
        onClick={props.onToggle}
        {...pressable(props.onToggle)}
        aria-expanded={props.expanded}
        title={props.expanded ? "Click to collapse" : "Click to see every mod"}
      >
        <Show when={!props.jewel} fallback={<span class="stash-row__score stash-row__score--none" aria-hidden="true" />}>
          <span class={`stash-row__score stash-row__score--${band()}`} data-tip={scoreTip(props.value)} data-guide="stash.score">
            {formatScore(props.value.score)}
          </span>
        </Show>
        <div class="stash-row__item">
          <div class="stash-row__title">
            <span class="stash-row__name">{props.item.name || props.item.type_line}</span>
            <span class="stash-row__base">{props.item.type_line}</span>
          </div>
          <div class="stash-row__meta">
            <Show when={props.item.slot && SLOT_LABELS[props.item.slot]}>
              <span class="stash-row__slot">{SLOT_LABELS[props.item.slot!]}</span>
            </Show>
            <span>ilvl {props.item.ilvl}</span>
            <span class="stash-row__tab" data-tip="Stash tab">{props.tabName}</span>
            <Show when={openAffixText(props.item)}>
              <span
                class="stash-row__open"
                data-tip="Free affix slots: an item with good mods and room for more is worth crafting on. Counted from the game data, crafted and fractured mods included; shown only when every mod's side is certain."
              >
                {openAffixText(props.item)}
              </span>
            </Show>
            <Show when={props.hidden}>
              <span class="stash-row__hidden-tag">Not interested</span>
            </Show>
          </div>
        </div>
        <div class="stash-row__mods" data-guide="stash.keymods">
          <Show when={shown().length > 0} fallback={
            <span class="stash-row__nokey">{props.jewel ? "" : "No high-tier mods that sell well"}</span>
          }>
            <For each={shown()}>
              {(m) => (
                <span class="stash-row__mod">
                  <TierChip mod={m.mod} />
                  <span class="stash-row__mod-text">{m.mod.mod_text}</span>
                </span>
              )}
            </For>
            <Show when={more() > 0}>
              <span class="stash-row__more">+{more()} more</span>
            </Show>
          </Show>
        </div>
        <div class="stash-row__actions">
          <button
            class="stash-row__btn"
            data-guide="stash.find"
            onClick={(e) => { e.stopPropagation(); props.onFind(); }}
            data-tip={`Copies a stash search for this item: in the game, open the ${props.tabName} tab, press Ctrl+F and paste`}
          >
            {props.copied ? "Copied ✓" : "Find"}
          </button>
          <button
            class="stash-row__btn stash-row__btn--quiet"
            data-guide="stash.hide"
            onClick={(e) => { e.stopPropagation(); props.onHide(!props.hidden); }}
            aria-label={props.hidden ? "Show this item again" : "Not interested: hide this item"}
            data-tip={props.hidden ? "Show this item again" : "Not interested: hide this item"}
          >
            {props.hidden ? "Show" : "✕"}
          </button>
        </div>
      </div>
      <Show when={props.copied}>
        <div class="stash-row__copied" role="status">
          Copied. In the game, open the <strong>{props.tabName}</strong> tab, press Ctrl+F and paste (Ctrl+V).
        </div>
      </Show>
      <Show when={props.expanded}>
        <div class="stash-row__details">
          <Show when={props.item.implicit_mods.length > 0}>
            <div class="stash-row__group-label">Implicit</div>
            <For each={props.item.implicit_mods}>
              {(text) => <div class="stash-line stash-line--minor"><span class="stash-line__text">{text}</span></div>}
            </For>
          </Show>
          <For each={sideGroups()}>
            {(g) => (
              <>
                <div class="stash-row__group-label">
                  {g.label}
                  <Show when={g.count}>
                    <span class="stash-row__group-count" data-tip="Crafted and fractured mods count too">{g.count}</span>
                  </Show>
                </div>
                <For each={g.mods}>
                  {(m) => <ModLine scored={m} match={props.jewel && props.terms.length > 0 && matches(m.mod.mod_text)} />}
                </For>
              </>
            )}
          </For>
          <Show when={props.item.crafted_mods.length > 0}>
            <div class="stash-row__group-label">Crafted</div>
            <For each={props.item.crafted_mods}>
              {(text) => <div class="stash-line"><span class="stash-line__text">{text}</span></div>}
            </For>
          </Show>
        </div>
      </Show>
    </div>
  );
}
