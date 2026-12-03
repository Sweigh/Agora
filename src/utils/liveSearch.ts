/**
 * Live search state shared by the Live view, the nav badge and the start
 * buttons (Trade tab, saved searches). The backend (live_search_service.rs)
 * owns the websockets; this module mirrors its status events and keeps the
 * feed of new listings.
 */

import { createRoot, createSignal } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import type { LiveFeedEntry, LiveSearchInfo, TradeResultItem } from "../types";
import { formatPrice, getCurrencyAbbrev } from "./tradeResultUtils";
import { forgetListingStatus, listingStatus, refreshListings } from "./listingStatus";
import { open as openFileDialog } from "@tauri-apps/plugin-dialog";
import {
  DEFAULT_SOUND,
  customSound,
  forgetCustomSound,
  playAlertSound,
  toAlertSound,
  type AlertSound,
  type Playback,
} from "./liveSounds";

/** Listings kept in the feed (oldest dropped first) */
export const MAX_FEED = 200;
/** Must match MAX_LIVE_SEARCHES in live_search_service.rs */
export const MAX_LIVE_SEARCHES = 10;

const SOUND_KEY = "agora.live.sound";
const ALERT_KEY = "agora.live.desktopAlert";
const SOUND_ID_KEY = "agora.live.soundId";
const VOLUME_KEY = "agora.live.volume";
const HIDDEN_ONLY_KEY = "agora.live.soundOnlyWhenHidden";
const SEARCH_SOUNDS_KEY = "agora.live.searchSounds";

/** A live search's sound: the default sound, none (muted), or a specific one */
export type SearchSound = "default" | "none" | AlertSound;

function loadSearchSounds(): Record<string, SearchSound> {
  try {
    const raw = JSON.parse(localStorage.getItem(SEARCH_SOUNDS_KEY) ?? "{}");
    const out: Record<string, SearchSound> = {};
    for (const [k, v] of Object.entries(raw ?? {})) {
      if (v === "none") out[k] = v;
      else {
        const id = toAlertSound(v); // sounds saved before the retro set are mapped
        if (id) out[k] = id;
      }
    }
    return out;
  } catch {
    return {};
  }
}

const store = createRoot(() => {
  const [searches, setSearches] = createSignal<LiveSearchInfo[]>([]);
  const [feed, setFeed] = createSignal<LiveFeedEntry[]>([]);
  const [unseen, setUnseen] = createSignal(0);
  const [viewing, setViewing] = createSignal(false);
  const [sound, setSoundSignal] = createSignal(localStorage.getItem(SOUND_KEY) !== "false");
  const [desktopAlert, setAlertSignal] = createSignal(localStorage.getItem(ALERT_KEY) !== "false");
  const [soundId, setSoundIdSignal] = createSignal<AlertSound>(toAlertSound(localStorage.getItem(SOUND_ID_KEY)) ?? DEFAULT_SOUND);
  const [customSounds, setCustomSounds] = createSignal<string[]>([]);
  const storedVolume = Number(localStorage.getItem(VOLUME_KEY));
  const [volume, setVolumeSignal] = createSignal(
    localStorage.getItem(VOLUME_KEY) !== null && Number.isFinite(storedVolume) ? Math.max(0, Math.min(100, storedVolume)) : 70,
  );
  const [onlyWhenHidden, setOnlyWhenHiddenSignal] = createSignal(localStorage.getItem(HIDDEN_ONLY_KEY) === "true");
  const [searchSounds, setSearchSoundsSignal] = createSignal<Record<string, SearchSound>>(loadSearchSounds());
  return {
    searches, setSearches, feed, setFeed, unseen, setUnseen, viewing, setViewing,
    sound, setSoundSignal, desktopAlert, setAlertSignal,
    soundId, setSoundIdSignal, volume, setVolumeSignal, onlyWhenHidden, setOnlyWhenHiddenSignal,
    searchSounds, setSearchSoundsSignal, customSounds, setCustomSounds,
  };
});

