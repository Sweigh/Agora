/**
 * ModRow - Single mod row with toggle, tier badge, and value inputs
 * Supports multi-line mods via continuationMods prop
 *
 * Layout: [badges] [stat lines stacked] [toggle]
 * Badges and toggle are vertically centered; stat lines stack vertically.
 */

import { ROW_CONTROLS } from "./rowToggle";
import { Index, Show } from "solid-js";
import type { ItemModifier, ModHighlightTierType } from "../../types";
import { ModHighlightTier } from "../../types";
import { TierBadge } from "./TierBadge";
import { ModSlider } from "./ModSlider";
import { NumberBox } from "../trade/NumberBox";

/** A continuation stat line from the same affix descriptor */
export interface ContinuationMod {
  mod: ItemModifier;
  index: number;
  adjustment?: { min?: number; max?: number };
  enabled: boolean;
}

interface ModRowProps {
  mod: ItemModifier;
  index: number;
  enabled: boolean;
  adjustment?: { min?: number; max?: number };
  tier?: ModHighlightTierType;
  showTierHighlight: boolean;
  isFracturedAsExplicit?: boolean;
  isSearchable?: boolean;
  /** false: the trade stat has no number (a yes/no stat: searched as present,
   *  so no slider / Min / Max) */
  valued?: boolean;
  isUniqueKind?: boolean;
  descriptiveAffixLabels?: boolean;
  /** Mutated mods: "Mutated" (PoE2 corruption) or "Foulborn" (PoE1) */
  isPoe2?: boolean;
  isJewel?: boolean;
  searchByTier?: boolean;
  continuationMods?: ContinuationMod[];
  onToggle: () => void;
  /** Adjustment for the PRIMARY stat line (props.index) */
  onAdjustmentChange: (field: 'min' | 'max', value: string) => void;
  /** Adjustment for a continuation stat line — receives that line's own mod index */
  onContinuationAdjustmentChange?: (index: number, field: 'min' | 'max', value: string) => void;
  onTierCycle?: () => void;
  onToggleFracturedAsExplicit?: () => void;
}

/** Map mod_kind to descriptive name */
const DESCRIPTIVE_NAMES: Record<string, string> = {
  'prefix': 'Prefix',
  'suffix': 'Suffix',
  'implicit': 'Implicit',
  'rune': 'Rune',
  'unique': 'Unique',
  'crafted': 'Crafted',
  'enchant': 'Enchant',
  'fractured': 'Fractured',
  'desecrated': 'Desecrated',
  'scourge': 'Scourge',
  'searingexarch': 'Searing',
  'eaterofworlds': 'Eater',
  'shaper': 'Shaper',
  'elder': 'Elder',
  'crusader': 'Crusader',
  'redeemer': 'Redeemer',
  'hunter': 'Hunter',
  'warlord': 'Warlord',
};

/** Get CSS class for the standalone tier number badge */
function getTierNumberBadgeClass(tier: number | null | undefined): string {
  if (tier === 1) return 'tier-number-badge--t1';
  if (tier === 2) return 'tier-number-badge--t2';
  if (tier != null && tier >= 3) return 'tier-number-badge--t3plus';
  return '';
}

/** Map eldritch tier name to a visual tier level matching the T1/T2/T3+ colour scheme */
function eldritchTierClass(name: string | null | undefined): 't1' | 't2' | 't3plus' {
  switch (name) {
    case 'Exquisite':
    case 'Perfect':     return 't1';
    case 'Grand':
    case 'Exceptional': return 't2';
    default:            return 't3plus'; // Lesser, Greater, or unknown
  }
}

/** The overall range of possible values is known (all tiers, or e.g. a PoE2
 *  tablet's 1-10 uses from the parser) */
function hasKnownOverallRange(mod: ItemModifier): boolean {
  return mod.all_tier_min != null && mod.all_tier_max != null && mod.all_tier_min !== mod.all_tier_max;
}

/** Check if a mod has a fixed value (no meaningful range to slide) */
function isModFixedValue(mod: ItemModifier): boolean {
  if (mod.mod_kind === 'searingexarch' || mod.mod_kind === 'eaterofworlds') return true;
  if (mod.is_unscalable && mod.values.length === 0) return true;
  if (mod.values.length === 0) return false;
  if (hasKnownOverallRange(mod)) return false;
  if (mod.tier_min == null && mod.tier_max == null) return true;
  if (mod.tier_min != null && mod.tier_max != null && mod.tier_min === mod.tier_max) return true;
  return false;
}

