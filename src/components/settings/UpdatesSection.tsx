/**
 * UpdatesSection - Settings > Updates: current version, manual check, and
 * download + install with progress. All updater work happens in Rust
 * (services/updater_service.rs); on Windows Agora exits when the installer
 * starts and the installer relaunches it.
 */

import { createSignal, For, onCleanup, onMount, Show } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { GameDataStatus, ReleaseNotesEntry, UpdateInfo, UpdateProgress, UpdateStatus } from "../../types/update";
import { parseReleaseNotes, type InlinePart } from "../../utils/releaseNotes";
import { SettingsGroup } from "./SettingHelp";

/** One line of notes text with its **bold** / `code` parts */
function Inline(p: { parts: InlinePart[] }) {
  return (
    <For each={p.parts}>
      {(part) => (part.bold ? <strong>{part.text}</strong> : part.code ? <code>{part.text}</code> : part.text)}
    </For>
  );
}

/** Release notes (Markdown) as headings, lists and paragraphs; `nested` when they
 *  sit under a release's own heading (their headings go one level down) */
function NotesBlocks(p: { notes: string; nested?: boolean }) {
  const blocks = () => parseReleaseNotes(p.notes);
  return (
    <For each={blocks()}>
      {(b) =>
        b.kind === "heading" ? (
          p.nested
            ? <h6 class="updates-notes__heading"><Inline parts={b.parts} /></h6>
            : <h5 class="updates-notes__heading"><Inline parts={b.parts} /></h5>
        ) : b.kind === "list" ? (
          <ul class="updates-notes__list">
            <For each={b.items}>{(item) => <li><Inline parts={item} /></li>}</For>
          </ul>
        ) : (
          <p class="updates-notes__para"><Inline parts={b.parts} /></p>
        )
      }
    </For>
  );
}

/** The available update's notes (Markdown in latest.json) */
function ReleaseNotes(p: { notes: string; version: string }) {
  return (
    <section class="updates-notes" aria-label={`What's new in Agora ${p.version}`}>
      <h4 class="updates-notes__title">What's new</h4>
      <NotesBlocks notes={p.notes} />
    </section>
  );
}

const formatDate = (iso: string | null) => (iso ? new Date(iso).toLocaleDateString(undefined, { year: "numeric", month: "short", day: "numeric" }) : "");

/** The last few releases' notes from GitHub (fetched once a session, by the backend);
 *  each folds, the newest starts open */