export const liveSearches = store.searches;
export const liveFeed = store.feed;
/** New listings that arrived while the Live view wasn't shown */
export const liveUnseen = store.unseen;
export const liveSound = store.sound;
export const liveDesktopAlert = store.desktopAlert;
/** The default alert sound, its volume (0–100), and "sound only while Agora is hidden" */
export const liveSoundId = store.soundId;
export const liveVolume = store.volume;
export const liveSoundOnlyWhenHidden = store.onlyWhenHidden;
/** The user's imported sound files (names in %APPDATA%\Agora\Sounds) */
export const liveCustomSounds = store.customSounds;
export const runningLiveCount = () => store.searches().filter((s) => isRunning(s.status)).length;

export const isRunning = (status: LiveSearchInfo["status"]) => status !== "stopped" && status !== "error";

export function setLiveSound(on: boolean) {
  store.setSoundSignal(on);
  localStorage.setItem(SOUND_KEY, String(on));
}

export function setLiveDesktopAlert(on: boolean) {
  store.setAlertSignal(on);
  localStorage.setItem(ALERT_KEY, String(on));
}

export function setLiveSoundId(id: AlertSound) {
  store.setSoundIdSignal(id);
  localStorage.setItem(SOUND_ID_KEY, id);
}

export function setLiveVolume(v: number) {
  const vol = Math.max(0, Math.min(100, Math.round(v)));
  store.setVolumeSignal(vol);
  localStorage.setItem(VOLUME_KEY, String(vol));
}

export function setLiveSoundOnlyWhenHidden(on: boolean) {
  store.setOnlyWhenHiddenSignal(on);
  localStorage.setItem(HIDDEN_ONLY_KEY, String(on));
}

/** FNV-1a, for a stable short key of a query */
function fnv(text: string): string {
  let h = 0x811c9dc5;
  for (let i = 0; i < text.length; i++) {
    h ^= text.charCodeAt(i);
    h = Math.imul(h, 0x01000193);
  }
  return (h >>> 0).toString(16);
}

/** Per-search settings survive restarts: keyed by the saved search, or by the
 *  query itself (game + league + query) for searches started from the editor */
export function searchSettingsKey(s: LiveSearchInfo): string {
  return s.saved_search_id ? `saved:${s.saved_search_id}` : `q:${s.is_poe2 ? 2 : 1}:${s.league}:${fnv(JSON.stringify(s.query))}`;
}

export function liveSearchSound(s: LiveSearchInfo): SearchSound {
  return store.searchSounds()[searchSettingsKey(s)] ?? "default";
}

export function setLiveSearchSound(s: LiveSearchInfo, sound: SearchSound) {
  const next = { ...store.searchSounds() };
  const key = searchSettingsKey(s);
  if (sound === "default") delete next[key];
  else next[key] = sound;
  store.setSearchSoundsSignal(next);
  localStorage.setItem(SEARCH_SOUNDS_KEY, JSON.stringify(next));
}

/** The sound a search plays (null = muted), resolving "default" */
export function resolvedSound(s: LiveSearchInfo | undefined): AlertSound | null {
  const choice = s ? liveSearchSound(s) : "default";
  if (choice === "none") return null;
  return choice === "default" ? store.soundId() : choice;
}

const readSoundFile = (name: string) => invoke<ArrayBuffer>("read_alert_sound", { name });

// ---- Previews (▶ / ■ buttons) ------------------------------------------------
// One preview at a time: starting one stops the previous, and the button that
// started it shows ■ until it ends (so clicks can't stack overlapping sounds).
const preview = createRoot(() => createSignal<string | null>(null));
let currentPreview: Playback | null = null;

/** Which preview button is playing (its key), or null */
export const livePreviewKey = preview[0];

export function stopPreview() {
  currentPreview?.stop();
  currentPreview = null;
  preview[1](null);
}

/** Play `id` as the preview for button `key` (stops any other preview) */
export async function playPreview(key: string, id: AlertSound | null) {
  stopPreview();
  if (!id) return;
  preview[1](key);
  const pb = await playAlertSound(id, store.volume(), readSoundFile);
  if (preview[0]() !== key) {
    pb?.stop(); // another preview started meanwhile
    return;
  }
  if (!pb) {
    preview[1](null);
    return;
  }
  currentPreview = pb;
  void pb.ended.then(() => {
    if (currentPreview === pb) {
      currentPreview = null;
      preview[1](null);
    }
  });
}

