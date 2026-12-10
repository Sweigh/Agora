//! Game data kept current while Agora runs (features-app.md "Game Data Updates").
//!
//! - **Update game data now** (Settings → Updates, `update_now`): downloads GGG's
//!   trade data again and re-reads the game files, for each installed game.
//! - **The patch watcher** (`start_watcher`): every 2 minutes it looks at the
//!   game's data file (size + modified time). When a patch has changed it and the
//!   file has stopped changing, GGG's trade data is downloaded again right away
//!   (that doesn't need the game closed), and the game files are read once the
//!   game is closed. It also re-checks GGG's league list every 30 minutes, so a
//!   league that starts or ends while Agora runs is handled without a restart.
//!
//! Startup (`lib.rs`) still does the same work at launch; this covers the rest of
//! the session. One run at a time (`RUN_LOCK`). GGG's `/data/*` downloads aren't
//! rate-limited endpoints (startup has always fetched them directly); they're
//! bounded here instead: at most once per `TRADE_DATA_MIN_GAP` per game, and the
//! league list once per `LEAGUES_EVERY`.

use once_cell::sync::Lazy;
use serde::Serialize;
use std::sync::Mutex;
use std::time::{Duration, Instant, UNIX_EPOCH};
use tauri::{AppHandle, Emitter};

use crate::services::{
    self, area_mod_service, base_service, config_service, currency_service, filter_service,
    game_data_service, gem_data_service, league_service, stat_tier_service,
};

/// How often the watcher looks at the game files
const WATCH_EVERY: Duration = Duration::from_secs(120);
/// How often the watcher re-checks GGG's league list
const LEAGUES_EVERY: Duration = Duration::from_secs(30 * 60);
/// GGG's trade data for one game is downloaded at most this often outside startup
const TRADE_DATA_MIN_GAP: Duration = Duration::from_secs(5 * 60);

/// One run at a time (the button, the watcher, the league check)
static RUN_LOCK: Lazy<tokio::sync::Mutex<()>> = Lazy::new(|| tokio::sync::Mutex::new(()));

/// What the watcher remembers about one game
#[derive(Default)]
struct GameWatch {
    /// The data file's (size, modified) at the last look: unchanged twice in a
    /// row means a patch has finished writing it
    last_stamp: Option<(u64, u64)>,
    /// The game version whose trade data was already refreshed (once per patch)
    trade_refreshed_for: Option<(u64, u64)>,
    trade_refreshed_at: Option<Instant>,
    /// "Update game data now" found the game running: read the files once it closes
    forced_pending: bool,
    /// The step running now, for Settings → Updates
    busy: Option<String>,
    /// How the last run ended (Settings → Updates)
    message: Option<String>,
    ok: Option<bool>,
}

static WATCH: Lazy<Mutex<[GameWatch; 2]>> = Lazy::new(|| Mutex::new([GameWatch::default(), GameWatch::default()]));

fn with_watch<R>(is_poe2: bool, f: impl FnOnce(&mut GameWatch) -> R) -> R {
    let mut guard = WATCH.lock().unwrap_or_else(|e| e.into_inner());
    f(&mut guard[is_poe2 as usize])
}

fn label(is_poe2: bool) -> &'static str {
    if is_poe2 { "PoE2" } else { "PoE1" }
}

fn install_path(is_poe2: bool) -> Option<String> {
    if is_poe2 { config_service::get_poe2_install_path() } else { config_service::get_poe1_install_path() }
}

/// One game's state for Settings → Updates (`get_game_data_status`, `game-data-status`)
#[derive(Debug, Clone, Serialize)]
pub struct GameDataStatus {
    pub is_poe2: bool,
    /// The game's files were found (install path known)
    pub installed: bool,
    pub game_running: bool,
    /// The game changed since its files were last read (a patch)
    pub patched: bool,
    /// Patched (or asked for) but the game is running: read when it closes
    pub waiting_for_close: bool,
    /// The step running now
    pub busy: Option<String>,
    /// When the game files were last read (RFC 3339)
    pub read_at: Option<String>,
    /// How the last update ended
    pub message: Option<String>,
    pub ok: Option<bool>,
}