/** A number whose possible range isn't known (no tier data, no range in the
 *  copy, e.g. an implicit copied without its range): typed Min / Max instead of
 *  a slider. A known range (a tablet's 1-10 uses) gets the slider like any row. */
function isOpenRangeValue(mod: ItemModifier): boolean {
  if (mod.mod_kind === 'searingexarch' || mod.mod_kind === 'eaterofworlds') return false;
  if (hasKnownOverallRange(mod)) return false;
  return mod.values.length > 0 && mod.tier_min == null && mod.tier_max == null;
}

/** Renders a single stat line: text + slider (or tier range when disabled) */
function StatLine(props: {
  mod: ItemModifier;
  enabled: boolean;
  adjustment?: { min?: number; max?: number };
  condensed?: boolean;
  searchByTier?: boolean;
  onAdjustmentChange: (field: 'min' | 'max', value: string) => void;
}) {
  const hasRange = () => !isModFixedValue(props.mod);

  return (
    <div class="mod-row__stat-line">
      <span class="mod-row__text">
        {props.mod.parsed_text || props.mod.raw_text}
      </span>
      <Show when={props.enabled && props.mod.values.length > 0 && hasRange()}>
        {/* Padded dead zone: clicks near the slider never toggle the row */}
        <div class="mod-row__slider-zone" onClick={(e) => e.stopPropagation()}>
        <ModSlider
          currentValue={props.adjustment?.min ?? props.mod.values[0] ?? 0}
          originalValue={props.mod.values[0] ?? 0}
          tierMin={props.mod.tier_min}
          tierMax={props.mod.tier_max}
          allTierMin={props.mod.all_tier_min}
          allTierMax={props.mod.all_tier_max}
          allTiers={props.mod.all_tiers}
          currentTier={props.mod.tier}
          searchByTier={props.searchByTier}
          condensed={props.condensed}
          onValueChange={(value) => props.onAdjustmentChange('min', String(value))}
        />
        </div>
      </Show>
      {/* No known range: Min / Max boxes. An empty Min means this item's own
          value (its placeholder); the search then sends it as the minimum. */}
      <Show when={props.enabled && isOpenRangeValue(props.mod)}>
        <div class="mod-row__slider-zone mod-row__minmax" onClick={(e) => e.stopPropagation()}>
          <NumberBox
            value={props.adjustment?.min ?? null}
            placeholder={String(props.mod.values[0])}
            label={`Minimum: ${props.mod.parsed_text || props.mod.raw_text}`}
            step={1}
            allowNegative
            onChange={(v) => props.onAdjustmentChange('min', v == null ? '' : String(v))}
          />
          <NumberBox
            value={props.adjustment?.max ?? null}
            placeholder="max"
            label={`Maximum: ${props.mod.parsed_text || props.mod.raw_text}`}
            step={1}
            allowNegative
            onChange={(v) => props.onAdjustmentChange('max', v == null ? '' : String(v))}
          />
        </div>
      </Show>
      <Show when={!props.enabled && props.mod.tier_min !== null && props.mod.tier_max !== null}>
        <span class="mod-row__range">
          ({props.mod.tier_min}-{props.mod.tier_max})
        </span>
      </Show>
    </div>
  );
}

