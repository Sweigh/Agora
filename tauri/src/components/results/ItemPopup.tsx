/**
 * ItemPopup - Detailed item information popup
 * Supports two modes:
 * - Hover mode: appears near cursor, no title bar, disappears when mouse leaves
 * - Pinned mode: has title bar, draggable, stays until closed
 */

import { createSignal, onMount, onCleanup, Show, For } from "solid-js";
import type { TradeResultItem, PopupPosition } from "../../types";

interface ItemPopupProps {
  item: TradeResultItem;
  position: PopupPosition;
  /** Whether this is a pinned popup (vs hover popup) */
  isPinned?: boolean;
  /** Called to close the popup */
  onClose: () => void;
  /** Called to pin a hover popup */
  onPin?: () => void;
  /** Called when mouse enters the popup (to keep it open during hover) */
  onMouseEnter?: () => void;
  /** Called when mouse leaves the popup */
  onMouseLeave?: () => void;
  /** Called when position changes (for dragging) */
  onPositionChange?: (position: PopupPosition) => void;
}

/** Get rarity class for name coloring based on frame type */
function getRarityClass(frameType: number): string {
  switch (frameType) {
    case 3: return 'popup-item-name--unique';
    case 2: return 'popup-item-name--rare';
    case 1: return 'popup-item-name--magic';
    case 5: return 'popup-item-name--currency';
    case 4: return 'popup-item-name--gem';
    case 6: return 'popup-item-name--divination';
    default: return 'popup-item-name--normal';
  }
}

/** Format relative time for listing */
function formatListedTime(time: string): string {
  try {
    const date = new Date(time);
    const now = new Date();
    const diffMs = now.getTime() - date.getTime();
    const diffMins = Math.floor(diffMs / 60000);
    const diffHours = Math.floor(diffMins / 60);
    const diffDays = Math.floor(diffHours / 24);

    if (diffMins < 1) return 'Just now';
    if (diffMins < 60) return `${diffMins}m ago`;
    if (diffHours < 24) return `${diffHours}h ago`;
    if (diffDays < 7) return `${diffDays}d ago`;
    return date.toLocaleDateString();
  } catch {
    return time;
  }
}

/** Extract quality from properties if available */
function getQuality(props: TradeResultItem): number | null {
  if (!props.properties) return null;
  const qualityProp = props.properties.find(p => p.name === 'Quality');
  if (qualityProp && qualityProp.values.length > 0) {
    const val = qualityProp.values[0][0];
    const match = val.match(/\+?(\d+)/);
    return match ? parseInt(match[1], 10) : null;
  }
  return null;
}

/** Get mod badge label based on mod type */
function getModBadgeClass(modType: string): string {
  switch (modType) {
    case 'implicit': return 'tier-badge--implicit';
    case 'crafted': return 'tier-badge--crafted';
    case 'enchant': return 'tier-badge--enchant';
    case 'fractured': return 'tier-badge--fractured';
    case 'rune': return 'tier-badge--rune';
    case 'desecrated': return 'tier-badge--desecrated';
    case 'scourge': return 'tier-badge--scourge';
    default: return 'tier-badge--explicit';
  }
}

