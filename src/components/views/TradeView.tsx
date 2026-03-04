/**
 * TradeView - Main view for item price checking and trade search
 * Tabbed layout: Filters tab (header, search toggles, mods) | Results tab (trade results)
 */

import { Show, For } from "solid-js";
import type { ItemData, TradeResultItem, ModHighlightTierType, PseudoModFilters, StatFilters, DescriptionLine } from "../../types";
import type { PseudoField } from "../../context";
import { ItemHeader } from "../item";
import { ModList, PseudoModList } from "../mods";
import { TradeResults } from "../results";

type TradeTab = 'filters' | 'results' | 'browser';

interface TradeViewProps {
  // Item data
  item: ItemData | null;

  // Tab state
  activeTab: TradeTab;
  onTabChange: (tab: TradeTab) => void;

  // Mod state
  enabledMods: Set<number>;
  modAdjustments: Map<number, { min?: number; max?: number }>;
  modTiers: Map<number, ModHighlightTierType>;
  fracturedAsExplicit: Set<number>;
  modSearchability?: boolean[];
  uniqueKindMods?: boolean[];

  // Pseudo-mod state
  pseudoFilters: PseudoModFilters;

  // Stat filter state
  statFilters: StatFilters;

  // Trade state
  isSearching: boolean;
  searchError: string | null;
  tradeResults: TradeResultItem[];
  totalResults: number;

  // Callbacks
  onToggleMod: (index: number) => void;
  onToggleAllMods: () => void;
  onUpdateAdjustment: (index: number, field: 'min' | 'max', value: string) => void;
  onCycleTier: (index: number) => void;
  onToggleFracturedAsExplicit: (index: number) => void;
  onTogglePseudoFilter: (field: PseudoField) => void;
  onUpdatePseudoMin: (field: PseudoField, value: string) => void;
  onUpdatePseudoMax: (field: PseudoField, value: string) => void;
  onToggleStatFilter: (field: keyof StatFilters) => void;
  onUpdateStatMin: (field: keyof StatFilters, value: string) => void;
  onUpdateStatMax: (field: keyof StatFilters, value: string) => void;
  // Search toggles (Category, Base Type, Rarity + tri-state misc filters)
  searchToggles: {
    include_category: boolean;
    include_base_type: boolean;
    include_rarity: boolean;
    corrupted: string;
    mirrored: string;
    identified: string;
    synthesised: string;
    fractured: string;
    split: string;
    crafted: string;
    veiled: string;
    foulborn: string;
    foreseeing: string;
    foil: string;
    alternate_art: string;
    transfigured: string;
    vaal_gem: string;
    crucible: string;
    searing: string;
    tangled: string;
    scourged: string;
  };
  onToggleSearchOption: (field: 'include_category' | 'include_base_type' | 'include_rarity') => void;
  onCycleFilterState: (field: string) => void;
  onToggleImbuedSupport: () => void;
  // Pagination props (for results tab)
  hasSearched: boolean;
  loadedCount: number;
  searchInfo: { queryId: string; total: number } | null;
  allResultIds: string[];
  isLoadingMore: boolean;
  onLoadMore: (count?: number) => void;
  // Item popup callbacks
  onInfoMouseEnter?: (result: TradeResultItem, event: MouseEvent) => void;
  onInfoMouseLeave?: (result: TradeResultItem, event: MouseEvent) => void;
  onInfoClick?: (result: TradeResultItem, event: MouseEvent) => void;
  descriptiveAffixLabels?: boolean;
  searchByTier?: boolean;
  onToggleSearchByTier?: () => void;

  // Browser tab
  browserContainerRef?: (el: HTMLDivElement) => void;

  // Rate limit state (shown in tab text)
  isRateLimited?: boolean;
  isRateWaiting?: boolean;
  rateLimitCountdown?: number;
  rateWaitCountdown?: number;

  // Purchase / auth props
  onPurchaseClick?: (result: TradeResultItem) => void;
  purchaseStates?: Map<string, 'idle' | 'loading' | 'success' | 'error'>;
  isTradeAuthed?: boolean | null;

