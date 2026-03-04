/**
 * TradeInfluenceChips - Renders influence/status chips from TradeResultItem fields.
 * Adapter for trade results since the existing InfluenceChip expects ItemFlag.
 */

import { Show } from "solid-js";
import type { TradeResultItem } from "../../types";

interface TradeInfluenceChipsProps {
  item: TradeResultItem;
}

export function TradeInfluenceChips(props: TradeInfluenceChipsProps) {
  return (
    <span class="trade-influence-chips">
      <Show when={props.item.corrupted}>
        <span class="influence-chip influence-chip--corrupted">Corrupted</span>
      </Show>
      <Show when={props.item.mirrored}>
        <span class="influence-chip influence-chip--mirrored">Mirrored</span>
      </Show>
      <Show when={props.item.synthesised}>
        <span class="influence-chip influence-chip--synthesised">Synthesised</span>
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
    </span>
  );
}