export function ItemPopup(props: ItemPopupProps) {
  let popupRef: HTMLDivElement | undefined;
  let titleBarRef: HTMLDivElement | undefined;
  const [isDragging, setIsDragging] = createSignal(false);
  const [dragOffset, setDragOffset] = createSignal({ x: 0, y: 0 });
  const [localPosition, setLocalPosition] = createSignal(props.position);

  // Update local position when prop changes
  onMount(() => {
    setLocalPosition(props.position);
  });

  // Dragging logic for pinned popups
  const handleMouseDown = (e: MouseEvent) => {
    if (!props.isPinned || !titleBarRef?.contains(e.target as Node)) return;

    setIsDragging(true);
    setDragOffset({
      x: e.clientX - localPosition().x,
      y: e.clientY - localPosition().y
    });
    e.preventDefault();
  };

  const handleMouseMove = (e: MouseEvent) => {
    if (!isDragging()) return;

    const newPos = {
      x: e.clientX - dragOffset().x,
      y: e.clientY - dragOffset().y
    };
    setLocalPosition(newPos);
    props.onPositionChange?.(newPos);
  };

  const handleMouseUp = () => {
    setIsDragging(false);
  };

  // Handle ESC to close
  const handleKeyDown = (e: KeyboardEvent) => {
    if (e.key === 'Escape') {
      props.onClose();
    }
  };

  onMount(() => {
    if (props.isPinned) {
      document.addEventListener('mousemove', handleMouseMove);
      document.addEventListener('mouseup', handleMouseUp);
    }
    document.addEventListener('keydown', handleKeyDown);
  });

  onCleanup(() => {
    document.removeEventListener('mousemove', handleMouseMove);
    document.removeEventListener('mouseup', handleMouseUp);
    document.removeEventListener('keydown', handleKeyDown);
  });

  // Display name (item name or type_line for unidentified/normal)
  const displayName = () => props.item.name || props.item.type_line;
  const showTypeLine = () => props.item.name && props.item.type_line !== props.item.name;
  const quality = () => getQuality(props.item);

  // Calculate position (hover popup positions bottom-left near cursor)
  const popupStyle = () => {
    const pos = props.isPinned ? localPosition() : props.position;
    return {
      left: `${pos.x}px`,
      top: `${pos.y}px`,
    };
  };

  return (
    <div
      ref={popupRef}
      class="item-popup"
      classList={{
        'item-popup--pinned': props.isPinned,
        'item-popup--hover': !props.isPinned,
        'item-popup--dragging': isDragging()
      }}
      style={popupStyle()}
      onMouseEnter={props.onMouseEnter}
      onMouseLeave={props.onMouseLeave}
    >
      {/* Title bar for pinned popups */}
      <Show when={props.isPinned}>
        <div
          ref={titleBarRef}
          class="item-popup__title-bar"
          classList={{ 'item-popup__title-bar--dragging': isDragging() }}
          onMouseDown={handleMouseDown}
        >
          <span class="item-popup__title-text">Item Details</span>
          <div class="item-popup__actions">
            <button
              class="item-popup__btn item-popup__btn--close"
              onClick={props.onClose}
              title="Close (ESC)"
            >
              ×
            </button>
          </div>
        </div>
      </Show>

      {/* Seller and listing info */}
      <div class="item-popup__header">
        <div class="item-popup__seller">
          <span class="item-popup__seller-label">Seller:</span>
          <span class="item-popup__seller-name">{props.item.seller}</span>
        </div>
        <Show when={!props.isPinned}>
          <div class="item-popup__actions">
            <button
              class="item-popup__btn"
              onClick={() => props.onPin?.()}
              title="Pin popup"
            >
              📌
            </button>
          </div>
        </Show>
      </div>

      {/* Listed time */}
      <div class="item-popup__listed">
        Listed: {formatListedTime(props.item.listed_time)}
      </div>

      {/* Item name and type */}
      <div class="item-popup__item-info">
        <div class={`item-popup__item-name ${getRarityClass(props.item.frame_type)}`}>
          {displayName()}
        </div>
        <Show when={showTypeLine()}>
          <div class="item-popup__item-type">{props.item.type_line}</div>
        </Show>
        <div class="item-popup__item-meta">
          <Show when={props.item.ilvl}>
            <span>iLvl: {props.item.ilvl}</span>
          </Show>
          <Show when={quality()}>
            <span>Quality: +{quality()}%</span>
          </Show>
          <Show when={props.item.corrupted}>
            <span class="item-popup__corrupted">Corrupted</span>
          </Show>
          <Show when={props.item.mirrored}>
            <span class="item-popup__mirrored">Mirrored</span>
          </Show>
          <Show when={props.item.synthesised}>
            <span class="item-popup__synthesised">Synthesised</span>
          </Show>
        </div>
      </div>

      {/* Properties (Armour, ES, etc) */}
      <Show when={props.item.properties && props.item.properties.length > 0}>
        <div class="item-popup__mod-section">
          <div class="item-popup__mod-section-title">Properties</div>
          <For each={props.item.properties!.filter(p => p.name !== 'Quality')}>
            {(prop) => (
              <div class="item-popup__property-row">
                <span class="item-popup__property-name">{prop.name}:</span>
                <span class="item-popup__property-value">
                  {prop.values.map(v => v[0]).join(', ')}
                </span>
              </div>
            )}
          </For>
        </div>
      </Show>

      {/* Enchant Mods */}
      <Show when={props.item.enchant_mods && props.item.enchant_mods.length > 0}>
        <div class="item-popup__mod-section">
          <div class="item-popup__mod-section-title">Enchant</div>
          <For each={props.item.enchant_mods!}>
            {(mod) => (
              <div class="item-popup__mod-row">
                <span class={`tier-badge ${getModBadgeClass('enchant')}`}>E</span>
                <span class="item-popup__mod-text item-popup__mod-text--enchant">{mod}</span>
              </div>
            )}
          </For>
        </div>
      </Show>

      {/* Implicit Mods */}
      <Show when={props.item.implicit_mods && props.item.implicit_mods.length > 0}>
        <div class="item-popup__mod-section">
          <div class="item-popup__mod-section-title">Implicit</div>
          <For each={props.item.implicit_mods!}>
            {(mod) => (
              <div class="item-popup__mod-row">
                <span class={`tier-badge ${getModBadgeClass('implicit')}`}>I</span>
                <span class="item-popup__mod-text item-popup__mod-text--implicit">{mod}</span>
              </div>
            )}
          </For>
        </div>
      </Show>

      {/* Explicit Mods */}
      <Show when={props.item.explicit_mods && props.item.explicit_mods.length > 0}>
        <div class="item-popup__mod-section">
          <div class="item-popup__mod-section-title">Explicit Mods</div>
          <For each={props.item.explicit_mods!}>
            {(mod) => (
              <div class="item-popup__mod-row">
                <span class={`tier-badge ${getModBadgeClass('explicit')}`}>M</span>
                <span class="item-popup__mod-text">{mod}</span>
              </div>
            )}
          </For>
        </div>
      </Show>

      {/* Fractured Mods */}
      <Show when={props.item.fractured_mods && props.item.fractured_mods.length > 0}>
        <div class="item-popup__mod-section">
          <div class="item-popup__mod-section-title">Fractured Mods</div>
          <For each={props.item.fractured_mods!}>
            {(mod) => (
              <div class="item-popup__mod-row">
                <span class={`tier-badge ${getModBadgeClass('fractured')}`}>F</span>
                <span class="item-popup__mod-text item-popup__mod-text--fractured">{mod}</span>
              </div>
            )}
          </For>
        </div>
      </Show>

      {/* Crafted Mods */}
      <Show when={props.item.crafted_mods && props.item.crafted_mods.length > 0}>
        <div class="item-popup__mod-section">
          <div class="item-popup__mod-section-title">Crafted Mods</div>
          <For each={props.item.crafted_mods!}>
            {(mod) => (
              <div class="item-popup__mod-row">
                <span class={`tier-badge ${getModBadgeClass('crafted')}`}>C</span>
                <span class="item-popup__mod-text item-popup__mod-text--crafted">{mod}</span>
              </div>
            )}
          </For>
        </div>
      </Show>

      {/* Rune Mods (PoE2) */}
      <Show when={props.item.rune_mods && props.item.rune_mods.length > 0}>
        <div class="item-popup__mod-section">
          <div class="item-popup__mod-section-title">Rune Mods</div>
          <For each={props.item.rune_mods!}>
            {(mod) => (
              <div class="item-popup__mod-row">
                <span class={`tier-badge ${getModBadgeClass('rune')}`}>R</span>
                <span class="item-popup__mod-text item-popup__mod-text--rune">{mod}</span>
              </div>
            )}
          </For>
        </div>
      </Show>

      {/* Desecrated Mods (PoE2) */}
      <Show when={props.item.desecrated_mods && props.item.desecrated_mods.length > 0}>
        <div class="item-popup__mod-section">
          <div class="item-popup__mod-section-title">Desecrated Mods</div>
          <For each={props.item.desecrated_mods!}>
            {(mod) => (
              <div class="item-popup__mod-row">
                <span class={`tier-badge ${getModBadgeClass('desecrated')}`}>D</span>
                <span class="item-popup__mod-text item-popup__mod-text--desecrated">{mod}</span>
              </div>
            )}
          </For>
        </div>
      </Show>

      {/* Scourge Mods (PoE1) */}
      <Show when={props.item.scourge_mods && props.item.scourge_mods.length > 0}>
        <div class="item-popup__mod-section">
          <div class="item-popup__mod-section-title">Scourge Mods</div>
          <For each={props.item.scourge_mods!}>
            {(mod) => (
              <div class="item-popup__mod-row">
                <span class={`tier-badge ${getModBadgeClass('scourge')}`}>S</span>
                <span class="item-popup__mod-text item-popup__mod-text--scourge">{mod}</span>
              </div>
            )}
          </For>
        </div>
      </Show>

      {/* Price */}
      <Show when={props.item.price_amount !== null}>
        <div class="item-popup__price">
          <span class="item-popup__price-amount">{props.item.price_amount}</span>
          <span class="item-popup__price-currency">{props.item.price_currency}</span>
        </div>
      </Show>
    </div>
  );
}