/** ▶ / ■: play the preview for `key`, or stop it if it is the one playing */
export function togglePreview(key: string, id: AlertSound | null) {
  if (preview[0]() === key) stopPreview();
  else void playPreview(key, id);
}

export async function loadCustomSounds() {
  try {
    store.setCustomSounds(await invoke<string[]>("list_alert_sounds"));
  } catch (e) {
    console.error("Failed to list alert sounds:", e);
  }
}

/** Pick a sound file and copy it into Agora; returns its id, or null if cancelled */
export async function importCustomSound(): Promise<AlertSound | null> {
  const picked = await openFileDialog({
    multiple: false,
    directory: false,
    title: "Choose an alert sound",
    filters: [{ name: "Sound files", extensions: ["wav", "mp3", "ogg", "m4a"] }],
  });
  if (!picked || Array.isArray(picked)) return null;
  const name = await invoke<string>("import_alert_sound", { path: picked });
  await loadCustomSounds();
  return customSound(name);
}

/** Remove a sound file; the default and any search that used it go back to the default sound */
export async function removeCustomSound(fileName: string) {
  await invoke("delete_alert_sound", { name: fileName });
  forgetCustomSound(fileName);
  const id = customSound(fileName);
  if (store.soundId() === id) setLiveSoundId(DEFAULT_SOUND);
  const next = { ...store.searchSounds() };
  for (const [k, v] of Object.entries(next)) if (v === id) delete next[k];
  store.setSearchSoundsSignal(next);
  localStorage.setItem(SEARCH_SOUNDS_KEY, JSON.stringify(next));
  await loadCustomSounds();
}

/** The App tells the store whether the Live view is on screen (clears the badge) */
export function setLiveViewVisible(visible: boolean) {
  store.setViewing(visible);
  if (visible) store.setUnseen(0);
}

function upsert(info: LiveSearchInfo) {
  store.setSearches((prev) => {
    const i = prev.findIndex((s) => s.id === info.id);
    if (i < 0) return [...prev, info];
    const next = prev.slice();
    next[i] = info;
    return next;
  });
}

let initialised = false;

/** Subscribe to the backend's live search events (once, at app start). */
export async function initLiveSearch(): Promise<() => void> {
  if (initialised) return () => {};
  initialised = true;
  const unStatus = await listen<LiveSearchInfo>("live-search-status", (e) => {
    // A removed search can still send a late event: ignore it
    if (removed.has(e.payload.id)) return;
    upsert(e.payload);
  });
  const unItems = await listen<{ search_id: string; items: TradeResultItem[] }>("live-search-items", (e) => {
    if (removed.has(e.payload.search_id)) return;
    onItems(e.payload.search_id, e.payload.items);
  });
  void loadCustomSounds();
  const stopRecheck = startRecheckLoop();
  try {
    store.setSearches(await invoke<LiveSearchInfo[]>("list_live_searches"));
  } catch (err) {
    console.error("Failed to list live searches:", err);
  }
  return () => { unStatus(); unItems(); stopRecheck(); initialised = false; };
}

const removed = new Set<string>();
let arrivalSeq = 0;

function onItems(searchId: string, items: TradeResultItem[]) {
  const now = Date.now();
  // Announced again (relisted): any earlier "gone" mark no longer applies
  forgetListingStatus(items.map((i) => i.id));
  const entries: LiveFeedEntry[] = items.map((item) => ({ key: `${searchId}:${item.id}:${++arrivalSeq}`, searchId, receivedAt: now, item }));
  store.setFeed((prev) => {
    // A relisted item replaces its older entry
    const ids = new Set(items.map((i) => `${searchId}:${i.id}`));
    const kept = prev.filter((p) => !ids.has(`${p.searchId}:${p.item.id}`));
    return [...entries.reverse(), ...kept].slice(0, MAX_FEED);
  });
  if (!store.viewing()) store.setUnseen((n) => n + items.length);
  void alertFor(searchId, items);
}

