// Updater service - in-app updates via tauri-plugin-updater.
//
// Flow: check `latest.json` on Sweigh/Agora's latest release (endpoint +
// pubkey in tauri.conf.json > plugins.updater) -> if newer, remember the `Update` ->
// on user request download, verify the minisign signature against the pubkey,
// and run the NSIS installer with `/UPDATE /P /R` (passive, in place, relaunch).
// Our custom installer template (src-tauri/windows/installer.nsi) updates in
// place in /UPDATE mode. On Windows the plugin exits the process to let the
// installer replace the exe, so `install` only returns on failure.
//
// Everything runs in Rust behind Agora's own commands: the webview gets no
// updater plugin permissions.

use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Emitter};
use tauri_plugin_updater::{Update, UpdaterExt};

/// Set at startup: is `plugins.updater` present in tauri.conf.json?
static CONFIGURED: AtomicBool = AtomicBool::new(false);
/// The update found by the last check, kept for `install`.
static PENDING: Lazy<tokio::sync::Mutex<Option<Update>>> = Lazy::new(|| tokio::sync::Mutex::new(None));
/// One download/install at a time.
static INSTALLING: AtomicBool = AtomicBool::new(false);

/// Where a portable copy gets its new version (the latest release's
/// `Agora_<version>_portable.zip`). Fixed here, never taken from the page.
pub const RELEASES_URL: &str = "https://github.com/Sweigh/Agora/releases/latest";
/// The file next to Agora.exe that marks a portable copy (`scripts/release.ps1`
/// puts it in the portable zip; the installer never installs it)
pub const PORTABLE_MARKER: &str = "portable";

fn portable_marker_in(dir: &std::path::Path) -> bool {
    dir.join(PORTABLE_MARKER).is_file()
}

/// This copy runs from the portable zip: the installer must never run (it would
/// install a second, regular copy into Program Files instead of updating this one)
pub fn is_portable() -> bool {
    static PORTABLE: Lazy<bool> = Lazy::new(|| {
        std::env::current_exe().ok().and_then(|exe| exe.parent().map(portable_marker_in)).unwrap_or(false)
    });
    *PORTABLE
}

pub fn set_configured(configured: bool) {
    CONFIGURED.store(configured, Ordering::SeqCst);
}

pub fn is_configured() -> bool {
    CONFIGURED.load(Ordering::SeqCst)
}

#[derive(Debug, Clone, Serialize)]
pub struct UpdateInfo {
    pub version: String,
    pub current_version: String,
    /// Release notes from latest.json (`notes`)
    pub notes: Option<String>,
    /// RFC 3339 publish date from latest.json (`pub_date`)
    pub date: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct UpdateStatus {
    pub current_version: String,
    pub configured: bool,
    /// Portable copy: updates are downloaded by hand (`RELEASES_URL`), never installed
    pub portable: bool,
    pub available: Option<UpdateInfo>,
    pub installing: bool,
}

fn info_of(u: &Update) -> UpdateInfo {
    UpdateInfo {
        version: u.version.clone(),
        current_version: u.current_version.clone(),
        notes: u.body.clone().filter(|n| !n.trim().is_empty()),
        date: u
            .date
            .and_then(|d| chrono::DateTime::from_timestamp(d.unix_timestamp(), 0))
            .map(|d| d.to_rfc3339()),
    }
}

/// Ask the endpoint for a newer version. Remembers it for `install`.
pub async fn check(app: &AppHandle) -> Result<Option<UpdateInfo>, String> {
    if !is_configured() {
        return Err("In-app updates are not configured in this build.".to_string());
    }
    let updater = app.updater().map_err(|e| format!("Updater unavailable: {}", e))?;
    let found = updater
        .check()
        .await
        .map_err(|e| format!("Could not check for updates: {}", e))?;
    let info = found.as_ref().map(info_of);
    match &info {
        Some(i) => println!("[Updater] Update available: {} -> {}", i.current_version, i.version),
        None => println!("[Updater] Agora is up to date"),
    }
    *PENDING.lock().await = found;
    Ok(info)
}

pub async fn status(app: &AppHandle) -> UpdateStatus {
    UpdateStatus {
        current_version: app.package_info().version.to_string(),
        configured: is_configured(),
        portable: is_portable(),
        available: PENDING.lock().await.as_ref().map(info_of),
        installing: INSTALLING.load(Ordering::SeqCst),
    }
}

/// Agora's releases on GitHub's API (public, no login; unauthenticated callers get
/// 60 requests an hour per IP, so the answer is kept for the session)
const RELEASES_API_URL: &str = "https://api.github.com/repos/Sweigh/Agora/releases?per_page=10";
/// How many releases Settings → Updates lists
const RELEASE_HISTORY_KEPT: usize = 5;
static RELEASE_HISTORY: Lazy<tokio::sync::Mutex<Option<Vec<ReleaseNotesEntry>>>> =
    Lazy::new(|| tokio::sync::Mutex::new(None));

/// One published release: its version, date and notes (the release's Markdown)
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct ReleaseNotesEntry {
    pub version: String,
    /// RFC 3339 publish date
    pub date: Option<String>,
    pub notes: String,
}

#[derive(Deserialize)]
struct GithubRelease {
    tag_name: String,
    published_at: Option<String>,
    body: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
}

/// The newest published releases (no drafts or pre-releases), newest first
fn parse_release_history(body: &str) -> Result<Vec<ReleaseNotesEntry>, String> {
    let releases: Vec<GithubRelease> =
        serde_json::from_str(body).map_err(|e| format!("Couldn't read the release list: {}", e))?;
    Ok(releases
        .into_iter()
        .filter(|r| !r.draft && !r.prerelease)
        .take(RELEASE_HISTORY_KEPT)
        .map(|r| ReleaseNotesEntry {
            version: r.tag_name.trim_start_matches('v').to_string(),
            date: r.published_at,
            notes: r.body.unwrap_or_default().trim().to_string(),
        })
        .collect())
}

/// The last few releases' notes, for Settings → Updates. Fetched once a session
/// (when the tab first asks); a failure isn't kept, so the next visit tries again.
pub async fn release_history() -> Result<Vec<ReleaseNotesEntry>, String> {
    let mut cache = RELEASE_HISTORY.lock().await;
    if let Some(history) = cache.as_ref() {
        return Ok(history.clone());
    }
    let response = super::http::client()
        .get(RELEASES_API_URL)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| format!("Couldn't reach GitHub: {}", e))?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!("GitHub answered {} for the release list", status));
    }
    let body = response.text().await.map_err(|e| format!("Couldn't read the release list: {}", e))?;
    let history = parse_release_history(&body)?;
    *cache = Some(history.clone());
    Ok(history)
}

