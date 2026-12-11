/**
 * LiveView: running live searches and the feed of listings they found.
 * State lives in utils/liveSearch.ts; the backend owns the websockets.
 */

import { createEffect, createMemo, createResource, createSignal, For, on, onCleanup, Show } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import { formatRange, queryUniqueName, summarizeQuery } from "../../utils/querySummary";
import type { LiveSearchInfo, TradeResultItem } from "../../types";
import { TradeResultRow } from "../results/TradeResultRow";
import { ResultColumnsHeader } from "../results/ResultColumnsHeader";
import { DensitySwitch } from "../results/DensitySwitch";
import { createListLayout } from "../results/listLayout";
import { listFitRef } from "../results/listFit";
import { resultDensity } from "../../utils/resultDensity";
import { listFacts, rollColumns, splitColumns, visibleColumns } from "../../utils/resultColumns";
import { priceValueInBase } from "../../utils/tradeResultUtils";
import { createColumnFit, CELL_MIN_PX, COMPACT_CELL_MIN_PX } from "../results/columnFit";
import {
  clearLiveFeed,
  isRunning,
  liveDesktopAlert,
  liveFeed,
  liveSearches,
  liveSound,
  MAX_LIVE_SEARCHES,
  removeLiveSearch,
  restartLiveSearch,
  runningLiveCount,
  setLiveDesktopAlert,
  setLiveSound,
  liveSoundId,
  liveVolume,
  liveSoundOnlyWhenHidden,
  setLiveSoundId,
  setLiveVolume,
  setLiveSoundOnlyWhenHidden,
  liveSearchSound,
  setLiveSearchSound,
  resolvedSound,
  togglePreview,
  playPreview,
  livePreviewKey,
  liveCustomSounds,
  importCustomSound,
  removeCustomSound,
  type SearchSound,
  stopLiveSearch,
  refreshLiveListing,
  liveRecheck,
  setLiveRecheck,
} from "../../utils/liveSearch";
import { showToast } from "../Toast";
import { SOUNDS, alertSoundLabel, customSound, toAlertSound, type AlertSound } from "../../utils/liveSounds";

const soundLabel = alertSoundLabel;

interface LiveViewProps {
  onPurchaseClick: (result: TradeResultItem, search: LiveSearchInfo) => void;
  /** Load the search's filters into the Trade editor (Update live search there) */
  onEdit: (search: LiveSearchInfo) => void;
  /** A listing's mods → the live search's filters (loaded into the editor) */
  onAddModsToFilters?: (result: TradeResultItem, search: LiveSearchInfo) => void;
  purchaseStates: Map<string, "idle" | "loading" | "success" | "error">;
  isTradeAuthed: boolean | null;
  priceInBase?: (amount: number, currency: string) => { value: number; unit: string } | null;
}

const STATUS_LABEL: Record<LiveSearchInfo["status"], string> = {
  connecting: "Connecting…",
  live: "Live",
  reconnecting: "Reconnecting…",
  error: "Stopped (error)",
  stopped: "Stopped",
};

