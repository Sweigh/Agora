/**
 * InfluenceChip - Displays item influence/status markers
 */

import { Show } from "solid-js";
import type { ItemFlag } from "../../types";

interface InfluenceChipProps {
  flag: ItemFlag;
}

export function InfluenceChip(props: InfluenceChipProps) {
  return (
    <>
      <Show when={props.flag.corrupted}>
        <span class="influence-chip influence-chip--corrupted">Corrupted</span>
      </Show>
      <Show when={props.flag.mirrored}>
        <span class="influence-chip influence-chip--mirrored">Mirrored</span>
      </Show>
      <Show when={props.flag.synthesised}>
        <span class="influence-chip influence-chip--synthesised">Synthesised</span>
      </Show>
      <Show when={props.flag.shaper}>
        <span class="influence-chip influence-chip--shaper">Shaper</span>
      </Show>
      <Show when={props.flag.elder}>
        <span class="influence-chip influence-chip--elder">Elder</span>
      </Show>
      <Show when={props.flag.foulborn}>
        <span class="influence-chip influence-chip--foulborn">Foulborn</span>
      </Show>
      <Show when={props.flag.fractured}>
        <span class="influence-chip influence-chip--fractured">Fractured</span>
      </Show>
      <Show when={props.flag.scourged}>
        <span class="influence-chip influence-chip--scourged">Scourged</span>
      </Show>
      <Show when={props.flag.split}>
        <span class="influence-chip influence-chip--split">Split</span>
      </Show>
      <Show when={props.flag.crucible}>
        <span class="influence-chip influence-chip--crucible">Crucible</span>
      </Show>
      <Show when={props.flag.foreseeing}>
        <span class="influence-chip influence-chip--foreseeing">Foreseeing</span>
      </Show>
    </>
  );
}
