/**
 * TradeInfluenceChips - Renders influence/status chips and tier count badges from TradeResultItem.
 * Ordered rarest to most common: Mirrored > Synthesised > Fractured > Influences > Corrupted.
 * Tier badges use the same .tier-number-badge styling as the Filters tab.
 */

import { Show } from "solid-js";
import type { TradeResultItem } from "../../types";

interface TradeInfluenceChipsProps {
  item: TradeResultItem;
}

export function TradeInfluenceChips(props: TradeInfluenceChipsProps) {
  return (
    <span class="trade-influence-chips">
      <Show when={props.item.mirrored}>
        <span class="influence-chip influence-chip--mirrored">Mirrored</span>
      </Show>
      <Show when={props.item.synthesised}>
        <span class="influence-chip influence-chip--synthesised">Synthesised</span>
      </Show>
      <Show when={props.item.fractured_mods && props.item.fractured_mods.length > 0}>
        <span class="influence-chip influence-chip--fractured">Fractured</span>
      </Show>
      <Show when={props.item.influences?.shaper}>
        <span class="influence-chip influence-chip--shaper">Shaper</span>
      </Show>
      <Show when={props.item.influences?.elder}>
        <span class="influence-chip influence-chip--elder">Elder</span>
      </Show>
      <Show when={props.item.influences?.crusader}>
        <span class="influence-chip influence-chip--crusader">Crusader</span>
      </Show>
      <Show when={props.item.influences?.hunter}>
        <span class="influence-chip influence-chip--hunter">Hunter</span>
      </Show>
      <Show when={props.item.influences?.redeemer}>
        <span class="influence-chip influence-chip--redeemer">Redeemer</span>
      </Show>
      <Show when={props.item.influences?.warlord}>
        <span class="influence-chip influence-chip--warlord">Warlord</span>
      </Show>
      <Show when={(props.item.desecrated_mods?.length ?? 0) > 0 || props.item.explicit_mod_domains?.includes('desecrated')}>
        <span class="influence-chip influence-chip--desecrated" title="Has desecrated mods">Desecrated</span>
      </Show>
      <Show when={props.item.corrupted}>
        <span class="influence-chip influence-chip--corrupted">Corrupted</span>
      </Show>
    </span>
  );
}
