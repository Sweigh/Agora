/**
 * App-wide instant tooltips, in the in-game style of InfoTip (dark panel,
 * bronze border). Mounted once. Any element with `data-tip="…"` gets one the
 * moment it's hovered or keyboard-focused; a native `title` waits ~0.5–1 s,
 * which reads as "no tooltip" (user feedback, Dec 2 2026).
 *
 *   <span data-tip="What this badge means">…</span>
 *   <span data-tip={name} data-tip-overflow>…</span>   only when the text is cut off
 *
 * Line breaks in the text are kept. A source badge token ("⟦fractured⟧",
 * "⟦desecrated⟧", "⟦crafted⟧", "⟦mutated⟧") is drawn as that tag, in its
 * colours (a result value's tooltip: where the roll comes from). Use `title` instead (the browser's own,
 * slow tooltip) for:
 * - "click to …" hints on whole rows: an instant pop-up on every row the
 *   mouse crosses is noise;
 * - controls that can be disabled: Chromium sends no mouse events to a
 *   disabled button, so this layer would never see the hover;
 * - <option> elements (native dropdowns).
 * Icon-only buttons still need an aria-label: data-tip is not an accessible name.
 */

import { For, Show, createSignal, createEffect, onCleanup, onMount } from "solid-js";
import { Portal } from "solid-js/web";

const TIP_ID = "agora-tooltip";

/** Badge tokens a tooltip's text may hold, and their labels */
const BADGES: Record<string, string> = {
  fractured: "Fractured",
  desecrated: "Desecrated",
  crafted: "Crafted",
  mutated: "Mutated",
  foulborn: "Foulborn",
};

/** Text split into plain pieces and known badge tokens */
function tipPieces(text: string): { badge?: string; text: string }[] {
  const out: { badge?: string; text: string }[] = [];
  const re = /⟦([a-z-]+)⟧/g;
  let last = 0;
  for (let m = re.exec(text); m; m = re.exec(text)) {
    if (!(m[1] in BADGES)) continue;
    if (m.index > last) out.push({ text: text.slice(last, m.index) });
    out.push({ badge: m[1], text: BADGES[m[1]] });
    last = m.index + m[0].length;
  }
  if (last < text.length) out.push({ text: text.slice(last) });
  return out;
}

interface TipState {
  el: HTMLElement;
  text: string;
}

export function TooltipLayer() {
  const [tip, setTip] = createSignal<TipState | null>(null);
  let popRef: HTMLDivElement | undefined;

  /** The closest element with a tooltip to show (null: none, or an overflow
   *  tip whose text isn't cut off) */
  const tipTarget = (node: EventTarget | null): HTMLElement | null => {
    const el = node instanceof Element ? (node.closest("[data-tip]") as HTMLElement | null) : null;
    if (!el) return null;
    const text = el.getAttribute("data-tip");
    if (!text || !text.trim()) return null;
    if (el.hasAttribute("data-tip-overflow") && el.scrollWidth <= el.clientWidth && el.scrollHeight <= el.clientHeight) return null;
    return el;
  };

  const show = (el: HTMLElement) => {
    const cur = tip();
    if (cur && cur.el === el) return;
    cur?.el.removeAttribute("aria-describedby");
    el.setAttribute("aria-describedby", TIP_ID);
    setTip({ el, text: el.getAttribute("data-tip") ?? "" });
  };
  const hide = () => {
    tip()?.el.removeAttribute("aria-describedby");
    setTip(null);
  };

  onMount(() => {
    const onOver = (e: PointerEvent) => {
      const el = tipTarget(e.target);
      if (el) show(el);
      else if (tip()) hide();
    };
    const onOut = (e: PointerEvent) => {
      const cur = tip();
      if (!cur) return;
      const to = e.relatedTarget;
      if (!(to instanceof Node) || !cur.el.contains(to)) {
        // Moving onto another tip target is handled by pointerover
        if (!tipTarget(to)) hide();
      }
    };
    const onFocusIn = (e: FocusEvent) => {
      const el = tipTarget(e.target);
      // Keyboard focus only: a mouse click focuses buttons too
      if (el && (e.target as Element).matches?.(":focus-visible")) show(el);
    };
    const onFocusOut = () => { if (tip()) hide(); };
    const onKey = (e: KeyboardEvent) => { if (e.key === "Escape" && tip()) hide(); };
    const onScroll = () => { if (tip()) hide(); };
    const onDown = () => { if (tip()) hide(); };

    document.addEventListener("pointerover", onOver);
    document.addEventListener("pointerout", onOut);
    document.addEventListener("focusin", onFocusIn);
    document.addEventListener("focusout", onFocusOut);
    document.addEventListener("keydown", onKey, true);
    document.addEventListener("pointerdown", onDown, true);
    window.addEventListener("scroll", onScroll, true);
    window.addEventListener("blur", onScroll);
    onCleanup(() => {
      document.removeEventListener("pointerover", onOver);
      document.removeEventListener("pointerout", onOut);
      document.removeEventListener("focusin", onFocusIn);
      document.removeEventListener("focusout", onFocusOut);
      document.removeEventListener("keydown", onKey, true);
      document.removeEventListener("pointerdown", onDown, true);
      window.removeEventListener("scroll", onScroll, true);
      window.removeEventListener("blur", onScroll);
    });
  });

  // While shown: follow text changes on the element; hide if it leaves the page
  createEffect(() => {
    const cur = tip();
    if (!cur) return;
    const obs = new MutationObserver(() => {
      const text = cur.el.getAttribute("data-tip");
      if (!text) hide();
      else if (text !== tip()?.text) setTip({ el: cur.el, text });
    });
    obs.observe(cur.el, { attributes: true, attributeFilter: ["data-tip"] });
    const timer = window.setInterval(() => { if (!cur.el.isConnected) hide(); }, 250);
    onCleanup(() => { obs.disconnect(); window.clearInterval(timer); });
  });

  // Below the element (flipped above near the bottom), kept inside the window
  createEffect(() => {
    const cur = tip();
    if (!cur || !popRef) return;
    const r = cur.el.getBoundingClientRect();
    const el = popRef;
    el.style.visibility = "hidden";
    el.style.left = "0px";
    el.style.top = "0px";
    const gap = 6;
    const w = el.offsetWidth;
    const h = el.offsetHeight;
    // Small targets: start just left of them; wide ones: at their left edge
    let left = r.width < 40 ? r.left + r.width / 2 - 16 : r.left;
    left = Math.max(6, Math.min(left, window.innerWidth - w - 6));
    let top = r.bottom + gap;
    if (top + h > window.innerHeight - 6) top = Math.max(6, r.top - gap - h);
    el.style.left = `${left}px`;
    el.style.top = `${top}px`;
    el.style.visibility = "visible";
  });

  return (
    <Show when={tip()}>
      {(t) => (
        <Portal>
          <div class="info-tip__pop info-tip__pop--plain" id={TIP_ID} role="tooltip" ref={popRef}>
            <For each={tipPieces(t().text)}>
              {(p) => (p.badge ? <span class={`tip-badge tip-badge--${p.badge}`}>{p.text}</span> : p.text)}
            </For>
          </div>
        </Portal>
      )}
    </Show>
  );
}
