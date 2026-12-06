/** In-app updater types (mirror services/updater_service.rs) */

export interface UpdateInfo {
  version: string;
  current_version: string;
  /** release notes from latest.json */
  notes: string | null;
  /** RFC 3339 publish date */
  date: string | null;
}

export interface UpdateStatus {
  current_version: string;
  /** false when the build has no plugins.updater config */
  configured: boolean;
  /** Portable copy (a `portable` file next to Agora.exe): updates are downloaded, never installed */
  portable: boolean;
  /** update found by the last check (startup or manual) */
  available: UpdateInfo | null;
  installing: boolean;
}

/** `update-progress` event payload */
export interface UpdateProgress {
  downloaded?: number;
  total?: number | null;
  done?: boolean;
}
