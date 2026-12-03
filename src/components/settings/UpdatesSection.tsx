/**
 * UpdatesSection - Settings > Updates: current version, manual check, and
 * download + install with progress. All updater work happens in Rust
 * (services/updater_service.rs); on Windows Agora exits when the installer
 * starts and the installer relaunches it.
 */

import { createSignal, For, onCleanup, onMount, Show } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { UpdateInfo, UpdateProgress, UpdateStatus } from "../../types/update";
import { parseReleaseNotes, type InlinePart } from "../../utils/releaseNotes";

/** One line of notes text with its **bold** / `code` parts */
function Inline(p: { parts: InlinePart[] }) {
  return (
    <For each={p.parts}>
      {(part) => (part.bold ? <strong>{part.text}</strong> : part.code ? <code>{part.text}</code> : part.text)}
    </For>
  );
}

/** The release notes (Markdown in latest.json) as headings, lists and paragraphs */
function ReleaseNotes(p: { notes: string; version: string }) {
  const blocks = () => parseReleaseNotes(p.notes);
  return (
    <section class="updates-notes" aria-label={`What's new in Agora ${p.version}`}>
      <h4 class="updates-notes__title">What's new</h4>
      <For each={blocks()}>
        {(b) =>
          b.kind === "heading" ? (
            <h5 class="updates-notes__heading"><Inline parts={b.parts} /></h5>
          ) : b.kind === "list" ? (
            <ul class="updates-notes__list">
              <For each={b.items}>{(item) => <li><Inline parts={item} /></li>}</For>
            </ul>
          ) : (
            <p class="updates-notes__para"><Inline parts={b.parts} /></p>
          )
        }
      </For>
    </section>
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
      if (!info) setMessage("Agora is up to date.");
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

  return (
    <div>
      <h3 class="settings-section-title">Updates</h3>
      <p class="settings-section-desc">
        Agora checks for a new version once at startup. Updates are downloaded from Agora's public
        releases page, verified with Agora's signing key, and installed in place — your settings and
        data are kept.
      </p>

      <div class="updates-section__row">
        <span class="text-sm text-poe-text">
          Installed version: <strong>{status()?.current_version ?? "…"}</strong>
        </span>
        <button
          class="px-3 py-1.5 bg-poe-accent/20 hover:bg-poe-accent/30 border border-poe-accent/50 rounded text-sm text-poe-accent-text transition-colors disabled:opacity-50"
          onClick={check}
          disabled={checking() || installing() || status()?.configured === false}
        >
          {checking() ? "Checking…" : "Check for updates"}
        </button>
      </div>

      <Show when={status()?.configured === false}>
        <p class="text-xs text-poe-muted mt-2">In-app updates are not configured in this build.</p>
      </Show>

      <Show when={available()}>
        {(info) => (
          <div class="updates-section__available">
            <div class="updates-section__row">
              <span class="text-sm text-poe-text">
                <strong>Agora {info().version}</strong> is available
                <Show when={info().date}>
                  {(d) => <span class="text-poe-muted"> · {new Date(d()).toLocaleDateString()}</span>}
                </Show>
              </span>
              <button
                class="px-3 py-1.5 bg-green-600/30 hover:bg-green-600/40 border border-green-500/60 rounded text-sm text-green-300 transition-colors disabled:opacity-50"
                onClick={install}
                disabled={installing()}
              >
                {installing() ? "Updating…" : "Update now"}
              </button>
            </div>
            <Show when={info().notes}>
              {(notes) => <ReleaseNotes notes={notes()} version={info().version} />}
            </Show>
            <Show when={installing()}>
              <div class="updates-section__progress">
                <div class="updates-section__bar" style={{ width: `${percent() ?? 0}%` }} />
              </div>
              <p class="text-xs text-poe-muted mt-1">
                {progress()?.done
                  ? "Starting the installer — Agora will close and reopen when the update is done."
                  : progress()?.downloaded
                    ? `Downloading… ${formatBytes(progress()!.downloaded!)}${progress()?.total ? ` of ${formatBytes(progress()!.total!)}` : ""}`
                    : "Downloading…"}
              </p>
            </Show>
          </div>
        )}
      </Show>

      <Show when={message()}>
        <p class="text-sm text-green-400 mt-3">{message()}</p>
      </Show>
      <Show when={error()}>
        <p class="text-sm text-red-400 mt-3">{error()}</p>
      </Show>
    </div>
  );
}
