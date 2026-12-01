/**
 * TradeResultDetail - Inline expandable detail view for a trade result item.
 * Replaces the old ItemPopup window with an inline two-column layout.
 */

import { Show, For } from "solid-js";
import type { TradeResultItem } from "../../types";
import { formatListedTime, getQuality, getModBadgeClass, getModBadgeLabel, getTierBadgeClass, stripMarkup } from "../../utils/tradeResultUtils";

interface TradeResultDetailProps {
  item: TradeResultItem;
}

interface ModSectionData {
  type: string;
  label: string;
  mods: string[] | undefined;
  tiers: string[] | undefined;
}

export function TradeResultDetail(props: TradeResultDetailProps) {
  const quality = () => getQuality(props.item);
  const showTypeLine = () => props.item.name && props.item.type_line !== props.item.name;

  const modSections = (): ModSectionData[] => [
    { type: 'enchant', label: 'Enchant', mods: props.item.enchant_mods, tiers: undefined },
    { type: 'implicit', label: 'Implicit', mods: props.item.implicit_mods, tiers: props.item.implicit_mod_tiers },
    { type: 'explicit', label: 'Explicit', mods: props.item.explicit_mods, tiers: props.item.explicit_mod_tiers },
    { type: 'fractured', label: 'Fractured', mods: props.item.fractured_mods, tiers: props.item.fractured_mod_tiers },
    { type: 'crafted', label: 'Crafted', mods: props.item.crafted_mods, tiers: undefined },
    { type: 'rune', label: 'Rune', mods: props.item.rune_mods, tiers: undefined },
    { type: 'desecrated', label: 'Desecrated', mods: props.item.desecrated_mods, tiers: undefined },
    { type: 'scourge', label: 'Scourge', mods: props.item.scourge_mods, tiers: undefined },
  ];

  const nonEmptySections = () => modSections().filter(s => s.mods && s.mods.length > 0);

  return (
    <div class="trade-result-detail">
      <div class="trade-result-detail__columns">
        {/* Left column: meta info */}
        <div class="trade-result-detail__left">
          <div class="trade-result-detail__meta-row">
            <span class="trade-result-detail__meta-label">Seller:</span>
            <span class="trade-result-detail__meta-value">{props.item.seller}</span>
          </div>
          <div class="trade-result-detail__meta-row">
            <span class="trade-result-detail__meta-label">Listed:</span>
            <span class="trade-result-detail__meta-value">{formatListedTime(props.item.listed_time)}</span>
          </div>
          <Show when={showTypeLine()}>
            <div class="trade-result-detail__meta-row">
              <span class="trade-result-detail__meta-label">Base:</span>
              <span class="trade-result-detail__meta-value">{props.item.type_line}</span>
            </div>
          </Show>
          <Show when={props.item.ilvl}>
            <div class="trade-result-detail__meta-row">
              <span class="trade-result-detail__meta-label">iLvl:</span>
              <span class="trade-result-detail__meta-value">{props.item.ilvl}</span>
            </div>
          </Show>
          <Show when={quality()}>
            <div class="trade-result-detail__meta-row">
              <span class="trade-result-detail__meta-label">Quality:</span>
              <span class="trade-result-detail__meta-value">+{quality()}%</span>
            </div>
          </Show>

          {/* Properties (Armour, Evasion, ES, etc.) */}
          <Show when={props.item.properties && props.item.properties.length > 0}>
            <div class="trade-result-detail__properties">
              <For each={props.item.properties!.filter(p => {
                const name = stripMarkup(p.name);
                // Quality is shown above; value-less entries are category headers ("Body Armour")
                return name !== 'Quality' && p.values.length > 0;
              })}>
                {(prop) => (
                  <div class="trade-result-detail__meta-row">
                    <span class="trade-result-detail__meta-label">{stripMarkup(prop.name)}:</span>
                    <span class="trade-result-detail__meta-value trade-result-detail__meta-value--highlight">
                      {prop.values.map(v => v[0]).join(', ')}
                    </span>
                  </div>
                )}
              </For>
            </div>
          </Show>
        </div>

        {/* Right column: mods with tier-badge styling */}
        <div class="trade-result-detail__right">
          <For each={nonEmptySections()}>
            {(section) => (
              <div class="trade-result-detail__mod-section">
                <div class="trade-result-detail__mod-section-title">{section.label}</div>
                <For each={section.mods!}>
                  {(mod, index) => {
                    const tierLabel = () => section.tiers?.[index()];
                    const hasTier = () => !!tierLabel();
                    return (
                      <div class="trade-result-detail__mod-row">
                        <Show when={hasTier()} fallback={
                          <span class={`tier-badge ${getModBadgeClass(section.type)}`}>
                            {getModBadgeLabel(section.type)}
                          </span>
                        }>
                          <span class={`tier-badge ${getTierBadgeClass(tierLabel()!)}`}>
                            {tierLabel()}
                          </span>
                        </Show>
                        <span class={`trade-result-detail__mod-text trade-result-detail__mod-text--${section.type}`}>
                          {mod}
                        </span>
                      </div>
                    );
                  }}
                </For>
              </div>
            )}
          </For>
          <Show when={nonEmptySections().length === 0}>
            <div class="trade-result-detail__no-mods">No mods</div>
          </Show>
        </div>
      </div>
    </div>
  );
}
