/**
 * What the PoE1 Stash view knows, for the Stash guide (src/guides/stash.tsx):
 * set by StashView while it's mounted, kept afterwards. The guide reads it
 * instead of reaching into the view.
 */

import { createSignal } from "solid-js";

export interface StashStatus {
  /** An account name is saved (a session to read the stash with comes from
   *  the Trade Site login or a saved POESESSID) */
  connected: boolean;
  account: string;
  /** Stash tabs in the loaded tab list */
  tabs: number;
  /** Tabs chosen to read */
  chosen: number;
  /** Items read by the last scan (or from the cache) */
  items: number;
}

const [stashStatus, setStashStatusRaw] = createSignal<StashStatus>({
  connected: false,
  account: "",
  tabs: 0,
  chosen: 0,
  items: 0,
});

export { stashStatus };

export function setStashStatus(patch: Partial<StashStatus>): void {
  setStashStatusRaw((s) => ({ ...s, ...patch }));
}
