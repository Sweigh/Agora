/**
 * Currency view → Alerts tab: the player's price alerts (both games), the
 * alert settings and the recent-alerts log.
 */

import { For, Show, createMemo, createSignal, onMount } from "solid-js";
import type { PricingItem } from "../../types";
import {
  alertSettings, clearAlertLog, defaultAlert, describeAlert, marketData, marketError,
  markAlertLogSeen, playMarketSound, setAlertEnabled, deleteAlert, setAlertSnooze, isSnoozed, type PriceAlert,
} from "../../utils/market";

/** Snooze choices: seconds from now, or "morning" (the next 08:00) */
const SNOOZES: { id: string; label: string }[] = [
  { id: "3600", label: "1 hour" },
  { id: "14400", label: "4 hours" },
  { id: "86400", label: "24 hours" },
  { id: "morning", label: "Until 8:00" },
];

function snoozeUntil(id: string): number {
  const now = new Date();
  if (id === "morning") {
    const t = new Date(now);
    t.setHours(8, 0, 0, 0);
    if (t <= now) t.setDate(t.getDate() + 1);
    return Math.floor(t.getTime() / 1000);
  }
  return Math.floor(now.getTime() / 1000) + Number(id);
}

const clock = (secs: number) => new Date(secs * 1000).toLocaleString(undefined, { weekday: "short", hour: "numeric", minute: "2-digit" });
import { SOUNDS, alertSoundLabel, customSound, type AlertSound } from "../../utils/liveSounds";
import { liveCustomSounds } from "../../utils/liveSearch";
import { AlertEditor } from "./AlertEditor";

interface AlertsPanelProps {
  isPoe2: boolean;
  items: PricingItem[];
  /** Open a currency on the Prices tab */
  onOpenCurrency: (name: string) => void;
}

function timeAgo(secs: number): string {
  const d = Math.floor(Date.now() / 1000) - secs;
  if (d < 60) return "just now";
  if (d < 3600) return `${Math.floor(d / 60)} min ago`;
  if (d < 86400) return `${Math.floor(d / 3600)} h ago`;
  return new Date(secs * 1000).toLocaleDateString(undefined, { month: "short", day: "numeric" });
}

