/**
 * ItemArt - the item's picture with its sockets drawn over it, like the
 * trade site and the game (user's request, Dec 5 2026). GGG's art is the bare
 * base (its image address only encodes the base, size and realm), so the
 * sockets come from the listing (`socket_slots`) and are drawn here:
 * - PoE1: on the item's cells in the game's order (left to right, then right
 *   to left on the next row: a snake), coloured R / G / B / W (A abyss, DV
 *   delve), a link bar between linked sockets (same group), the gem's art in
 *   a filled socket;
 * - PoE2: a centred row of rune / gem / jewel sockets with the rune, soul
 *   core or talisman art in a filled one.
 * Each socket's tooltip names what's in it and its effect. Sizes follow the
 * game (47 px a cell) unless the item is tall (capped at 88 px).
 */

import { For, Show } from "solid-js";
import type { SocketSlot, TradeResultItem } from "../../types";

/** A socket's place on the grid (PoE1): row by row, every other row reversed */
function snakeCell(i: number, w: number): { col: number; row: number } {
  const row = Math.floor(i / w);
  const pos = i % w;
  return { row, col: row % 2 === 0 ? pos : w - 1 - pos };
}

const COLOUR_NAMES: Record<string, string> = {
  R: "Red", G: "Green", B: "Blue", W: "White", A: "Abyssal", DV: "Delve",
};

function socketTip(s: SocketSlot, isPoe2: boolean | undefined): string {
  if (s.filled) return [s.filled.name, ...(s.filled.lines ?? [])].join("\n");
  if (isPoe2) return `Empty ${s.kind === "gem" ? "gem" : s.kind === "jewel" ? "jewel" : "rune"} socket`;
  return `Empty ${COLOUR_NAMES[s.colour ?? ""] ?? ""} socket`.replace("  ", " ");
}

export function ItemArt(props: { item: TradeResultItem; maxHeight?: number }) {
  const w = () => Math.max(1, props.item.w ?? 1);
  const h = () => Math.max(1, props.item.h ?? 1);
  /** px per cell at 100% text (the game's 47, smaller for tall items: the
   *  picture is never taller than `maxHeight`, 88 px by default, about the
   *  item panel's stats; a 1x4 staff at 150 px left empty space beside it,
   *  user, Dec 5 2026) */
  const cell = () => Math.min(47, Math.floor((props.maxHeight ?? 88) / h()));
  const slots = () => props.item.socket_slots ?? [];
  const poe1 = () => props.item.is_poe2 === false && slots().some((s) => s.colour);
  /** What's socketed, for screen readers (the sockets' tooltips are hover-only) */
  const filledNames = () => slots().filter((s) => s.filled).map((s) => s.filled!.name).join(", ");

  // PoE1: the sockets' block (cells used) centred on the item
  const layout = () => {
    const n = slots().length;
    const cols = Math.min(n, w());
    const rows = Math.ceil(n / w());
    const offX = (w() - cols) / 2;
    const offY = (h() - rows) / 2;
    return slots().map((s, i) => {
      const c = snakeCell(i, w());
      // fewer sockets than cells in a row (one on a 2-wide item): centred
      return { s, x: c.col + offX + 0.5, y: c.row + offY + 0.5 };
    });
  };
  /** Link bars between consecutive sockets of one group */
  const links = () => {
    const l = layout();
    const out: { x1: number; y1: number; x2: number; y2: number }[] = [];
    for (let i = 1; i < l.length; i++) {
      if (l[i].s.group === l[i - 1].s.group) out.push({ x1: l[i - 1].x, y1: l[i - 1].y, x2: l[i].x, y2: l[i].y });
    }
    return out;
  };

  return (
    <div
      class="item-art"
      classList={{ "item-art--poe1": poe1() }}
      style={{ "--art-w": String(w()), "--art-h": String(h()), "--art-cell": `${cell()}px` }}
      role="img"
      aria-label={`${props.item.name || props.item.type_line}${slots().length > 0 ? `, ${slots().length} socket${slots().length === 1 ? "" : "s"}` : ""}${filledNames() ? `: ${filledNames()}` : ""}`}
    >
      <Show when={props.item.icon}>
        <img class="item-art__img" src={props.item.icon!} alt="" loading="lazy" decoding="async" />
      </Show>
      <Show when={slots().length > 0}>
        <Show
          when={poe1()}
          fallback={
            <div class="item-art__row">
              <For each={slots()}>
                {(s) => (
                  <span class={`item-art__socket item-art__socket--${s.kind ?? "rune"}`} classList={{ "item-art__socket--filled": !!s.filled }} data-tip={socketTip(s, true)}>
                    <Show when={s.filled?.icon}>{(src) => <img src={src()} alt="" loading="lazy" decoding="async" />}</Show>
                  </span>
                )}
              </For>
            </div>
          }
        >
          <For each={links()}>
            {(k) => (
              <span
                class="item-art__link"
                classList={{ "item-art__link--v": k.x1 === k.x2 }}
                style={{
                  "--x": String(Math.min(k.x1, k.x2)), "--y": String(Math.min(k.y1, k.y2)),
                  "--len": String(Math.abs(k.x2 - k.x1) + Math.abs(k.y2 - k.y1)),
                }}
              />
            )}
          </For>
          <For each={layout()}>
            {({ s, x, y }) => (
              <span
                class={`item-art__socket item-art__socket--c-${(s.colour ?? "w").toLowerCase()}`}
                classList={{ "item-art__socket--filled": !!s.filled }}
                style={{ "--x": String(x), "--y": String(y) }}
                data-tip={socketTip(s, false)}
              >
                <Show when={s.filled?.icon}>{(src) => <img src={src()} alt="" loading="lazy" decoding="async" />}</Show>
              </span>
            )}
          </For>
        </Show>
      </Show>
    </div>
  );
}
