/**
 * Guided tours (Help → Guides, Dec 4 2026).
 *
 * A guide is a list of steps. Each step can open the part of Agora it's about
 * (`goTo`), point at one element there (`anchor` = the element's
 * `data-guide="…"` id), explain it, and wait for the user to do the thing
 * (`done`, a reactive check of the app's state) before moving on. The overlay
 * is `components/guide/GuideLayer.tsx`; the guides themselves are in
 * `src/guides/`.
 *
 * The app tells the guides what they need through a `GuideHost` registered by
 * `AppRefactored` (which view is open, is there an item, did a search finish…),
 * so steps never reach into component internals.
 *
 * Progress is saved in AgoraTauri.json (`set_guide_progress`), not
 * localStorage: the backend decides at startup whether Getting Started opens
 * on its own (config_service::autostart_getting_started), and the config file
 * is backed up / written atomically.
 */

import { createSignal, type JSX } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import type { HotkeyConfig, ViewType } from "../types";
import type { SettingsSection } from "../components/SettingsPanel";
import { formatHotkey } from "./hotkeys";
import type { ThemeId } from "../themes/registry";

/** What a guide can ask of the app (registered by AppRefactored) */
export interface GuideHost {
  /** The game Agora is set to */
  isPoe2(): boolean;
  /** Switch game (leagues, prices…) */
  setGame(isPoe2: boolean): Promise<void>;
  /** Open a view (closes Settings) */
  openView(view: ViewType): void;
  /** Open Settings on a section */
  openSettings(section: SettingsSection): void;
  /** Open the Trade view's Filters tab */
  openTradeFilters(): void;
  /** The checked item: none, gear for the Trade view, a currency, a map check */
  itemKind(): "none" | "trade" | "currency" | "map";
  /** The item on screen is the guides' example item */
  isExampleItem(): boolean;
  /** Load the example item as if it had been copied in game */
  loadExampleItem(): Promise<void>;
  /** A search has been answered (results or none) and nothing is searching */
  searchDone(): boolean;
  /** Listings found by the last search */
  resultCount(): number;
  /** Logged in on the trade site (the Trade Site tab's session) */
  tradeAuthed(): boolean;
  /** Show the trade site's home page in the Trade Site tab (to log in) */
  openTradeLogin(): void;
  /** Ask the Trade Site tab whether the user is logged in (no trade API calls) */
  checkTradeAuth(): void;
  /** The selected league's display name */
  leagueName(): string;
  /** The current game's leagues */
  leagues(): { id: string; text: string }[];
  /** The selected league's id */
  selectedLeague(): string;
  /** Switch league (saved, like the title bar's picker) */
  setLeague(id: string): void;
  /** The title-bar pin is on (Agora stays open) */
  pinned(): boolean;
  setPinned(pinned: boolean): void;
  /** Text size in percent (Settings → Display) */
  textScale(): number;
  setTextScale(percent: number): void;
  /** Transparency in percent, 0 = solid (Settings → Display) */
  transparency(): number;
  setTransparency(percent: number): void;
  /** The theme (Settings → Display → Theme) */
  theme(): ThemeId;
  /** Switch theme (saved, cross-faded, as in Settings) */
  setTheme(id: ThemeId): void;
  /** The checked item's name (or base type), "" without one */
  itemName(): string;
  /** The last search's price figures, as shown above the results; null without
   *  priced listings */
  priceSummary(): { cheapest: string; typical: string | null } | null;

  // Phase 2 (Trading, Currency, Maps guides)
  /** The view on screen ("settings" while Settings is open, "mods" during a map check) */
  currentView(): ViewType;
  /** The Trade view's tab */
  tradeTab(): "filters" | "results" | "browser" | "compare";
  /** Open the Trade view on a tab (no search is started) */
  openTradeTab(tab: "filters" | "results" | "compare"): void;
  /** Listings starred for the Compare tab */
  starredCount(): number;
  /** Saved searches (both games) */
  savedCount(): number;
  /** The currency selected in the Currency view, or null */
  highlightedCurrency(): string | null;
  /** Open the Currency view on a tab */
  openCurrency(tab?: "prices" | "alerts" | "portfolio"): void;
  /** Open the Mods view, optionally on a section (Tablets: PoE2) */
  openMods(section?: "waystones" | "tablets"): void;
  /** Map / waystone mods marked Good / Warning / Dangerous */
  areaMarks(): { good: number; warning: number; dangerous: number };
  /** The tablet mod list exists (PoE2, once loaded) */
  hasTablets(): boolean;
  /** Tablet mods marked wanted */
  tabletMarks(): number;
  /** The checked item is a map / waystone, a tablet, or neither */
  checkedMapKind(): "map" | "tablet" | null;
}

