/**
 * Transparency (Settings → Display): how see-through the whole Agora UI is,
 * so it can sit over the game without blocking it.
 *
 * One value drives one CSS `opacity` on <body> (`--ui-opacity`, base.css), so
 * panels, text, icons, images, charts, tooltips and toasts all fade together.
 * It replaced the separate Background / Text Opacity settings (Dec 2 2026),
 * which only reached the colours written with --opacity-background/-text.
 *
 * "Solid while the mouse is over Agora" (on by default): the mouse tracker
 * (Rust, overlay/mouse_tracker.rs) polls the cursor against the window rect and
 * emits `click-through-changed` (false = cursor inside). Browser mouseenter /
 * mouseleave can't be used: the window is click-through while the cursor is
 * outside, so the page never hears about it.
 *
 * "Solid until you click elsewhere" (on by default): when a price check or
 * another action shows something (holdSolid), Agora stays solid until the next
 * mouse click outside its window, which the mouse tracker reports as
 * `clicked-outside` while `watch_outside_clicks` is on.
 *
 * Not affected: the Trade Site tab, a native webview drawn above the page
 * (CSS can't reach it).
 */

import { invoke } from "@tauri-apps/api/core";

/** Most transparent allowed, in percent (keep in step with UI_TRANSPARENCY_MAX in config_service.rs) */
export const UI_TRANSPARENCY_MAX = 90;

/** Clamp a transparency percentage to 0..UI_TRANSPARENCY_MAX (anything invalid = solid) */
export function clampTransparency(percent: number): number {
  if (!Number.isFinite(percent)) return 0;
  return Math.min(UI_TRANSPARENCY_MAX, Math.max(0, percent));
}

const state = {
  percent: 0,
  solidOnHover: true,
  pointerInside: false,
  /** The user is adjusting the Transparency slider: show it even while hovered */
  previewing: false,
  /** "Find Agora": solid for a moment so the window can be found */
  revealing: false,
  /** A resize handle is being dragged: stay solid (see setResizing) */
  resizing: false,
  /** "Solid until you click elsewhere" on/off */
  solidOnShow: true,
  /** Agora just showed something: solid until a click outside (holdSolid) */
  holding: false,
  /** A guide is open (Help → Guides): solid, so its text and highlights read */
  guiding: false,
  /** A guide's transparency choice is pointed at: show that value (percent),
   *  over every "solid" reason but resizing, so the user sees it before picking */
  guidePreview: null as number | null,
};

/** Opacity for a given state (pure, for tests) */
export function effectiveOpacity(s: typeof state): number {
  if (s.guidePreview != null && !s.resizing) return 1 - clampTransparency(s.guidePreview) / 100;
  const solid = s.revealing || s.resizing || s.holding || s.guiding
    || (s.solidOnHover && s.pointerInside && !s.previewing);
  return solid ? 1 : 1 - clampTransparency(s.percent) / 100;
}

function update(): void {
  document.documentElement.style.setProperty('--ui-opacity', String(effectiveOpacity(state)));
}

/** Apply a transparency percentage (0 = solid) to the page */
export function applyTransparency(percent: number): void {
  state.percent = clampTransparency(percent);
  // Solid now: nothing to hold (and no clicks to watch)
  if (state.percent === 0) releaseHold();
  update();
}

/** "Solid while the mouse is over Agora" on/off */
export function setSolidOnHover(enabled: boolean): void {
  state.solidOnHover = enabled;
  update();
}

/** Cursor inside / outside the window (from the mouse tracker) */
export function setPointerInside(inside: boolean): void {
  state.pointerInside = inside;
  update();
}

/** While true, the slider's value is shown even with the mouse over Agora */
export function setTransparencyPreview(previewing: boolean): void {
  state.previewing = previewing;
  update();
}

/**
 * Solid while a resize handle is dragged. A fast drag leaves the cursor a few
 * pixels outside the window between steps, so "solid on hover" flickered
 * between solid and transparent (Dec 3 2026).
 */
export function setResizing(resizing: boolean): void {
  state.resizing = resizing;
  update();
}

/** Solid while a guide is open (utils/guides.ts) */
export function setGuiding(guiding: boolean): void {
  state.guiding = guiding;
  if (!guiding) state.guidePreview = null;
  update();
}

/** Show a transparency (percent) while a guide's choice is pointed at; null ends it */
export function setGuideTransparencyPreview(percent: number | null): void {
  state.guidePreview = percent == null ? null : clampTransparency(percent);
  update();
}

function watchOutsideClicks(enabled: boolean): void {
  invoke("watch_outside_clicks", { enabled }).catch(() => {});
}

/**
 * Agora just showed something (a price check, map check, the Live hotkey,
 * Settings, a clicked alert): with "Solid until you click elsewhere" on, stay
 * solid until the next click outside the window (releaseHold). Only matters
 * with Transparency above 0.
 */
export function holdSolid(): void {
  if (!state.solidOnShow || clampTransparency(state.percent) === 0) return;
  if (!state.holding) watchOutsideClicks(true);
  state.holding = true;
  update();
}

/** The user clicked outside Agora (or the setting was turned off): back to normal */
export function releaseHold(): void {
  if (!state.holding) return;
  state.holding = false;
  watchOutsideClicks(false);
  update();
}

/** "Solid until you click elsewhere" on/off */
export function setSolidOnShow(enabled: boolean): void {
  state.solidOnShow = enabled;
  if (!enabled) releaseHold();
}

/** Reveal requests from the backend (lib.rs WINDOW_REVEAL) */
export const REVEAL_NONE = 0;
/** First show of the session: only revealed while Agora is transparent */
export const REVEAL_FIRST_SHOW = 1;
/** Asked for (tray: Find Agora, Move Agora to This Screen, a click on the icon) */
export const REVEAL_ASKED = 2;

/** How long the window stays solid with its frame lit, then how long it fades back */
const REVEAL_MS = 1600;
const REVEAL_FADE_MS = 700;
let revealTimer: ReturnType<typeof setTimeout> | undefined;
let revealFadeTimer: ReturnType<typeof setTimeout> | undefined;

/**
 * "Find Agora": make the window solid at once with a pulsing gold frame
 * (`html.agora-reveal`, base.css), then fade back to the Transparency setting
 * (`html.agora-reveal-fade`). A see-through window in an odd spot is otherwise
 * hard to find. Calling it again restarts it.
 */
export function revealWindow(kind: number): void {
  if (kind === REVEAL_NONE) return;
  if (kind === REVEAL_FIRST_SHOW && clampTransparency(state.percent) === 0) return;
  const root = document.documentElement;
  clearTimeout(revealTimer);
  clearTimeout(revealFadeTimer);
  root.classList.remove('agora-reveal-fade');
  root.classList.add('agora-reveal');
  state.revealing = true;
  update();
  revealTimer = setTimeout(() => {
    root.classList.remove('agora-reveal');
    root.classList.add('agora-reveal-fade');
    state.revealing = false;
    update();
    revealFadeTimer = setTimeout(() => root.classList.remove('agora-reveal-fade'), REVEAL_FADE_MS);
  }, REVEAL_MS);
}