/// When the game files were last read: the fingerprint file is written by each successful extraction
fn read_at(is_poe2: bool) -> Option<String> {
    let name = if is_poe2 { "GameDataFingerprintTwo.json" } else { "GameDataFingerprint.json" };
    let path = dirs::config_dir()?.join("Agora").join("Data").join(name);
    let secs = std::fs::metadata(path).ok()?.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_secs();
    chrono::DateTime::from_timestamp(secs as i64, 0).map(|d| d.to_rfc3339())
}

pub fn status() -> Vec<GameDataStatus> {
    [true, false]
        .into_iter()
        .map(|is_poe2| {
            let path = install_path(is_poe2).filter(|p| game_data_service::game_source_stamp(p).is_some());
            let installed = path.is_some();
            let game_running = path.as_deref().is_some_and(|p| game_data_service::is_game_running(is_poe2, p));
            let patched = path.as_deref().is_some_and(|p| game_data_service::game_changed_since_extraction(is_poe2, p));
            let (busy, message, ok, forced) =
                with_watch(is_poe2, |w| (w.busy.clone(), w.message.clone(), w.ok, w.forced_pending));
            GameDataStatus {
                is_poe2,
                installed,
                game_running,
                patched,
                waiting_for_close: game_running && (patched || forced) && busy.is_none(),
                busy,
                read_at: if installed { read_at(is_poe2) } else { None },
                message,
                ok,
            }
        })
        .collect()
}

fn emit_status(app: &AppHandle) {
    let _ = app.emit("game-data-status", status());
}

fn set_busy(app: &AppHandle, is_poe2: bool, step: Option<&str>) {
    with_watch(is_poe2, |w| w.busy = step.map(str::to_string));
    emit_status(app);
}

fn set_outcome(is_poe2: bool, ok: bool, message: String) {
    with_watch(is_poe2, |w| {
        w.ok = Some(ok);
        w.message = Some(message);
    });
}

