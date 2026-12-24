/**
 * Cloudflare's browser check for searches (backend: services/search_view.rs),
 * over whatever the user is doing. The check itself is a NATIVE view that the
 * backend lays over `area` once Cloudflare's page has loaded, and takes away
 * when it's passed: the text underneath shows before and after.
 */

import { onCleanup, onMount } from "solid-js";
import { Portal } from "solid-js/web";
import { invoke } from "@tauri-apps/api/core";

export function SearchCheckDialog(props: { onClose: () => void }) {
  let area!: HTMLDivElement;
  let closeBtn!: HTMLButtonElement;

  const place = () => {
    const r = area.getBoundingClientRect();
    invoke("show_search_check", { x: r.left, y: r.top, width: r.width, height: r.height })
      .catch((e) => console.error("Search check:", e));
  };
  const onKey = (e: KeyboardEvent) => {
    if (e.key !== "Escape") return;
    e.stopPropagation(); // closes the dialog, not Agora
    props.onClose();
  };

  onMount(() => {
    const before = document.activeElement as HTMLElement | null;
    const resized = new ResizeObserver(place); // also runs once at the start
    resized.observe(area);
    window.addEventListener("resize", place); // centred: it moves without changing size
    document.addEventListener("keydown", onKey, true);
    closeBtn.focus();
    onCleanup(() => {
      resized.disconnect();
      window.removeEventListener("resize", place);
      document.removeEventListener("keydown", onKey, true);
      invoke("hide_search_check").catch(() => {});
      before?.focus?.();
    });
  });

  return (
    <Portal>
      <div class="market-modal__backdrop">
        <div class="market-modal search-check" role="dialog" aria-modal="true" aria-labelledby="search-check-title" aria-describedby="search-check-text">
          <h2 class="market-modal__title" id="search-check-title">Cloudflare's browser check</h2>
          <p class="search-check__text" id="search-check-text">
            Passing it lets Agora search up to GGG's posted limits. This closes by itself once you're through.
          </p>
          <div class="search-check__area" ref={area}>
            <div class="trade-results__spinner" aria-hidden="true" />
            <span role="status">Waiting for Cloudflare…</span>
          </div>
          <div class="market-modal__actions search-check__actions">
            <button ref={closeBtn} class="market-btn" onClick={props.onClose}>Not now</button>
          </div>
        </div>
      </div>
    </Portal>
  );
}
