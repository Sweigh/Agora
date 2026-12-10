/**
 * A small "i" in a circle that shows details instantly on hover / focus, in
 * the app's tooltip style (the Currency view's item tooltip: dark panel,
 * bronze border). Used where a native `title` was too slow to notice (the
 * browser waits ~0.5–1 s) and too plain for structured detail.
 *
 * The icon is drawn as SVG, so the glyph sits exactly in the circle at any
 * text scale (a text "?" inside a CSS circle sat off-centre with the PoE font).
 */

import { Show, For, createSignal, createEffect, onCleanup, createUniqueId } from "solid-js";
import type { JSX } from "solid-js";
import { Portal } from "solid-js/web";

export interface InfoSection {
  /** Omit when the text the icon sits next to already says it (e.g. a setting's name) */
  title?: string;
  text?: string;
  /** Listed under the title (e.g. other mods' text) */
  items?: string[];
  /** A warning (red title) */
  warn?: boolean;
}

interface InfoTipProps {
  sections?: InfoSection[];
  /** Custom content instead of sections (rendered only while open) */
  children?: JSX.Element;
  /** Extra class on the popup (e.g. an item-tooltip look) */
  popClass?: string;
  /** Called when it opens (e.g. to load what the content shows) */
  onOpen?: () => void;
  /** Accessible name of the icon (default "Details") */
  label?: string;
  /** Red icon: one of the sections is a warning */
  warn?: boolean;
}

export function InfoTip(props: InfoTipProps) {
  const id = createUniqueId();
  const [anchor, setAnchor] = createSignal<DOMRect | null>(null);
  let iconRef: HTMLButtonElement | undefined;
  let tipRef: HTMLDivElement | undefined;

  const open = () => {
    if (!iconRef) return;
    setAnchor(iconRef.getBoundingClientRect());
    props.onOpen?.();
  };
  const close = () => setAnchor(null);

  // Below the icon, starting at its left edge; flipped above near the bottom
  // of the window and shifted left near its right edge
  createEffect(() => {
    const r = anchor();
    if (!r || !tipRef) return;
    const el = tipRef;
    const gap = 6;
    const w = el.offsetWidth;
    const h = el.offsetHeight;
    let left = Math.min(r.left - 8, window.innerWidth - w - 6);
    left = Math.max(6, left);
    let top = r.bottom + gap;
    if (top + h > window.innerHeight - 6) top = Math.max(6, r.top - gap - h);
    el.style.left = `${left}px`;
    el.style.top = `${top}px`;
    el.style.visibility = "visible";
  });

  // Scrolling moves the icon away from the tooltip
  createEffect(() => {
    if (!anchor()) return;
    const onScroll = () => close();
    window.addEventListener("scroll", onScroll, true);
    onCleanup(() => window.removeEventListener("scroll", onScroll, true));
  });

  const stop = (e: Event) => e.stopPropagation();

  return (
    <>
      <button
        type="button"
        class="info-tip"
        classList={{ "info-tip--warn": props.warn, "info-tip--open": !!anchor() }}
        ref={iconRef}
        aria-label={props.label ?? "Details"}
        aria-describedby={anchor() ? id : undefined}
        // An empty title hides the row's own native hint while over the icon
        // (otherwise both tooltips would show)
        title=""
        onMouseEnter={open}
        onMouseLeave={close}
        onFocus={open}
        onBlur={close}
        // Reading the details must not toggle the row the icon sits in
        onClick={(e) => { stop(e); if (anchor()) close(); else open(); }}
        onKeyDown={(e) => {
          stop(e);
          if (e.key === "Escape") close();
        }}
      >
        <svg viewBox="0 0 16 16" aria-hidden="true">
          <circle cx="8" cy="8" r="7" fill="none" stroke="currentColor" stroke-width="1.3" />
          <circle cx="8" cy="4.9" r="1.05" fill="currentColor" />
          <line x1="8" y1="7.4" x2="8" y2="11.6" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" />
        </svg>
      </button>
      <Show when={anchor()}>
        <Portal>
          <div class={`info-tip__pop${props.popClass ? ` ${props.popClass}` : ""}`} id={id} role="tooltip" ref={tipRef}>
            {props.children}
            <For each={props.sections ?? []}>
              {(s) => (
                <div class="info-tip__section">
                  <Show when={s.title}>
                    <div class="info-tip__title" classList={{ "info-tip__title--warn": s.warn }}>{s.title}</div>
                  </Show>
                  <Show when={s.items && s.items.length > 0}>
                    <ul class="info-tip__items">
                      <For each={s.items}>{(it) => <li>{it}</li>}</For>
                    </ul>
                  </Show>
                  <Show when={s.text}>
                    <div class="info-tip__text">{s.text}</div>
                  </Show>
                </div>
              )}
            </For>
          </div>
        </Portal>
      </Show>
    </>
  );
}