  // Diagnostic
  onDiagnose?: () => void;
}

/** Inline stat filter chip with editable number value */
function StatFilterChip(chipProps: {
  label: string;
  value: number | null;
  suffix?: string;
  enabled: boolean;
  filterMin: number | null;
  onToggle: () => void;
  onValueChange: (value: string) => void;
  step?: number;
}) {
  const increment = () => chipProps.step ?? 1;
  const handleWheel = (e: WheelEvent) => {
    if (!chipProps.enabled) return;
    e.preventDefault();
    const current = chipProps.filterMin ?? chipProps.value ?? 0;
    const delta = e.deltaY < 0 ? increment() : -increment();
    const newVal = Math.min(9999, Math.max(0, Math.round((Number(current) + delta) * 100) / 100));
    chipProps.onValueChange(String(newVal));
  };

  return (
    <label class="search-toggle">
      <input
        type="checkbox"
        checked={chipProps.enabled}
        onChange={() => chipProps.onToggle()}
      />
      <span class="search-toggle__label">{chipProps.label}</span>
      <input
        type="number"
        step={increment()}
        class="search-toggle__stat-input"
        value={chipProps.filterMin ?? ''}
        placeholder={String(chipProps.value ?? '')}
        max={9999}
        min={0}
        onInput={(e) => chipProps.onValueChange(e.currentTarget.value)}
        onWheel={handleWheel}
        disabled={!chipProps.enabled}
        onClick={(e) => e.stopPropagation()}
      />
      <Show when={chipProps.suffix}>
        <span class="search-toggle__suffix">{chipProps.suffix}</span>
      </Show>
    </label>
  );
}

/** Tri-state filter chip: cycles Any → Yes → No → Any on click */
function TriStateChip(chipProps: {
  label: string;
  state: string;  // "any" | "true" | "false"
  onCycle: () => void;
}) {
  const displayValue = () => {
    switch (chipProps.state) {
      case "true": return "Yes";
      case "false": return "No";
      default: return "Any";
    }
  };

  const stateClass = () => {
    switch (chipProps.state) {
      case "true": return "search-toggle--tristate-yes";
      case "false": return "search-toggle--tristate-no";
      default: return "search-toggle--tristate-any";
    }
  };

  return (
    <label
      class={`search-toggle search-toggle--tristate ${stateClass()}`}
      onClick={(e) => { e.preventDefault(); chipProps.onCycle(); }}
    >
      <span class="search-toggle__label">{chipProps.label}</span>
      <span class="search-toggle__value">{displayValue()}</span>
    </label>
  );
}