export function ModRow(props: ModRowProps) {
  /** GGG's "mutated": PoE2 = mutated by corruption, PoE1 = Foulborn */
  const mutatedName = () => (props.isPoe2 === false ? 'Foulborn' : 'Mutated');
  const tier = () => props.tier ?? ModHighlightTier.None;
  const hasContinuations = () => (props.continuationMods?.length ?? 0) > 0;

  const getTierIcon = (tier: ModHighlightTierType): string => {
    switch (tier) {
      case ModHighlightTier.Good: return "✓";
      case ModHighlightTier.Warning: return "!";
      case ModHighlightTier.Dangerous: return "✗";
      default: return "";
    }
  };

  const getTierClass = (tier: ModHighlightTierType): string => {
    switch (tier) {
      case ModHighlightTier.Good: return "mod-row--good";
      case ModHighlightTier.Warning: return "mod-row--warning";
      case ModHighlightTier.Dangerous: return "mod-row--dangerous";
      default: return "";
    }
  };

  // Override mod_kind for display: implicits treated as unique-kind show "UNIQUE" badge
  const effectiveModKind = () =>
    props.isUniqueKind && props.mod.mod_kind === 'implicit'
      ? 'unique'
      : props.mod.mod_kind;

  const canToggle = () => props.isSearchable !== false;

  // A press that starts on an interactive element (slider zone, toggle, clickable
  // badge) must not toggle the row even if the mouse is released elsewhere: the
  // click then fires on the row itself (e.g. a slider drag ending on the text).
  const INTERACTIVE = ROW_CONTROLS;
  let pressStartedOnControl = false;
  const handleMouseDown = (e: MouseEvent) => {
    pressStartedOnControl = !!(e.target as HTMLElement | null)?.closest(INTERACTIVE);
  };

  const handleClick = (e: MouseEvent) => {
    if (props.showTierHighlight && props.onTierCycle) {
      props.onTierCycle();
      return;
    }
    if (!canToggle() || pressStartedOnControl) return;
    if ((e.target as HTMLElement | null)?.closest(INTERACTIVE)) return;
    // Selecting mod text to copy it is not a toggle
    if (window.getSelection()?.toString()) return;
    props.onToggle();
  };

  return (
    <div
      class="mod-row"
      classList={{
        'mod-row--disabled': !props.enabled,
        // In use (price check): filled like an active filter row. Not where the
        // row's background shows a tier highlight (Mods view, map checks)
        'mod-row--on': props.enabled && !props.showTierHighlight && props.isSearchable !== false,
        'mod-row--unsearchable': props.isSearchable === false,
        'mod-row--mutated': props.mod.affix_flag.mutated,
        'mod-row--veiled': props.mod.affix_flag.veiled,
        'mod-row--clickable': props.showTierHighlight || canToggle(),
        [getTierClass(tier())]: props.showTierHighlight,
      }}
      onMouseDown={handleMouseDown}
      onClick={handleClick}
      role={props.showTierHighlight ? "button" : undefined}
      tabIndex={props.showTierHighlight ? 0 : undefined}
      onKeyDown={(e) => {
        if (!props.showTierHighlight || e.target !== e.currentTarget) return;
        if (e.key === "Enter" || e.key === " ") { e.preventDefault(); props.onTierCycle?.(); }
      }}
      title={props.isSearchable === false
        ? "Not searchable - mod not in trade API database"
        : (props.showTierHighlight ? "Click to cycle highlight tier" : undefined)}
    >
      {/* Left section: badges (vertically centered) */}
      <div class="mod-row__badges">
        {/* Eldritch tier name badge (Lesser, Greater, Grand, etc.) — leftmost for easy scanning */}
        <Show when={(props.mod.mod_kind === 'searingexarch' || props.mod.mod_kind === 'eaterofworlds') && props.mod.eldritch_tier_name}>
          <span
            class={`tier-badge tier-badge--eldritch-tier tier-badge--eldritch-tier--${eldritchTierClass(props.mod.eldritch_tier_name)}`}
            data-tip={props.mod.eldritch_tier_name}
          >
            {props.mod.eldritch_tier_name}
          </span>
        </Show>

        {/* Tier highlight icon */}
        <Show when={props.showTierHighlight && tier() !== ModHighlightTier.None}>
          <span class={`tier-icon tier-icon--${tier()}`}>
            {getTierIcon(tier())}
          </span>
        </Show>

        {/* Tier number badge (T1, T2, etc.) */}
        <Show when={props.mod.tier_label && props.mod.tier && !props.isJewel}>
          <span class={`tier-number-badge ${getTierNumberBadgeClass(props.mod.tier)}`}>
            {props.descriptiveAffixLabels ? `Tier ${props.mod.tier}` : `T${props.mod.tier}`}
          </span>
        </Show>

        {/* Crafted badge (before mod-kind for visual scanning consistency).
            PoE2: a switch like Fractured / Desecrated, searched as Crafted (only
            items with it crafted, e.g. by an essence) or Explicit (any source; an
            Explicit filter matches crafted rolls too, verified live Dec 3 2026).
            PoE1 crafted mods stay Crafted (unverified there). */}
        <Show when={props.mod.affix_flag.crafted && props.mod.mod_kind !== 'crafted'}>
          <Show
            when={props.isPoe2}
            fallback={
              <span
                class="tier-badge tier-badge--crafted"
                data-tip={!props.descriptiveAffixLabels ? 'Crafted' : undefined}
              >
                {props.descriptiveAffixLabels ? 'Crafted' : 'Craft'}
              </span>
            }
          >
            <span
              class={`tier-badge tier-badge--clickable ${props.isFracturedAsExplicit ? 'tier-badge--crafted-disabled' : 'tier-badge--crafted'}`}
              role="switch"
              aria-checked={!props.isFracturedAsExplicit}
              tabIndex={0}
              onClick={(e) => {
                e.stopPropagation();
                props.onToggleFracturedAsExplicit?.();
              }}
              onKeyDown={(e) => {
                if (e.key !== "Enter" && e.key !== " ") return;
                e.preventDefault();
                e.stopPropagation();
                props.onToggleFracturedAsExplicit?.();
              }}
              data-tip={props.isFracturedAsExplicit
                ? "Searched as Explicit: this stat from any source, crafted or not. Click to search only items with it crafted."
                : "Searched as Crafted: only items with this mod crafted (e.g. by an essence). Click to search it as Explicit (any source)."}
            >
              {props.descriptiveAffixLabels ? 'Crafted' : 'Craft'}
            </span>
          </Show>
        </Show>

        {/* Essence badge */}
        <Show when={props.mod.is_essence}>
          <span
            class="tier-badge tier-badge--essence"
            data-tip={!props.descriptiveAffixLabels ? 'Essence' : undefined}
          >
            {props.descriptiveAffixLabels ? 'Essence' : 'Ess'}
          </span>
        </Show>

        {/* Revealed desecrated prefix / suffix: a switch like the Fractured badge,
            searched as Desecrated (only items with it desecrated) or Explicit (from
            any source; an Explicit filter matches desecrated rolls too). Shown next
            to its Prefix/Suffix badge (TierBadge is skipped for mods with a kind
            label; before Dec 3 2026 the row said only "Tier 2 Suffix" while the
            search used desecrated.stat_…). Mods without a kind label keep TierBadge. */}
        <Show when={props.mod.affix_flag.desecrated && !props.mod.affix_flag.veiled && props.mod.tier_label}>
          <span
            class={`tier-badge tier-badge--clickable ${props.isFracturedAsExplicit ? 'tier-badge--desecrated-disabled' : 'tier-badge--desecrated'}`}
            role="switch"
            aria-checked={!props.isFracturedAsExplicit}
            tabIndex={0}
            onClick={(e) => {
              e.stopPropagation();
              props.onToggleFracturedAsExplicit?.();
            }}
            onKeyDown={(e) => {
              if (e.key !== "Enter" && e.key !== " ") return;
              e.preventDefault();
              e.stopPropagation();
              props.onToggleFracturedAsExplicit?.();
            }}
            data-tip={props.isFracturedAsExplicit
              ? "Searched as Explicit: this stat from any source, desecrated or not. Click to search only items with it desecrated."
              : "Searched as Desecrated: only items with this mod desecrated. Click to search it as Explicit (any source)."}
          >
            {props.descriptiveAffixLabels ? 'Desecrated' : 'Desec'}
          </span>
        </Show>

        {/* Unrevealed (PoE2 desecrated) / Veiled (PoE1) placeholder: shown next to
            its Prefix/Suffix badge, since it has a kind label (TierBadge is skipped then) */}
        <Show when={props.mod.affix_flag.veiled}>
          <span
            class="tier-badge tier-badge--veiled"
            data-tip={props.isPoe2 === false ? 'Veiled mod' : 'Unrevealed desecrated mod: no stat to search; the "Unrevealed" filter is set instead'}
          >
            {props.isPoe2 === false
              ? (props.descriptiveAffixLabels ? 'Veiled' : 'Veil')
              : (props.descriptiveAffixLabels ? 'Unrevealed' : 'Unrev')}
          </span>
        </Show>

        {/* Mod-kind badge (Prefix, Suffix, Implicit, etc.) */}
        {/* Mutated (foulborn) mods override the badge to show "Foulborn" instead of "Unique" */}
        {/* Implicits treated as unique-kind show "UNIQUE" badge instead of "IMPLICIT" */}
        <Show when={props.mod.tier_label}>
          <span
            class={`tier-label-badge tier-label-badge--${props.mod.affix_flag.mutated ? 'mutated' : effectiveModKind()}`}
            data-tip={!props.descriptiveAffixLabels
              ? (props.mod.affix_flag.mutated ? mutatedName() : (DESCRIPTIVE_NAMES[effectiveModKind()] || props.mod.tier_label)) ?? undefined
              : undefined}
          >
            {props.descriptiveAffixLabels
              ? (props.mod.affix_flag.mutated ? mutatedName() : (DESCRIPTIVE_NAMES[effectiveModKind()] || props.mod.tier_label))
              : (props.mod.affix_flag.mutated ? mutatedName().charAt(0) : (DESCRIPTIVE_NAMES[effectiveModKind()]?.charAt(0) ?? props.mod.tier_label!.charAt(0)))}
          </span>
        </Show>

        {/* Implicit badge — shown alongside UNIQUE badge when an implicit mod is on a unique item */}
        <Show when={props.isUniqueKind && props.mod.mod_kind === 'implicit'}>
          <span
            class="tier-badge tier-badge--implicit"
            data-tip={!props.descriptiveAffixLabels ? 'Implicit' : undefined}
          >
            {props.descriptiveAffixLabels ? 'Implicit' : 'Imp'}
          </span>
        </Show>

        {/* Fractured badge */}
        <Show when={props.mod.affix_flag.fractured}>
          <span
            class={`tier-badge tier-badge--clickable ${props.isFracturedAsExplicit ? 'tier-badge--fractured-disabled' : 'tier-badge--fractured'}`}
            onClick={(e) => {
              e.stopPropagation();
              props.onToggleFracturedAsExplicit?.();
            }}
            data-tip={props.isFracturedAsExplicit
              ? "Fractured filter disabled — click to enable"
              : "Filtering as Fractured — click to disable"}
          >
            {props.descriptiveAffixLabels ? 'Fractured' : 'Frac'}
          </span>
        </Show>

        {/* Mod type badge (Exp, Craft, Imp, etc.) - only if no tier_label and not fractured */}
        <Show when={!props.mod.tier_label && !props.mod.affix_flag.fractured}>
          <TierBadge mod={props.mod} descriptive={props.descriptiveAffixLabels} isPoe2={props.isPoe2} />
        </Show>

        {/* Tier data validation failed indicator */}
        <Show when={props.mod.tier_data_failed && !props.mod.all_tier_min && (props.mod.mod_kind === 'prefix' || props.mod.mod_kind === 'suffix')}>
          <span
            class="tier-badge tier-badge--data-issue"
            data-tip="Tier data could not be verified for this mod. Data may need regeneration."
          >
            ?
          </span>
        </Show>

        {/* Sanctified (PoE2): the value was rerolled outside its tier's range */}
        <Show when={props.mod.sanctified_beyond_range && (props.mod.mod_kind === 'prefix' || props.mod.mod_kind === 'suffix')}>
          <span
            class="tier-badge tier-badge--kalandra"
            data-tip="Value is outside the normal tier range: the item is sanctified (its values were rerolled)."
          >
            S
          </span>
        </Show>

        {/* Kalandra mirrored beyond normal range indicator */}
        <Show when={props.mod.mirrored_beyond_range && (props.mod.mod_kind === 'prefix' || props.mod.mod_kind === 'suffix')}>
          <span
            class="tier-badge tier-badge--kalandra"
            data-tip="Value exceeds normal tier range due to Kalandra mirroring."
          >
            K
          </span>
        </Show>
      </div>

      {/* Center section: stat lines stacked vertically */}
      <div class={`mod-row__content${hasContinuations() ? ' mod-row__content--multiline' : ''}`}>
        {/* Primary stat line */}
        <StatLine
          mod={props.mod}
          enabled={props.enabled && props.valued !== false}
          adjustment={props.adjustment}
          condensed={hasContinuations()}
          searchByTier={props.searchByTier}
          onAdjustmentChange={props.onAdjustmentChange}
        />

        {/* Continuation stat lines (additional stats from the same affix).
            <Index> (keyed by position) instead of <For> (keyed by object identity):
            the parent rebuilds the continuation objects on every adjustment, and
            <For> would then unmount/remount the slider mid-drag. Each line reports
            its OWN mod index so dragging line 2 doesn't write line 1's min. */}
        <Index each={props.continuationMods ?? []}>
          {(cont) => (
            <StatLine
              mod={cont().mod}
              enabled={cont().enabled}
              adjustment={cont().adjustment}
              condensed
              searchByTier={props.searchByTier}
              onAdjustmentChange={(field, value) => props.onContinuationAdjustmentChange?.(cont().index, field, value)}
            />
          )}
        </Index>
      </div>

      {/* Right section: toggle (vertically centered) */}
      <label class="toggle-switch" onClick={(e) => e.stopPropagation()}>
        <input
          type="checkbox"
          checked={props.enabled}
          onChange={props.onToggle}
          disabled={props.isSearchable !== undefined && !props.isSearchable}
        />
        <span class="toggle-slider"></span>
      </label>
    </div>
  );
}