struct InstallingGuard;
impl Drop for InstallingGuard {
    fn drop(&mut self) {
        INSTALLING.store(false, Ordering::SeqCst);
    }
}

/// Download, verify and install the pending update (checking first if none
/// is pending). Emits `update-progress` {downloaded, total} while downloading
/// and {done: true} when the download finished. On Windows the process exits
/// when the installer starts; an Err means nothing was installed.
pub async fn install(app: &AppHandle) -> Result<(), String> {
    if is_portable() {
        return Err("This is the portable version of Agora: download the new one from the releases page.".to_string());
    }
    if INSTALLING.swap(true, Ordering::SeqCst) {
        return Err("An update is already being installed.".to_string());
    }
    let _guard = InstallingGuard;

    let pending = PENDING.lock().await.take();
    let update = match pending {
        Some(u) => u,
        None => {
            check(app).await?;
            PENDING
                .lock()
                .await
                .take()
                .ok_or_else(|| "Agora is already up to date.".to_string())?
        }
    };
    println!("[Updater] Downloading {} ...", update.version);

    let progress_app = app.clone();
    let done_app = app.clone();
    let mut downloaded: u64 = 0;
    let result = update
        .download_and_install(
            move |chunk, total| {
                downloaded += chunk as u64;
                let _ = progress_app.emit(
                    "update-progress",
                    serde_json::json!({ "downloaded": downloaded, "total": total }),
                );
            },
            move || {
                println!("[Updater] Download complete, starting installer");
                let _ = done_app.emit("update-progress", serde_json::json!({ "done": true }));
            },
        )
        .await;

    match result {
        Ok(()) => Ok(()), // non-Windows: installed; Windows never gets here
        Err(e) => {
            // Forget it: the next attempt checks the endpoint again
            *PENDING.lock().await = None;
            Err(format!("Update failed: {}", e))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_history_skips_drafts_and_keeps_the_newest() {
        let body = r#"[
            {"tag_name":"v1.1.0","published_at":null,"body":"draft","draft":true,"prerelease":false},
            {"tag_name":"v1.0.9-beta","published_at":null,"body":"beta","draft":false,"prerelease":true},
            {"tag_name":"v1.0.6","published_at":"2026-12-10T00:00:00Z","body":"  ## Fixes\n\n- six  ","draft":false,"prerelease":false},
            {"tag_name":"v1.0.5","published_at":"2026-12-09T00:00:00Z","body":null,"draft":false,"prerelease":false},
            {"tag_name":"v1.0.4","published_at":null,"body":"4","draft":false,"prerelease":false},
            {"tag_name":"v1.0.3","published_at":null,"body":"3","draft":false,"prerelease":false},
            {"tag_name":"v1.0.2","published_at":null,"body":"2","draft":false,"prerelease":false},
            {"tag_name":"v1.0.1","published_at":null,"body":"1","draft":false,"prerelease":false}
        ]"#;
        let history = parse_release_history(body).unwrap();
        let versions: Vec<&str> = history.iter().map(|r| r.version.as_str()).collect();
        assert_eq!(versions, ["1.0.6", "1.0.5", "1.0.4", "1.0.3", "1.0.2"]);
        assert_eq!(history[0].notes, "## Fixes\n\n- six");
        assert_eq!(history[0].date.as_deref(), Some("2026-12-10T00:00:00Z"));
        assert_eq!(history[1].notes, "", "a release without notes");
        assert!(parse_release_history("{\"message\":\"API rate limit exceeded\"}").is_err());
    }

    #[test]
    fn portable_copies_are_recognised_by_their_marker_file() {
        let dir = std::env::temp_dir().join(format!("agora-portable-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert!(!portable_marker_in(&dir), "no marker: an installed copy");
        std::fs::create_dir_all(dir.join(PORTABLE_MARKER)).unwrap();
        assert!(!portable_marker_in(&dir), "a folder of that name isn't the marker");
        std::fs::remove_dir_all(dir.join(PORTABLE_MARKER)).unwrap();
        std::fs::write(dir.join(PORTABLE_MARKER), "Agora portable").unwrap();
        assert!(portable_marker_in(&dir), "the marker file: a portable copy");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
