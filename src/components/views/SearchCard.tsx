/**
 * SearchCard - what a saved search looks for, laid out like an in-game item
 * tooltip: the item (a unique's name, the base type or category) in its
 * rarity's colour, the item filters, then the stat filters in the game's mod
 * colour with their ranges (extra groups under their own heading: Not, Count
 * ≥ 2, …), and the listing type. Shown from the ⓘ beside a saved search.
 */

import { For, Show } from "solid-js";
import { formatRange, queryItem, queryStatusLabel, rarityLabel, summarizeQuery } from "../../utils/querySummary";
import type { QueryStat } from "../../utils/querySummary";

interface Props {
  query: Record<string, unknown>;
  isPoe2: boolean;
  /** A stat id's trade-site text (get_stat_texts); the id shows until loaded */
  textOf: (id: string) => string | undefined;
}

/** Ranges in words the game's font can show (Fontin has a blank "≥" / "≤"):
 *  "≥ 60" → "60+", "≤ 10" → "up to 10"; "60–80" and "= 5" stay. */
const gameRange = (text: string) =>
  text.replace(/≥ ?(-?[\d.]+)/g, "$1+").replace(/≤ ?(-?[\d.]+)/g, "up to $1");

/** Consecutive stats of one group, with that group's heading ("" = the main list) */
function byGroup(stats: QueryStat[]): { group: string; stats: QueryStat[] }[] {
  const out: { group: string; stats: QueryStat[] }[] = [];
  for (const st of stats) {
    const last = out[out.length - 1];
    if (last && last.group === st.group) last.stats.push(st);
    else out.push({ group: st.group, stats: [st] });
  }
  return out;
}

export function SearchCard(props: Props) {
  const item = () => queryItem(props.query, props.isPoe2);
  const summary = () => summarizeQuery(props.query, props.isPoe2);
  /** The header's colour: the rarity searched for; a named item is a unique */
  const rarity = () => {
    const r = item().rarity ?? (item().name ? "unique" : "normal");
    return ["unique", "rare", "magic", "normal"].includes(r) ? r : "normal";
  };
  const status = () => queryStatusLabel(props.query);

  return (
    <div class="search-card">
      <div class={`search-card__head search-card__head--${rarity()}`}>
        <Show when={item().name}><div class="search-card__name">{item().name}</div></Show>
        <div class="search-card__base">{item().base ?? "Any item"}</div>
        <Show when={item().rarity && item().rarity !== "unique"}>
          <div class="search-card__rarity">{rarityLabel(item().rarity!)}</div>
        </Show>
      </div>

      <Show when={summary().others.length > 0}>
        <div class="search-card__block search-card__props">
          <For each={summary().others}>{(o) => <div>{gameRange(o)}</div>}</For>
        </div>
      </Show>

      <div class="search-card__block">
        <Show when={summary().stats.length > 0} fallback={<div class="search-card__none">No stat filters</div>}>
          <For each={byGroup(summary().stats)}>
            {(g) => (
              <>
                <Show when={g.group}><div class="search-card__group">{gameRange(g.group)}</div></Show>
                <For each={g.stats}>
                  {(st) => (
                    <div class="search-card__mod">
                      {props.textOf(st.id) ?? st.id}
                      <Show when={formatRange(st.min, st.max)}>
                        <span class="search-card__range"> ({gameRange(formatRange(st.min, st.max))})</span>
                      </Show>
                    </div>
                  )}
                </For>
              </>
            )}
          </For>
        </Show>
      </div>

      <Show when={status()}>
        <div class="search-card__block search-card__status">{status()}</div>
      </Show>
    </div>
  );
}
