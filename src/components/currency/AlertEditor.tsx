/**
 * Create / edit a price alert (modal). The player picks what to be alerted on:
 * a price threshold, a % move over a time window, a buy/sell signal or a
 * trading-volume level, plus repeat behaviour and sound.
 */

import { noteGuideEvent } from "../../utils/guides";
import { For, Show, createMemo, createSignal, onCleanup, onMount } from "solid-js";
import { Portal } from "solid-js/web";
import type { PricingItem } from "../../types";
import {
  UNIT_LABEL, UNIT_SHORT, deleteAlert, formatAmount, fromChaos, saveAlert, unitsFor,
  type AlertKind, type ChangeWindow, type PriceAlert, type PriceUnit,
} from "../../utils/market";
import { unitsPerHour } from "../../utils/marketSignals";
import { SOUNDS, alertSoundLabel, customSound, type AlertSound } from "../../utils/liveSounds";
import { liveCustomSounds } from "../../utils/liveSearch";

interface AlertEditorProps {
  alert: PriceAlert;
  /** True when editing a saved alert (shows Delete) */
  existing: boolean;
  /** The pricing table of the alert's game (current price hints, currency list) */
  items: PricingItem[];
  onClose: () => void;
}

const KINDS: { kind: AlertKind; label: string }[] = [
  { kind: "below", label: "Price falls to or below" },
  { kind: "above", label: "Price rises to or above" },
  { kind: "fall", label: "Price drops by a %" },
  { kind: "rise", label: "Price climbs by a %" },
  { kind: "signal", label: "A buy / sell signal appears" },
  { kind: "volume", label: "Trading volume reaches" },
];

const WINDOWS: { w: ChangeWindow; label: string }[] = [
  { w: "1h", label: "within 1 hour" },
  { w: "6h", label: "within 6 hours" },
  { w: "24h", label: "within 24 hours" },
  { w: "7d", label: "within 7 days" },
];

