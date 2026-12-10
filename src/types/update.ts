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

/** One published release (`get_release_history`, newest first) */
export interface ReleaseNotesEntry {
  version: string;
  /** RFC 3339 publish date */
  date: string | null;
  /** the release's Markdown notes ("" when it has none) */
  notes: string;
}

/** One game's data state (`get_game_data_status`, `game-data-status` event; game_data_refresh.rs) */
export interface GameDataStatus {
  is_poe2: boolean;
  /** the game's files were found */
  installed: boolean;
  game_running: boolean;
  /** the game changed (a patch) since its files were last read */
  patched: boolean;
  /** patched or asked for, but the game is running: read when it closes */
  waiting_for_close: boolean;
  /** the step running now */
  busy: string | null;
  /** when the game files were last read (RFC 3339) */
  read_at: string | null;
  /** how the last update ended */
  message: string | null;
  ok: boolean | null;
}

/** `update-progress` event payload */
export interface UpdateProgress {
  downloaded?: number;
  total?: number | null;
  done?: boolean;
}
