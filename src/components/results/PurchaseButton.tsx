/**
 * PurchaseButton - "Purchase Now" (travel to the seller's hideout) for one
 * listing: result cards and the Compare tab. Only one purchase can be pending
 * at a time (single shared trade webview, the result event carries no listing
 * id), so `blocked` disables it while another listing's purchase runs.
 * A listing a re-check or purchase found gone can't be bought ("Sold").
 */

import type { TradeResultItem } from "../../types";
import { isListingGone } from "../../utils/listingStatus";

export type PurchaseState = 'idle' | 'loading' | 'success' | 'error';

interface PurchaseButtonProps {
  result: TradeResultItem;
  onPurchase: (result: TradeResultItem) => void;
  state?: PurchaseState;
  /** Another listing's purchase is pending */
  blocked?: boolean;
  /** Trade-site login: null = still checking */
  isTradeAuthed?: boolean | null;
  /** First line of the tip (Live feed: "Listed 25s ago"; user, Dec 11 2026:
   *  the age took a line above every card, useful only now and then) */
  note?: string;
}

/** Short labels, so the button fits beside the price (Dec 3 2026: "Purchase
 *  Now" → "Purchase"); the tooltip says the rest */
function purchaseLabel(isAuthed: boolean | null | undefined, state: PurchaseState | undefined): string {
  const s = state ?? 'idle';
  if (s === 'loading') return 'Traveling…';
  if (s === 'success') return 'Success!';
  if (s === 'error') return 'Retry';
  if (isAuthed === null) return 'Checking…';
  if (isAuthed === false) return 'Log in';
  return 'Purchase';
}

function purchaseTip(isAuthed: boolean | null | undefined, state: PurchaseState | undefined): string {
  const s = state ?? 'idle';
  if (s === 'loading') return "Traveling to the seller's hideout";
  if (s === 'success') return "Sent: you're traveling to the seller's hideout";
  if (s === 'error') return "The purchase failed: click to try again";
  if (isAuthed === null) return 'Checking the trade-site login';
  if (isAuthed === false) return 'Log in on the Trade Site tab to buy';
  return "Travel to the seller's hideout to buy it";
}

export function PurchaseButton(props: PurchaseButtonProps) {
  const gone = () => isListingGone(props.result.id) && props.state !== 'loading';
  const disabled = () => gone() || props.state === 'loading' || !!props.blocked || props.isTradeAuthed === null;
  const tip = () => {
    const main = gone() ? "No longer listed: sold or taken down" : purchaseTip(props.isTradeAuthed, props.state);
    return props.note ? `${props.note}\n${main}` : main;
  };
  return (
    <button
      class="trade-result-row__purchase-btn"
      classList={{
        'trade-result-row__purchase-btn--gone': gone(),
        'trade-result-row__purchase-btn--loading': props.state === 'loading',
        'trade-result-row__purchase-btn--success': props.state === 'success',
        'trade-result-row__purchase-btn--error': props.state === 'error',
        'trade-result-row__purchase-btn--login': props.isTradeAuthed === false && props.state !== 'loading',
        'trade-result-row__purchase-btn--checking': props.isTradeAuthed === null && props.state !== 'loading',
      }}
      onClick={(e) => {
        e.stopPropagation();
        if (!disabled()) props.onPurchase(props.result);
      }}
      disabled={disabled()}
      // The in-app tip while it can be clicked; a disabled button gets no
      // pointer events in WebView2, so then the native title
      data-tip={disabled() ? undefined : tip()}
      title={disabled() ? tip() : undefined}
    >
      {/* Compact lists short of room show only the icon (rc-list--buy-icon);
          the label stays for screen readers */}
      <svg class="trade-result-row__purchase-icon" viewBox="0 0 16 16" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">
        <path d="M1.5 2.5h2l1.7 7.3a1 1 0 0 0 1 .7h5.6a1 1 0 0 0 1-.7L14.5 5H4.3" />
        <circle cx="6.8" cy="13.3" r="1" />
        <circle cx="12" cy="13.3" r="1" />
      </svg>
      <span class="trade-result-row__purchase-label">{gone() ? 'No longer listed' : purchaseLabel(props.isTradeAuthed, props.state)}</span>
    </button>
  );
}

/** True while any listing's purchase is pending */
export function purchasePending(states: Map<string, PurchaseState> | undefined): boolean {
  if (!states) return false;
  for (const s of states.values()) if (s === 'loading') return true;
  return false;
}