export function AlertEditor(props: AlertEditorProps) {
  const [a, setA] = createSignal<PriceAlert>({ ...props.alert });
  const [error, setError] = createSignal<string | null>(null);
  const set = <K extends keyof PriceAlert>(k: K, v: PriceAlert[K]) => setA((x) => ({ ...x, [k]: v }));

  const item = createMemo(() => props.items.find((i) => i.name === a().currency) ?? null);
  const priceNow = (unit: PriceUnit) => {
    const it = item();
    return it ? fromChaos(it.chaos_value, unit, props.items) : null;
  };

  // A new threshold alert starts at today's price, so it's easy to adjust
  if (!props.existing && a().value === 0 && (a().kind === "below" || a().kind === "above")) {
    const p = priceNow(a().unit);
    if (p) set("value", Number(formatAmount(p).replace(/,/g, "")));
  }

  const changeKind = (kind: AlertKind) => {
    setA((x) => {
      const next = { ...x, kind };
      if (kind === "below" || kind === "above") {
        const p = priceNow(x.unit);
        next.value = p ? Number(formatAmount(p).replace(/,/g, "")) : 0;
      } else if (kind === "rise" || kind === "fall") {
        next.value = 10;
      } else if (kind === "volume") {
        const it = item();
        const u = it ? unitsPerHour(it) : null;
        next.value = u ? Math.max(1, Math.ceil(u * 2)) : 10;
      }
      return next;
    });
  };

  const save = () => {
    const x = a();
    if (!x.currency.trim()) return setError("Choose a currency.");
    if (!props.items.some((i) => i.name === x.currency)) return setError(`"${x.currency}" isn't in this game's price list.`);
    if (x.kind !== "signal" && !(x.value > 0)) return setError("Enter a value above 0.");
    saveAlert({ ...x, currency: x.currency.trim(), enabled: true });
    noteGuideEvent("currency.alert-saved");
    props.onClose();
  };

  const onKey = (e: KeyboardEvent) => { if (e.key === "Escape") props.onClose(); };
  onMount(() => document.addEventListener("keydown", onKey));
  onCleanup(() => document.removeEventListener("keydown", onKey));

  const soundChoices = (): { id: string; label: string }[] => [
    { id: "default", label: "Default sound" },
    { id: "none", label: "No sound" },
    ...SOUNDS.map((s) => ({ id: s.id as string, label: s.label })),
    ...liveCustomSounds().map((f) => ({ id: customSound(f) as string, label: alertSoundLabel(customSound(f)) })),
  ];

  const listId = `alert-currencies-${a().id}`;

  return (
    <Portal>
      <div class="market-modal__backdrop" onClick={props.onClose}>
        <div class="market-modal" role="dialog" aria-modal="true" aria-labelledby="alert-editor-title" onClick={(e) => e.stopPropagation()}>
          <h2 class="market-modal__title" id="alert-editor-title">{props.existing ? "Edit price alert" : "New price alert"}</h2>

          <label class="market-field">
            <span>Currency</span>
            <input
              list={listId}
              value={a().currency}
              onInput={(e) => set("currency", e.currentTarget.value)}
              placeholder="e.g. Divine Orb"
            />
            <datalist id={listId}>
              <For each={props.items}>{(i) => <option value={i.name} />}</For>
            </datalist>
          </label>

          <label class="market-field">
            <span>Alert me when</span>
            <select onChange={(e) => changeKind(e.currentTarget.value as AlertKind)}>
              <For each={KINDS}>{(k) => <option value={k.kind} selected={a().kind === k.kind}>{k.label}</option>}</For>
            </select>
          </label>

          <Show when={a().kind === "below" || a().kind === "above"}>
            <div class="market-field market-field--row">
              <span>Price</span>
              <input type="number" min="0" step="any" value={a().value} aria-label="Price"
                onInput={(e) => set("value", parseFloat(e.currentTarget.value) || 0)} />
              <select aria-label="Unit" onChange={(e) => set("unit", e.currentTarget.value as PriceUnit)}>
                <For each={unitsFor(a().is_poe2)}>{(u) => <option value={u} selected={a().unit === u}>{UNIT_LABEL[u]}</option>}</For>
              </select>
            </div>
            <Show when={priceNow(a().unit) != null}>
              <div class="alert-presets">
                <span class="market-hint">Now: {formatAmount(priceNow(a().unit)!)} {UNIT_SHORT[a().unit]} ·</span>
                <For each={a().kind === "below" ? [-20, -10, -5] : [5, 10, 20]}>
                  {(pct) => (
                    <button class="market-btn market-btn--small" type="button"
                      data-tip={`${pct > 0 ? "+" : ""}${pct}% from today's price`}
                      onClick={() => set("value", Number(formatAmount(priceNow(a().unit)! * (1 + pct / 100)).replace(/,/g, "")))}>
                      {pct > 0 ? "+" : ""}{pct}%
                    </button>
                  )}
                </For>
              </div>
            </Show>
          </Show>

          <Show when={a().kind === "rise" || a().kind === "fall"}>
            <div class="market-field market-field--row">
              <span>By</span>
              <input type="number" min="0" step="any" value={a().value} aria-label="Percent"
                onInput={(e) => set("value", parseFloat(e.currentTarget.value) || 0)} />
              <span>%</span>
              <select aria-label="Time window" onChange={(e) => set("window", e.currentTarget.value as ChangeWindow)}>
                <For each={WINDOWS}>{(w) => <option value={w.w} selected={a().window === w.w}>{w.label}</option>}</For>
              </select>
            </div>
            <p class="market-hint">
              {a().window === "7d"
                ? "Uses poe.ninja's 7-day change."
                : "Compares with Agora's own price record from that long ago, so Agora must have been running then."}
            </p>
          </Show>

          <Show when={a().kind === "signal"}>
            <div class="market-field market-field--row">
              <span>Signal</span>
              <select aria-label="Signal" onChange={(e) => set("signal", e.currentTarget.value as PriceAlert["signal"])}>
                <option value="buy" selected={a().signal === "buy"}>Buy (below its usual price)</option>
                <option value="sell" selected={a().signal === "sell"}>Sell (above its usual price)</option>
                <option value="either" selected={a().signal === "either"}>Either</option>
              </select>
              <select aria-label="Strength" onChange={(e) => set("min_strength", e.currentTarget.value as PriceAlert["min_strength"])}>
                <option value="moderate" selected={a().min_strength === "moderate"}>Moderate or strong</option>
                <option value="strong" selected={a().min_strength === "strong"}>Strong only</option>
              </select>
            </div>
            <p class="market-hint">Signals compare the price with its 7-day median (see the Signal column).</p>
          </Show>

          <Show when={a().kind === "volume"}>
            <div class="market-field market-field--row">
              <span>At least</span>
              <input type="number" min="0" step="any" value={a().value} aria-label="Units per hour"
                onInput={(e) => set("value", parseFloat(e.currentTarget.value) || 0)} />
              <span>traded per hour</span>
            </div>
            <Show when={item() && unitsPerHour(item()!) != null}>
              <p class="market-hint">Now: {formatAmount(unitsPerHour(item()!)!)} per hour</p>
            </Show>
          </Show>

          <fieldset class="market-field market-fieldset">
            <legend>Repeat</legend>
            <label class="market-radio">
              <input type="radio" name={`repeat-${a().id}`} checked={a().repeat === "once"} onChange={() => set("repeat", "once")} />
              Once, then switch the alert off
            </label>
            <label class="market-radio">
              <input type="radio" name={`repeat-${a().id}`} checked={a().repeat === "every"} onChange={() => set("repeat", "every")} />
              Every time it happens again (at most every 30 minutes)
            </label>
          </fieldset>

          <label class="market-field">
            <span>Sound</span>
            <select onChange={(e) => set("sound", e.currentTarget.value as "default" | "none" | AlertSound)}>
              <For each={soundChoices()}>{(s) => <option value={s.id} selected={a().sound === s.id}>{s.label}</option>}</For>
            </select>
          </label>

          <label class="market-field">
            <span>Note (optional)</span>
            <input value={a().note} maxLength={200} onInput={(e) => set("note", e.currentTarget.value)} placeholder="e.g. buy 20 for the Omen flip" />
          </label>

          <Show when={error()}>
            <p class="market-error" role="alert">{error()}</p>
          </Show>

          <div class="market-modal__actions">
            <Show when={props.existing}>
              <button class="market-btn market-btn--danger" onClick={() => { deleteAlert(a().id); props.onClose(); }}>Delete</button>
            </Show>
            <span class="market-spacer" />
            <button class="market-btn" onClick={props.onClose}>Cancel</button>
            <button class="market-btn market-btn--primary" onClick={save}>Save alert</button>
          </div>
        </div>
      </div>
    </Portal>
  );
}