export function TradeView(props: TradeViewProps) {
  // Tier highlighting is only shown in mapcheck view and Mods tab, not on Trade tab
  const showTierHighlight = () => false;

  const hasPseudoStats = () => {
    if (!props.item || !props.item.pseudo_stats) return false;
    return props.item.pseudo_stats.total_life > 0 ||
           props.item.pseudo_stats.total_resistance > 0 ||
           props.item.pseudo_stats.total_energy_shield > 0;
  };

  const shouldShowPseudoMods = () => {
    return hasPseudoStats() &&
           props.item &&
           props.item.flag.identified &&
           !props.item.flag.unique &&
           !props.item.flag.jewel &&
           !props.item.flag.waystones &&
           !props.item.flag.map &&
           !props.item.flag.gem;
  };

  /** Collect description lines: unsearchable mod texts + item description/flavor text */
  const descriptionLines = (): DescriptionLine[] => {
    const lines: DescriptionLine[] = [];
    const currentItem = props.item;
    if (!currentItem) return lines;

    // Unsearchable mods are now displayed in the mod list (with disabled toggle),
    // so we no longer add them here as description text.

    // Add item description/flavor text (already categorized from parser)
    if (currentItem.description && currentItem.description.length > 0) {
      for (const line of currentItem.description) {
        if (line && line.text) lines.push(line);
      }
    }

    return lines;
  };

  // Calculate physical DPS for display
  const physicalDps = () => {
    if (!props.item?.physical_damage || !props.item?.attack_speed) return null;
    const avgPhys = (props.item.physical_damage[0] + props.item.physical_damage[1]) / 2;
    return Math.round(avgPhys * props.item.attack_speed);
  };

  return (
    <div class="trade-view">
      {/* Empty State */}
      <Show when={!props.item}>
        <div class="trade-view__empty">
          <p class="trade-view__empty-title">No item loaded</p>
          <p class="trade-view__empty-hint">Press CTRL+D in PoE to lookup an item</p>
          <p class="trade-view__empty-hint">Press CTRL+X for map/waystone check</p>
        </div>
      </Show>

      {/* Item Content */}
      <Show when={props.item}>
        {(item) => (
          <>
            {/* Tab Bar */}
            <div class="trade-tabs">
              <button
                class="trade-tabs__tab"
                classList={{ 'trade-tabs__tab--active': props.activeTab === 'filters' }}
                onClick={() => props.onTabChange('filters')}
              >
                Filters
              </button>
              <button
                class="trade-tabs__tab"
                classList={{
                  'trade-tabs__tab--active': props.activeTab === 'results',
                  'trade-tabs__tab--disabled': props.isSearching || props.isRateLimited || props.isRateWaiting,
                }}
                onClick={() => props.onTabChange('results')}
                disabled={props.isSearching || props.isRateLimited || props.isRateWaiting}
                title={props.activeTab === 'results' && !props.isSearching ? 'Click to refresh' : undefined}
              >
                {props.isRateLimited && props.activeTab === 'results'
                  ? `Blocked (${props.rateLimitCountdown}s)`
                  : props.isRateWaiting && props.activeTab === 'results'
                    ? `Wait (${props.rateWaitCountdown}s)`
                    : props.isSearching && props.activeTab === 'results'
                      ? 'Searching...'
                      : 'Results'}
                <Show when={props.totalResults > 0 && !props.isSearching}>
                  <span class="trade-tabs__badge">{props.totalResults}</span>
                </Show>
                <Show when={props.searchError && props.activeTab === 'results'}>
                  <span class="trade-tabs__error" title={props.searchError!}>!</span>
                </Show>
                <Show when={props.activeTab === 'results' && props.isSearching}>
                  <span class="trade-tabs__spinner" />
                </Show>
                <Show when={props.activeTab === 'results' && !props.isSearching && !props.isRateLimited && !props.isRateWaiting}>
                  <span class="trade-tabs__refresh-icon">&#x21bb;</span>
                </Show>
              </button>
              <button
                class="trade-tabs__tab"
                classList={{
                  'trade-tabs__tab--active': props.activeTab === 'browser',
                  'trade-tabs__tab--disabled': props.isSearching || props.isRateLimited || props.isRateWaiting,
                }}
                onClick={() => props.onTabChange('browser')}
                disabled={props.isSearching || props.isRateLimited || props.isRateWaiting}
                title={props.activeTab === 'browser' && !props.isSearching ? 'Click to refresh' : undefined}
              >
                {props.isRateLimited && props.activeTab === 'browser'
                  ? `Blocked (${props.rateLimitCountdown}s)`
                  : props.isRateWaiting && props.activeTab === 'browser'
                    ? `Wait (${props.rateWaitCountdown}s)`
                    : props.isSearching && props.activeTab === 'browser'
                      ? 'Searching...'
                      : 'Trade Site'}
                <Show when={props.searchError && props.activeTab === 'browser'}>
                  <span class="trade-tabs__error" title={props.searchError!}>!</span>
                </Show>
                <Show when={props.activeTab === 'browser' && props.isSearching}>
                  <span class="trade-tabs__spinner" />
                </Show>
                <Show when={props.activeTab === 'browser' && !props.isSearching && !props.isRateLimited && !props.isRateWaiting}>
                  <span class="trade-tabs__refresh-icon">&#x21bb;</span>
                </Show>
              </button>
            </div>

            {/* Filters Tab Content - always rendered, hidden via CSS for scroll preservation */}
            <div class="trade-tab-content" classList={{ 'trade-tab-content--hidden': props.activeTab !== 'filters' }}>
              {/* Item Header (name, rarity, influences, class/base, display-only stats) */}
              <ItemHeader item={item()} />

              {/* Unified Search Filter Chips */}
              <div class="search-toggles">
                {/* Category chip */}
                <Show when={item().item_class}>
                  <label class="search-toggle">
                    <input
                      type="checkbox"
                      checked={props.searchToggles.include_category}
                      onChange={() => props.onToggleSearchOption('include_category')}
                    />
                    <span class="search-toggle__label">Category</span>
                    <span class="search-toggle__value">{item().item_class}</span>
                  </label>
                </Show>

                {/* Base chip */}
                <Show when={!item().flag.unique && item().type_line}>
                  <label class="search-toggle">
                    <input
                      type="checkbox"
                      checked={props.searchToggles.include_base_type}
                      onChange={() => props.onToggleSearchOption('include_base_type')}
                    />
                    <span class="search-toggle__label">Base</span>
                    <span class="search-toggle__value">{item().type_line}</span>
                  </label>
                </Show>

                {/* Rarity chip */}
                <Show when={!item().flag.unique && item().rarity !== 'Unique' && !item().flag.gem}>
                  <label class="search-toggle">
                    <input
                      type="checkbox"
                      checked={props.searchToggles.include_rarity}
                      onChange={() => props.onToggleSearchOption('include_rarity')}
                    />
                    <span class="search-toggle__label">Rarity</span>
                    <span class="search-toggle__value">{item().rarity}</span>
                  </label>
                </Show>

                {/* Tri-state misc filter chips */}
                {/* Corrupted: always visible for equipment/gems */}
                <Show when={item().flag.weapon || item().flag.armour || item().flag.accessory || item().flag.jewel || item().flag.flask || item().flag.gem}>
                  <TriStateChip label="Corrupted" state={props.searchToggles.corrupted} onCycle={() => props.onCycleFilterState('corrupted')} />
                </Show>
                {/* Mirrored: only when detected */}
                <Show when={item().flag.mirrored}>
                  <TriStateChip label="Mirrored" state={props.searchToggles.mirrored} onCycle={() => props.onCycleFilterState('mirrored')} />
                </Show>
                {/* Identified: only when item is unidentified (the notable state) */}
                <Show when={!item().flag.identified}>
                  <TriStateChip label="Identified" state={props.searchToggles.identified} onCycle={() => props.onCycleFilterState('identified')} />
                </Show>

                {/* Detected-only filters (PoE1 only unless noted) */}
                <Show when={item().flag.synthesised && !item().is_poe2}>
                  <TriStateChip label="Synthesised" state={props.searchToggles.synthesised} onCycle={() => props.onCycleFilterState('synthesised')} />
                </Show>
                <Show when={item().flag.fractured && !item().is_poe2}>
                  <TriStateChip label="Fractured" state={props.searchToggles.fractured} onCycle={() => props.onCycleFilterState('fractured')} />
                </Show>
                <Show when={item().flag.split && !item().is_poe2}>
                  <TriStateChip label="Split" state={props.searchToggles.split} onCycle={() => props.onCycleFilterState('split')} />
                </Show>
                <Show when={item().flag.veiled && !item().is_poe2}>
                  <TriStateChip label="Veiled" state={props.searchToggles.veiled} onCycle={() => props.onCycleFilterState('veiled')} />
                </Show>
                <Show when={!item().is_poe2 && item().flag.unique}>
                  <TriStateChip label="Foulborn" state={props.searchToggles.foulborn} onCycle={() => props.onCycleFilterState('foulborn')} />
                </Show>
                <Show when={item().flag.foreseeing && !item().is_poe2}>
                  <TriStateChip label="Foreseeing" state={props.searchToggles.foreseeing} onCycle={() => props.onCycleFilterState('foreseeing')} />
                </Show>
                <Show when={item().flag.foil_variant && !item().is_poe2}>
                  <TriStateChip label="Foil" state={props.searchToggles.foil} onCycle={() => props.onCycleFilterState('foil')} />
                </Show>
                {/* Transfigured toggle hidden for gems - gem name already identifies it as transfigured */}
                <Show when={item().flag.transfigured && !item().is_poe2 && !item().flag.gem}>
                  <TriStateChip label="Transfigured" state={props.searchToggles.transfigured} onCycle={() => props.onCycleFilterState('transfigured')} />
                </Show>
                <Show when={item().flag.vaal_gem && !item().is_poe2 && item().flag.gem}>
                  <TriStateChip label="Vaal Gem" state={props.searchToggles.vaal_gem} onCycle={() => props.onCycleFilterState('vaal_gem')} />
                </Show>
                <Show when={item().flag.imbued && item().built_in_support && !item().is_poe2}>
                  <TriStateChip label={"Imbued: " + item().built_in_support} state={props.searchToggles.built_in_support !== "any" ? "true" : "any"} onCycle={() => props.onToggleImbuedSupport()} />
                </Show>
                <Show when={item().flag.crucible && !item().is_poe2}>
                  <TriStateChip label="Crucible" state={props.searchToggles.crucible} onCycle={() => props.onCycleFilterState('crucible')} />
                </Show>
                <Show when={item().flag.searing_exarch && !item().is_poe2}>
                  <TriStateChip label="Searing Exarch" state={props.searchToggles.searing} onCycle={() => props.onCycleFilterState('searing')} />
                </Show>
                <Show when={item().flag.eater_of_worlds && !item().is_poe2}>
                  <TriStateChip label="Eater of Worlds" state={props.searchToggles.tangled} onCycle={() => props.onCycleFilterState('tangled')} />
                </Show>
                <Show when={item().flag.scourged && !item().is_poe2}>
                  <TriStateChip label="Scourged" state={props.searchToggles.scourged} onCycle={() => props.onCycleFilterState('scourged')} />
                </Show>
                {/* Alternate Art - both PoE1 and PoE2 */}
                <Show when={item().flag.alternate_art}>
                  <TriStateChip label="Alternate Art" state={props.searchToggles.alternate_art} onCycle={() => props.onCycleFilterState('alternate_art')} />
                </Show>

                {/* Stat filter chips */}
                <Show when={item().item_level && !item().flag.gem}>
                  <StatFilterChip
                    label="iLvl"
                    value={item().item_level}
                    enabled={props.statFilters.item_level.enabled}
                    filterMin={props.statFilters.item_level.min}
                    onToggle={() => props.onToggleStatFilter('item_level')}
                    onValueChange={(v) => props.onUpdateStatMin('item_level', v)}
                  />
                </Show>

                <Show when={item().memory_strands}>
                  <StatFilterChip
                    label="Strands"
                    value={item().memory_strands}
                    enabled={props.statFilters.memory_strands.enabled}
                    filterMin={props.statFilters.memory_strands.min}
                    onToggle={() => props.onToggleStatFilter('memory_strands')}
                    onValueChange={(v) => props.onUpdateStatMin('memory_strands', v)}
                  />
                </Show>

                <Show when={item().gem_level}>
                  <StatFilterChip
                    label="Level"
                    value={item().gem_level}
                    enabled={props.statFilters.gem_level.enabled}
                    filterMin={props.statFilters.gem_level.min}
                    onToggle={() => props.onToggleStatFilter('gem_level')}
                    onValueChange={(v) => props.onUpdateStatMin('gem_level', v)}
                  />
                </Show>

                <Show when={item().quality || item().flag.gem}>
                  <StatFilterChip
                    label="Quality"
                    value={item().quality ?? 0}
                    suffix="%"
                    enabled={props.statFilters.quality.enabled}
                    filterMin={props.statFilters.quality.min}
                    onToggle={() => props.onToggleStatFilter('quality')}
                    onValueChange={(v) => props.onUpdateStatMin('quality', v)}
                  />
                </Show>

                <Show when={item().armour}>
                  <StatFilterChip
                    label="Armour"
                    value={item().armour}
                    enabled={props.statFilters.armour.enabled}
                    filterMin={props.statFilters.armour.min}
                    onToggle={() => props.onToggleStatFilter('armour')}
                    onValueChange={(v) => props.onUpdateStatMin('armour', v)}
                  />
                </Show>

                <Show when={item().energy_shield}>
                  <StatFilterChip
                    label="ES"
                    value={item().energy_shield}
                    enabled={props.statFilters.energy_shield.enabled}
                    filterMin={props.statFilters.energy_shield.min}
                    onToggle={() => props.onToggleStatFilter('energy_shield')}
                    onValueChange={(v) => props.onUpdateStatMin('energy_shield', v)}
                  />
                </Show>

                <Show when={item().evasion}>
                  <StatFilterChip
                    label="Evasion"
                    value={item().evasion}
                    enabled={props.statFilters.evasion.enabled}
                    filterMin={props.statFilters.evasion.min}
                    onToggle={() => props.onToggleStatFilter('evasion')}
                    onValueChange={(v) => props.onUpdateStatMin('evasion', v)}
                  />
                </Show>

                <Show when={item().spirit}>
                  <StatFilterChip
                    label="Spirit"
                    value={item().spirit}
                    enabled={props.statFilters.spirit.enabled}
                    filterMin={props.statFilters.spirit.min}
                    onToggle={() => props.onToggleStatFilter('spirit')}
                    onValueChange={(v) => props.onUpdateStatMin('spirit', v)}
                  />
                </Show>

                <Show when={item().block}>
                  <StatFilterChip
                    label="Block"
                    value={item().block}
                    suffix="%"
                    enabled={props.statFilters.block.enabled}
                    filterMin={props.statFilters.block.min}
                    onToggle={() => props.onToggleStatFilter('block')}
                    onValueChange={(v) => props.onUpdateStatMin('block', v)}
                  />
                </Show>

                <Show when={physicalDps()}>
                  <StatFilterChip
                    label="pDPS"
                    value={physicalDps()}
                    enabled={props.statFilters.physical_dps.enabled}
                    filterMin={props.statFilters.physical_dps.min}
                    onToggle={() => props.onToggleStatFilter('physical_dps')}
                    onValueChange={(v) => props.onUpdateStatMin('physical_dps', v)}
                  />
                </Show>

                <Show when={item().crit_chance && !item().flag.gem}>
                  <StatFilterChip
                    label="Crit"
                    value={item().crit_chance}
                    suffix="%"
                    enabled={props.statFilters.crit_chance.enabled}
                    filterMin={props.statFilters.crit_chance.min}
                    onToggle={() => props.onToggleStatFilter('crit_chance')}
                    onValueChange={(v) => props.onUpdateStatMin('crit_chance', v)}
                    step={0.01}
                  />
                </Show>

                <Show when={item().attack_speed}>
                  <StatFilterChip
                    label="APS"
                    value={item().attack_speed}
                    enabled={props.statFilters.attack_speed.enabled}
                    filterMin={props.statFilters.attack_speed.min}
                    onToggle={() => props.onToggleStatFilter('attack_speed')}
                    onValueChange={(v) => props.onUpdateStatMin('attack_speed', v)}
                    step={0.01}
                  />
                </Show>

                <Show when={item().map_tier}>
                  <StatFilterChip
                    label={item().is_poe2 ? 'Tier' : 'Tier'}
                    value={item().map_tier}
                    enabled={props.statFilters.map_tier.enabled}
                    filterMin={props.statFilters.map_tier.min}
                    onToggle={() => props.onToggleStatFilter('map_tier')}
                    onValueChange={(v) => props.onUpdateStatMin('map_tier', v)}
                  />
                </Show>

                <Show when={item().area_level}>
                  <StatFilterChip
                    label="aLvl"
                    value={item().area_level}
                    enabled={props.statFilters.area_level.enabled}
                    filterMin={props.statFilters.area_level.min}
                    onToggle={() => props.onToggleStatFilter('area_level')}
                    onValueChange={(v) => props.onUpdateStatMin('area_level', v)}
                  />
                </Show>

                {/* Map/Waystone stat filters */}
                <Show when={(item().flag.waystones || item().flag.map) && item().monster_pack_size !== null}>
                  <StatFilterChip
                    label="Pack"
                    value={item().monster_pack_size}
                    enabled={props.statFilters.monster_pack_size.enabled}
                    filterMin={props.statFilters.monster_pack_size.min}
                    onToggle={() => props.onToggleStatFilter('monster_pack_size')}
                    onValueChange={(v) => props.onUpdateStatMin('monster_pack_size', v)}
                  />
                </Show>
                <Show when={(item().flag.waystones || item().flag.map) && item().item_rarity_bonus !== null}>
                  <StatFilterChip
                    label="IIR"
                    value={item().item_rarity_bonus}
                    enabled={props.statFilters.item_rarity_bonus.enabled}
                    filterMin={props.statFilters.item_rarity_bonus.min}
                    onToggle={() => props.onToggleStatFilter('item_rarity_bonus')}
                    onValueChange={(v) => props.onUpdateStatMin('item_rarity_bonus', v)}
                  />
                </Show>
                <Show when={(item().flag.waystones || item().flag.map) && item().item_quantity_bonus !== null}>
                  <StatFilterChip
                    label="IIQ"
                    value={item().item_quantity_bonus}
                    enabled={props.statFilters.item_quantity_bonus.enabled}
                    filterMin={props.statFilters.item_quantity_bonus.min}
                    onToggle={() => props.onToggleStatFilter('item_quantity_bonus')}
                    onValueChange={(v) => props.onUpdateStatMin('item_quantity_bonus', v)}
                  />
                </Show>
                <Show when={item().flag.waystones && item().waystone_drop_chance !== null}>
                  <StatFilterChip
                    label="Drop"
                    value={item().waystone_drop_chance}
                    enabled={props.statFilters.waystone_drop_chance.enabled}
                    filterMin={props.statFilters.waystone_drop_chance.min}
                    onToggle={() => props.onToggleStatFilter('waystone_drop_chance')}
                    onValueChange={(v) => props.onUpdateStatMin('waystone_drop_chance', v)}
                  />
                </Show>
                <Show when={item().flag.waystones && item().magic_monsters !== null}>
                  <StatFilterChip
                    label="Magic"
                    value={item().magic_monsters}
                    enabled={props.statFilters.magic_monsters.enabled}
                    filterMin={props.statFilters.magic_monsters.min}
                    onToggle={() => props.onToggleStatFilter('magic_monsters')}
                    onValueChange={(v) => props.onUpdateStatMin('magic_monsters', v)}
                  />
                </Show>
                <Show when={item().flag.waystones && item().rare_monsters !== null}>
                  <StatFilterChip
                    label="Rare"
                    value={item().rare_monsters}
                    enabled={props.statFilters.rare_monsters.enabled}
                    filterMin={props.statFilters.rare_monsters.min}
                    onToggle={() => props.onToggleStatFilter('rare_monsters')}
                    onValueChange={(v) => props.onUpdateStatMin('rare_monsters', v)}
                  />
                </Show>

                {/* Socket/Link filters (PoE1 only) */}
                <Show when={item().socket_count && !item().is_poe2}>
                  <StatFilterChip
                    label="Sockets"
                    value={item().socket_count}
                    enabled={props.statFilters.sockets.enabled}
                    filterMin={props.statFilters.sockets.min}
                    onToggle={() => props.onToggleStatFilter('sockets')}
                    onValueChange={(v) => props.onUpdateStatMin('sockets', v)}
                  />
                </Show>
                <Show when={item().largest_link && !item().is_poe2}>
                  <StatFilterChip
                    label="Links"
                    value={item().largest_link}
                    enabled={props.statFilters.links.enabled}
                    filterMin={props.statFilters.links.min}
                    onToggle={() => props.onToggleStatFilter('links')}
                    onValueChange={(v) => props.onUpdateStatMin('links', v)}
                  />
                </Show>
              </div>

              {/* Mod List */}
              <Show when={item().all_mods.length > 0}>
                <ModList
                  mods={item().all_mods}
                  enabledMods={props.enabledMods}
                  modAdjustments={props.modAdjustments}
                  modTiers={props.modTiers}
                  showTierHighlight={showTierHighlight()}
                  fracturedAsExplicit={props.fracturedAsExplicit}
                  modSearchability={props.modSearchability}
                  uniqueKindMods={props.uniqueKindMods}
                  descriptiveAffixLabels={props.descriptiveAffixLabels}
                  isJewel={item().flag.jewel}
                  searchByTier={props.searchByTier}
                  onToggleMod={props.onToggleMod}
                  onToggleAllMods={props.onToggleAllMods}
                  onUpdateAdjustment={props.onUpdateAdjustment}
                  onCycleTier={props.onCycleTier}
                  onToggleFracturedAsExplicit={props.onToggleFracturedAsExplicit}
                  onToggleSearchByTier={props.onToggleSearchByTier}
                />
              </Show>

              {/* Item Description (for currency, div cards, etc. with unsearchable or no mods) */}
              <Show when={descriptionLines().length > 0}>
                <div class="item-description">
                  <For each={descriptionLines()}>
                    {(line) => (
                      <Show when={line.category === 'gem-separator'} fallback={
                        <p class={`item-description__line item-description__line--${line.category}`}>
                          {line.text}
                        </p>
                      }>
                        <hr class="item-description__separator" />
                      </Show>
                    )}
                  </For>
                </div>
              </Show>

              {/* Pseudo-Mods */}
              <Show when={shouldShowPseudoMods() && item().pseudo_stats}>
                <PseudoModList
                  pseudoStats={item().pseudo_stats!}
                  filters={props.pseudoFilters}
                  onToggleFilter={props.onTogglePseudoFilter}
                  onUpdateMin={props.onUpdatePseudoMin}
                  onUpdateMax={props.onUpdatePseudoMax}
                />
              </Show>
            </div>

            {/* Results Tab Content - always rendered, hidden via CSS for scroll preservation */}
            <div class="trade-tab-content" classList={{ 'trade-tab-content--hidden': props.activeTab !== 'results' }}>
              {/* Trade Results */}
              <Show when={props.tradeResults.length > 0 || props.isSearching || props.searchError || props.hasSearched}>
                <TradeResults
                  results={props.tradeResults}
                  totalCount={props.totalResults}
                  isLoading={props.isSearching}
                  error={props.searchError}
                  onInfoMouseEnter={props.onInfoMouseEnter}
                  onInfoMouseLeave={props.onInfoMouseLeave}
                  onInfoClick={props.onInfoClick}
                  onPurchaseClick={props.onPurchaseClick}
                  purchaseStates={props.purchaseStates}
                  isTradeAuthed={props.isTradeAuthed}
                  onDiagnose={props.onDiagnose}
                />
              </Show>

              {/* Empty state when no search has been done */}
              <Show when={!props.hasSearched && !props.isSearching}>
                <div class="trade-results__empty">
                  Click Search to find listings
                </div>
              </Show>

              {/* Load More button */}
              <Show when={props.hasSearched && props.loadedCount < (props.searchInfo?.total ?? 0) && props.loadedCount < props.allResultIds.length}>
                <button
                  class="trade-view__load-more-btn"
                  onClick={() => props.onLoadMore(20)}
                  disabled={props.isLoadingMore}
                >
                  {props.isLoadingMore ? 'Loading...' : `Load More (${props.loadedCount}/${Math.min(props.searchInfo?.total ?? 0, props.allResultIds.length)})`}
                </button>
              </Show>
            </div>

            {/* Browser Tab Content - placeholder div that the native webview overlays */}
            <div
              class="trade-tab-content trade-tab-content--browser"
              classList={{ 'trade-tab-content--hidden': props.activeTab !== 'browser' }}
              ref={props.browserContainerRef}
            >
              <div class="trade-results__empty">
                Loading trade site...
              </div>
            </div>
          </>
        )}
      </Show>
    </div>
  );
}
