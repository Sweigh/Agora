// Updater service - in-app updates via tauri-plugin-updater.
//
// Flow: check `latest.json` on the source repo's latest release, else on the
// old releases repo (endpoints, tried in order, + pubkey in tauri.conf.json >
// plugins.updater) -> if newer, remember the `Update` ->
// on user request download, verify the minisign signature against the pubkey,
// and run the NSIS installer with `/UPDATE /P /R` (passive, in place, relaunch).
// Our custom installer template (src-tauri/windows/installer.nsi) updates in
// place in /UPDATE mode. On Windows the plugin exits the process to let the
// installer replace the exe, so `install` only returns on failure.
//
// Everything runs in Rust behind Agora's own commands: the webview gets no
// updater plugin permissions.

use once_cell::sync::Lazy;
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Emitter};
use tauri_plugin_updater::{Update, UpdaterExt};

/// Set at startup: is `plugins.updater` present in tauri.conf.json?
static CONFIGURED: AtomicBool = AtomicBool::new(false);
/// The update found by the last check, kept for `install`.
static PENDING: Lazy<tokio::sync::Mutex<Option<Update>>> = Lazy::new(|| tokio::sync::Mutex::new(None));
/// One download/install at a time.
static INSTALLING: AtomicBool = AtomicBool::new(false);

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
        available: PENDING.lock().await.as_ref().map(info_of),
        installing: INSTALLING.load(Ordering::SeqCst),
    }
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