export function AlertsPanel(props: AlertsPanelProps) {
  const [editing, setEditing] = createSignal<{ alert: PriceAlert; existing: boolean } | null>(null);

  // Opening the tab counts as seeing the alerts
  onMount(() => markAlertLogSeen());

  const iconOf = (name: string) => props.items.find((i) => i.name === name)?.icon ?? null;

  const groups = createMemo(() => {
    const all = marketData().alerts;
    const mine = all.filter((a) => a.is_poe2 === props.isPoe2);
    const other = all.filter((a) => a.is_poe2 !== props.isPoe2);
    return [
      { title: props.isPoe2 ? "Path of Exile 2" : "Path of Exile", alerts: mine, editable: true },
      { title: props.isPoe2 ? "Path of Exile (switch game to edit)" : "Path of Exile 2 (switch game to edit)", alerts: other, editable: false },
    ].filter((g) => g.alerts.length > 0);
  });

  const log = createMemo(() => [...marketData().alert_log].reverse());

  const soundChoices = (): { id: string; label: string }[] => [
    ...SOUNDS.map((s) => ({ id: s.id as string, label: s.label })),
    ...liveCustomSounds().map((f) => ({ id: customSound(f) as string, label: alertSoundLabel(customSound(f)) })),
  ];

  return (
    <div class="market-panel" data-guide="currency.alerts">
      <div class="market-panel__header">
        <h2 class="market-panel__title">Price alerts</h2>
        <button class="market-btn market-btn--primary" onClick={() => setEditing({ alert: defaultAlert(props.isPoe2, ""), existing: false })}>
          + New alert
        </button>
      </div>
      <p class="market-hint">
        Checked each time poe.ninja publishes new prices (about hourly; Agora looks every 10 minutes), for both games, while Agora runs.
        To have them always on, turn on Settings → Display → Start with Windows.
      </p>
      <Show when={marketError()}>
        <p class="market-error" role="alert">{marketError()}</p>
      </Show>

      <Show when={groups().length > 0} fallback={
        <p class="market-empty">No alerts yet. Use “+ New alert”, or the bell on a currency's chart.</p>
      }>
        <For each={groups()}>
          {(g) => (
            <section class="market-section">
              <h3 class="market-section__title">{g.title}</h3>
              <ul class="alert-list">
                <For each={g.alerts}>
                  {(a) => (
                    <li class="alert-row" classList={{ "alert-row--off": !a.enabled }}>
                      <input
                        type="checkbox"
                        checked={a.enabled}
                        aria-label={`${a.enabled ? "Disable" : "Enable"} alert for ${a.currency}`}
                        onChange={(e) => setAlertEnabled(a.id, e.currentTarget.checked)}
                      />
                      <Show when={iconOf(a.currency)}>
                        <img class="alert-row__icon" src={iconOf(a.currency)!} alt="" />
                      </Show>
                      <div class="alert-row__text">
                        <button class="alert-row__currency" onClick={() => props.onOpenCurrency(a.currency)} disabled={!g.editable}>
                          {a.currency}
                        </button>
                        <span class="alert-row__rule">{describeAlert(a)}</span>
                        <Show when={a.note}>
                          <span class="alert-row__note">{a.note}</span>
                        </Show>
                      </div>
                      <Show when={a.enabled} fallback={<span />}>
                        <Show when={isSnoozed(a)} fallback={
                          <select class="alert-row__snooze" aria-label={`Snooze the alert for ${a.currency}`}
                            onChange={(e) => { const v = e.currentTarget.value; e.currentTarget.value = ""; if (v) setAlertSnooze(a.id, snoozeUntil(v)); }}>
                            <option value="" selected hidden>Snooze…</option>
                            <For each={SNOOZES}>{(s) => <option value={s.id}>{s.label}</option>}</For>
                          </select>
                        }>
                          <span class="alert-row__snoozed">
                            Snoozed until {clock(a.snoozed_until!)}
                            <button class="market-btn market-btn--small" onClick={() => setAlertSnooze(a.id, null)}>Resume</button>
                          </span>
                        </Show>
                      </Show>
                      <span class="alert-row__meta">
                        {a.repeat === "once" ? "Once" : "Repeats"}
                        <Show when={a.last_fired}>{" · last "}{timeAgo(a.last_fired!)}</Show>
                        <Show when={!a.enabled && a.repeat === "once" && a.last_fired}>{" · done"}</Show>
                      </span>
                      <Show when={g.editable} fallback={
                        <button class="market-btn market-btn--small" onClick={() => deleteAlert(a.id)} aria-label={`Delete alert for ${a.currency}`}>Delete</button>
                      }>
                        <button class="market-btn market-btn--small" onClick={() => setEditing({ alert: a, existing: true })}>Edit</button>
                      </Show>
                    </li>
                  )}
                </For>
              </ul>
            </section>
          )}
        </For>
      </Show>

      <section class="market-section">
        <h3 class="market-section__title">How alerts reach you</h3>
        <div class="alert-settings">
          <label class="market-check">
            <input type="checkbox" checked={alertSettings.sound()} onChange={(e) => alertSettings.setSound(e.currentTarget.checked)} />
            Play a sound
          </label>
          <div class="alert-settings__row">
            <select aria-label="Default alert sound" disabled={!alertSettings.sound()}
              onChange={(e) => alertSettings.setSoundId(e.currentTarget.value as AlertSound)}>
              <For each={soundChoices()}>{(s) => <option value={s.id} selected={alertSettings.soundId() === s.id}>{s.label}</option>}</For>
            </select>
            <button class="market-btn market-btn--small" aria-label="Play the alert sound" disabled={!alertSettings.sound()}
              onClick={() => void playMarketSound(alertSettings.soundId())}>▶</button>
            <label class="alert-settings__volume">
              Volume
              <input type="range" min="0" max="100" value={alertSettings.volume()} disabled={!alertSettings.sound()}
                onInput={(e) => alertSettings.setVolume(Number(e.currentTarget.value))} />
              <span>{alertSettings.volume()}%</span>
            </label>
          </div>
          <label class="market-check">
            <input type="checkbox" checked={alertSettings.onlyWhenHidden()} disabled={!alertSettings.sound()}
              onChange={(e) => alertSettings.setOnlyWhenHidden(e.currentTarget.checked)} />
            Sound only while Agora is hidden
          </label>
          <label class="market-check">
            <input type="checkbox" checked={alertSettings.desktop()} onChange={(e) => alertSettings.setDesktop(e.currentTarget.checked)} />
            Desktop notification while Agora is hidden (click it to open the currency)
          </label>
          <label class="market-check">
            <input type="checkbox" checked={alertSettings.inApp()} onChange={(e) => alertSettings.setInApp(e.currentTarget.checked)} />
            Notification inside Agora while it's open
          </label>
          <div class="alert-settings__quiet">
            <label class="market-check">
              <input type="checkbox" checked={alertSettings.quiet()} onChange={(e) => alertSettings.setQuiet(e.currentTarget.checked)} />
              Quiet hours from
            </label>
            <input type="time" aria-label="Quiet hours start" value={alertSettings.quietFrom()} disabled={!alertSettings.quiet()}
              onChange={(e) => alertSettings.setQuietFrom(e.currentTarget.value)} />
            <span>to</span>
            <input type="time" aria-label="Quiet hours end" value={alertSettings.quietTo()} disabled={!alertSettings.quiet()}
              onChange={(e) => alertSettings.setQuietTo(e.currentTarget.value)} />
          </div>
          <p class="market-hint alert-settings__note">During quiet hours alerts are still logged and counted, without sound or notifications.</p>
        </div>
      </section>

      <section class="market-section">
        <div class="market-section__head">
          <h3 class="market-section__title">Recent alerts</h3>
          <Show when={log().length > 0}>
            <button class="market-btn market-btn--small" onClick={clearAlertLog}>Clear</button>
          </Show>
        </div>
        <Show when={log().length > 0} fallback={<p class="market-empty">Nothing has fired yet.</p>}>
          <ul class="alert-log">
            <For each={log()}>
              {(e) => (
                <li class="alert-log__row">
                  <span class="alert-log__time" data-tip={new Date(e.time * 1000).toLocaleString()}>{timeAgo(e.time)}</span>
                  <span class="alert-log__game">{e.is_poe2 ? "PoE2" : "PoE1"}</span>
                  <span class="alert-log__msg">{e.message}</span>
                </li>
              )}
            </For>
          </ul>
        </Show>
      </section>

      <Show when={editing()}>
        {(ed) => <AlertEditor alert={ed().alert} existing={ed().existing} items={props.items} onClose={() => setEditing(null)} />}
      </Show>
    </div>
  );
}