/** Sound and desktop alert for new listings, per the alert settings */
async function alertFor(searchId: string, items: TradeResultItem[]) {
  let hidden = false;
  try {
    hidden = !(await getCurrentWindow().isVisible());
  } catch {
    /* assume visible */
  }
  if (store.sound() && (!store.onlyWhenHidden() || hidden)) {
    const id = resolvedSound(store.searches().find((x) => x.id === searchId));
    if (id) playThrottled(id);
  }
  if (store.desktopAlert() && hidden) void desktopAlert(searchId, items);
}

function describe(item: TradeResultItem): string {
  const name = item.name || item.type_line;
  const price = item.price_amount != null && item.price_currency
    ? ` — ${formatPrice(item.price_amount)} ${getCurrencyAbbrev(item.price_currency)}`
    : "";
  return `${name}${price}`;
}

/** Desktop toast (called only while Agora is hidden: the feed shows them otherwise) */
async function desktopAlert(searchId: string, items: TradeResultItem[]) {
  try {
    const s = store.searches().find((x) => x.id === searchId);
    const more = items.length > 1 ? ` (+${items.length - 1} more)` : "";
    await invoke("show_desktop_toast", {
      title: `Live: ${s?.name ?? "new listing"}`,
      message: `${describe(items[0])}${more} · Click to open`,
      toastType: "success",
      durationMs: 8000,
      // Clicking the alert opens Agora on the Live tab
      action: "live",
    });
  } catch (err) {
    console.error("Live alert failed:", err);
  }
}

let lastSound = 0;

/** At most one alert sound per second (a burst of listings is one alert) */
function playThrottled(id: AlertSound) {
  const now = Date.now();
  if (now - lastSound < 1000) return;
  lastSound = now;
  playAlertSound(id, store.volume(), readSoundFile);
}

/** Start (or return the already running) live search for a trade query */
export async function startLiveSearch(args: {
  name: string;
  query: unknown;
  isPoe2: boolean;
  league: string;
  savedSearchId?: string | null;
}): Promise<LiveSearchInfo> {
  const info = await invoke<LiveSearchInfo>("start_live_search", {
    name: args.name,
    query: args.query,
    isPoe2: args.isPoe2,
    league: args.league,
    savedSearchId: args.savedSearchId ?? null,
  });
  removed.delete(info.id);
  upsert(info);
  return info;
}

/** Change a live search's filters (Edit). Its sound setting follows it. */
export async function updateLiveSearch(old: LiveSearchInfo, name: string | null, query: unknown): Promise<LiveSearchInfo> {
  const info = await invoke<LiveSearchInfo>("update_live_search", { id: old.id, name, query });
  const oldKey = searchSettingsKey(old);
  const newKey = searchSettingsKey(info);
  const sounds = store.searchSounds();
  if (oldKey !== newKey && sounds[oldKey]) {
    const next = { ...sounds, [newKey]: sounds[oldKey] };
    delete next[oldKey];
    store.setSearchSoundsSignal(next);
    localStorage.setItem(SEARCH_SOUNDS_KEY, JSON.stringify(next));
  }
  upsert(info);
  return info;
}

export async function stopLiveSearch(id: string) {
  await invoke("stop_live_search", { id });
}

export async function restartLiveSearch(id: string) {
  upsert(await invoke<LiveSearchInfo>("restart_live_search", { id }));
}

export async function removeLiveSearch(id: string) {
  removed.add(id);
  await invoke("remove_live_search", { id });
  store.setSearches((prev) => prev.filter((s) => s.id !== id));
  store.setFeed((prev) => prev.filter((f) => f.searchId !== id));
}

export function clearLiveFeed(searchId?: string | null) {
  store.setFeed((prev) => (searchId ? prev.filter((f) => f.searchId !== searchId) : []));
}

// ---- Availability re-checks ---------------------------------------------------

/** Swap re-checked listings into the feed (current price, fresh hideout token),
 *  keeping each entry's place and arrival time */
