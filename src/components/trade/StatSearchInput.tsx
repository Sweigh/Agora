/**
 * StatSearchInput - the stat search used by Add Stat Filters, the extra stat
 * groups, and changing an added stat (click its text), like the trade site's.
 *
 * Keyboard: ↑ / ↓ move through the results, Enter or Tab picks, Esc clears what was
 * typed (or, with nothing typed, cancels a change). The result list shows only
 * while the field has focus; "No results" only after a search that found none.
 * As on the trade site, the results come in GGG's order under a heading per
 * category (in its colours), with the typed words highlighted where they start
 * a word; a word may also name the category ("fire dam frac"). Every row but
 * an Explicit one carries its category's tag (as the trade site does).
 */

import { For, Show, createMemo, createSignal, onCleanup, onMount } from "solid-js";
import type { JSX } from "solid-js";
import type { FilterSearchResult } from "../../types";
import { categoryBadge } from "../mods/AdditionalModFilters";

/** Lower-case words: letters / digits (an apostrophe inside stays), as the backend's search_words */
const wordsOf = (s: string) => s.toLowerCase().split(/[^\p{L}\p{N}']+/u).map((w) => w.replace(/^'+|'+$/g, "")).filter(Boolean);

/** Every row but an Explicit one shows its category's tag, as on the trade
 *  site: explicit is the usual pick, and a fractured / implicit / rune / … stat
 *  reads exactly like it, so the tag beside it stops the wrong one being picked */
const tagged = (r: FilterSearchResult) => r.category.toLowerCase() !== "explicit";

/** The stat's text with each typed word marked where it starts a word
 *  (the backend matches the same way: search_filter_entries) */
function highlight(text: string, query: string): JSX.Element {
  const words = wordsOf(query);
  if (words.length === 0) return text;
  const parts: JSX.Element[] = [];
  const re = /[\p{L}\p{N}']+/gu;
  let last = 0;
  for (let m = re.exec(text); m; m = re.exec(text)) {
    const w = words.filter((q) => m![0].toLowerCase().startsWith(q)).sort((a, b) => b.length - a.length)[0];
    if (!w) continue;
    if (m.index > last) parts.push(text.slice(last, m.index));
    parts.push(<mark class="stat-filter-search__hit">{text.slice(m.index, m.index + w.length)}</mark>);
    last = m.index + w.length;
  }
  parts.push(text.slice(last));
  return <>{parts}</>;
}

interface Props {
  onSearch: (query: string) => Promise<FilterSearchResult[]>;
  onPick: (r: FilterSearchResult, query: string) => void;
  placeholder: string;
  /** Accessible name of the field */
  label: string;
  /** Text to start with (changing a stat: the words it was found with) */
  initialQuery?: string;
  /** Focus the field when it appears (changing a stat) */
  autoFocus?: boolean;
  /** Leaving the field or Esc with nothing typed (changing a stat: keep the old one) */
  onCancel?: () => void;
  /** Extra class on the wrapper */
  class?: string;
}

export function StatSearchInput(props: Props) {
  const [query, setQuery] = createSignal(props.initialQuery ?? "");
  const [results, setResults] = createSignal<FilterSearchResult[]>([]);
  const [searched, setSearched] = createSignal(false);
  const [focused, setFocused] = createSignal(false);
  const [active, setActive] = createSignal(0);
  let inputEl: HTMLInputElement | undefined;
  let listEl: HTMLDivElement | undefined;
  let seq = 0;
  let timer: ReturnType<typeof setTimeout> | undefined;
  /** Typed in since it got focus (or opened to change a stat): only then does Tab complete */
  let typed = !!props.initialQuery;
  onCleanup(() => clearTimeout(timer));

  const run = (q: string, now = false) => {
    clearTimeout(timer);
    if (!q.trim()) { seq++; setResults([]); setSearched(false); return; }
    const mine = ++seq;
    timer = setTimeout(async () => {
      try {
        const r = await props.onSearch(q);
        if (mine === seq) { setResults(r); setActive(0); setSearched(true); } // ignore out-of-order answers
      } catch {
        if (mine === seq) { setResults([]); setSearched(true); }
      }
    }, now ? 0 : 120);
  };

  onMount(() => {
    if (props.initialQuery) run(props.initialQuery, true);
    if (props.autoFocus) setTimeout(() => { inputEl?.focus(); inputEl?.select(); });
  });

  const clear = () => { setQuery(""); run(""); };

  const pick = (r: FilterSearchResult) => {
    const q = query();
    clear();
    props.onPick(r, q);
  };

  /** Keep the keyboard-selected result in view */
  const moveTo = (i: number) => {
    setActive(i);
    queueMicrotask(() => listEl?.querySelector(`[data-index="${i}"]`)?.scrollIntoView({ block: "nearest" }));
  };

  const open = () => focused() && query().trim().length > 0;

  /** The results by category, in order; each row keeps its index in the flat list (↑ / ↓, Enter) */
  const sections = createMemo(() => {
    const out: { category: string; rows: { r: FilterSearchResult; i: number }[] }[] = [];
    results().forEach((r, i) => {
      const last = out[out.length - 1];
      if (last && last.category === r.category) last.rows.push({ r, i });
      else out.push({ category: r.category, rows: [{ r, i }] });
    });
    return out;
  });

  return (
    <div class={`stat-filter-search${props.class ? ` ${props.class}` : ""}`}>
      <input
        ref={inputEl}
        class="stat-filter-search__input"
        type="text"
        placeholder={props.placeholder}
        aria-label={props.label}
        role="combobox"
        aria-expanded={open() && results().length > 0}
        aria-autocomplete="list"
        value={query()}
        onInput={(e) => { typed = true; setQuery(e.currentTarget.value); run(e.currentTarget.value); }}
        onFocus={() => { if (!props.initialQuery) typed = false; setFocused(true); }}
        onBlur={() => {
          // After a click on a result (mousedown keeps the focus, so this is a real leave)
          setFocused(false);
          props.onCancel?.();
        }}
        onKeyDown={(e) => {
          const n = results().length;
          if (e.key === "ArrowDown" && n) { e.preventDefault(); moveTo((active() + 1) % n); }
          else if (e.key === "ArrowUp" && n) { e.preventDefault(); moveTo((active() - 1 + n) % n); }
          else if (e.key === "Enter" && n && open()) { e.preventDefault(); pick(results()[active()]); }
          // Tab completes: picks the highlighted result, then moves on as usual
          else if (e.key === "Tab" && !e.shiftKey && typed && n && open()) { pick(results()[active()]); }
          else if (e.key === "Escape") {
            e.preventDefault();
            if (query()) clear();
            else props.onCancel?.();
          }
        }}
      />
      <Show when={open() && results().length > 0}>
        <div class="stat-filter-search__results" role="listbox" ref={listEl}>
          {/* One section per category: its heading stays pinned only while its own
              rows scroll past (headings in one flat list all stuck at the top and
              piled up on each other) */}
          <For each={sections()}>
            {(sec) => (
              <div class="stat-filter-search__section" role="group" aria-label={sec.category}>
                <div class="stat-filter-search__group" role="presentation">
                  {/* In its category's colours (the same as its badge everywhere else) */}
                  <span class={`tier-badge ${categoryBadge(sec.category).cssClass}`}>{sec.category}</span>
                </div>
                <For each={sec.rows}>
                  {({ r, i }) => (
                    <div
                      class="stat-filter-search__result-item"
                      classList={{ "stat-filter-search__result-item--active": i === active() }}
                      role="option"
                      aria-selected={i === active()}
                      aria-label={`${r.text} (${r.category})`}
                      data-index={i}
                      // mousedown: picks before the field loses focus
                      onMouseDown={(e) => { e.preventDefault(); pick(r); }}
                      onMouseEnter={() => setActive(i)}
                    >
                      <Show when={tagged(r)}>
                        <span class={`tier-badge ${categoryBadge(r.category).cssClass}`}>{categoryBadge(r.category).text}</span>
                      </Show>
                      <span class="stat-filter-search__result-text">{highlight(r.text, query())}</span>
                    </div>
                  )}
                </For>
              </div>
            )}
          </For>
        </div>
      </Show>
      <Show when={open() && searched() && results().length === 0}>
        <div class="stat-filter-search__results">
          <div class="stat-filter-search__empty">No results</div>
        </div>
      </Show>
    </div>
  );
}