function ReleaseHistory(p: { installed: string | null }) {
  const [history, setHistory] = createSignal<ReleaseNotesEntry[] | null>(null);
  const [error, setError] = createSignal<string | null>(null);
  const [loading, setLoading] = createSignal(false);
  const [open, setOpen] = createSignal<Set<string>>(new Set());

  const load = async () => {
    if (loading()) return;
    setLoading(true);
    setError(null);
    try {
      const list = await invoke<ReleaseNotesEntry[]>("get_release_history");
      setHistory(list);
      setOpen(new Set(list.slice(0, 1).map((r) => r.version)));
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  };
  onMount(load);

  const toggle = (version: string) => {
    const next = new Set(open());
    if (next.has(version)) next.delete(version); else next.add(version);
    setOpen(next);
  };

  return (
    <section class="updates-notes updates-history" aria-label="Release history">
      <h4 class="updates-notes__title">Release history</h4>
      <Show when={loading() && !history()}>
        <p class="settings-hint" role="status">Loading the latest releases…</p>
      </Show>
      <Show when={error()}>
        <p class="settings-hint" role="alert">
          Couldn't load the release history ({error()}).{" "}
          <button type="button" class="settings-btn" onClick={load} disabled={loading()}>Try again</button>
        </p>
      </Show>
      <Show when={history()?.length === 0}>
        <p class="settings-hint">No releases found.</p>
      </Show>
      <For each={history() ?? []}>
        {(r) => {
          const isOpen = () => open().has(r.version);
          return (
            <div class="updates-history__item">
              <h5 class="updates-history__head">
                <button
                  type="button"
                  class="updates-history__toggle"
                  aria-expanded={isOpen()}
                  onClick={() => toggle(r.version)}
                >
                  <span class="updates-history__chev" aria-hidden="true">{isOpen() ? "▾" : "▸"}</span>
                  <span class="updates-history__version">Agora {r.version}</span>
                  <Show when={r.version === p.installed}>
                    <span class="updates-history__tag">Installed</span>
                  </Show>
                  <span class="updates-history__date">{formatDate(r.date)}</span>
                </button>
              </h5>
              <Show when={isOpen()}>
                <div class="updates-history__notes">
                  <Show when={r.notes} fallback={<p class="updates-notes__para">No notes for this release.</p>}>
                    <NotesBlocks notes={r.notes} nested />
                  </Show>
                </div>
              </Show>
            </div>
          );
        }}
      </For>
    </section>
  );
}

const formatDateTime = (iso: string) =>
  new Date(iso).toLocaleString(undefined, { month: "short", day: "numeric", hour: "2-digit", minute: "2-digit" });

/** One game's line in the Game data card */
function gameDataLine(s: GameDataStatus): string {
  const game = s.is_poe2 ? "PoE2" : "PoE1";
  if (!s.installed) return `${game}: not found on this PC`;
  if (s.busy) return `${game}: ${s.busy}`;
  if (s.waiting_for_close) return `${game}: mods and tiers update when you close the game`;
  if (s.patched) return `${game}: a game update was found; updating shortly`;
  return s.read_at ? `${game}: up to date (game files read ${formatDateTime(s.read_at)})` : `${game}: up to date`;
}

/** Settings → Updates → Game data: what each game's data is, and "Update game data now"
 *  (game_data_refresh.rs: the trade site's stats, filters and leagues, then the game files) */
function GameDataCard() {
  const [games, setGames] = createSignal<GameDataStatus[]>([]);
  const [error, setError] = createSignal<string | null>(null);
  let unlisten: UnlistenFn | null = null;
  let disposed = false;

  onMount(async () => {
    const un = await listen<GameDataStatus[]>("game-data-status", (e) => setGames(e.payload));
    if (disposed) un(); else unlisten = un;
    try {
      setGames(await invoke<GameDataStatus[]>("get_game_data_status"));
    } catch (e) {
      setError(String(e));
    }
  });
  onCleanup(() => {
    disposed = true;
    unlisten?.();
  });

  const busy = () => games().some((g) => g.busy);
  /** Last outcomes worth showing: failures, and what's waiting */
  const notes = () => games().filter((g) => g.installed && g.message && !g.busy);

  const updateNow = async () => {
    setError(null);
    try {
      await invoke("update_game_data_now");
    } catch (e) {
      setError(String(e));
    }
  };

  return (
    <SettingsGroup title="Game data" tip={[{
      text: "Mods, tiers and item bases come from the game's own files; searchable stats, filters and leagues from the trade site. Agora updates them when it starts, after a game update (the game files once the game is closed), and when a league starts or ends.",
    }]}>
      <div class="updates-card">
        <div class="updates-card__main">
          <span class="updates-card__icon" aria-hidden="true">{busy() ? "↻" : "✓"}</span>
          <div class="updates-card__text">
            <div class="updates-card__title">{busy() ? "Updating game data…" : "Game data"}</div>
            <For each={games()}>
              {(g) => <div class="updates-card__sub" role={g.busy ? "status" : undefined}>{gameDataLine(g)}</div>}
            </For>
          </div>
          <div class="updates-card__actions">
            <button
              type="button"
              class="settings-btn"
              onClick={updateNow}
              disabled={busy()}
            >
              {busy() ? "Updating…" : "Update game data now"}
            </button>
          </div>
        </div>
        <For each={notes()}>
          {(g) => (
            <p class={`${g.ok === false ? "settings-alert" : "settings-hint"} updates-card__msg`} role={g.ok === false ? "alert" : "status"}>
              {(g.is_poe2 ? "PoE2: " : "PoE1: ") + g.message}
            </p>
          )}
        </For>
        <Show when={error()}>
          <p class="settings-alert updates-card__msg" role="alert">{error()}</p>
        </Show>
      </div>
    </SettingsGroup>
  );
}

interface Props {
  /** called when the check finds (or clears) an update, so the header pill can follow */
  onAvailableChange?: (info: UpdateInfo | null) => void;
}

const formatBytes = (n: number) =>
  n >= 1024 * 1024 ? `${(n / (1024 * 1024)).toFixed(1)} MB` : `${Math.round(n / 1024)} KB`;

export function UpdatesSection(props: Props) {
  const [status, setStatus] = createSignal<UpdateStatus | null>(null);
  const [available, setAvailable] = createSignal<UpdateInfo | null>(null);
  const [checking, setChecking] = createSignal(false);
  const [message, setMessage] = createSignal<string | null>(null);
  const [error, setError] = createSignal<string | null>(null);
  const [installing, setInstalling] = createSignal(false);
  const [progress, setProgress] = createSignal<UpdateProgress | null>(null);
  /** When "Check for updates" last answered (this session) */
  const [checkedAt, setCheckedAt] = createSignal<Date | null>(null);

  let unlisten: UnlistenFn | null = null;
  let disposed = false;

  const apply = (info: UpdateInfo | null) => {
    setAvailable(info);
    props.onAvailableChange?.(info);
  };

  onMount(async () => {
    const un = await listen<UpdateProgress>("update-progress", (e) => setProgress(e.payload));
    if (disposed) un(); else unlisten = un;
    try {
      const s = await invoke<UpdateStatus>("get_update_status");
      setStatus(s);
      setAvailable(s.available);
      setInstalling(s.installing);
    } catch (e) {
      setError(String(e));
    }
  });

  onCleanup(() => {
    disposed = true;
    unlisten?.();
  });

  const check = async () => {
    if (checking() || installing()) return;
    setChecking(true);
    setError(null);
    setMessage(null);
    try {
      const info = await invoke<UpdateInfo | null>("check_for_update");
      apply(info);
      setCheckedAt(new Date());
    } catch (e) {
      setError(String(e));
    } finally {
      setChecking(false);
    }
  };

  const install = async () => {
    if (installing()) return;
    setInstalling(true);
    setError(null);
    setMessage(null);
    setProgress(null);
    try {
      // On Windows this only returns on failure: Agora exits when the installer starts.
      await invoke("install_update");
      setMessage("Update installed. Restart Agora to finish.");
    } catch (e) {
      setError(String(e));
      apply(null);
    } finally {
      setInstalling(false);
    }
  };

  const percent = () => {
    const p = progress();
    if (!p || !p.total || !p.downloaded) return null;
    return Math.min(100, Math.round((p.downloaded / p.total) * 100));
  };

  const current = () => status()?.current_version ?? "…";
  const notConfigured = () => status()?.configured === false;
  /** Portable copy: the installer would install a second, regular copy, so the update is downloaded instead */
  const portable = () => status()?.portable === true;
  const openDownloadPage = () => {
    invoke("open_download_page").catch((e) => setError(String(e)));
  };
  /** The panel's headline: what's known, never "up to date" before a check said so */
  const title = () => {
    const a = available();
    if (a) return `Agora ${a.version} is available`;
    if (notConfigured()) return `Agora ${current()}`;
    if (checkedAt()) return "Agora is up to date";
    return `Agora ${current()}`;
  };
  const subtitle = () => {
    const a = available();
    if (a && portable()) return `You have ${current()} (portable). Download the new portable .zip and replace this folder; your settings are kept.`;
    if (a) return `You have ${current()}${a.date ? ` · released ${new Date(a.date).toLocaleDateString()}` : ""}`;
    if (notConfigured()) return "In-app updates aren't set up in this build.";
    const at = checkedAt();
    const kind = portable() ? " (portable)" : "";
    if (at) return `Version ${current()}${kind} · checked at ${at.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })}`;
    return portable() ? `Version ${current()} (portable) · Agora checks for a new version each time it starts.` : "Agora checks for a new version each time it starts.";
  };

  return (
    <div>
      <SettingsGroup title="Updates" tip={[{
        text: "Updates come from Agora's public releases page, are checked against Agora's signing key, and install in place. Your settings and data are kept.",
      }]}>
        <div class="updates-card" classList={{ "updates-card--available": !!available() }}>
          <div class="updates-card__main">
            <span class="updates-card__icon" aria-hidden="true">{available() ? "⬆" : checkedAt() ? "✓" : "↻"}</span>
            <div class="updates-card__text">
              <div class="updates-card__title">{title()}</div>
              <div class="updates-card__sub">{subtitle()}</div>
            </div>
            <div class="updates-card__actions">
              <Show
                when={available()}
                fallback={
                  <button
                    type="button"
                    class="settings-btn"
                    onClick={check}
                    disabled={checking() || installing() || notConfigured()}
                  >
                    {checking() ? "Checking…" : "Check for updates"}
                  </button>
                }
              >
                <Show
                  when={!portable()}
                  fallback={
                    <button type="button" class="settings-btn settings-btn--primary" onClick={openDownloadPage}>
                      Download the new version
                    </button>
                  }
                >
                  <button
                    type="button"
                    class="settings-btn settings-btn--primary"
                    onClick={install}
                    disabled={installing()}
                  >
                    {installing() ? "Updating…" : "Update now"}
                  </button>
                </Show>
              </Show>
            </div>
          </div>

          <Show when={installing()}>
            <div class="updates-card__progress">
              <div class="updates-section__progress">
                <div class="updates-section__bar" style={{ width: `${percent() ?? 0}%` }} />
              </div>
              <p class="settings-hint" role="status">
                {progress()?.done
                  ? "Starting the installer: Agora closes and opens again when the update is done."
                  : progress()?.downloaded
                    ? `Downloading… ${formatBytes(progress()!.downloaded!)}${progress()?.total ? ` of ${formatBytes(progress()!.total!)}` : ""}`
                    : "Downloading…"}
              </p>
            </div>
          </Show>
          <Show when={message()}>
            <p class="settings-success updates-card__msg" role="status">{message()}</p>
          </Show>
          <Show when={error()}>
            <p class="settings-alert updates-card__msg" role="alert">{error()}</p>
          </Show>
        </div>
      </SettingsGroup>

      <GameDataCard />

      {/* "What's new": below the group, on its own panel (the notes can be long) */}
      <Show when={available()?.notes}>
        {(notes) => <ReleaseNotes notes={notes()} version={available()!.version} />}
      </Show>

      {/* The last few releases, so what changed stays readable after updating */}
      <ReleaseHistory installed={status()?.current_version ?? null} />
    </div>
  );
}
