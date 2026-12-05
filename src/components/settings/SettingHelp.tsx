/**
 * Building blocks shared by every Settings tab, so they all look and behave
 * the same (polish pass, Dec 2 2026):
 *  - SettingsGroup: a heading (with its "i") over one panel of rows;
 *  - SettingRow: the setting's name + "i" on the left, its control on the
 *    right, an optional note (status / error) on a line of its own below;
 *  - SettingRange: a slider with a bronze fill and its value beside it.
 * Explanations live in InfoTips ("i" icon, instant on hover / focus), never in
 * muted text under each setting.
 */

import { Show, type JSX } from "solid-js";
import { InfoTip, type InfoSection } from "../InfoTip";

/** A plain string becomes one untitled section: the setting's name is right
 *  beside the icon, so a title would only repeat it */
function toSections(tip: string | InfoSection[]): InfoSection[] {
  return typeof tip === "string" ? [{ text: tip }] : tip;
}

/** A section heading ("Keyboard Shortcuts") with its intro / notes in an "i" */
export function SectionTitle(props: { title: string; tip?: InfoSection[] }) {
  return (
    <h3 class="settings-section-title settings-section-title--tip">
      <span>{props.title}</span>
      <Show when={props.tip}>
        {(tip) => <InfoTip sections={tip()} label={`About ${props.title}`} />}
      </Show>
    </h3>
  );
}

/** A setting's name with its description in an "i". `for` = the control's id. */
export function SettingLabel(props: { text: string; for?: string; tip?: string | InfoSection[] }) {
  return (
    <span class="settings-label">
      <Show
        when={props.for}
        fallback={<span class="settings-label__text">{props.text}</span>}
      >
        <label class="settings-label__text" for={props.for}>{props.text}</label>
      </Show>
      <Show when={props.tip}>
        {(tip) => <InfoTip sections={toSections(tip())} label={`About ${props.text}`} />}
      </Show>
    </span>
  );
}

/** A heading over one panel of rows */
export function SettingsGroup(props: {
  title: string;
  tip?: InfoSection[];
  /** `data-guide` id: a guide step can point at the group (utils/guides.ts) */
  guide?: string;
  children: JSX.Element;
}) {
  return (
    <section class="settings-group" data-guide={props.guide}>
      <SectionTitle title={props.title} tip={props.tip} />
      <div class="settings-list">{props.children}</div>
    </section>
  );
}

/** One setting: name (+ "i") left, control right, optional note below */
export function SettingRow(props: {
  label: string;
  /** id of the control the name labels */
  for?: string;
  tip?: string | InfoSection[];
  /** before the name (the hotkey on/off toggle) */
  lead?: JSX.Element;
  /** right after the name (e.g. "✓ Valid", the installed version) */
  status?: JSX.Element;
  /** on its own line under the row (errors, hints) */
  note?: JSX.Element;
  /** the control(s) */
  children?: JSX.Element;
  /** extra classes, e.g. "settings-row--sub" (a setting that belongs to the
   *  one above), "settings-row--idle" (it doesn't apply right now) */
  class?: string;
}) {
  return (
    <div class={props.class ? `settings-row ${props.class}` : "settings-row"}>
      <div class="settings-row__main">
        {props.lead}
        <SettingLabel text={props.label} for={props.for} tip={props.tip} />
        {props.status}
      </div>
      <Show when={props.children}>
        <div class="settings-row__control">{props.children}</div>
      </Show>
      <Show when={props.note}>
        <div class="settings-row__note">{props.note}</div>
      </Show>
    </div>
  );
}

/** A slider with a bronze fill up to the thumb and its value shown beside it */
export function SettingRange(props: {
  id: string;
  min: number;
  max: number;
  step: number;
  value: number;
  /** the value as shown ("110%", "Solid") */
  display: string;
  ariaValueText?: string;
  onInput: (v: number) => void;
  onChange: (v: number) => void;
  /** a Reset link, shown when not at the default */
  onReset?: () => void;
  resetTip?: string;
  /** extra handlers on the input (the Transparency preview) */
  inputProps?: JSX.InputHTMLAttributes<HTMLInputElement>;
}) {
  const pct = () => ((props.value - props.min) / (props.max - props.min)) * 100;
  return (
    <div class="settings-range">
      {/* Reset sits right before the value; the pair has a fixed minimum width,
          so every slider starts at the same place */}
      <span class="settings-range__readout">
        <Show when={props.onReset}>
          <button type="button" class="settings-link" onClick={() => props.onReset!()} data-tip={props.resetTip}>
            Reset
          </button>
        </Show>
        <span class="settings-range__value">{props.display}</span>
      </span>
      <input
        {...props.inputProps}
        id={props.id}
        type="range"
        class="settings-range__input"
        min={props.min}
        max={props.max}
        step={props.step}
        value={props.value}
        aria-valuetext={props.ariaValueText ?? props.display}
        style={{ "--pct": `${pct()}%` }}
        onInput={(e) => props.onInput(parseInt(e.currentTarget.value))}
        onChange={(e) => props.onChange(parseInt(e.currentTarget.value))}
      />
    </div>
  );
}