/** A part of a guide ("Set up", "Your first price check"): the progress track
 *  groups its steps, and the welcome step can list them */
export interface GuideChapter {
  id: string;
  title: string;
  /** One line for the welcome step's outline */
  summary?: string;
}

export interface GuideStep {
  /** Saved as the resume point: lowercase letters, digits, "-" */
  id: string;
  title: string | ((h: GuideHost) => string);
  /** The explanation (may hold buttons, e.g. "Use an example item") */
  body: (h: GuideHost) => JSX.Element;
  /** `data-guide` id of the element to point at; none = a centred box */
  anchor?: string;
  /**
   * "dock": a bar at the bottom of the window instead of a box over the page,
   * for the Trade Site tab: the trade site is a native webview drawn above the
   * page, which no HTML can cover. The page shrinks to make room.
   */
  placement?: "dock" | ((h: GuideHost) => "dock" | undefined);
  /**
   * More `data-guide` ids framed together with `anchor` while they're on
   * screen (a dropdown or form it opens), so the box never covers them: the
   * frame, the cut-out and the box's place use the area around all of them.
   */
  include?: string[];
  /** Open the part of Agora the step is about (on entry, and "Show me") */
  goTo?: (h: GuideHost) => void | Promise<void>;
  /** The user did what the step asks: moves on by itself (after a moment) */
  done?: (h: GuideHost) => boolean;
  /** Called every few seconds while the step is open, for state the app only
   *  learns by asking (e.g. the trade site login) */
  recheck?: (h: GuideHost) => void;
  /** Left out when this is true on arrival (e.g. already logged in) */
  skip?: (h: GuideHost) => boolean;
  /** Only when this is true (e.g. PoE2 only): unlike `skip`, a step that
   *  doesn't apply is left out of the count and the track from the start */
  only?: (h: GuideHost) => boolean;
  /** A step that waits for something the user may not want or be able to do:
   *  offers "Skip this step" */
  optional?: boolean;
  /** Clicking into the game may hide Agora during this step (it waits for an
   *  in-game action); every other step keeps Agora open while a guide runs */
  letHide?: boolean;
  /** Label of the main button (default "Next"; the last step "Finish") */
  nextLabel?: string;
  /** Label of the close button on this step (default "Close guide") */
  closeLabel?: string;
  /** The chapter (Guide.chapters id); a step without one belongs to the
   *  previous step's chapter */
  chapter?: string;
  /** What the user achieved once `done` is true, e.g. "Found 42 listings":
   *  shown with a check for a moment, then at the top of the next step */
  success?: (h: GuideHost) => string;
  /** A short tip at the bottom of the step, beyond what the step asks
   *  (nothing returned: no tip this time) */
  tip?: (h: GuideHost) => JSX.Element | undefined;
  /** No dimming around the box: for steps about the whole window (text size,
   *  transparency), where the user must see Agora as it is */
  noDim?: boolean;
  /** A guide's first step: the box opens with the Agora medallion */
  hero?: boolean;
  /** The guide's last step: the medallion with a glow, and a celebration */
  celebrate?: boolean;
}

export interface Guide {
  id: string;
  title: string;
  /** One line for Help → Guides */
  summary: string;
  /** About how long it takes, e.g. "3 min" */
  length: string;
  /** Shown on its card in Help → Guides (an emoji) */
  icon?: string;
  /** A short tag on its card, e.g. "Endgame" for a feature a new player won't need yet */
  tag?: string;
  /** Only for one game (undefined = both) */
  poe2Only?: boolean;
  poe1Only?: boolean;
  /** Parts of the guide, in order (optional: one unnamed chapter) */
  chapters?: GuideChapter[];
  steps: GuideStep[];
}