function applyRefreshed(searchId: string, items: TradeResultItem[]) {
  if (items.length === 0) return;
  const byId = new Map(items.map((i) => [i.id, i]));
  store.setFeed((prev) =>
    prev.map((e) => (e.searchId === searchId && byId.has(e.item.id) ? { ...e, item: byId.get(e.item.id)! } : e)),
  );
}

/** Refresh on a live card: is this listing still listed? (normal priority) */
export async function refreshLiveListing(searchId: string, item: TradeResultItem) {
  const s = store.searches().find((x) => x.id === searchId);
  if (!s) throw new Error("This live search was removed");
  applyRefreshed(searchId, await refreshListings([item], { isPoe2: s.is_poe2, liveSearchId: searchId }));
}

const RECHECK_KEY = "agora.live.recheck";
/** One background check (≤ 10 listings, one request) this often */
const RECHECK_INTERVAL_MS = 3 * 60_000;
/** Only the newest listings of the feed are re-checked automatically */
const RECHECK_NEWEST = 30;
/** A listing checked this recently (e.g. by Refresh) is skipped */
const RECHECK_MIN_AGE_MS = 2 * 60_000;

const recheck = createRoot(() => createSignal(localStorage.getItem(RECHECK_KEY) !== "false"));
/** Re-check the feed's newest listings in the background (crossed out once gone) */
export const liveRecheck = recheck[0];

export function setLiveRecheck(on: boolean) {
  recheck[1](on);
  localStorage.setItem(RECHECK_KEY, String(on));
}

/**
 * The listings the next background check covers: among the feed's newest
 * RECHECK_NEWEST that aren't known to be gone, the least recently checked
 * (never checked first, then newest first), all from one live search (one
 * fetch is for one search), at most 10. Pure, for testing.
 */
export function pickRecheckBatch(
  feed: LiveFeedEntry[],
  statusOf: (id: string) => { state: string; at: number } | undefined,
  searchExists: (id: string) => boolean,
  now: number,
): { searchId: string; items: TradeResultItem[] } | null {
  const candidates = feed
    .slice(0, RECHECK_NEWEST)
    .map((e, order) => ({ e, order, s: statusOf(e.item.id) }))
    .filter(({ e, s }) => searchExists(e.searchId) && s?.state !== "gone" && s?.state !== "checking")
    .filter(({ s }) => !s || now - s.at >= RECHECK_MIN_AGE_MS)
    .sort((a, b) => (a.s?.at ?? 0) - (b.s?.at ?? 0) || a.order - b.order);
  if (candidates.length === 0) return null;
  const searchId = candidates[0].e.searchId;
  const items = candidates.filter((c) => c.e.searchId === searchId).slice(0, 10).map((c) => c.e.item);
  return { searchId, items };
}

let recheckBusy = false;

/** One background check, if there's anything to check */
async function recheckTick() {
  if (recheckBusy || !recheck[0]()) return;
  // Only while something is live: a stopped feed is a snapshot (Refresh still works)
  if (runningLiveCount() === 0) return;
  const searches = new Map(store.searches().map((s) => [s.id, s]));
  const batch = pickRecheckBatch(store.feed(), listingStatus, (id) => searches.has(id), Date.now());
  if (!batch) return;
  const s = searches.get(batch.searchId)!;
  recheckBusy = true;
  try {
    const fresh = await refreshListings(batch.items, { isPoe2: s.is_poe2, liveSearchId: s.id }, { background: true });
    applyRefreshed(batch.searchId, fresh);
  } catch (e) {
    // Background: a busy limiter or a dropped connection just means "next time"
    console.warn("[Live] background re-check skipped:", e);
  } finally {
    recheckBusy = false;
  }
}

let recheckTimer: number | undefined;

function startRecheckLoop(): () => void {
  if (recheckTimer === undefined) recheckTimer = window.setInterval(() => void recheckTick(), RECHECK_INTERVAL_MS);
  return () => {
    if (recheckTimer !== undefined) window.clearInterval(recheckTimer);
    recheckTimer = undefined;
  };
}
