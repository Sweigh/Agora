/**
 * Parts several guides use: game names, the "check an item (or use the
 * example)" step body, and the "Where next" cards at the end of a guide.
 */

import { For, Show } from "solid-js";
import { finishGuide, hasGuide, hotkeyText, startGuide, type GuideHost } from "../utils/guides";
import { Key } from "../components/guide/GuideParts";
import type { ViewType } from "../types";

export const gameName = (h: GuideHost) => (h.isPoe2() ? "Path of Exile 2" : "Path of Exile 1");
export const plural = (n: number, one: string, many = `${one}s`) => `${n.toLocaleString()} ${n === 1 ? one : many}`;

/** Price check a piece of gear in the game, or load the example item */
export function FirstCheck(props: { host: GuideHost; lead?: string }) {
  const h = props.host;
  return (
    <>
      <p>
        {props.lead ?? "In the game, hover over a piece of gear and press"} <Key>{hotkeyText("run", "Ctrl+Shift+D")}</Key>.
        Agora reads the item and opens here with its search filters (
        <Key>{hotkeyText("quickcheck", "Ctrl+D")}</Key> searches at once instead).
      </p>
      <Show when={h.itemKind() === "currency"}>
        <p class="guide-note">
          That was currency: its price is in the Currency view. For this guide, check a piece of gear, or use the
          example item.
        </p>
      </Show>
      <Show when={h.itemKind() === "map"}>
        <p class="guide-note">
          That was a map check. For this guide, check a piece of gear with {hotkeyText("run", "Ctrl+Shift+D")}, or use the
          example item.
        </p>
      </Show>
      <p class="guide-muted">
        Agora may hide when you click into the game. Your price check brings it back.
      </p>
      <div class="guide-actions">
        <span class="guide-muted">Game not open?</span>
        <button type="button" class="settings-btn" onClick={() => void h.loadExampleItem()}>
          Use an example item
        </button>
      </div>
    </>
  );
}

/** The guides offered at the end of another (each starts its guide; the view
 *  opens instead while a guide doesn't exist) */
const NEXT: {
  guide: string;
  view: ViewType;
  icon: string;
  title: (h: GuideHost) => string;
  text: (h: GuideHost) => string;
  /** When it matters, for features a new player won't need yet */
  tag?: string;
  /** Path of Exile 1 only (the stash) */
  poe1Only?: boolean;
}[] = [
  {
    guide: "trading",
    view: "trade",
    icon: "⚡",
    title: () => "Trading",
    text: () => "Every filter, comparing listings, saving searches and live searches.",
  },
  {
    guide: "currency",
    view: "currency",
    icon: "💰",
    title: () => "Currency & market",
    text: () => "Prices, charts, alerts and your portfolio.",
  },
  {
    guide: "maps",
    view: "mods",
    icon: "🗺️",
    title: (h) => (h.isPoe2() ? "Waystones & tablets" : "Maps"),
    text: (h) =>
      `Once you reach the endgame's ${h.isPoe2() ? "waystones" : "maps"}: mark the mods you don't want, and copy a stash search that hides them.`,
    tag: "Endgame",
  },
  {
    guide: "stash",
    view: "stash",
    icon: "🧰",
    title: () => "Your stash",
    text: () => "Read your stash tabs and see which rares are worth selling.",
    poe1Only: true,
  },
];

/** "Where next" cards: the other guides (not `current`), finished ones last */
export function WhereNext(props: { host: GuideHost; current: string; progress?: Record<string, { completed: boolean }> }) {
  const h = props.host;
  const cards = () =>
    NEXT.filter((n) => n.guide !== props.current && !(n.poe1Only && h.isPoe2()))
      .slice()
      .sort((a, b) => Number(!!props.progress?.[a.guide]?.completed) - Number(!!props.progress?.[b.guide]?.completed));
  const go = (n: (typeof NEXT)[number]) => {
    finishGuide();
    if (hasGuide(n.guide)) void startGuide(n.guide, { restart: true });
    else h.openView(n.view);
  };
  return (
    <>
      <p class="guide-label">Where next</p>
      <div class="guide-next">
        <For each={cards()}>
          {(n) => (
            <button type="button" class="guide-next__card" onClick={() => go(n)}>
              <span class="guide-next__icon" aria-hidden="true">{n.icon}</span>
              <span class="guide-next__body">
                <span class="guide-next__head">
                  <span class="guide-next__title">
                    {n.title(h)}
                    <Show when={n.tag}>
                      <span class="guide-next__tag">{n.tag}</span>
                    </Show>
                  </span>
                  <span class="guide-next__go">
                    {!hasGuide(n.guide) ? "Take a look →" : props.progress?.[n.guide]?.completed ? "Run again →" : "Start the guide →"}
                  </span>
                </span>
                <span class="guide-next__text">{n.text(h)}</span>
              </span>
            </button>
          )}
        </For>
      </div>
    </>
  );
}