/** Saved progress (config_service::GuideProgress) */
export interface GuideProgress {
  step: string;
  completed: boolean;
  dismissed: boolean;
  updated_at: number;
}

interface GuideStateInfo {
  new_install: boolean;
  progress: Record<string, GuideProgress>;
  poe1_path: boolean;
  poe2_path: boolean;
}

// ---------------------------------------------------------------------------
// State

let host: GuideHost | null = null;
const registry = new Map<string, Guide>();

/** `skipped`: steps passed over on the way (left out of "n of m" and the track) */
const [active, setActive] = createSignal<{ guide: Guide; index: number; skipped: ReadonlySet<number> } | null>(null);
const [progress, setProgress] = createSignal<Record<string, GuideProgress>>({});
const [gamePaths, setGamePaths] = createSignal({ poe1: false, poe2: false });
const [hotkeys, setHotkeys] = createSignal<HotkeyConfig[]>([]);
/** An element a step points at for a moment instead of its anchor (e.g. a nav
 *  item while its description is hovered); cleared on every step change */
const [spotlight, setSpotlight] = createSignal<string | null>(null);
/** What the user just achieved (the previous step's `success`), shown at the
 *  top of the step it led to: the guide moves on at once instead of pausing on
 *  the message (Dec 4 2026: the pause read as a delay after the price check) */
const [carried, setCarried] = createSignal<string | null>(null);

/** The previous step's success message, for the top of this step */
export const guideCarriedSuccess = carried;

// ---------------------------------------------------------------------------
// Guide events: things the user did inside a view (a stash search copied, an
// alert created, a mod marked) that the app doesn't otherwise expose. The view
// calls noteGuideEvent("area.thing"); a step's `done` checks guideEventSince.
// Counted always (cheap), so a step can also ask "ever done?".

const [events, setEvents] = createSignal<Record<string, number>>({});
/** Counts when the current step opened */
let eventsAtStep: Record<string, number> = {};

/** A view reports that the user did something a guide may wait for */
export function noteGuideEvent(name: string): void {
  setEvents((e) => ({ ...e, [name]: (e[name] ?? 0) + 1 }));
}

/** How often it happened since the current step opened (reactive) */
export function guideEventSince(name: string): number {
  return (events()[name] ?? 0) - (eventsAtStep[name] ?? 0);
}

/** How often it happened this session (reactive) */
export function guideEventCount(name: string): number {
  return events()[name] ?? 0;
}

/** The app registers itself once (AppRefactored onMount) */
export function registerGuideHost(h: GuideHost): void {
  host = h;
}

export function getGuideHost(): GuideHost | null {
  return host;
}

/** Guides call this once at load (src/guides/index.ts) */
export function defineGuide(g: Guide): Guide {
  registry.set(g.id, g);
  return g;
}

export function allGuides(): Guide[] {
  return [...registry.values()];
}

/** A guide with this id exists (e.g. a later phase's guide, offered at the end
 *  of Getting Started once it's built) */
export function hasGuide(id: string): boolean {
  return registry.has(id);
}

/** The running guide and step, or null */
export const activeGuide = active;

export const currentStep = (): GuideStep | null => {
  const a = active();
  return a ? a.guide.steps[a.index] ?? null : null;
};

/** A guide is open */
export const guideActive = () => active() !== null;

/** The step is a docked bar (the page shrinks; the Trade Site webview can show) */
/** The step asks to be the docked bar (now) */
export const guideWantsDock = (): boolean => {
  const p = currentStep()?.placement;
  if (typeof p === "function") return host ? p(host) === "dock" : false;
  return p === "dock";
};

/** The docked bar is on screen. Set by GuideLayer: a step that docks first
 *  glides its box down to the bottom (so the eye follows it from where the
 *  user clicked), and only then becomes the bar (Dec 4 2026: the bar appearing
 *  at the bottom while the user looked at the top went unnoticed). */
const [dockShown, setDockShown] = createSignal(false);
export const guideDocked = dockShown;
export const setGuideDockShown = setDockShown;

