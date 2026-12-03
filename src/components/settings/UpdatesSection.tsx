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
import { SettingRow, SettingsGroup } from "./SettingHelp";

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
      <SettingsGroup title="Updates" tip={[{
        text: "Agora checks for a new version once at startup. Updates are downloaded from Agora's public releases page, verified with Agora's signing key, and installed in place. Your settings and data are kept.",
      }]}>
        <SettingRow
          label="Installed Version"
          status={<span class="settings-status">{status()?.current_version ?? "…"}</span>}
          note={status()?.configured === false
            ? <p class="settings-hint">In-app updates are not configured in this build.</p>
            : undefined}
        >
          <button
            type="button"
            class="settings-btn"
            onClick={check}
            disabled={checking() || installing() || status()?.configured === false}
          >
            {checking() ? "Checking…" : "Check for updates"}
          </button>
        </SettingRow>

        <Show when={available()}>
          {(info) => (
            <SettingRow
              label={`Agora ${info().version} is available`}
              status={
                <Show when={info().date}>
                  {(d) => <span class="settings-hint">{new Date(d()).toLocaleDateString()}</span>}
                </Show>
              }
              note={installing() ? (
                <>
                  <div class="updates-section__progress">
                    <div class="updates-section__bar" style={{ width: `${percent() ?? 0}%` }} />
                  </div>
                  <p class="settings-hint" role="status">
                    {progress()?.done
                      ? "Starting the installer — Agora will close and reopen when the update is done."
                      : progress()?.downloaded
                        ? `Downloading… ${formatBytes(progress()!.downloaded!)}${progress()?.total ? ` of ${formatBytes(progress()!.total!)}` : ""}`
                        : "Downloading…"}
                  </p>
                </>
              ) : undefined}
            >
              <button
                type="button"
                class="settings-btn settings-btn--primary"
                onClick={install}
                disabled={installing()}
              >
                {installing() ? "Updating…" : "Update now"}
              </button>
            </SettingRow>
          )}
        </Show>
      </SettingsGroup>

      <Show when={message()}>
        <p class="settings-success" role="status">{message()}</p>
      </Show>
      <Show when={error()}>
        <p class="settings-alert" role="alert">{error()}</p>
      </Show>

      {/* "What's new": below the group, on its own panel (the notes can be long) */}
      <Show when={available()?.notes}>
        {(notes) => <ReleaseNotes notes={notes()} version={available()!.version} />}
      </Show>
    </div>
  );
}
