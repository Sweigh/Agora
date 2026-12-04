/**
 * Building blocks for guide steps (src/guides/*): keys, choices, the outline of
 * a guide's chapters, a checklist of what the user achieved. Styles in
 * styles/guides.css. Kept here so every guide looks and behaves the same.
 */

import { For, Show, createSignal, onCleanup, onMount, type JSX } from "solid-js";
import { activeGuide, applicableChapters, setGuideSpotlight } from "../../utils/guides";

/** A key as it's shown in the text */
export function Key(props: { children: string }) {
  return <kbd class="guide-kbd">{props.children}</kbd>;
}

export interface ChoiceOption<T> {
  value: T;
  label: string;
  /** A second line under the label */
  detail?: string;
}

/**
 * A set of buttons, one of them chosen (the setting takes effect at once).
 * `onPreview` is called while an option is pointed at or focused (null when
 * it isn't any more), for choices the user should see before picking
 * (transparency).
 */
export function Choice<T>(props: {
  label: string;
  options: ChoiceOption<T>[];
  value: T;
  onChange: (value: T) => void;
  onPreview?: (value: T | null) => void;
  /** Lay the options out in a column (long labels with details) */
  stacked?: boolean;
  /** Even columns (many options of different lengths, e.g. leagues) */
  grid?: boolean;
}) {
  return (
    <div
      class="guide-choice"
      classList={{ "guide-choice--stacked": props.stacked, "guide-choice--grid": props.grid }}
      role="group"
      aria-label={props.label}
      onMouseLeave={() => props.onPreview?.(null)}
    >
      <For each={props.options}>
        {(o) => (
          <button
            type="button"
            class="guide-choice__btn"
            classList={{ "guide-choice__btn--on": props.value === o.value }}
            aria-pressed={props.value === o.value}
            onClick={() => props.onChange(o.value)}
            onMouseEnter={() => props.onPreview?.(o.value)}
            onFocus={() => props.onPreview?.(o.value)}
            onBlur={() => props.onPreview?.(null)}
          >
            <span class="guide-choice__label">
              <Show when={props.value === o.value}>
                <CheckIcon class="guide-choice__check" />
              </Show>
              {o.label}
            </span>
            <Show when={o.detail}>
              <span class="guide-choice__detail">{o.detail}</span>
            </Show>
          </button>
        )}
      </For>
    </div>
  );
}

/** The running guide's chapters as a numbered outline (welcome steps) */
export function GuideOutline() {
  const chapters = () => {
    const g = activeGuide()?.guide;
    return g ? applicableChapters(g) : [];
  };
  return (
    <ol class="guide-outline">
      <For each={chapters()}>
        {(c, i) => (
          <li class="guide-outline__item">
            <span class="guide-outline__num" aria-hidden="true">{i() + 1}</span>
            <span>
              <span class="guide-outline__title">{c.title}</span>
              <Show when={c.summary}>
                <span class="guide-outline__summary">{c.summary}</span>
              </Show>
            </span>
          </li>
        )}
      </For>
    </ol>
  );
}

export interface GuidePoint {
  /** `data-guide` id of the element this line is about */
  anchor: string;
  title: string;
  text: JSX.Element;
}

/** The element is on screen (a 0×0 one is in a hidden view or tab) */
function onScreen(id: string): boolean {
  for (const el of document.querySelectorAll<HTMLElement>(`[data-guide="${CSS.escape(id)}"]`)) {
    const r = el.getBoundingClientRect();
    if (r.width > 0 || r.height > 0) return true;
  }
  return false;
}

/** The demonstration starts once the box has glided into place */
const DEMO_START_MS = 900;
/** How long the demonstration lights each part */
const DEMO_EACH_MS = 1500;

/**
 * Lines about parts of the screen: hovering, focusing or clicking one moves
 * the frame onto that part, so the user connects the words with what they see
 * (Around Agora: the nav items; the listings: columns, Purchase, the star).
 *
 * Made obvious (Dec 4 2026, user: "it's not clear to hover over these"): the
 * hint comes first and says what to do, each line has a locate icon and a
 * hover state, the lit line is marked, a click keeps it lit, and when the step
 * opens the frame visits each part once by itself (stops at the user's first
 * hover, focus or click).
 */