/** A box over the page: the native Trade Site webview must step aside, or it
 *  would hide the box (HTML can't be drawn above it) */
export const guideCoversPage = () => guideActive() && !guideDocked();

/** While a guide runs, clicking elsewhere doesn't hide Agora, except in steps
 *  that wait for something done in the game */
export const guideKeepsWindowOpen = () => guideActive() && !currentStep()?.letHide;

/** Saved progress per guide */
export const guideProgress = progress;

/** The element to point at now: the spotlight, else the step's anchor */
export const guideTarget = (): string | null => spotlight() ?? currentStep()?.anchor ?? null;

/** Point at another element for a moment (null: back to the step's anchor) */
export function setGuideSpotlight(id: string | null): void {
  setSpotlight(id);
}

/** Each step's chapter id (a step without one takes the previous step's) */
/** The step doesn't apply here at all (`only`) */
const notHere = (s: GuideStep) => !!(host && s.only && !s.only(host));

function stepChapters(guide: Guide): string[] {
  let current = guide.chapters?.[0]?.id ?? "";
  return guide.steps.map((s) => (current = s.chapter ?? current));
}

/** Steps of the guide that apply here (PoE2-only steps not counted in PoE1) */
export function stepCount(guide: Guide): number {
  return guide.steps.filter((s) => !notHere(s)).length;
}

/** The guide's chapters that have a step that applies here (a PoE2-only
 *  chapter isn't listed in PoE1) */
export function applicableChapters(guide: Guide): GuideChapter[] {
  const ids = stepChapters(guide);
  return (guide.chapters ?? []).filter((c) => guide.steps.some((s, i) => ids[i] === c.id && !notHere(s)));
}

export interface TrackChapter {
  id: string;
  title: string;
  /** "done" = passed (also when it was skipped), "current", "todo" */
  steps: ("done" | "current" | "todo")[];
  current: boolean;
}

/** The running guide's progress, by chapter, for the progress track */
export function guideTrack(): TrackChapter[] {
  const a = active();
  if (!a) return [];
  const ids = stepChapters(a.guide);
  const chapters: TrackChapter[] = (a.guide.chapters?.length ? a.guide.chapters : [{ id: "", title: "" }])
    .map((c) => ({ id: c.id, title: c.title, steps: [], current: false }));
  ids.forEach((cid, i) => {
    if (a.skipped.has(i) || notHere(a.guide.steps[i])) return;
    const c = chapters.find((x) => x.id === cid) ?? chapters[chapters.length - 1];
    const state = i < a.index ? "done" : i === a.index ? "current" : "todo";
    c.steps.push(state);
    if (state === "current") c.current = true;
  });
  return chapters.filter((c) => c.steps.length > 0);
}

/** A game folder is known for this game (Settings → System) */
export const hasGamePath = (isPoe2: boolean) => (isPoe2 ? gamePaths().poe2 : gamePaths().poe1);

/** The user's key for a hotkey ("Ctrl+D"), or `fallback` before they load */
export function hotkeyText(fonction: string, fallback: string): string {
  const hk = hotkeys().find((h) => h.fonction === fonction);
  if (!hk) return fallback;
  if (!hk.enabled || hk.keycode === 0) return "not set";
  return formatHotkey(hk.modifier, hk.keycode);
}

/** Read progress, game folders and hotkeys from the backend */
export async function loadGuideState(): Promise<void> {
  try {
    const s = await invoke<GuideStateInfo>("get_guide_state");
    setProgress(s.progress ?? {});
    setGamePaths({ poe1: s.poe1_path, poe2: s.poe2_path });
  } catch (e) {
    console.error("[Guides] Couldn't read the guide state:", e);
  }
  try {
    setHotkeys(await invoke<HotkeyConfig[]>("get_hotkeys"));
  } catch { /* keep the defaults in the texts */ }
}

function save(guide: Guide, step: string, completed: boolean, dismissed: boolean): void {
  const entry: GuideProgress = { step, completed, dismissed, updated_at: Math.floor(Date.now() / 1000) };
  setProgress((p) => ({ ...p, [guide.id]: entry }));
  invoke("set_guide_progress", { id: guide.id, step, completed, dismissed }).catch((e) =>
    console.error("[Guides] Couldn't save progress:", e),
  );
}

