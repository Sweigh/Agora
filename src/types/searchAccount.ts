import type { InfoSection } from "../components/InfoTip";

/** Do searches run as the user's account? (backend: search_view::AccountState) */
export interface SearchAccount {
  /** The user's choice; null = not asked yet */
  choice: boolean | null;
  /** What GGG's last answer said; null = none since the last change */
  signed_in: boolean | null;
}

/** The choice's "i" (banner and Settings): GGG's posted limits, seen Dec 24 2026 */
export const SEARCH_ACCOUNT_TIP: InfoSection[] = [
  { title: "Signed in", text: "60 searches and 100 result pages every 5 minutes. GGG counts them as your account's." },
  { title: "Signed out", text: "30 searches and 50 result pages every 5 minutes." },
];