export function GuidePoints(props: { points: GuidePoint[]; hint?: string }) {
  const [lit, setLit] = createSignal<string | null>(null);
  /** Clicked: stays lit when the pointer leaves */
  const [pinned, setPinned] = createSignal<string | null>(null);
  let demoTimer: ReturnType<typeof setTimeout> | undefined;
  let demoDone = false;

  const show = (id: string | null) => {
    setLit(id);
    setGuideSpotlight(id);
  };
  /** The user took over: no more demonstration */
  const takeOver = () => {
    if (demoDone) return;
    demoDone = true;
    clearTimeout(demoTimer);
  };

  const demo = (i: number) => {
    if (demoDone) return;
    const next = props.points.slice(i).findIndex((p) => onScreen(p.anchor));
    if (next < 0) {
      demoDone = true;
      show(null);
      return;
    }
    const at = i + next;
    show(props.points[at].anchor);
    demoTimer = setTimeout(() => demo(at + 1), DEMO_EACH_MS);
  };
  onMount(() => {
    demoTimer = setTimeout(() => demo(0), DEMO_START_MS);
  });
  onCleanup(() => {
    clearTimeout(demoTimer);
    setGuideSpotlight(null);
  });

  return (
    <>
      <p class="guide-points__hint">
        <svg class="guide-points__hint-icon" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true">
          <path stroke-linejoin="round" d="M3 2l9 5-4 1.2L6.6 13z" />
        </svg>
        {props.hint ?? "Hover over a line, or click it, to light up that part of the screen."}
      </p>
      <ul class="guide-points" onMouseLeave={() => { if (demoDone) show(pinned()); }}>
        <For each={props.points}>
          {(p) => (
            <li>
              <button
                type="button"
                class="guide-point"
                classList={{ "guide-point--on": lit() === p.anchor }}
                aria-pressed={pinned() === p.anchor}
                onMouseEnter={() => { takeOver(); show(p.anchor); }}
                onFocus={() => { takeOver(); show(p.anchor); }}
                onBlur={() => show(pinned())}
                onClick={() => {
                  takeOver();
                  const next = pinned() === p.anchor ? null : p.anchor;
                  setPinned(next);
                  show(next ?? p.anchor);
                }}
              >
                <span class="guide-point__body">
                  <span class="guide-point__title">{p.title}</span>
                  <span class="guide-point__text">{p.text}</span>
                </span>
                <svg class="guide-point__locate" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" aria-hidden="true">
                  <circle cx="8" cy="8" r="4.5" />
                  <path stroke-linecap="round" d="M8 1v3M8 12v3M1 8h3M12 8h3" />
                </svg>
              </button>
            </li>
          )}
        </For>
      </ul>
    </>
  );
}

export interface ChecklistEntry {
  done: boolean;
  label: JSX.Element;
  /** Under the label: a detail, or what to do when it isn't done yet */
  detail?: JSX.Element;
}

/** What the user did: done entries get a check, open ones a ring and a hint */
export function Checklist(props: { entries: ChecklistEntry[] }) {
  return (
    <ul class="guide-checklist">
      <For each={props.entries}>
        {(e, i) => (
          <li
            class="guide-checklist__item"
            classList={{ "guide-checklist__item--open": !e.done }}
            style={{ "--i": i() }}
          >
            <span class="guide-checklist__mark" aria-hidden="true">
              <Show when={e.done} fallback={<span class="guide-checklist__ring" />}>
                <CheckIcon />
              </Show>
            </span>
            <span class="guide-checklist__text">
              <span class="sr-only">{e.done ? "Done: " : "Not yet: "}</span>
              {e.label}
              <Show when={e.detail}>
                <span class="guide-checklist__detail">{e.detail}</span>
              </Show>
            </span>
          </li>
        )}
      </For>
    </ul>
  );
}

export function CheckIcon(props: { class?: string }) {
  return (
    <svg class={props.class} viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="2.2" aria-hidden="true">
      <path stroke-linecap="round" stroke-linejoin="round" d="M3.5 8.5l3 3 6-7" />
    </svg>
  );
}
