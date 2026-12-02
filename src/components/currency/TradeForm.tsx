/**
 * Log (or edit) a buy / sell in the portfolio ledger (modal). The price can be
 * entered per unit or for the whole lot; it's stored per unit in the game's
 * base unit at today's rates (utils/portfolio.ts).
 */

import { For, Show, createMemo, createSignal, onCleanup, onMount } from "solid-js";
import { Portal } from "solid-js/web";
import type { PricingItem } from "../../types";
import {
  UNIT_LABEL, UNIT_SHORT, baseUnit, deleteLedgerEntry, formatAmount, fromChaos, newId, saveLedgerEntry, toChaos, unitsFor,
  type LedgerEntry, type PriceUnit,
} from "../../utils/market";

interface TradeFormProps {
  isPoe2: boolean;
  league: string;
  items: PricingItem[];
  /** Edit this entry, or start a new one for `currency` */
  entry?: LedgerEntry;
  currency?: string;
  side?: "buy" | "sell";
  onClose: () => void;
}

/** "2026-12-01T19:30" in local time, for <input type=datetime-local> */
function toLocalInput(secs: number): string {
  const d = new Date(secs * 1000);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}T${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

export function TradeForm(props: TradeFormProps) {
  const e = props.entry;
  const [side, setSide] = createSignal<"buy" | "sell">(e?.side ?? props.side ?? "buy");
  const [currency, setCurrency] = createSignal(e?.currency ?? props.currency ?? "");
  const [quantity, setQuantity] = createSignal(e?.quantity ?? 1);
  const [unit, setUnit] = createSignal<PriceUnit>(e?.unit ?? (props.isPoe2 ? "exalted" : "chaos"));
  const [priceMode, setPriceMode] = createSignal<"each" | "total">("each");
  const [price, setPrice] = createSignal(e?.price ?? 0);
  const [when, setWhen] = createSignal(toLocalInput(e?.time ?? Math.floor(Date.now() / 1000)));
  const [note, setNote] = createSignal(e?.note ?? "");
  const [error, setError] = createSignal<string | null>(null);

  const item = createMemo(() => props.items.find((i) => i.name === currency()) ?? null);

  // A new entry starts at today's price, in a unit that reads well
  if (!e && item()) {
    const div = fromChaos(item()!.chaos_value, "divine", props.items);
    const u: PriceUnit = div != null && div >= 1 ? "divine" : props.isPoe2 ? "exalted" : "chaos";
    setUnit(u);
    const p = fromChaos(item()!.chaos_value, u, props.items);
    if (p) setPrice(Number(formatAmount(p).replace(/,/g, "")));
  }

  const eachPrice = () => (priceMode() === "total" && quantity() > 0 ? price() / quantity() : price());

  const save = () => {
    const name = currency().trim();
    if (!props.items.some((i) => i.name === name)) return setError(`Choose a currency from ${props.league}'s price list.`);
    if (!(quantity() > 0)) return setError("Enter a quantity above 0.");
    if (!(price() >= 0)) return setError("Enter a price.");
    const t = Math.floor(new Date(when()).getTime() / 1000);
    if (!Number.isFinite(t)) return setError("Enter a valid date.");
    const chaosEach = toChaos(eachPrice(), unit(), props.items);
    const baseEach = chaosEach != null ? fromChaos(chaosEach, baseUnit(props.isPoe2), props.items) : null;
    if (baseEach == null) return setError("Prices for this unit aren't loaded yet; try again in a moment.");
    saveLedgerEntry({
      id: e?.id ?? newId(), is_poe2: props.isPoe2, league: props.league, currency: name, side: side(),
      quantity: quantity(), price: eachPrice(), unit: unit(),
      // An edit keeps the original conversion unless the price or unit changed
      base_each: e && e.price === eachPrice() && e.unit === unit() ? e.base_each : baseEach,
      time: t, note: note().trim(), source: e?.source ?? "manual",
    });
    props.onClose();
  };

  const onKey = (ev: KeyboardEvent) => { if (ev.key === "Escape") props.onClose(); };
  onMount(() => document.addEventListener("keydown", onKey));
  onCleanup(() => document.removeEventListener("keydown", onKey));

  const listId = `trade-currencies-${e?.id ?? "new"}`;
  const total = () => eachPrice() * quantity();

  return (
    <Portal>
      <div class="market-modal__backdrop" onClick={props.onClose}>
        <div class="market-modal" role="dialog" aria-modal="true" aria-labelledby="trade-form-title" onClick={(ev) => ev.stopPropagation()}>
          <h2 class="market-modal__title" id="trade-form-title">{e ? "Edit trade" : "Log a trade"}</h2>

          <div class="market-segmented" role="radiogroup" aria-label="Buy or sell">
            <button role="radio" aria-checked={side() === "buy"} classList={{ "market-segmented--on": side() === "buy" }} onClick={() => setSide("buy")}>Bought</button>
            <button role="radio" aria-checked={side() === "sell"} classList={{ "market-segmented--on": side() === "sell" }} onClick={() => setSide("sell")}>Sold</button>
          </div>

          <label class="market-field">
            <span>Currency</span>
            <input list={listId} value={currency()} onInput={(ev) => setCurrency(ev.currentTarget.value)} placeholder="e.g. Omen of Whittling" />
            <datalist id={listId}>
              <For each={props.items}>{(i) => <option value={i.name} />}</For>
            </datalist>
          </label>

          <label class="market-field">
            <span>Quantity</span>
            <input type="number" min="0" step="any" value={quantity()} onInput={(ev) => setQuantity(parseFloat(ev.currentTarget.value) || 0)} />
          </label>

          <div class="market-field market-field--row">
            <span>Price</span>
            <input type="number" min="0" step="any" value={price()} aria-label="Price" onInput={(ev) => setPrice(parseFloat(ev.currentTarget.value) || 0)} />
            <select aria-label="Unit" onChange={(ev) => setUnit(ev.currentTarget.value as PriceUnit)}>
              <For each={unitsFor(props.isPoe2)}>{(u) => <option value={u} selected={unit() === u}>{UNIT_LABEL[u]}</option>}</For>
            </select>
            <select aria-label="Price per unit or for all" onChange={(ev) => setPriceMode(ev.currentTarget.value as "each" | "total")}>
              <option value="each" selected={priceMode() === "each"}>each</option>
              <option value="total" selected={priceMode() === "total"}>for all</option>
            </select>
          </div>
          <p class="market-hint">
            {priceMode() === "total" ? `${formatAmount(eachPrice())} ${UNIT_SHORT[unit()]} each` : `${formatAmount(total())} ${UNIT_SHORT[unit()]} in total`}
            <Show when={item()}>{` · market now ${formatAmount(fromChaos(item()!.chaos_value, unit(), props.items) ?? 0)} ${UNIT_SHORT[unit()]}`}</Show>
          </p>

          <label class="market-field">
            <span>When</span>
            <input type="datetime-local" value={when()} onInput={(ev) => setWhen(ev.currentTarget.value)} />
          </label>

          <label class="market-field">
            <span>Note (optional)</span>
            <input value={note()} maxLength={200} onInput={(ev) => setNote(ev.currentTarget.value)} />
          </label>

          <p class="market-hint">
            Profit is tracked in {UNIT_LABEL[baseUnit(props.isPoe2)]} Orbs, converted at today's rates when you save.
          </p>

          <Show when={error()}>
            <p class="market-error" role="alert">{error()}</p>
          </Show>

          <div class="market-modal__actions">
            <Show when={e}>
              <button class="market-btn market-btn--danger" onClick={() => { deleteLedgerEntry(e!.id); props.onClose(); }}>Delete</button>
            </Show>
            <span class="market-spacer" />
            <button class="market-btn" onClick={props.onClose}>Cancel</button>
            <button class="market-btn market-btn--primary" onClick={save}>Save</button>
          </div>
        </div>
      </div>
    </Portal>
  );
}