/// What one run found, for the toasts
#[derive(Default)]
struct News {
    ended: Vec<(&'static str, league_service::EndedLeague)>,
    new: Vec<(&'static str, bool, Vec<league_service::LeagueResult>)>,
    leagues_changed: bool,
}

/// GGG's league list again: an ended league is replaced, new ones are offered
async fn check_leagues(is_poe2: bool, news: &mut News) -> Result<(), String> {
    league_service::refresh_leagues(is_poe2).await?;
    news.leagues_changed = true;
    if let Some(change) = league_service::retire_ended_league(is_poe2) {
        news.ended.push((label(is_poe2), change));
    }
    let new = league_service::note_new_leagues(is_poe2);
    if !new.is_empty() {
        news.new.push((label(is_poe2), is_poe2, new));
    }
    Ok(())
}

/// GGG's trade data for one game: searchable stats, filter definitions, leagues,
/// currency, item bases (gems). Each part keeps its current copy on failure.
/// Skipped (Ok(false)) when it ran less than `TRADE_DATA_MIN_GAP` ago.
async fn refresh_trade_data(app: &AppHandle, is_poe2: bool, news: &mut News) -> Result<bool, String> {
    let recent = with_watch(is_poe2, |w| w.trade_refreshed_at.is_some_and(|t| t.elapsed() < TRADE_DATA_MIN_GAP));
    if recent {
        return Ok(false);
    }
    set_busy(app, is_poe2, Some("Downloading the trade site's stats and filters…"));
    with_watch(is_poe2, |w| w.trade_refreshed_at = Some(Instant::now()));
    let stats = filter_service::refresh_filter_data(is_poe2).await;
    if let Err(e) = services::trade_filter_defs_service::refresh(is_poe2).await {
        println!("[GameDataRefresh] {} filter definitions: {}", label(is_poe2), e);
    }
    if let Err(e) = check_leagues(is_poe2, news).await {
        println!("[GameDataRefresh] {} leagues: {}", label(is_poe2), e);
    }
    if let Err(e) = currency_service::refresh_currency_data(is_poe2).await {
        println!("[GameDataRefresh] {} currency: {}", label(is_poe2), e);
    }
    if let Err(e) = gem_data_service::refresh_gem_data(is_poe2).await {
        println!("[GameDataRefresh] {} items: {}", label(is_poe2), e);
    }
    // New stats change the links from trade stats to tiers (rebuilt only if Filters changed)
    let _ = tauri::async_runtime::spawn_blocking(move || stat_tier_service::rebuild_bridge(is_poe2)).await;
    stats.map(|_| true)
}

/// Read the game files again (Agora.Json) and swap in the new bases and tiers
async fn extract(app: &AppHandle, is_poe2: bool, path: String) -> Result<(), String> {
    set_busy(app, is_poe2, Some("Reading the game files (about a minute)…"));
    let defs = crate::current_dat_definitions(is_poe2).await;
    game_data_service::update_game_data_async(is_poe2, path, defs).await?;
    if let Err(e) = base_service::reload_base_data(is_poe2) {
        println!("[GameDataRefresh] {} bases not reloaded: {}", label(is_poe2), e);
    }
    set_busy(app, is_poe2, Some("Loading the new mod tiers…"));
    match tauri::async_runtime::spawn_blocking(move || stat_tier_service::reload(is_poe2)).await {
        Ok(Ok(count)) => println!("[GameDataRefresh] {} tiers reloaded ({} stat tier patterns)", label(is_poe2), count),
        Ok(Err(e)) => println!("[GameDataRefresh] {} tiers not reloaded: {}", label(is_poe2), e),
        Err(e) => println!("[GameDataRefresh] {} tier reload panicked: {}", label(is_poe2), e),
    }
    Ok(())
}

/// How a run treats the game files
#[derive(Clone, Copy, PartialEq)]
enum ReadFiles {
    /// Only if the game changed and its last attempt didn't fail recently (the watcher)
    IfNeeded,
    /// Always (the button): an up-to-date or recently failed game is read again
    Always,
}

/// Everything one game needs after a patch or a click. The game files wait while
/// the game runs. Returns what to say in a toast: (ok, message) when the files were read.
async fn update_game(app: &AppHandle, is_poe2: bool, trade: bool, files: ReadFiles, news: &mut News) -> Option<(bool, String)> {
    let game = label(is_poe2);
    // The game's files, if Agora found the game (the trade data doesn't need them)
    let path = install_path(is_poe2).filter(|p| game_data_service::game_source_stamp(p).is_some());

    let mut trade_note = None;
    if trade {
        match refresh_trade_data(app, is_poe2, news).await {
            Ok(_) => {}
            Err(e) => trade_note = Some(format!("The trade site's stats couldn't be downloaded ({}); the previous ones stay.", e)),
        }
        let _ = app.emit("game-data-refreshed", is_poe2);
    }

    let needed = match (&path, files) {
        (None, _) => false,
        (Some(_), ReadFiles::Always) => true,
        (Some(path), ReadFiles::IfNeeded) => {
            game_data_service::game_changed_since_extraction(is_poe2, path)
                && matches!(game_data_service::data_status(is_poe2, path), game_data_service::DataStatus::NeedsUpdate)
        }
    };
    let mut toast = None;
    if let (true, Some(path)) = (needed, path) {
        if game_data_service::is_game_running(is_poe2, &path) {
            with_watch(is_poe2, |w| w.forced_pending |= files == ReadFiles::Always);
            set_outcome(is_poe2, true, format!("Mods and tiers update when you close {}.", game));
        } else {
            with_watch(is_poe2, |w| w.forced_pending = false);
            match extract(app, is_poe2, path.clone()).await {
                Ok(()) => {
                    // Map / waystone mods come from RePoE, which may follow the patch later
                    if area_mod_service::recheck_map_mod_data(is_poe2).await {
                        crate::map_popup::marks_changed();
                        let _ = app.emit("area-mods-updated", is_poe2);
                    }
                    let msg = "Mods, tiers and item bases now match the game's files.".to_string();
                    set_outcome(is_poe2, trade_note.is_none(), trade_note.clone().unwrap_or_else(|| msg.clone()));
                    toast = Some((true, msg));
                }
                Err(e) => {
                    let msg = format!("Reading the game files failed: {}. The previous mods and tiers stay; Agora tries again later.", e);
                    set_outcome(is_poe2, false, msg.clone());
                    toast = Some((false, msg));
                }
            }
            let _ = app.emit("game-data-refreshed", is_poe2);
        }
    } else if let Some(note) = trade_note {
        set_outcome(is_poe2, false, note);
    } else if trade {
        set_outcome(is_poe2, true, "The trade site's stats and filters are up to date.".to_string());
    }
    set_busy(app, is_poe2, None);
    toast
}

/// The toasts after a run: what happened to the game files, then the leagues
async fn announce(app: &AppHandle, files: Vec<(bool, bool, String)>, news: News) {
    if news.leagues_changed {
        let _ = app.emit_to("main", "leagues-updated", ());
    }
    for (is_poe2, ok, message) in files {
        let title = if ok {
            format!("Agora: {} game data updated", label(is_poe2))
        } else {
            format!("Agora: {} game data not updated", label(is_poe2))
        };
        crate::show_toast_window(app, title, message, if ok { "success" } else { "warning" }.to_string(), 6000).await;
    }
    let results = crate::StartupResults { ended_leagues: news.ended, new_leagues: news.new, ..Default::default() };
    let ended: Vec<String> = results
        .ended_leagues
        .iter()
        .map(|(game, c)| format!("{} league {} has ended: now using {}", game, c.ended, c.now))
        .collect();
    let base = crate::StartupNotification {
        title: "Agora".to_string(),
        message: ended.join("\n"),
        notification_type: if ended.is_empty() { "success" } else { "warning" }.to_string(),
    };
    if let Some((n, action)) = results.new_league_notification(&base, config_service::get_last_game_is_poe2()) {
        crate::show_toast_window_with_action(app, n.title, n.message, n.notification_type, 12000, Some(action)).await;
    } else if !ended.is_empty() {
        crate::show_toast_window(app, "Agora: League ended".to_string(), base.message, base.notification_type, 8000).await;
    }
}

/// "Update game data now": every installed game, trade data and game files.
/// Runs in the background; Settings follows `game-data-status`.
pub fn update_now(app: AppHandle) -> Result<(), String> {
    let guard = RUN_LOCK.try_lock().map_err(|_| "An update is already running.".to_string())?;
    tauri::async_runtime::spawn(async move {
        let _guard = guard;
        let mut news = News::default();
        for is_poe2 in [true, false] {
            // The click asks for it: trade data even if the watcher refreshed it a moment ago
            with_watch(is_poe2, |w| w.trade_refreshed_at = None);
            // Its outcome shows in Settings, where the click came from: no toast for it
            let _ = update_game(&app, is_poe2, true, ReadFiles::Always, &mut news).await;
        }
        emit_status(&app);
        announce(&app, Vec::new(), news).await;
    });
    Ok(())
}

#[derive(Debug, PartialEq)]
enum WatchAction {
    Nothing,
    /// Update the game: its trade data too when `trade` (game files only if it isn't running)
    Update { trade: bool },
}

/// One look at one game. `settled`: its data file unchanged since the last look
/// (not mid-patch); `changed`: different from when its files were last read;
/// `forced`: the button found it running; `trade_done`: this version's trade data
/// was already downloaded. The trade data comes once per version, right away; the
/// game files only once the game is closed.
fn watch_decision(settled: bool, changed: bool, forced: bool, trade_done: bool, running: bool) -> WatchAction {
    if !settled || !(changed || forced) {
        return WatchAction::Nothing;
    }
    let trade = changed && !trade_done;
    if !trade && running {
        return WatchAction::Nothing; // waiting for the game to close
    }
    WatchAction::Update { trade }
}

/// The patch watcher and the league re-check, for the rest of the session
pub fn start_watcher(app: AppHandle) {
    // Startup has just downloaded the trade data for the game as it is now: the
    // watcher starts from there (no second download if its files are still to read)
    for is_poe2 in [true, false] {
        let stamp = install_path(is_poe2).and_then(|p| game_data_service::game_source_stamp(&p));
        with_watch(is_poe2, |w| {
            w.last_stamp = stamp;
            w.trade_refreshed_for = stamp;
            w.trade_refreshed_at = Some(Instant::now());
        });
    }
    tauri::async_runtime::spawn(async move {
        let mut last_league_check = Instant::now();
        loop {
            tokio::time::sleep(WATCH_EVERY).await;
            let Ok(_guard) = RUN_LOCK.try_lock() else { continue };
            let mut news = News::default();
            let mut files = Vec::new();
            // Something for Settings → Updates to show (a game changed, or a run)
            let mut worth_status = false;

            for is_poe2 in [true, false] {
                let Some(path) = install_path(is_poe2) else { continue };
                let Some(stamp) = game_data_service::game_source_stamp(&path) else { continue };
                let settled = with_watch(is_poe2, |w| {
                    let settled = w.last_stamp == Some(stamp);
                    w.last_stamp = Some(stamp);
                    settled
                });
                let changed = game_data_service::game_changed_since_extraction(is_poe2, &path);
                let forced = with_watch(is_poe2, |w| w.forced_pending);
                worth_status |= changed || forced;
                if !settled || !(changed || forced) {
                    continue; // still being patched, or nothing to do (no process scan)
                }
                let trade_done = with_watch(is_poe2, |w| w.trade_refreshed_for == Some(stamp));
                let running = game_data_service::is_game_running(is_poe2, &path);
                let WatchAction::Update { trade } = watch_decision(settled, changed, forced, trade_done, running) else {
                    continue;
                };
                if trade {
                    with_watch(is_poe2, |w| w.trade_refreshed_for = Some(stamp));
                    println!("[GameDataRefresh] {} changed since its files were read: updating", label(is_poe2));
                }
                let mode = if forced { ReadFiles::Always } else { ReadFiles::IfNeeded };
                if let Some((ok, msg)) = update_game(&app, is_poe2, trade, mode, &mut news).await {
                    files.push((is_poe2, ok, msg));
                } else if trade && running {
                    // Patched while running: say what happened and what waits
                    files.push((
                        is_poe2,
                        true,
                        format!(
                            "The trade site's stats are updated. Mods and tiers update when you close {}.",
                            label(is_poe2)
                        ),
                    ));
                }
            }

            // GGG's league list: a league starting or ending mid-session
            if last_league_check.elapsed() >= LEAGUES_EVERY {
                last_league_check = Instant::now();
                for is_poe2 in [true, false] {
                    let before = news.new.len();
                    if let Err(e) = check_leagues(is_poe2, &mut news).await {
                        println!("[GameDataRefresh] {} league check: {}", label(is_poe2), e);
                        continue;
                    }
                    // A new league brings its own stats and filters
                    if news.new.len() > before {
                        let mut ignored = News::default();
                        let _ = update_game(&app, is_poe2, true, ReadFiles::IfNeeded, &mut ignored).await;
                    }
                }
            }

            if worth_status || !files.is_empty() {
                emit_status(&app);
            }
            if !files.is_empty() || !news.new.is_empty() || !news.ended.is_empty() || news.leagues_changed {
                announce(&app, files, news).await;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_patch_is_followed_step_by_step() {
        use WatchAction::*;
        // Nothing changed: nothing to do
        assert_eq!(watch_decision(true, false, false, false, false), Nothing);
        // The patch is still being written: wait
        assert_eq!(watch_decision(false, true, false, false, true), Nothing);
        // Patched, game running: the trade data now, the files later
        assert_eq!(watch_decision(true, true, false, false, true), Update { trade: true });
        // Next looks, still running: nothing new
        assert_eq!(watch_decision(true, true, false, true, true), Nothing);
        // The game closed: the files, without downloading the trade data again
        assert_eq!(watch_decision(true, true, false, true, false), Update { trade: false });
        // Patched while Agora wasn't looking, game closed: both at once
        assert_eq!(watch_decision(true, true, false, false, false), Update { trade: true });
    }

    #[test]
    fn a_click_while_the_game_runs_waits_for_it_to_close() {
        use WatchAction::*;
        // "Update game data now" found the game running (no patch): wait, then read
        assert_eq!(watch_decision(true, false, true, false, true), Nothing);
        assert_eq!(watch_decision(true, false, true, false, false), Update { trade: false });
    }
}
