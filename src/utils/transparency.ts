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
 * Not affected: the Trade Site tab, a native webview drawn above the page
 * (CSS can't reach it).
 */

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
};

/** Opacity for a given state (pure, for tests) */
export function effectiveOpacity(s: typeof state): number {
  const solid = s.solidOnHover && s.pointerInside && !s.previewing;
  return solid ? 1 : 1 - clampTransparency(s.percent) / 100;
}

function update(): void {
  document.documentElement.style.setProperty('--ui-opacity', String(effectiveOpacity(state)));
}

/** Apply a transparency percentage (0 = solid) to the page */
export function applyTransparency(percent: number): void {
  state.percent = clampTransparency(percent);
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
