/**
 * Building blocks for guide steps (src/guides/*): keys, choices, the outline of
 * a guide's chapters, a checklist of what the user achieved. Styles in
 * styles/guides.css. Kept here so every guide looks and behaves the same.
 */

import { For, Show, onCleanup, type JSX } from "solid-js";
import { activeGuide, setGuideSpotlight } from "../../utils/guides";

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
  const chapters = () => activeGuide()?.guide.chapters ?? [];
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

/**
 * Lines about parts of the screen: pointing at one (or focusing it) moves the
 * frame onto that part, so the user connects the words with what they see
 * (Around Agora: the nav items; the listings: columns, Purchase, the star).
 */
export function GuidePoints(props: { points: GuidePoint[]; hint?: string }) {
  onCleanup(() => setGuideSpotlight(null));
  const point = (id: string | null) => setGuideSpotlight(id);
  return (
    <>
      <ul class="guide-around" onMouseLeave={() => point(null)}>
        <For each={props.points}>
          {(p) => (
            <li
              class="guide-around__item"
              tabindex="0"
              onMouseEnter={() => point(p.anchor)}
              onFocus={() => point(p.anchor)}
              onBlur={() => point(null)}
            >
              <span class="guide-around__title">{p.title}</span>
              <span class="guide-around__text">{p.text}</span>
            </li>
          )}
        </For>
      </ul>
      <p class="guide-muted">{props.hint ?? "Point at one to see it."}</p>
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