// ---------------------------------------------------------------------------
// Moving through a guide

/** First index from `index` in direction `dir` whose step isn't skipped;
 *  the skipped ones are added to `passed` */
function settle(guide: Guide, index: number, dir: 1 | -1, passed?: Set<number>): number {
  let i = index;
  while (i >= 0 && i < guide.steps.length) {
    const s = guide.steps[i];
    if (!(host && (s.skip?.(host) || notHere(s)))) return i;
    passed?.add(i);
    i += dir;
  }
  // Everything after is skipped: stay on the last (or first) step
  return dir === 1 ? guide.steps.length - 1 : 0;
}

function enter(guide: Guide, index: number, dir: 1 | -1 = 1, carry: string | null = null): void {
  const a = active();
  const skipped = new Set(a && a.guide.id === guide.id ? a.skipped : []);
  const i = settle(guide, index, dir, skipped);
  skipped.delete(i); // a step skipped earlier that applies now (going back) counts again
  eventsAtStep = { ...events() };
  setSpotlight(null);
  setCarried(carry);
  setActive({ guide, index: i, skipped });
  const step = guide.steps[i];
  save(guide, step.id, false, false);
  if (host && step.goTo) void step.goTo(host);
}

/**
 * Start a guide. Resumes where it was left unless `restart` (or it was
 * finished). Replaces any guide already open.
 */
export async function startGuide(id: string, opts: { restart?: boolean } = {}): Promise<void> {
  const guide = registry.get(id);
  if (!guide || !host) return;
  await loadGuideState();
  const saved = progress()[id];
  let index = 0;
  if (saved && !saved.completed && !opts.restart) {
    const at = guide.steps.findIndex((s) => s.id === saved.step);
    if (at > 0) index = at;
  }
  setActive(null); // a fresh count of skipped steps
  enter(guide, index);
}

/** Go on to the next step (the last step finishes the guide). A step the user
 *  completed carries its success message into the next one. */
export function nextStep(): void {
  const a = active();
  if (!a) return;
  const step = a.guide.steps[a.index];
  const carry = host && step.success && step.done?.(host) ? step.success(host) : null;
  if (a.index >= a.guide.steps.length - 1) {
    finishGuide();
    return;
  }
  // Everything after this step is skipped: finished
  const last = a.guide.steps[settle(a.guide, a.index + 1, 1)];
  if (host && (last.skip?.(host) || notHere(last))) {
    finishGuide();
    return;
  }
  // enter() settles again from here, recording the steps it passes over
  enter(a.guide, a.index + 1, 1, carry);
}

export function prevStep(): void {
  const a = active();
  if (!a || a.index === 0) return;
  enter(a.guide, a.index - 1, -1);
}

/** Re-open the part of Agora the current step is about ("Show me") */
export function showCurrentStep(): void {
  const step = currentStep();
  if (host && step?.goTo) void step.goTo(host);
}

/** Close before the end: kept as "put off" (resumable from Help → Guides, never
 *  started on its own again) */
export function closeGuide(): void {
  const a = active();
  if (!a) return;
  save(a.guide, a.guide.steps[a.index].id, false, true);
  setSpotlight(null);
  setCarried(null);
  setActive(null);
}

/** Finished */
export function finishGuide(): void {
  const a = active();
  if (!a) return;
  save(a.guide, "", true, false);
  setSpotlight(null);
  setCarried(null);
  setActive(null);
}

/** Position within the guide, for "Step 3 of 9". Steps skipped on the way
 *  are left out (Dec 4 2026: "10 of 13" then "12 of 13" read as a missing
 *  step), so the total can drop by one when a step is skipped. */
export function stepPosition(): { n: number; of: number } | null {
  const a = active();
  if (!a) return null;
  let before = 0;
  let out = 0;
  a.guide.steps.forEach((s, i) => {
    if (!a.skipped.has(i) && !notHere(s)) return;
    out++;
    if (i < a.index) before++;
  });
  return { n: a.index + 1 - before, of: a.guide.steps.length - out };
}