const leagueName = (league: string) => league.replace(/^poe2\//, "");

/** ▶ that turns into ■ while its sound plays (one preview at a time) */
function PreviewButton(p: { key: string; sound: () => AlertSound | null; label: string; class?: string; text?: [string, string] }) {
  const playing = () => livePreviewKey() === p.key;
  return (
    <button
      class={p.class ?? "live-search__test-btn"}
      aria-label={playing() ? `Stop ${p.label}` : `Play ${p.label}`}
      title={playing() ? "Stop" : "Play"}
      aria-pressed={playing()}
      disabled={!p.sound()}
      onClick={() => togglePreview(p.key, p.sound())}
    >
      {playing() ? (p.text?.[1] ?? "■") : (p.text?.[0] ?? "▶")}
    </button>
  );
}

type FeedSort = "newest" | "cheapest" | "tiers";
const SORT_KEY = "agora.live.feedSort";
/** Set once the user has picked a live search to show (the hint then goes) */
const PICKED_KEY = "agora.live.pickedSearch";

function ago(ms: number, now: number): string {
  const s = Math.max(0, Math.round((now - ms) / 1000));
  if (s < 60) return `${s}s ago`;
  const m = Math.floor(s / 60);
  if (m < 60) return `${m}m ago`;
  return `${Math.floor(m / 60)}h ago`;
}

export function LiveView(props: LiveViewProps) {
  const [filterId, setFilterId] = createSignal<string | null>(null);
  const [expandedKey, setExpandedKey] = createSignal<string | null>(null);
  const [now, setNow] = createSignal(Date.now());
  const timer = setInterval(() => setNow(Date.now()), 5000);
  onCleanup(() => clearInterval(timer));

  const byId = createMemo(() => new Map(liveSearches().map((s) => [s.id, s])));
  /** The one live search whose listings the feed shows: the one picked (a
   *  click on its card), else the first. The feed never mixes searches (user,
   *  Dec 11 2026: a search's name above each card was confusing when several
   *  searches found listings in quick succession). */
  const activeId = createMemo(() => {
    const f = filterId();
    if (f && byId().has(f)) return f;
    return liveSearches()[0]?.id ?? null;
  });
  const shown = createMemo(() => {
    const id = activeId();
    return id ? liveFeed().filter((e) => e.searchId === id) : [];
  });
  /** When each search's listings were last on screen: the others count what
   *  arrived since ("3 unseen" on their card) */
  const [seenAt, setSeenAt] = createSignal<Record<string, number>>({});
  createEffect(on(activeId, (id, prev) => {
    const t = Date.now();
    setSeenAt((m) => ({ ...m, ...(prev ? { [prev]: t } : {}), ...(id ? { [id]: t } : {}) }));
  }));
  /** Showing a search's listings; the first pick ends the hint over the feed */
  const [picked, setPicked] = createSignal(localStorage.getItem(PICKED_KEY) === "1");
  const pick = (id: string) => {
    setFilterId(id);
    if (!picked()) {
      setPicked(true);
      localStorage.setItem(PICKED_KEY, "1");
    }
  };
  const unseen = (id: string) =>
    id === activeId() ? 0 : liveFeed().filter((e) => e.searchId === id && e.receivedAt > (seenAt()[id] ?? 0)).length;
  // ---- Sort / filter the feed (best-of-the-best) ----
  const storedSort = localStorage.getItem(SORT_KEY);
  const [sortBy, setSortByRaw] = createSignal<FeedSort>(
    storedSort === "cheapest" || storedSort === "tiers" ? storedSort : "newest",
  );
  const setSortBy = (v: FeedSort) => {
    setSortByRaw(v);
    localStorage.setItem(SORT_KEY, v);
  };
  const [maxPrice, setMaxPrice] = createSignal<number | null>(null);
  const [minT1, setMinT1] = createSignal(0);
  let maxPriceInput: HTMLInputElement | undefined;
  /** Price in the game's base unit (ex / c), or null if unpriced / unknown rate */
  const baseValue = (item: TradeResultItem): number | null => priceValueInBase(item, props.priceInBase);
  const unit = () => props.priceInBase?.(1, "chaos")?.unit ?? "";
  const filtersActive = () => maxPrice() != null || minT1() > 0;
  const resetFilters = () => {
    setMaxPrice(null);
    setMinT1(0);
    if (maxPriceInput) maxPriceInput.value = "";
  };
  /** The feed after its filters, in arrival order (scored before sorting) */
  const filtered = createMemo(() => {
    const max = maxPrice();
    return shown().filter((e) => {
      const v = baseValue(e.item);
      if (max != null && (v == null || v > max)) return false;
      if (minT1() > 0 && (e.item.tier_t1_count ?? 0) < minT1()) return false;
      return true;
    });
  });

  const purchasePending = () => {
    for (const s of props.purchaseStates.values()) if (s === "loading") return true;
    return false;
  };

  // Columns only when the feed shows one search: different searches filter on
  // different stats (a mixed feed lists the searched lines as text instead)
  /** The feed shows listings of more than one live search: each listing's label
   *  then names its search (user, Dec 11 2026: with one search the name only
   *  repeated the item's, e.g. "Alpha's Howl" twice; the age always stays) */

  /** The searched columns of the feed (one live search shown), before Score */
  const feedSearched = createMemo(() => {
    const list = filtered();
    const ids = new Set(list.map((e) => e.searchId));
    if (ids.size !== 1) return [];
    const items = list.map((e) => e.item);
    const cols = byId().get(list[0].searchId)?.columns ?? [];
    // No stats searched (a unique by name): its rolls, from the listings
    // (rollColumns, as in the Trade results)
    return visibleColumns(cols.length > 0 ? cols : rollColumns(items), items);
  });
  const feedColumns = feedSearched;

  const visible = createMemo(() => {
    let list = filtered();
    const price = (e: { item: TradeResultItem }) => baseValue(e.item) ?? Number.POSITIVE_INFINITY;
    if (sortBy() === "cheapest") {
      list = [...list].sort((a, b) => price(a) - price(b));
    } else if (sortBy() === "tiers") {
      list = [...list].sort(
        (a, b) =>
          (b.item.tier_t1_count ?? 0) - (a.item.tier_t1_count ?? 0) ||
          (b.item.tier_t2_count ?? 0) - (a.item.tier_t2_count ?? 0) ||
          price(a) - price(b),
      );
    }
    return list;
  });
  const feedFit = createColumnFit(() => (resultDensity("live") === "compact" ? COMPACT_CELL_MIN_PX : CELL_MIN_PX));
  // Item | stats | deal from 560 px, stacked below (listLayout.ts)
  // The item-stat column, as in the Trade results: DPS or defences (user, Dec
  // 11 2026). Labels only here: the feed can't re-sort GGG's search
  const feedFacts = createMemo(() => listFacts(visible().map((e) => e.item), feedColumns(), resultDensity("live") === "compact"));
  const feedLayout = createListLayout(() => resultDensity("live") === "compact", () => feedFacts().length, () => feedColumns().length);
  const feedSplit = createMemo(() => splitColumns(feedColumns(), feedFit.fit()));
  const feedMixedCurrencies = createMemo(
    () => new Set(visible().map((e) => e.item.price_currency).filter(Boolean)).size > 1,
  );

  const act = async (what: string, fn: () => Promise<void>) => {
    try {
      await fn();
    } catch (e) {
      showToast({ title: `Couldn't ${what}`, message: String(e), type: "error" });
    }
  };

  const [detailsId, setDetailsId] = createSignal<string | null>(null);
  const [alertsOpen, setAlertsOpen] = createSignal(false);

  /** What a search looks for, with stat filters in the trade site's wording */
  const Details = (p: { search: LiveSearchInfo }) => {
    const summary = summarizeQuery(p.search.query, p.search.is_poe2);
    const [texts] = createResource(async () => {
      if (summary.stats.length === 0) return new Map<string, string>();
      try {
        const rows = await invoke<{ id: string; text: string }[]>("get_stat_texts", {
          ids: summary.stats.map((st) => st.id),
          isPoe2: p.search.is_poe2,
        });
        return new Map(rows.map((r) => [r.id, r.text]));
      } catch {
        return new Map<string, string>();
      }
    });
    return (
      <ul class="live-search__details">
        <For each={summary.stats}>
          {(st) => (
            <li>
              <Show when={st.group}><span class="live-search__group">{st.group}: </span></Show>
              {texts()?.get(st.id) ?? st.id}
              <Show when={formatRange(st.min, st.max)}>
                <span class="live-search__range"> {formatRange(st.min, st.max)}</span>
              </Show>
            </li>
          )}
        </For>
        <For each={summary.others}>{(o) => <li>{o}</li>}</For>
        <Show when={summary.stats.length === 0 && summary.others.length === 0}>
          <li>No filters besides the item.</li>
        </Show>
      </ul>
    );
  };

  const SearchRow = (s: LiveSearchInfo) => (
    <li
      class="live-search"
      classList={{ "live-search--filtered": liveSearches().length > 1 && activeId() === s.id, "live-search--pickable": liveSearches().length > 1 }}
      // Anywhere on the card picks it, except its own controls
      onClick={(e) => {
        if ((e.target as HTMLElement).closest("button, select, a, input, details, .live-search__details")) return;
        pick(s.id);
      }}
      // (a whole-card hint: the card isn't a control itself)
      title={liveSearches().length > 1 && activeId() !== s.id ? "Click to show this search's listings below" : undefined}
    >
      <span class={`live-dot live-dot--${s.status}`} aria-hidden="true" />
      <div class="live-search__main">
        {/* The name, then (several searches) which one the listings below
            belong to, or how many arrived for the others: so a first-time
            user sees the cards pick what the feed shows (user, Dec 11 2026) */}
        <div class="live-search__head">
          <button
            class="live-search__name"
            aria-pressed={activeId() === s.id}
            data-tip={liveSearches().length > 1 && activeId() !== s.id ? "Show this search's listings below" : undefined}
            onClick={() => pick(s.id)}
          >
            {s.name}
          </button>
          <Show when={liveSearches().length > 1 && activeId() === s.id}>
            <span class="live-search__showing">Shown below ▾</span>
          </Show>
          <Show when={unseen(s.id) > 0}>
            <span class="live-search__unseen" data-tip="Listings that arrived since you last looked at this search: click the search to see them">
              {unseen(s.id)} unseen
            </span>
          </Show>
        </div>
        <div class="live-search__summary">
          <span>{summarizeQuery(s.query, s.is_poe2).line}</span>
          <button
            class="live-search__details-btn"
            aria-expanded={detailsId() === s.id}
            onClick={() => setDetailsId((d) => (d === s.id ? null : s.id))}
          >
            {detailsId() === s.id ? "Hide details" : "Details"}
          </button>
        </div>
        <Show when={detailsId() === s.id}>
          <Details search={s} />
        </Show>
        <div class="live-search__meta">
          <span class="saved-search__badge">{s.is_poe2 ? "PoE2" : "PoE1"}</span>
          <span>{leagueName(s.league)}</span>
          <span class={`live-search__status live-search__status--${s.status}`}>{STATUS_LABEL[s.status]}</span>
          {/* "found", not "new": beside "N unseen" the two read as the same
              count (user, Dec 11 2026) */}
          <span data-tip="Listings this search has found since it started">· {s.item_count} found</span>
          <span class="live-search__sound">
            <select
              class="tf-input tf-input--select live-search__sound-select"
              aria-label={`Alert sound for ${s.name}`}
              data-tip="Alert sound for this search (remembered for it)"
              onChange={(e) => setLiveSearchSound(s, e.currentTarget.value as SearchSound)}
            >
              <option value="default" selected={liveSearchSound(s) === "default"}>
                Sound: default ({soundLabel(liveSoundId())})
              </option>
              <option value="none" selected={liveSearchSound(s) === "none"}>Sound: none (muted)</option>
              <For each={SOUNDS}>
                {(snd) => <option value={snd.id} selected={liveSearchSound(s) === snd.id}>Sound: {snd.label}</option>}
              </For>
              <Show when={liveCustomSounds().length > 0}>
                <optgroup label="Your sounds">
                  <For each={liveCustomSounds()}>
                    {(f) => (
                      <option value={customSound(f)} selected={liveSearchSound(s) === customSound(f)}>
                        Sound: {alertSoundLabel(customSound(f))}
                      </option>
                    )}
                  </For>
                </optgroup>
              </Show>
            </select>
            <PreviewButton key={`search:${s.id}`} sound={() => resolvedSound(s)} label={`${s.name}'s alert sound`} />
          </span>
        </div>
        <Show when={s.message}>
          <p class="live-search__message" classList={{ "live-search__message--error": s.status === "error" }}>{s.message}</p>
        </Show>
      </div>
      <div class="saved-search__actions">
        <Show
          when={isRunning(s.status)}
          fallback={
            <button
              class="searches-view__btn searches-view__btn--primary"
              disabled={runningLiveCount() >= MAX_LIVE_SEARCHES}
              title={runningLiveCount() >= MAX_LIVE_SEARCHES ? `At most ${MAX_LIVE_SEARCHES} can run at once` : "Connect again"}
              onClick={() => act("restart the live search", () => restartLiveSearch(s.id))}
            >
              Restart
            </button>
          }
        >
          <button class="searches-view__btn" onClick={() => act("stop the live search", () => stopLiveSearch(s.id))}>Stop</button>
        </Show>
        <button
          class="searches-view__btn"
          data-tip="Change this search's filters in the Trade tab, then press Update live search"
          onClick={() => props.onEdit(s)}
        >
          Edit
        </button>
        <button
          class="searches-view__btn searches-view__btn--danger"
          aria-label={`Remove ${s.name} and its listings`}
          data-tip="Remove (and its listings)"
          onClick={() => {
            void act("remove the live search", () => removeLiveSearch(s.id));
          }}
        >
          Remove
        </button>
      </div>
    </li>
  );

  return (
    <div class="searches-view live-view" data-guide="live.view">
      <div class="searches-view__header">
        <h2 class="searches-view__title">Live Searches</h2>
        <div class="live-view__options">
          <span class="live-view__count" data-guide="live.count">{runningLiveCount()} / {MAX_LIVE_SEARCHES} running</span>
          <button
            data-guide="live.alerts"
            class="searches-view__btn"
            aria-expanded={alertsOpen()}
            aria-controls="live-alert-settings"
            onClick={() => setAlertsOpen((o) => !o)}
          >
            {alertsOpen() ? "Hide alert settings" : "Alert settings"}
          </button>
        </div>
      </div>

      <Show when={alertsOpen()}>
        <div class="live-alerts" id="live-alert-settings" role="group" aria-label="Alert settings">
          <label class="live-view__toggle">
            <input type="checkbox" checked={liveSound()} onChange={(e) => setLiveSound(e.currentTarget.checked)} />
            Play a sound for new listings
          </label>
          <div class="live-alerts__row" classList={{ "live-alerts__row--off": !liveSound() }}>
            <label class="live-alerts__label" for="live-default-sound">Default sound</label>
            <select
              id="live-default-sound"
              class="tf-input tf-input--select"
              onChange={(e) => { const v = toAlertSound(e.currentTarget.value); if (v) { setLiveSoundId(v); void playPreview("default", v); } }}
            >
              <optgroup label="Built-in">
                <For each={SOUNDS}>
                  {(snd) => <option value={snd.id} selected={liveSoundId() === snd.id}>{snd.label}</option>}
                </For>
              </optgroup>
              <Show when={liveCustomSounds().length > 0}>
                <optgroup label="Your sounds">
                  <For each={liveCustomSounds()}>
                    {(f) => (
                      <option value={customSound(f)} selected={liveSoundId() === customSound(f)}>
                        {alertSoundLabel(customSound(f))}
                      </option>
                    )}
                  </For>
                </optgroup>
              </Show>
            </select>
            <PreviewButton key="default" sound={() => liveSoundId()} label="the default sound" class="searches-view__btn" text={["▶ Test", "■ Stop"]} />
          </div>
          <div class="live-alerts__row" classList={{ "live-alerts__row--off": !liveSound() }}>
            <label class="live-alerts__label" for="live-volume">Volume</label>
            <input
              id="live-volume"
              type="range"
              min="0"
              max="100"
              step="5"
              value={liveVolume()}
              onInput={(e) => setLiveVolume(Number(e.currentTarget.value))}
              onChange={() => void playPreview("default", liveSoundId())}
            />
            <span class="live-alerts__value">{liveVolume()}%</span>
          </div>
          <label class="live-view__toggle" classList={{ "live-alerts__row--off": !liveSound() }}>
            <input
              type="checkbox"
              checked={liveSoundOnlyWhenHidden()}
              onChange={(e) => setLiveSoundOnlyWhenHidden(e.currentTarget.checked)}
            />
            Only play sounds while Agora is hidden
          </label>
          <label class="live-view__toggle">
            <input type="checkbox" checked={liveDesktopAlert()} onChange={(e) => setLiveDesktopAlert(e.currentTarget.checked)} />
            Desktop notification while Agora is hidden (click it to open the Live tab)
          </label>
          <div class="live-alerts__custom">
            <div class="live-alerts__row">
              <span class="live-alerts__label">Your sounds</span>
              <button
                class="searches-view__btn"
                onClick={() => act("add the sound", async () => {
                  const id = await importCustomSound();
                  if (id) void playPreview(`file:${id}`, id);
                })}
              >
                Add sound file…
              </button>
            </div>
            <Show
              when={liveCustomSounds().length > 0}
              fallback={<p class="live-alerts__hint">None yet. WAV, MP3, OGG or M4A, up to 5 MB; at most 5 seconds are played.</p>}
            >
              <ul class="live-alerts__files">
                <For each={liveCustomSounds()}>
                  {(f) => (
                    <li class="live-alerts__file">
                      <span class="live-alerts__file-name" data-tip-overflow data-tip={f}>{alertSoundLabel(customSound(f))}</span>
                      <PreviewButton key={`file:${customSound(f)}`} sound={() => customSound(f)} label={f} />
                      <button
                        class="searches-view__btn searches-view__btn--danger"
                        aria-label={`Remove ${f}`}
                        onClick={() => act("remove the sound", () => removeCustomSound(f))}
                      >
                        Remove
                      </button>
                    </li>
                  )}
                </For>
              </ul>
              <p class="live-alerts__hint">
                Copied into Agora's data folder, so moving the original is fine. At most 5 seconds are played.
              </p>
            </Show>
          </div>
          <p class="live-alerts__hint">
            Each live search can use its own sound, or none: pick it under the search's name. It is remembered for that search.
          </p>
        </div>
      </Show>

      <Show
        when={liveSearches().length > 0}
        fallback={
          <div class="searches-view__empty">
            <p>No live searches.</p>
            <p>
              Press <strong>Live</strong> on the Trade tab to watch the current filters, or on a saved search. New listings
              appear here as soon as they're listed.
            </p>
            <p>Live search needs you logged in to pathofexile.com on the Trade Site tab.</p>
          </div>
        }
      >
        <ul class="searches-view__list" data-guide="live.list">
          <For each={liveSearches()}>{(s) => SearchRow(s)}</For>
        </ul>

        <div class="live-feed__header">
          <h3 class="live-feed__title">
            New listings
            <Show when={liveSearches().length > 1 && byId().get(activeId() ?? "")}>
              {(s) => <span class="live-feed__filter"> · {s().name}</span>}
            </Show>
          </h3>
          {/* Until the user has switched once: how to see the other searches */}
          <Show when={liveSearches().length > 1 && !picked()}>
            <span class="live-feed__hint">One search at a time: click another search above to see its listings</span>
          </Show>
          <button class="searches-view__btn" disabled={shown().length === 0} onClick={() => clearLiveFeed(activeId())}>
            Clear
          </button>
        </div>

        <div class="live-feed__tools" data-guide="live.feed-tools" role="group" aria-label="Sort and filter the listings">
          <label class="live-feed__tool">
            Sort
            <select class="tf-input tf-input--select" onChange={(e) => setSortBy(e.currentTarget.value as FeedSort)}>
              <option value="newest" selected={sortBy() === "newest"}>Newest first</option>
              <option value="cheapest" selected={sortBy() === "cheapest"}>Cheapest first</option>
              <option value="tiers" selected={sortBy() === "tiers"}>Best tiers first</option>
            </select>
          </label>
          <label class="live-feed__tool">
            Max price
            <input
              ref={maxPriceInput}
              class="tf-input tf-input--text live-feed__price"
              type="text"
              inputmode="decimal"
              placeholder="any"
              aria-label={`Maximum price in ${unit() || "the base currency"}`}
              onInput={(e) => {
                const v = parseFloat(e.currentTarget.value.replace(",", "."));
                setMaxPrice(Number.isFinite(v) && v >= 0 ? v : null);
              }}
            />
            <span class="live-feed__unit">{unit()}</span>
          </label>
          <label class="live-feed__tool">
            T1 mods
            <select class="tf-input tf-input--select" onChange={(e) => setMinT1(Number(e.currentTarget.value))}>
              <option value="0" selected={minT1() === 0}>Any</option>
              <option value="1" selected={minT1() === 1}>1+</option>
              <option value="2" selected={minT1() === 2}>2+</option>
              <option value="3" selected={minT1() === 3}>3+</option>
            </select>
          </label>
          <Show when={filtersActive()}>
            <button class="searches-view__btn" onClick={resetFilters}>Reset</button>
          </Show>
          <label
            class="live-feed__tool"
            data-tip="While a live search runs, Agora re-checks the newest listings every few minutes (up to 10 at a time, only when the trade API is idle) and crosses out the ones that are gone. ↻ on a listing checks it right away."
          >
            <input type="checkbox" checked={liveRecheck()} onChange={(e) => setLiveRecheck(e.currentTarget.checked)} />
            Cross out sold listings
          </label>
          <span class="live-feed__count" aria-live="polite">
            {visible().length === shown().length ? `${shown().length} listings` : `Showing ${visible().length} of ${shown().length}`}
          </span>
          <DensitySwitch list="live" />
        </div>

        <Show
          when={visible().length > 0}
          fallback={
            <p class="live-feed__empty">
              {shown().length > 0 ? "No listings match these filters." : "Waiting for new listings…"}
            </p>
          }
        >
          <div
            ref={(el) => { feedLayout.ref(el); listFitRef(el); }}
            class={`rc-list live-feed rc-list--${resultDensity("live")}${feedLayout.wide() ? " rc-list--wide" : ""}${feedLayout.buyIcon(feedColumns().length) ? " rc-list--buy-icon" : ""}${feedSplit().extra.length > 0 ? " rc-list--more" : ""}`}
            style={{
              "--rc-total-cols": String(feedColumns().length),
              "--rc-more-room": feedColumns().length > 1 ? "calc(30px * var(--text-scale))" : "0px",
            }}
            aria-live="polite"
            aria-relevant="additions"
          >
            <Show when={feedColumns().length > 0 || feedFacts().length > 0}>
              <ResultColumnsHeader
                columns={feedSplit().main}
                allColumns={feedColumns()}
                isPoe2={visible()[0]?.item.is_poe2}
                cellsRef={feedFit.ref}
                facts={feedFacts()}
              />
            </Show>
            <For each={visible()}>
              {(entry) => {
                const search = () => byId().get(entry.searchId);
                return (
                  <div class="live-feed__entry">
                    <TradeResultRow
                      density={resultDensity("live")}
                      purchaseNote={`Listed ${ago(entry.receivedAt, now())}`}
                      result={entry.item}
                      searchedUnique={queryUniqueName(search()?.query)}
                      isExpanded={expandedKey() === entry.key}
                      onToggleExpand={() => setExpandedKey((k) => (k === entry.key ? null : entry.key))}
                      onPurchaseClick={search() ? (r) => props.onPurchaseClick(r, search()!) : undefined}
                      onAddMods={search() && props.onAddModsToFilters ? (r) => props.onAddModsToFilters!(r, search()!) : undefined}
                      purchaseState={props.purchaseStates.get(entry.item.id) ?? "idle"}
                      purchaseBlocked={purchasePending() && props.purchaseStates.get(entry.item.id) !== "loading"}
                      isTradeAuthed={props.isTradeAuthed}
                      priceInBase={props.priceInBase}
                      columns={feedColumns().length > 0 ? feedSplit().main : undefined}
                      extraColumns={feedSplit().extra}
                      allColumns={feedColumns()}
                      facts={feedFacts()}
                      showEquiv={feedMixedCurrencies()}
                      onRefresh={search() ? (r) => void act("check the listing", () => refreshLiveListing(entry.searchId, r)) : undefined}
                    />
                  </div>
                );
              }}
            </For>
          </div>
        </Show>
      </Show>
    </div>
  );
}
