use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::thread;
use std::time::{Duration, Instant};
use tauri::{Emitter, Manager, Window};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri_plugin_clipboard_manager::ClipboardExt;
use once_cell::sync::OnceCell;

// Global hotkey crate - provides proper key suppression (keys don't pass through to game)
use global_hotkey::{GlobalHotKeyManager, GlobalHotKeyEvent, HotKeyState, hotkey::{HotKey, Modifiers, Code}};

mod game_data_refresh;
mod map_popup;
mod overlay;
mod parser;
mod services;

use overlay::MouseTracker;
use parser::ItemData;
use services::game_detection::detect_games;
use services::input_service::{send_ctrl_alt_c, send_alt_release, send_key_release, send_chat_command, wait_for_modifiers_released};
use services::{filter_service, trade_api, league_service, config_service, game_data_service, base_service, rate_limit_service, currency_service, ninja_pricing_service, price_history_service, area_mod_service, gem_data_service, mod_tier_service, stash_service, poe2_listings_service, stat_tier_service, tier_validation_service};

/// Wrapper for GlobalHotKeyManager that implements Sync
/// SAFETY: The GlobalHotKeyManager is only accessed from the main thread during setup
/// and from the GlobalHotKeyEvent handler. The event handler only reads the registered
/// hotkeys map, not the manager itself. All manager.register/unregister calls happen
/// on the main thread.
struct HotKeyManagerWrapper(GlobalHotKeyManager);

// SAFETY: We ensure all access to the manager is from appropriate threads
unsafe impl Send for HotKeyManagerWrapper {}
unsafe impl Sync for HotKeyManagerWrapper {}

/// Global hotkey manager - stored in static because we need it to stay alive
static HOTKEY_MANAGER: OnceCell<HotKeyManagerWrapper> = OnceCell::new();

/// Registered hotkeys mapping fonction name -> HotKey (for unregistration)
/// Uses Mutex for interior mutability
static REGISTERED_HOTKEYS: OnceCell<Mutex<HashMap<String, HotKey>>> = OnceCell::new();

/// Initialize the global hotkey state
fn init_hotkey_globals() -> Result<(), String> {
    let manager = GlobalHotKeyManager::new()
        .map_err(|e| format!("Failed to create hotkey manager: {:?}", e))?;

    HOTKEY_MANAGER.set(HotKeyManagerWrapper(manager))
        .map_err(|_| "Hotkey manager already initialized")?;

    REGISTERED_HOTKEYS.set(Mutex::new(HashMap::new()))
        .map_err(|_| "Registered hotkeys already initialized")?;

    Ok(())
}

/// Get the global hotkey manager (must be called after init_hotkey_globals)
fn get_hotkey_manager() -> Option<&'static GlobalHotKeyManager> {
    HOTKEY_MANAGER.get().map(|w| &w.0)
}

/// Get the registered hotkeys map (must be called after init_hotkey_globals)
fn get_registered_hotkeys() -> Option<&'static Mutex<HashMap<String, HotKey>>> {
    REGISTERED_HOTKEYS.get()
}

/// True once enough data (trade filters, base types) is loaded for a price check
/// to produce a meaningful search. Hotkeys are registered immediately at startup,
/// so lookups pressed before this is set show a "still loading" toast instead of
/// searching with empty data ("Unknown item base type").
static DATA_READY: AtomicBool = AtomicBool::new(false);

/// True while a clipboard-copy hotkey worker (Ctrl+D etc.) is running.
/// Overlapping workers would interleave synthetic key presses, so extra presses
/// arriving mid-copy are dropped.
static COPY_WORKER_BUSY: AtomicBool = AtomicBool::new(false);

/// Incremented by every toast. A toast only hides the shared toast window if it
/// is still the latest one when its timer expires.
static TOAST_GENERATION: AtomicU64 = AtomicU64::new(0);

/// "Find Agora": a pending request for the page to reveal the window (solid for
/// a moment with a pulsing frame, then back to the Transparency setting), so a
/// see-through window in an odd spot can be found. The page takes it with
/// `take_window_reveal` (also when it loaded after the event was sent).
/// 0 = none; the larger request wins.
static WINDOW_REVEAL: AtomicU8 = AtomicU8::new(0);
/// The window's first show this session: revealed only if Agora is transparent
const REVEAL_FIRST_SHOW: u8 = 1;
/// Asked for from the tray: always revealed
const REVEAL_ASKED: u8 = 2;
/// Set once the main window has been shown this session
static FIRST_SHOW_DONE: AtomicBool = AtomicBool::new(false);

/// Ask the page to reveal the window (see WINDOW_REVEAL)
fn request_reveal(app: &tauri::AppHandle, kind: u8) {
    WINDOW_REVEAL.fetch_max(kind, Ordering::SeqCst);
    let _ = app.emit_to("main", "reveal-window", ());
}

/// Tauri command: take the pending reveal request (0 = none)
#[tauri::command]
fn take_window_reveal() -> u8 {
    WINDOW_REVEAL.swap(0, Ordering::SeqCst)
}

/// A guide the page should start (Help → Guides, `src/utils/guides.ts`), held
/// until the page takes it, so one asked for before the page's listener
/// existed isn't lost (like WINDOW_REVEAL). Set at startup for Getting Started.
static PENDING_GUIDE: Mutex<Option<String>> = Mutex::new(None);

/// Ask the page to start a guide (`start-guide` event + PENDING_GUIDE)
fn request_guide(app: &tauri::AppHandle, id: &str) {
    if let Ok(mut g) = PENDING_GUIDE.lock() {
        *g = Some(id.to_string());
    }
    let _ = app.emit_to("main", "start-guide", ());
}

/// Tauri command: take the guide the page should start, if any
#[tauri::command]
fn take_pending_guide() -> Option<String> {
    PENDING_GUIDE.lock().ok().and_then(|mut g| g.take())
}

/// Guide state for the page (Help → Guides)
#[derive(serde::Serialize)]
struct GuideStateInfo {
    /// A fresh install (this config was created by the first launch)
    new_install: bool,
    /// guide id -> progress
    progress: std::collections::BTreeMap<String, config_service::GuideProgress>,
    /// A game folder is known (Settings → System)
    poe1_path: bool,
    poe2_path: bool,
}

/// Tauri command: guide progress and the setup facts the guides read
#[tauri::command]
fn get_guide_state() -> GuideStateInfo {
    let c = config_service::get_config();
    let guides = c.guides.unwrap_or_default();
    GuideStateInfo {
        new_install: guides.new_install,
        progress: guides.progress,
        poe1_path: c.poe1_install_path.is_some(),
        poe2_path: c.poe2_install_path.is_some(),
    }
}

/// Tauri command: save a guide's progress (`step` = the step to resume at)
#[tauri::command]
fn set_guide_progress(id: String, step: String, completed: bool, dismissed: bool) -> Result<(), String> {
    config_service::set_guide_progress(&id, &step, completed, dismissed)
}

/// Tauri command: the guides' example item for a game, parsed like a real
/// copy (Getting Started offers it to users without the game open)
#[tauri::command]
fn get_example_item(is_poe2: bool) -> ItemCopiedPayload {
    let text = services::example_items::clipboard(is_poe2).to_string();
    let mut item = ItemData::parse(&text, is_poe2);
    augment_parsed_item(&mut item, is_poe2);
    ItemCopiedPayload {
        item: if item.is_valid() { Some(item) } else { None },
        clipboard_text: text,
        game_version: if is_poe2 { 1 } else { 0 },
        hotkey: "run".to_string(),
    }
}

/// Smallest window size in logical pixels (keep in step with minWidth /
/// minHeight of the main window in tauri.conf.json)
const WINDOW_MIN_LOGICAL: f64 = 400.0;
/// Set while `start_window_resize` follows the cursor
static WINDOW_RESIZING: AtomicBool = AtomicBool::new(false);

/// Tauri command: resize the main window from one of the page's edge / corner
/// handles (`edge`: n, s, e, w, ne, nw, se, sw) while the mouse button is held.
///
/// The window has no frame or shadow (tauri.conf.json `shadow: false`, so it
/// can fade with the Transparency setting). Windows' own sizing loop, started by
/// `startResizeDragging`, then only worked from the top edge, and Tauri's edge
/// strip didn't resize at all (Dec 3 2026). This follows the cursor itself
/// (`win32::follow_resize`) and emits `window-resize-ended` when released.
#[tauri::command]
fn start_window_resize(app: tauri::AppHandle, edge: String) -> Result<(), String> {
    let edges = match edge.as_str() {
        "n" => (false, false, true, false),
        "s" => (false, false, false, true),
        "e" => (false, true, false, false),
        "w" => (true, false, false, false),
        "ne" => (false, true, true, false),
        "nw" => (true, false, true, false),
        "se" => (false, true, false, true),
        "sw" => (true, false, false, true),
        _ => return Err(format!("Unknown window edge: {}", edge)),
    };
    #[cfg(windows)]
    {
        let window = app.get_window("main").ok_or("Main window not found")?;
        if window.is_maximized().unwrap_or(false) {
            return Ok(());
        }
        if WINDOW_RESIZING.swap(true, Ordering::SeqCst) {
            return Ok(());
        }
        let hwnd = match window.hwnd() {
            Ok(h) => h.0 as isize,
            Err(e) => {
                WINDOW_RESIZING.store(false, Ordering::SeqCst);
                return Err(e.to_string());
            }
        };
        let scale = window.scale_factor().unwrap_or(1.0);
        let min = (WINDOW_MIN_LOGICAL * scale).round() as i32;
        // In case Tauri's strip came back (it is re-attached on some window changes)
        let _ = app.run_on_main_thread(move || {
            win32::remove_tauri_resize_strip(hwnd);
        });
        std::thread::spawn(move || {
            win32::follow_resize(hwnd, edges, min, min);
            WINDOW_RESIZING.store(false, Ordering::SeqCst);
            let _ = app.emit_to("main", "window-resize-ended", ());
        });
    }
    #[cfg(not(windows))]
    {
        let _ = (app, edges);
    }
    Ok(())
}

/// Put a window at a saved position and size (physical pixels). Position first:
/// moving to a monitor with another scale resizes the window (its size × new /
/// old scale), so a size set before the move came out smaller at every start.
/// Setting the size can itself move most of a window that straddles two monitors
/// to the other one, so look again until it fits.
fn restore_window_rect(window: &tauri::WebviewWindow, position: Option<(i32, i32)>, size: Option<(u32, u32)>) {
    for _ in 0..3 {
        if let Some((x, y)) = position {
            let _ = window.set_position(tauri::Position::Physical(tauri::PhysicalPosition::new(x, y)));
        }
        let Some((w, h)) = size else { return };
        let _ = window.set_size(tauri::Size::Physical(tauri::PhysicalSize::new(w, h)));
        if window.outer_size().map_or(true, |s| (s.width, s.height) == (w, h)) {
            return;
        }
    }
}

/// Centre the main window on the monitor under the mouse cursor (where the user
/// just clicked the tray icon), shrunk to fit that monitor's work area. A
/// maximized window is restored first. The page saves the new position.
fn move_main_window_to_cursor_screen(app: &tauri::AppHandle) {
    let Some(window) = app.get_window("main") else { return };
    let monitor = app
        .cursor_position()
        .ok()
        .and_then(|c| app.monitor_from_point(c.x, c.y).ok().flatten())
        .or_else(|| window.primary_monitor().ok().flatten());
    let Some(monitor) = monitor else { return };
    if window.is_maximized().unwrap_or(false) {
        let _ = window.unmaximize();
    }
    let wa = monitor.work_area();
    let area = ScreenRect::new(wa.position.x, wa.position.y, wa.size.width, wa.size.height);
    let size = window
        .outer_size()
        .unwrap_or(tauri::PhysicalSize::new(460, 600));
    let (w, h) = (size.width.min(wa.size.width), size.height.min(wa.size.height));
    if (w, h) != (size.width, size.height) {
        let _ = window.set_size(tauri::Size::Physical(tauri::PhysicalSize::new(w, h)));
    }
    let (x, y) = centered_position(&area, w, h);
    let _ = window.set_position(tauri::Position::Physical(tauri::PhysicalPosition::new(x, y)));
}
/// What clicking the current toast opens: (toast generation, action): "live"
/// (the Live searches tab), "currency:<1|2>:<name>" (a price alert's currency),
/// "leagues:<1|2>" (the window on that game, with its new-league banner)
/// or GUIDES_TOAST_ACTION (Help → Guides).
/// Toast action: open Help → Guides (the one-time "guided tours" offer)
const GUIDES_TOAST_ACTION: &str = "help:guides";
static TOAST_ACTION: once_cell::sync::Lazy<Mutex<Option<(u64, String)>>> =
    once_cell::sync::Lazy::new(|| Mutex::new(None));

/// Hotkey registration failures from the startup registration pass, reported in
/// the startup toast.
static STARTUP_HOTKEY_FAILURES: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Timeout for each network step during startup (filters, leagues, currency, gems, area mods).
const STARTUP_STEP_TIMEOUT: Duration = Duration::from_secs(30);

/// The splash screen is closed after this long no matter what the startup task is doing.
const SPLASH_WATCHDOG: Duration = Duration::from_secs(90);

/// Run a startup step with `STARTUP_STEP_TIMEOUT`; a timeout becomes that step's error.
async fn startup_step<T>(
    label: &str,
    fut: impl std::future::Future<Output = Result<T, String>>,
) -> Result<T, String> {
    match tokio::time::timeout(STARTUP_STEP_TIMEOUT, fut).await {
        Ok(result) => result,
        Err(_) => {
            println!("[Startup] {} timed out after {}s", label, STARTUP_STEP_TIMEOUT.as_secs());
            Err(format!("timed out after {}s", STARTUP_STEP_TIMEOUT.as_secs()))
        }
    }
}

/// Current schema-generated dat definitions for an extraction (refreshes the
/// community schema when the cached copy is > 1 h old). None = let Agora.Json
/// use its bundled definitions (no schema available, e.g. first run offline).
async fn current_dat_definitions(is_poe2: bool) -> Option<std::path::PathBuf> {
    let label = if is_poe2 { "PoE2 dat schema" } else { "PoE1 dat schema" };
    match startup_step(
        label,
        services::dat_schema_service::ensure_definitions(is_poe2, services::dat_schema_service::SCHEMA_MAX_AGE),
    )
    .await
    {
        Ok(path) => Some(path),
        Err(e) => {
            println!("[Startup] {} unavailable ({}); using bundled definitions", label, e);
            None
        }
    }
}

/// Run `work` on a background thread so the main (UI/event-loop) thread is never
/// blocked by the copy sequence's sleeps (~0.2-0.45s per press). global-hotkey
/// delivers events on the main thread, so handlers must hand off immediately.
/// Drops the request if a previous copy worker is still running.
fn spawn_copy_worker(name: &'static str, work: impl FnOnce() + Send + 'static) {
    if COPY_WORKER_BUSY.swap(true, Ordering::AcqRel) {
        println!("[Hotkey] '{}' ignored: previous copy still in progress", name);
        return;
    }
    struct BusyReset;
    impl Drop for BusyReset {
        fn drop(&mut self) {
            COPY_WORKER_BUSY.store(false, Ordering::Release);
        }
    }
    let spawned = thread::Builder::new()
        .name(format!("hotkey-{}", name))
        .spawn(move || {
            let _reset = BusyReset; // cleared even if `work` panics
            work();
        });
    if let Err(e) = spawned {
        eprintln!("[Hotkey] Failed to spawn worker for '{}': {}", name, e);
        COPY_WORKER_BUSY.store(false, Ordering::Release);
    }
}

// Store the mouse tracker in app state (hotkey state is now global)
struct AppState {
    mouse_tracker: Mutex<Option<MouseTracker>>,
}

/// Win32 API module for window manipulation
#[cfg(windows)]
mod win32 {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos,
        GWL_EXSTYLE, WS_EX_TRANSPARENT, WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_NOACTIVATE,
        HWND_TOPMOST, SWP_NOMOVE, SWP_NOSIZE, SWP_NOACTIVATE, SWP_SHOWWINDOW,
        GetForegroundWindow, GetWindowThreadProcessId,
        SetForegroundWindow, BringWindowToTop, ShowWindow, SW_SHOWNA, FindWindowW,
        IsIconic, GetWindowPlacement, WINDOWPLACEMENT, WPF_RESTORETOMAXIMIZED,
        SW_SHOWNOACTIVATE, SW_RESTORE,
        SWP_FRAMECHANGED, SWP_NOZORDER,
        DestroyWindow, FindWindowExW, GetCursorPos, GetSystemMetrics, GetWindowRect, SM_SWAPBUTTON,
    };
    use windows::Win32::Foundation::{POINT, RECT};
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};

    /// Remove Tauri's own resize strip for frameless windows (a child window,
    /// class TAURI_DRAG_RESIZE_BORDERS, covering the outer few pixels above the
    /// page). In Agora it showed resize cursors but never resized (Dec 3 2026),
    /// and it sat over the page's own handles. Must run on the main thread
    /// (DestroyWindow only works from the thread that owns the window).
    pub fn remove_tauri_resize_strip(hwnd: isize) -> bool {
        unsafe {
            let parent = HWND(hwnd as *mut core::ffi::c_void);
            match FindWindowExW(
                parent,
                HWND::default(),
                windows::core::w!("TAURI_DRAG_RESIZE_BORDERS"),
                windows::core::w!("TAURI_DRAG_RESIZE_WINDOW"),
            ) {
                Ok(child) if !child.is_invalid() => DestroyWindow(child).is_ok(),
                _ => false,
            }
        }
    }

    /// Resize the window by following the cursor until the (primary) mouse
    /// button is released: `edges` = (left, right, top, bottom) being dragged.
    /// Replaces Windows' own sizing loop, which only worked from the top edge
    /// for this frameless, layered window (see `start_window_resize`).
    pub fn follow_resize(hwnd: isize, edges: (bool, bool, bool, bool), min_w: i32, min_h: i32) {
        let (left, right, top, bottom) = edges;
        unsafe {
            let handle = HWND(hwnd as *mut core::ffi::c_void);
            // GetAsyncKeyState reads PHYSICAL buttons: with swapped buttons the
            // primary one is the physical right button
            let button = if GetSystemMetrics(SM_SWAPBUTTON) != 0 { VK_RBUTTON } else { VK_LBUTTON };
            let mut start_rect = RECT::default();
            let mut start = POINT::default();
            if GetWindowRect(handle, &mut start_rect).is_err() || GetCursorPos(&mut start).is_err() {
                return;
            }
            let began = std::time::Instant::now();
            let mut last = start_rect;
            // Safety net: never follow the cursor for more than 2 minutes
            while GetAsyncKeyState(button.0 as i32) < 0 && began.elapsed().as_secs() < 120 {
                let mut p = POINT::default();
                if GetCursorPos(&mut p).is_ok() {
                    let (dx, dy) = (p.x - start.x, p.y - start.y);
                    let mut r = start_rect;
                    if left { r.left = (start_rect.left + dx).min(start_rect.right - min_w); }
                    if right { r.right = (start_rect.right + dx).max(start_rect.left + min_w); }
                    if top { r.top = (start_rect.top + dy).min(start_rect.bottom - min_h); }
                    if bottom { r.bottom = (start_rect.bottom + dy).max(start_rect.top + min_h); }
                    if r != last {
                        let _ = SetWindowPos(
                            handle,
                            HWND::default(),
                            r.left, r.top, r.right - r.left, r.bottom - r.top,
                            SWP_NOZORDER | SWP_NOACTIVATE,
                        );
                        last = r;
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(8));
            }
        }
    }
    use windows::Win32::Graphics::Gdi::{
        RedrawWindow, HRGN, RDW_ALLCHILDREN, RDW_ERASE, RDW_FRAME, RDW_INVALIDATE, RDW_UPDATENOW,
    };

    /// Repaint the whole window, WebView2's child window included.
    ///
    /// The window turns layered (`setup_overlay_window`) after it was created,
    /// which gives it a new surface that nothing has painted yet. On the very
    /// first show, Agora was composed over that surface (white) instead of tao's
    /// transparent erase, so the Transparency setting showed a white window
    /// until it was hidden and shown again (Dec 3 2026, 0.6.0). Repainting on
    /// every show makes the background erase run before anyone sees it.
    pub fn repaint(hwnd: isize) {
        unsafe {
            let handle = HWND(hwnd as *mut core::ffi::c_void);
            let _ = RedrawWindow(
                handle,
                None,
                HRGN::default(),
                RDW_ERASE | RDW_FRAME | RDW_INVALIDATE | RDW_ALLCHILDREN | RDW_UPDATENOW,
            );
        }
    }

    /// Make the window visible WITHOUT activating it.
    /// tao's `window.show()` uses ShowWindow(SW_SHOW), which activates the window —
    /// and right after a WM_HOTKEY our process holds foreground rights, so that
    /// actually stole focus from PoE. Calling this first makes the window visible
    /// non-activated; the subsequent `window.show()` (needed to keep tao's internal
    /// VISIBLE flag in sync, otherwise a later `hide()` is a no-op) then finds the
    /// window already visible and SW_SHOW does nothing.
    ///
    /// SW_SHOWNA ("in its current state"), NOT SW_SHOWNOACTIVATE: the latter
    /// shows the window RESTORED, which un-maximized a maximized (e.g. pinned on
    /// a second monitor) window on every price check and moved it (Dec 1 2026).
    ///
    /// A MINIMIZED window is restored, though: SW_SHOWNA left it minimized, so
    /// a price check after minimizing Agora (taskbar, Win+Down) showed nothing
    /// (user report, Dec 5 2026). Restored to normal with SW_SHOWNOACTIVATE (no
    /// activation); one minimized from maximized needs SW_RESTORE to come back
    /// maximized, which activates, so the focus is handed back to the window
    /// that had it (the game).
    pub fn show_no_activate(hwnd: isize) {
        unsafe {
            let handle = HWND(hwnd as *mut core::ffi::c_void);
            if IsIconic(handle).as_bool() {
                let mut placement = WINDOWPLACEMENT {
                    length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
                    ..Default::default()
                };
                let to_maximized = GetWindowPlacement(handle, &mut placement).is_ok()
                    && placement.flags.0 & WPF_RESTORETOMAXIMIZED.0 != 0;
                if to_maximized {
                    let previous = GetForegroundWindow();
                    let _ = ShowWindow(handle, SW_RESTORE);
                    if !previous.0.is_null() && previous != handle {
                        let _ = SetForegroundWindow(previous);
                    }
                } else {
                    let _ = ShowWindow(handle, SW_SHOWNOACTIVATE);
                }
                return;
            }
            let _ = ShowWindow(handle, SW_SHOWNA);
        }
    }

    /// Whether this window has the keyboard focus (is the foreground window)
    pub fn is_foreground(hwnd: isize) -> bool {
        unsafe { GetForegroundWindow().0 as isize == hwnd }
    }

    /// Give the focus to PoE's window (PoE1 and PoE2 share the class name).
    /// Only works while our process owns the foreground, i.e. Agora has focus.
    pub fn focus_poe() -> bool {
        unsafe {
            match FindWindowW(windows::core::w!("POEWindowClass"), windows::core::PCWSTR::null()) {
                Ok(h) if !h.0.is_null() => SetForegroundWindow(h).as_bool(),
                _ => false,
            }
        }
    }
    use windows::Win32::System::Threading::{GetCurrentThreadId, AttachThreadInput};

    /// Show window without stealing focus from other applications
    /// Note: This uses SetWindowPos which may not fully prevent activation
    pub fn show_without_focus(hwnd: isize) -> Result<(), String> {
        unsafe {
            let handle = HWND(hwnd as *mut core::ffi::c_void);
            SetWindowPos(
                handle,
                HWND_TOPMOST,
                0, 0, 0, 0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            ).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    /// Force the window to the foreground, even when another app (e.g. PoE) has focus.
    /// Uses the standard AttachThreadInput technique to bypass Windows foreground restrictions.
    /// This is the same approach used by Discord, Steam, and other overlay applications.
    pub fn force_foreground(hwnd: isize) -> Result<(), String> {
        unsafe {
            let handle = HWND(hwnd as *mut core::ffi::c_void);
            let foreground = GetForegroundWindow();
            let foreground_thread = GetWindowThreadProcessId(foreground, None);
            let current_thread = GetCurrentThreadId();

            let threads_differ = foreground_thread != current_thread && foreground_thread != 0;

            if threads_differ {
                let _ = AttachThreadInput(current_thread, foreground_thread, true);
            }

            let _ = SetForegroundWindow(handle);
            let _ = BringWindowToTop(handle);

            if threads_differ {
                let _ = AttachThreadInput(current_thread, foreground_thread, false);
            }
        }
        Ok(())
    }

    /// A window that never takes the focus, even when clicked (the quick map
    /// check popup): clicks still reach its page, the game keeps the keyboard.
    pub fn set_no_activate(hwnd: isize) {
        unsafe {
            let handle = HWND(hwnd as *mut core::ffi::c_void);
            let style = GetWindowLongPtrW(handle, GWL_EXSTYLE);
            SetWindowLongPtrW(
                handle,
                GWL_EXSTYLE,
                style | WS_EX_NOACTIVATE.0 as isize | WS_EX_TOOLWINDOW.0 as isize,
            );
            let _ = SetWindowPos(
                handle,
                HWND::default(),
                0, 0, 0, 0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
        }
    }

    /// Set up window for overlay mode (tool window style)
    pub fn setup_overlay_window(hwnd: isize) -> Result<(), String> {
        unsafe {
            let handle = HWND(hwnd as *mut core::ffi::c_void);
            let style = GetWindowLongPtrW(handle, GWL_EXSTYLE);

            // Add WS_EX_TOOLWINDOW (hides from Alt+Tab), WS_EX_LAYERED, WS_EX_TRANSPARENT
            let new_style = style
                | WS_EX_TOOLWINDOW.0 as isize
                | WS_EX_LAYERED.0 as isize
                | WS_EX_TRANSPARENT.0 as isize;
            SetWindowLongPtrW(handle, GWL_EXSTYLE, new_style);
            // Style changes made with SetWindowLongPtr only fully apply after
            // SWP_FRAMECHANGED (Microsoft's SetWindowLong docs). Without it the
            // first show used a stale, unpainted surface (white).
            let _ = SetWindowPos(
                handle,
                HWND::default(),
                0, 0, 0, 0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
        }
        Ok(())
    }
}

/// Tauri command: Show window without stealing focus
/// Also registers close hotkey so it can close the window
/// Note: Opacity is now CSS-based, no Win32 API calls needed
#[tauri::command]
fn show_without_focus(app: tauri::AppHandle, window: Window) -> Result<(), String> {
    show_window_internal(&app, &window, ShowMode::NoActivate)
}

/// Tauri command: Hide the window
/// Also unregisters close hotkey so game receives it
#[tauri::command]
fn hide_window(app: tauri::AppHandle, window: Window) -> Result<(), String> {
    hide_window_internal(&app, &window)
}

/// How a window should be shown by `show_window_internal`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ShowMode {
    /// Topmost overlay, PoE keeps keyboard focus (item lookups)
    NoActivate,
    /// Normal focus request (tray click — user is already outside the game)
    Focus,
    /// Force foreground even though PoE is focused (settings hotkey: user needs to type)
    ForceForeground,
}

/// Shared show path. EVERY show of the overlay must go through here (or
/// `show_main_window`) so the close hotkey is registered while the window is visible.
fn show_window_internal(app: &tauri::AppHandle, window: &Window, mode: ShowMode) -> Result<(), String> {
    // Agora's window takes over from the quick map check's popup
    map_popup::hide(app);
    #[cfg(windows)]
    {
        let hwnd = window.hwnd().map_err(|e| e.to_string())?.0 as isize;
        if mode == ShowMode::NoActivate {
            // Also brings a minimized Agora back (without taking the focus)
            win32::show_no_activate(hwnd);
        } else if window.is_minimized().unwrap_or(false) {
            // A shown-but-minimized window stays minimized through show() /
            // set_focus(): restore it (back to maximized if it was)
            let _ = window.unminimize();
        }
        // Show via Tauri to keep tao's VISIBLE state in sync (hide() is a no-op otherwise)
        window.show().map_err(|e| e.to_string())?;
        // Topmost without activation
        win32::show_without_focus(hwnd)?;
        // Paint the transparent background before anything shows through it
        win32::repaint(hwnd);
        // First show this session: let the user see where Agora is
        if !FIRST_SHOW_DONE.swap(true, Ordering::SeqCst) {
            request_reveal(app, REVEAL_FIRST_SHOW);
        }
        match mode {
            ShowMode::NoActivate => {}
            ShowMode::Focus => {
                let _ = window.set_focus();
            }
            ShowMode::ForceForeground => {
                if let Err(e) = win32::force_foreground(hwnd) {
                    eprintln!("Warning: Failed to force foreground: {}", e);
                }
            }
        }
    }

    #[cfg(not(windows))]
    {
        window.show().map_err(|e| e.to_string())?;
        let _ = mode;
        let _ = window.set_focus();
    }

    // Register close hotkey on main thread (where GlobalHotKeyManager was created).
    // Deferred via run_on_main_thread so it never runs inside a hotkey callback.
    // Not while pinned: the window stays open, and the hotkey (Escape) is taken
    // from every other app, PoE included, for as long as it's registered.
    if !config_service::get_window_pinned() {
        let app_for_register = app.clone();
        let _ = app.run_on_main_thread(move || {
            register_close_hotkey_internal(&app_for_register);
        });
    }

    Ok(())
}

/// Shared hide path: unregisters the close hotkey (so Escape reaches PoE again) and hides.
fn hide_window_internal(app: &tauri::AppHandle, window: &Window) -> Result<(), String> {
    // The quick map check's popup still needs the close hotkey while it's shown
    if !map_popup::is_visible() {
        let app_for_unregister = app.clone();
        let _ = app.run_on_main_thread(move || {
            unregister_close_hotkey_internal(&app_for_unregister);
        });
    }

    window.hide().map_err(|e| e.to_string())
}

/// Show the main overlay window via the shared path.
fn show_main_window(app: &tauri::AppHandle, mode: ShowMode) {
    if let Some(window) = app.get_window("main") {
        if let Err(e) = show_window_internal(app, &window, mode) {
            eprintln!("Failed to show main window: {}", e);
        }
    }
}

/// Hide the main overlay window via the shared path.
fn hide_main_window(app: &tauri::AppHandle) {
    if let Some(window) = app.get_window("main") {
        if let Err(e) = hide_window_internal(app, &window) {
            eprintln!("Failed to hide main window: {}", e);
        }
    }
}

/// Whether the main window needs the close hotkey (shown and not pinned): the
/// quick map check's popup keeps it registered only while this is false.
fn close_hotkey_needed_by_main(app: &tauri::AppHandle) -> bool {
    is_main_window_visible(app) && !config_service::get_window_pinned()
}

/// Send a checked item to the main window (what Ctrl+D / Ctrl+X do; the page
/// shows the window). Used by the quick map check's "Open in Agora".
fn emit_item_copied(app: &tauri::AppHandle, item: ItemData, game_version: u8, hotkey: &str) {
    let payload = ItemCopiedPayload {
        clipboard_text: String::new(),
        game_version,
        hotkey: hotkey.to_string(),
        item: Some(item),
    };
    let _ = app.emit_to("main", "item-copied", payload);
}

/// Whether the main overlay window is currently visible.
fn is_main_window_visible(app: &tauri::AppHandle) -> bool {
    app.get_webview_window("main")
        .and_then(|w| w.is_visible().ok())
        .unwrap_or(false)
}

/// Internal: Get the close hotkey from config
fn get_close_hotkey() -> Option<HotKey> {
    let hotkeys = config_service::get_hotkeys();
    let close_hk = hotkeys.into_iter().find(|h| h.fonction == "close")?;

    if !close_hk.enabled || close_hk.keycode == 0 {
        return None;
    }

    let code = keycode_to_code(close_hk.keycode)?;
    let modifiers = modifier_to_modifiers(close_hk.modifier);
    Some(HotKey::new(modifiers, code))
}

/// Internal: Register the close hotkey (from config, not hardcoded ESC)
fn register_close_hotkey_internal(_app: &tauri::AppHandle) {
    let hotkey = match get_close_hotkey() {
        Some(h) => h,
        None => {
            eprintln!("Close hotkey: no hotkey configured or disabled");
            return;
        }
    };

    // Get global hotkey state
    let manager = match get_hotkey_manager() {
        Some(m) => m,
        None => return,
    };
    let registered = match get_registered_hotkeys() {
        Some(r) => r,
        None => return,
    };

    if let Ok(mut guard) = registered.lock() {
        // Check if already registered
        if guard.contains_key("close") {
            return;
        }

        // Register the hotkey
        match manager.register(hotkey) {
            Ok(_) => {
                println!("Close hotkey registered successfully: {:?}", hotkey);
                guard.insert("close".to_string(), hotkey);
            }
            Err(e) => {
                eprintln!("Failed to register close hotkey: {:?}", e);
            }
        }
    }
}

/// Internal: Unregister the close hotkey (safe to call from outside handler)
fn unregister_close_hotkey_internal(_app: &tauri::AppHandle) {
    // Get global hotkey state
    let manager = match get_hotkey_manager() {
        Some(m) => m,
        None => return,
    };
    let registered = match get_registered_hotkeys() {
        Some(r) => r,
        None => return,
    };

    if let Ok(mut guard) = registered.lock() {
        // Remove from registered map and unregister
        if let Some(hotkey) = guard.remove("close") {
            if let Err(e) = manager.unregister(hotkey) {
                eprintln!("Warning: Failed to unregister close hotkey: {:?}", e);
            }
        }
    }
}

/// Internal: Update splash screen status using direct JS evaluation
/// This bypasses the Tauri event system which doesn't work reliably in secondary windows
fn emit_splash_status(app: &tauri::AppHandle, status: &str) {
    if let Some(splash) = app.get_webview_window("splashscreen") {
        // JSON-encode the string: produces a valid, fully escaped JS string literal
        // (manual quote-escaping broke on backslashes in Windows paths and \r)
        let js = format!("updateStatus({})", js_string(status));
        let _ = splash.eval(&js);
    }
}

/// Encode a Rust string as a JavaScript string literal for use in webview.eval().
/// JSON string syntax is valid JS, and serde_json escapes quotes, backslashes,
/// control characters and line separators. Use this for EVERY value interpolated
/// into eval'd JS — hand-rolled escaping silently broke on Windows paths.
fn js_string(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".to_string())
}

/// Startup notification payload
#[derive(Clone, serde::Serialize)]
struct StartupNotification {
    title: String,
    message: String,
    notification_type: String, // "success", "warning", "error"
}

/// Show the desktop toast window with given content, positioned at bottom-right of screen.
/// Reusable by startup notifications and on-demand commands (e.g. signal summary hotkey).
async fn show_toast_window(
    app: &tauri::AppHandle,
    title: String,
    message: String,
    toast_type: String,
    duration_ms: u64,
) {
    show_toast_window_with_action(app, title, message, toast_type, duration_ms, None).await
}

/// A toast that opens something when clicked (`action`, see TOAST_ACTION)
async fn show_toast_window_with_action(
    app: &tauri::AppHandle,
    title: String,
    message: String,
    toast_type: String,
    duration_ms: u64,
    action: Option<String>,
) {
    // Each toast takes a generation number; only the latest toast may hide the window
    let generation = TOAST_GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    if let Ok(mut a) = TOAST_ACTION.lock() {
        *a = action.map(|act| (generation, act));
    }

    if let Some(toast_window) = app.get_webview_window("toast") {
        // Position at bottom-right of primary monitor
        if let Ok(Some(monitor)) = toast_window.primary_monitor() {
            let size = monitor.size();
            let scale = monitor.scale_factor();
            // Window is 380x180, add margin for padding from screen edge
            // Use larger bottom margin (60px) to clear Windows taskbar (~40-48px)
            let window_width = 380.0;
            let window_height = 180.0;
            let margin = 60.0;

            let x = (size.width as f64 / scale) - window_width - margin;
            let y = (size.height as f64 / scale) - window_height - margin;

            let _ = toast_window.set_position(tauri::Position::Logical(
                tauri::LogicalPosition::new(x, y)
            ));
        }

        // Show window first to trigger DOM load
        let _ = toast_window.show();

        // Wait for webview DOM to be ready
        tokio::time::sleep(tokio::time::Duration::from_millis(200)).await;

        // Call showToast() directly via eval - bypasses Tauri event system
        let js = format!(
            "showToast({}, {}, {}, {})",
            js_string(&title), js_string(&message), js_string(&toast_type), duration_ms
        );
        let _ = toast_window.eval(&js);

        // Auto-hide window after toast dismisses (duration + animation + buffer)
        let hide_delay = duration_ms + 500;
        tokio::time::sleep(tokio::time::Duration::from_millis(hide_delay)).await;
        // A newer toast may be showing in the same window — leave it to that toast's timer
        if TOAST_GENERATION.load(Ordering::SeqCst) == generation {
            let _ = toast_window.hide();
        }
    } else {
        eprintln!("[Toast] Warning: Toast window not found");
    }
}

/// Emit startup notification via system-level toast window (positioned at screen corner)
fn emit_startup_notification(app: &tauri::AppHandle, notification: StartupNotification) {
    emit_startup_notification_with_action(app, notification, None, 5000);
}

/// The startup toast, opening `action` when clicked (see TOAST_ACTION)
fn emit_startup_notification_with_action(
    app: &tauri::AppHandle,
    notification: StartupNotification,
    action: Option<String>,
    duration_ms: u64,
) {
    println!("[Startup] Emitting notification: {} - {}", notification.title, notification.message);

    // Emit to main webview so frontend can react (e.g., reload area mods)
    if let Some(main_window) = app.get_webview_window("main") {
        let _ = main_window.emit("startup-notification", &notification);
    }

    let app_clone = app.clone();
    tauri::async_runtime::spawn(async move {
        show_toast_window_with_action(
            &app_clone,
            notification.title,
            notification.message,
            notification.notification_type,
            duration_ms,
            action,
        ).await;
    });
}

/// Tauri command: show a desktop-level toast notification
#[tauri::command]
async fn show_desktop_toast(
    app: tauri::AppHandle,
    title: String,
    message: String,
    toast_type: String,
    duration_ms: Option<u64>,
    action: Option<String>,
) -> Result<(), String> {
    let duration = duration_ms.unwrap_or(5000);
    // "live" (Live tab) or "currency:<1|2>:<name>" (a currency's price alert)
    let action = action.filter(|a| a == "live" || (a.starts_with("currency:") && a.len() <= 300));
    tauri::async_runtime::spawn(async move {
        show_toast_window_with_action(&app, title, message, toast_type, duration, action).await;
    });
    Ok(())
}

/// Tauri command (toast window only): the user clicked the toast. Opens what
/// it was about, if anything (only the newest toast counts).
#[tauri::command]
fn toast_clicked(app: tauri::AppHandle) {
    let action = TOAST_ACTION.lock().ok().and_then(|a| a.clone());
    if let Some((generation, action)) = action {
        if generation == TOAST_GENERATION.load(Ordering::SeqCst) {
            if action == "live" {
                open_live_view(&app, ShowMode::Focus);
            } else if action == GUIDES_TOAST_ACTION {
                show_main_window(&app, ShowMode::Focus);
                let _ = app.emit_to("main", "open-guides", ());
            } else if let Some(game) = action.strip_prefix("leagues:") {
                // The window on that game: its banner offers the new leagues
                show_main_window(&app, ShowMode::Focus);
                let _ = app.emit_to("main", "open-new-leagues", serde_json::json!({ "is_poe2": game == "2" }));
            } else if let Some(rest) = action.strip_prefix("currency:") {
                // "<1|2>:<name>": open the Currency view on that currency
                if let Some((game, name)) = rest.split_once(':') {
                    show_main_window(&app, ShowMode::Focus);
                    let _ = app.emit_to(
                        "main",
                        "open-currency",
                        serde_json::json!({ "is_poe2": game == "2", "name": name }),
                    );
                }
            }
        }
    }
}

/// Show Agora on the Live searches tab
fn open_live_view(app: &tauri::AppHandle, mode: ShowMode) {
    show_main_window(app, mode);
    let _ = app.emit_to("main", "open-live", ());
}

/// Results of startup data loading
#[derive(Default)]
struct StartupResults {
    // API data results
    filters_loaded: bool,
    filters_error: Option<String>,
    poe2_leagues_loaded: bool,
    poe2_leagues_error: Option<String>,
    poe1_leagues_loaded: bool,
    poe1_leagues_error: Option<String>,
    /// Saved leagues GGG no longer lists, replaced at startup ("PoE2", what happened)
    ended_leagues: Vec<(&'static str, league_service::EndedLeague)>,
    /// Leagues listed for the first time ("PoE2", is_poe2, the leagues), offered in the window
    new_leagues: Vec<(&'static str, bool, Vec<league_service::LeagueResult>)>,

    // Game data results (via Agora.Json.exe)
    poe1_game_updated: bool,
    poe1_game_skipped: bool,  // Game was running
    poe1_game_error: Option<String>,
    poe2_game_updated: bool,
    poe2_game_skipped: bool,  // Game was running
    poe2_game_error: Option<String>,
}

impl StartupResults {
    /// Build notification from results
    fn build_notification(&self) -> StartupNotification {
        let mut messages = Vec::new();
        let mut has_error = false;
        let mut has_warning = false;

        // Config file was unreadable/corrupt: settings reset, original backed up
        if let Some(warning) = config_service::get_config_load_warning() {
            messages.push(warning);
            has_warning = true;
        }

        // Hotkeys that could not be registered (combo owned by another app, etc.)
        if let Ok(failures) = STARTUP_HOTKEY_FAILURES.lock() {
            if !failures.is_empty() {
                messages.push(format!("Hotkeys not registered: {}", failures.join("; ")));
                has_warning = true;
            }
        }

        // The league the user had chosen has ended: prices and searches now use another.
        // A warning, so even a quiet start (with Windows) says so.
        for (game, change) in &self.ended_leagues {
            messages.push(format!("{} league {} has ended: now using {}", game, change.ended, change.now));
            has_warning = true;
        }

        // Filters
        if self.filters_loaded {
            messages.push("Trade filters updated".to_string());
        } else if let Some(ref err) = self.filters_error {
            messages.push(format!("Filters failed: {}", err));
            has_error = true;
        }

        // PoE2 leagues
        if self.poe2_leagues_loaded {
            messages.push("PoE2 leagues updated".to_string());
        } else if let Some(ref err) = self.poe2_leagues_error {
            messages.push(format!("PoE2 leagues failed: {}", err));
            has_warning = true;
        }

        // PoE1 leagues
        if self.poe1_leagues_loaded {
            messages.push("PoE1 leagues updated".to_string());
        } else if let Some(ref err) = self.poe1_leagues_error {
            messages.push(format!("PoE1 leagues failed: {}", err));
            has_warning = true;
        }

        // Game data updates
        let mut game_updates = Vec::new();
        let mut game_skipped = Vec::new();
        let mut game_failed = Vec::new();

        if self.poe2_game_updated {
            game_updates.push("PoE2");
        }
        if self.poe1_game_updated {
            game_updates.push("PoE1");
        }
        if self.poe2_game_skipped {
            game_skipped.push("PoE2");
        }
        if self.poe1_game_skipped {
            game_skipped.push("PoE1");
        }
        if let Some(ref err) = self.poe2_game_error {
            game_failed.push(format!("PoE2: {}", err));
        }
        if let Some(ref err) = self.poe1_game_error {
            game_failed.push(format!("PoE1: {}", err));
        }

        if !game_updates.is_empty() {
            messages.push(format!("Game data updated: {}", game_updates.join(", ")));
        }
        if !game_skipped.is_empty() {
            messages.push(format!("Skipped (game running): {}", game_skipped.join(", ")));
            has_warning = true;
        }
        if !game_failed.is_empty() {
            messages.push(format!("Game data failed: {}", game_failed.join(", ")));
            has_warning = true;
        }

        let (title, notification_type) = if has_error {
            ("Agora: Startup Failed", "error")
        } else if has_warning {
            ("Agora: Startup Notice", "warning")
        } else {
            ("Agora: Startup Complete", "success")
        };

        StartupNotification {
            title: title.to_string(),
            message: messages.join("\n"),
            notification_type: notification_type.to_string(),
        }
    }

    /// The startup toast when leagues were listed for the first time: names them and
    /// opens the window's league banner when clicked ("leagues:<1|2>", the last game
    /// played first). Replaces `base` unless startup failed (then the banner waits);
    /// a warning's lines are kept below.
    fn new_league_notification(&self, base: &StartupNotification, last_game_is_poe2: bool) -> Option<(StartupNotification, String)> {
        if self.new_leagues.is_empty() || base.notification_type == "error" {
            return None;
        }
        let mut lines: Vec<String> = self
            .new_leagues
            .iter()
            .map(|(game, _, leagues)| {
                let names: Vec<&str> = leagues.iter().map(|l| l.text.as_str()).collect();
                format!("{}: {}", game, names.join(", "))
            })
            .collect();
        lines.push("Click to choose one.".to_string());
        if base.notification_type == "warning" {
            lines.push(base.message.clone());
        }
        let count: usize = self.new_leagues.iter().map(|(_, _, l)| l.len()).sum();
        let game = self
            .new_leagues
            .iter()
            .find(|(_, is_poe2, _)| *is_poe2 == last_game_is_poe2)
            .or(self.new_leagues.first())
            .map(|(_, is_poe2, _)| if *is_poe2 { "2" } else { "1" })?;
        Some((
            StartupNotification {
                title: if count == 1 { "Agora: New league available" } else { "Agora: New leagues available" }.to_string(),
                message: lines.join("\n"),
                notification_type: base.notification_type.clone(),
            },
            format!("leagues:{}", game),
        ))
    }
}

/// Internal: Close splash screen with fade-out animation
/// Uses direct JS evaluation to trigger the animation
async fn close_splash_with_fade(app: tauri::AppHandle) {
    if let Some(splash) = app.get_webview_window("splashscreen") {
        // Trigger fade-out animation via direct JS call
        let _ = splash.eval("closeSplash()");
        // Wait for fade-out animation to complete (400ms)
        tokio::time::sleep(tokio::time::Duration::from_millis(400)).await;
        // Close the splash window
        let _ = splash.close();
    }
}

/// Internal: Setup system tray icon with menu
fn setup_tray(app: &tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    // Create menu items
    let find_item = MenuItem::with_id(app, "find", "Find Agora", true, None::<&str>)?;
    let move_item = MenuItem::with_id(app, "move_here", "Move Agora to This Screen", true, None::<&str>)?;
    let live_item = MenuItem::with_id(app, "live", "Live Searches", true, None::<&str>)?;
    let settings_item = MenuItem::with_id(app, "settings", "Settings", true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, "quit", "Exit", true, None::<&str>)?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(
        app,
        &[&find_item, &move_item, &sep1, &live_item, &settings_item, &sep2, &quit_item],
    )?;

    // Load tray icon - embedded at compile time from icons/icon.ico
    let icon_bytes = include_bytes!("../icons/icon.ico");
    let tray_icon = tauri::image::Image::from_bytes(icon_bytes)
        .unwrap_or_else(|_| app.default_window_icon().unwrap().clone());

    // Build tray icon
    TrayIconBuilder::new()
        .icon(tray_icon)
        .menu(&menu)
        .show_menu_on_left_click(false) // Right-click for menu, left-click to show window
        .tooltip("Agora - PoE Overlay")
        .on_menu_event(|app, event| {
            match event.id.as_ref() {
                // A see-through window in an odd spot: show it and make it stand out
                "find" => {
                    show_main_window(app, ShowMode::Focus);
                    request_reveal(app, REVEAL_ASKED);
                }
                // Lost on another (or a disconnected) screen: bring it to this one
                "move_here" => {
                    move_main_window_to_cursor_screen(app);
                    show_main_window(app, ShowMode::Focus);
                    request_reveal(app, REVEAL_ASKED);
                }
                "live" => open_live_view(app, ShowMode::Focus),
                "settings" => {
                    // Show window (shared path registers the close hotkey) and open settings
                    show_main_window(app, ShowMode::Focus);
                    let _ = app.emit("open-settings", ());
                }
                "quit" => {
                    app.exit(0);
                }
                _ => {}
            }
        })
        .on_tray_icon_event(|tray, event| {
            // Left-click to show/toggle window
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                // Route through the shared helpers so the close hotkey (Escape) is
                // registered/unregistered with visibility — bypassing them left Escape
                // swallowed system-wide after hiding from the tray.
                let app = tray.app_handle();
                if is_main_window_visible(app) {
                    hide_main_window(app);
                } else {
                    show_main_window(app, ShowMode::Focus);
                    request_reveal(app, REVEAL_ASKED);
                }
            }
        })
        .build(app)?;

    println!("System tray initialized");
    Ok(())
}

/// Tauri command: Get current click-through state from mouse tracker
#[tauri::command]
fn get_click_through_state(state: tauri::State<AppState>) -> bool {
    if let Ok(guard) = state.mouse_tracker.lock() {
        if let Some(ref tracker) = *guard {
            return tracker.is_click_through();
        }
    }
    true // Default to click-through enabled
}

/// Result of attempting tier data augmentation for a single group.
#[derive(PartialEq)]
enum AugmentResult {
    /// Augmentation succeeded, tier data is valid
    Success,
    /// Failed validation but plausibly the right mod group
    ValidationFail,
    /// Value wildly outside range — different mod family shares the affix name
    WrongFamily,
}

/// Try to augment a modifier with tier data from a specific group.
/// Returns the augmentation result indicating success, plausible failure, or wrong family.
fn try_augment_with_group(
    m: &mut parser::item_modifier::ItemModifier,
    group: &mod_tier_service::ModTierGroup,
    name: &str,
    pos: usize,
    is_mirrored: bool,
    // Sanctified (PoE2): rerolled values can land outside the tier range
    is_sanctified: bool,
) -> AugmentResult {
    // Find the tier entry matching this mod's affix name
    let matched_entry = group.tiers.iter()
        .find(|t| t.name.eq_ignore_ascii_case(name));

    // Check for stat position mismatch
    if let Some(entry) = &matched_entry {
        if pos >= entry.stat_min.len() || pos >= entry.stat_max.len() {
            tier_validation_service::inc_stat_position_mismatch();
            tier_validation_service::log_event(
                tier_validation_service::ValidationSeverity::Warning,
                name,
                &format!("Stat position {} exceeds tier data length (min:{}, max:{})",
                    pos, entry.stat_min.len(), entry.stat_max.len()),
            );
            m.tier_data_failed = true;
            return AugmentResult::ValidationFail;
        }
    }

    // Determine which tiers apply to this item type.
    // AMD uses relative tier numbers (T1 = best for this item type),
    // our data uses absolute tiers (T1 = globally best).
    // Compute the best available absolute tier from the offset:
    //   best_absolute = matched_absolute - relative + 1
    // e.g., relative=3 at absolute=7 → best available = T5 (tiers 5-10)
    let min_applicable_tier = match (m.tier, &matched_entry) {
        (Some(rel), Some(entry)) if rel > 0 => {
            let best = entry.tier as i32 - rel as i32 + 1;
            best.max(1) as u32
        },
        _ => 1,
    };

    // --- Detect scaling transform ---
    // PoE stores many stats as raw integers with hidden conversions.
    // Most mods use multiplicative scaling: display = raw / divisor
    // Some mods (e.g., leech) use affine scaling: display = slope * raw + offset
    //
    // Unified model: display = scale_a * raw + scale_b
    //   Multiplicative: scale_a = 1/divisor, scale_b = 0
    //   Affine fallback: scale_a = slope, scale_b = offset
    let mut scale_a = 1.0_f64;
    let mut scale_b = 0.0_f64;
    if let (Some(clip_min), Some(clip_max)) = (m.tier_min, m.tier_max) {
        if clip_min.abs() > 0.01 && clip_max.abs() > 0.01 {
            if let Some(entry) = &matched_entry {
                if let (Some(&raw_min), Some(&raw_max)) = (entry.stat_min.get(pos), entry.stat_max.get(pos)) {
                    // Use absolute values to handle negative mods correctly
                    let factor_min = (raw_min as f64).abs() / clip_min.abs();
                    let factor_max = (raw_max as f64).abs() / clip_max.abs();
                    let avg = (factor_min + factor_max) / 2.0;
                    if avg.abs() > 0.01 {
                        let diff = (factor_min - factor_max).abs() / avg.abs();
                        if diff < 0.25 {
                            // Multiplicative scaling: factors agree
                            let raw_negative = raw_min < 0 || (raw_min == 0 && raw_max < 0);
                            let clip_negative = clip_min < 0.0 || (clip_min == 0.0 && clip_max < 0.0);
                            let divisor = if raw_negative != clip_negative { -avg } else { avg };
                            scale_a = 1.0 / divisor;
                            // scale_b stays 0.0
                        } else if raw_max != raw_min {
                            // Affine fallback: factors diverge, use linear interpolation
                            // display = slope * raw + offset
                            scale_a = (clip_max - clip_min) / (raw_max as f64 - raw_min as f64);
                            scale_b = clip_min - scale_a * (raw_min as f64);
                            tier_validation_service::log_event(
                                tier_validation_service::ValidationSeverity::Info,
                                name,
                                &format!("Affine fallback: display = {:.4} * raw + {:.2} (divisor factors {:.2}/{:.2} differed by {:.1}%)",
                                    scale_a, scale_b, factor_min, factor_max, diff * 100.0),
                            );
                        } else {
                            // raw_min == raw_max: can't compute affine transform
                            tier_validation_service::inc_divisor_rejected();
                            tier_validation_service::log_event(
                                tier_validation_service::ValidationSeverity::Warning,
                                name,
                                &format!("Divisor rejected and affine impossible (raw_min == raw_max): factors {:.2}/{:.2} differ by {:.1}%",
                                    factor_min, factor_max, diff * 100.0),
                            );
                        }
                    }
                }
            }
        }
    }

    // --- Filter to applicable tiers and compute range ---
    let applicable_tiers: Vec<_> = group.tiers.iter()
        .filter(|t| t.tier >= min_applicable_tier)
        .collect();

    if !applicable_tiers.is_empty() {
        let amin = applicable_tiers.iter()
            .filter_map(|t| t.stat_min.get(pos).copied())
            .min().unwrap_or(0);
        let amax = applicable_tiers.iter()
            .filter_map(|t| t.stat_max.get(pos).copied())
            .max().unwrap_or(0);

        let scaled_min = scale_a * (amin as f64) + scale_b;
        let scaled_max = scale_a * (amax as f64) + scale_b;

        // Detect display precision from the mod's primary value
        // e.g., 56.0 → 0 decimals, 1.6 → 1, 0.14 → 2
        let primary_val = m.values.first().copied().unwrap_or(0.0);
        let display_decimals = {
            let s = format!("{}", primary_val);
            match s.find('.') {
                Some(dot) => s.trim_end_matches('0').len() - dot - 1,
                None => 0,
            }
        };
        let is_int_display = display_decimals == 0;
        let round_val = |v: f64| -> f64 {
            let factor = 10f64.powi(display_decimals as i32);
            (v * factor).round() / factor
        };

        // Set rounded all-tier min/max
        m.all_tier_min = Some(round_val(scaled_min));
        m.all_tier_max = Some(round_val(scaled_max));

        // Build tier entries with scaled values (applicable tiers only)
        m.all_tiers = Some(
            applicable_tiers.iter().filter_map(|t| {
                let tmin = t.stat_min.get(pos).copied()?;
                let tmax = t.stat_max.get(pos).copied()?;
                Some(parser::item_modifier::TierRangeInfo {
                    tier: t.tier - min_applicable_tier + 1,
                    name: t.name.clone(),
                    min: vec![round_val(scale_a * (tmin as f64) + scale_b)],
                    max: vec![round_val(scale_a * (tmax as f64) + scale_b)],
                })
            }).collect()
        );

        // Validate: mod's actual value should be in scaled range
        if let Some(&primary_val) = m.values.first() {
            // For mirrored items (Kalandra), mod values can be sign-inverted.
            // If the value has opposite sign from the tier range, use absolute value.
            let check_val = if is_mirrored
                && ((primary_val < 0.0 && scaled_min > 0.0) || (primary_val > 0.0 && scaled_max < 0.0))
            {
                primary_val.abs()
            } else {
                primary_val
            };
            let range = (scaled_max - scaled_min).abs();
            let tolerance = range * 0.30 + 2.0;
            if check_val < scaled_min - tolerance || check_val > scaled_max + tolerance {
                if is_mirrored {
                    // Kalandra mirroring can amplify/invert values beyond normal range.
                    // Keep tier data for comparison, flag for distinct UI badge.
                    m.mirrored_beyond_range = true;
                } else if is_sanctified {
                    // Sanctification rerolls values outside the tier range: the
                    // tier is still right, the value isn't an error
                    m.sanctified_beyond_range = true;
                } else {
                    let nearest = if primary_val < scaled_min { scaled_min } else { scaled_max };
                    let distance = (primary_val - nearest).abs();
                    let range_size = range.max(1.0);

                    if distance > range_size {
                        // Value is more than one full range-width beyond the boundary.
                        // This strongly indicates a different mod family sharing the affix name.
                        tier_validation_service::log_event(
                            tier_validation_service::ValidationSeverity::Info,
                            name,
                            &format!("Wrong mod family: value {:.1} is {:.1} away from [{:.1}, {:.1}] (range={:.1})",
                                primary_val, distance, scaled_min, scaled_max, range_size),
                        );
                        m.all_tier_min = None;
                        m.all_tier_max = None;
                        m.all_tiers = None;
                        return AugmentResult::WrongFamily;
                    }

                    tier_validation_service::inc_value_out_of_range();
                    tier_validation_service::log_event(
                        tier_validation_service::ValidationSeverity::Warning,
                        name,
                        &format!("Value out of range: {:.1} not in [{:.1}, {:.1}] (tol={:.1})",
                            primary_val, scaled_min, scaled_max, tolerance),
                    );
                    m.all_tier_min = None;
                    m.all_tier_max = None;
                    m.all_tiers = None;
                    m.tier_data_failed = true;
                }
            }
        }

        // Validate: all-tier range must encompass current tier range
        // Tolerance scales with range to account for divisor averaging error
        if let (Some(tier_min), Some(tier_max)) = (m.tier_min, m.tier_max) {
            if m.all_tier_min.is_some() {
                let range = (scaled_max - scaled_min).abs().max(1.0);
                let tol = if is_int_display {
                    range * 0.04 + 2.0
                } else {
                    range * 0.04 + 0.3
                };
                if tier_min < scaled_min - tol || tier_max > scaled_max + tol {
                    tier_validation_service::inc_tier_range_not_encompassed();
                    tier_validation_service::log_event(
                        tier_validation_service::ValidationSeverity::Warning,
                        name,
                        &format!("Tier range not encompassed: [{:.1}, {:.1}] not in [{:.1}, {:.1}]",
                            tier_min, tier_max, scaled_min, scaled_max),
                    );
                    m.all_tier_min = None;
                    m.all_tier_max = None;
                    m.all_tiers = None;
                    m.tier_data_failed = true;
                }
            }
        }
    }

    if m.tier_data_failed {
        AugmentResult::ValidationFail
    } else {
        AugmentResult::Success
    }
}

/// Post-process a parsed item: currency fallback detection and tier data augmentation.
/// Called from both the parse_item command and the hotkey handler.
fn augment_parsed_item(item: &mut ItemData, is_poe2: bool) {
    // Fallback: if item wasn't detected as currency by class, check currency data.
    if !item.flag.currency && !item.flag.divination_card && !item.flag.gem
        && !item.flag.weapon && !item.flag.armour && !item.flag.accessory
        && !item.flag.jewel && !item.flag.flask
        && !item.flag.map && !item.flag.waystones && !item.flag.tablet
    {
        let lookup_name = if !item.name.is_empty() { &item.name } else { &item.type_line };
        if !lookup_name.is_empty() && currency_service::find_trade_tag(lookup_name, is_poe2).is_some() {
            item.flag.currency = true;
            item.flag.normal = false;
        }
    }

    // Build stat position map for multi-line mods.
    // A descriptor can cover multiple stat lines; the first line is position 0,
    // continuation lines increment the position (used to index into stat arrays).
    let mut stat_positions: Vec<usize> = Vec::with_capacity(item.all_mods.len());
    let mut current_position = 0usize;
    for m in item.all_mods.iter() {
        if m.is_continuation {
            current_position += 1;
        } else {
            current_position = 0;
        }
        stat_positions.push(current_position);
    }

    // Augment mods with tier data from ModTiers JSON
    for (i, m) in item.all_mods.iter_mut().enumerate() {
        // Only regular prefix/suffix mods get tier data — crafted, enchant,
        // implicit, unique etc. come from different mod pools. Fractured
        // prefixes / suffixes are included: fracturing locks a regular roll.
        use parser::item_modifier::ModKind;
        if m.mod_kind != ModKind::Prefix && m.mod_kind != ModKind::Suffix {
            continue;
        }
        if m.is_essence {
            continue;
        }
        // Crafted mods have their own tier pools — don't match against regular tier data
        if m.affix_flag.crafted {
            continue;
        }
        // Unique items have their own mod ranges — regular tier data doesn't apply
        if item.flag.unique {
            continue;
        }
        // Regular jewels have their own mod pools (all T1) — skip tier augmentation
        // Abyss jewels DO have meaningful tiers, so allow them through
        if item.flag.jewel && !item.flag.item_class.to_lowercase().contains("abyss") {
            continue;
        }

        tier_validation_service::inc_total_processed();

        if let Some(name) = m.descriptor_name.clone() {
            if let Some(group) = mod_tier_service::get_tier_group(&name, is_poe2) {
                tier_validation_service::inc_with_tier_data();
                let pos = stat_positions[i];

                // Try primary group first
                let result = try_augment_with_group(m, &group, &name, pos, item.flag.mirrored, item.flag.sanctified);

                // If primary failed, search for alternative groups (name collision fallback)
                if result != AugmentResult::Success {
                    let mut any_plausible_fail = result == AugmentResult::ValidationFail;
                    let alternatives = mod_tier_service::find_groups_with_tier_name(&name, is_poe2);
                    for alt_group in &alternatives {
                        // Skip if same as primary (dedup by first tier name + count)
                        if alt_group.tiers.len() == group.tiers.len()
                            && alt_group.tiers.first().map(|t| &t.name)
                                == group.tiers.first().map(|t| &t.name)
                        {
                            continue;
                        }
                        // Reset state for retry
                        m.tier_data_failed = false;
                        m.all_tier_min = None;
                        m.all_tier_max = None;
                        m.all_tiers = None;
                        let alt_result = try_augment_with_group(m, alt_group, &name, pos, item.flag.mirrored, item.flag.sanctified);
                        if alt_result == AugmentResult::Success {
                            tier_validation_service::log_event(
                                tier_validation_service::ValidationSeverity::Info,
                                &name,
                                "Resolved via alternative tier group (name collision fallback)",
                            );
                            break;
                        }
                        if alt_result == AugmentResult::ValidationFail {
                            any_plausible_fail = true;
                        }
                    }

                    // If ALL attempts returned WrongFamily (none plausible), suppress ? badge
                    if m.tier_data_failed && !any_plausible_fail {
                        m.tier_data_failed = false;
                        tier_validation_service::log_event(
                            tier_validation_service::ValidationSeverity::Info,
                            &name,
                            "Suppressed ? badge: all tier groups are wrong mod family (affix name collision)",
                        );
                    }
                }

                if !m.tier_data_failed {
                    tier_validation_service::inc_successful();
                }
            } else {
                // Descriptor name found but no tier group in ModTiers data
                tier_validation_service::inc_missing_tier_data();
                tier_validation_service::log_event(
                    tier_validation_service::ValidationSeverity::Info,
                    &name,
                    "No tier data found in ModTiers JSON (mod may be new or use a different naming convention)",
                );
            }
        }
    }

}

// ============================================================
// Stash Tab Analyzer Commands
// ============================================================

/// Tauri command: Fetch stash tab list using POESESSID cookie auth
#[tauri::command]
async fn fetch_stash_tabs(app: tauri::AppHandle, league: String) -> Result<Vec<stash_service::StashTab>, String> {
    stash_service::fetch_tabs(&app, &league).await
}

/// Tauri command: Fetch items from a specific stash tab by index
#[tauri::command]
async fn fetch_stash_tab_items(
    app: tauri::AppHandle,
    league: String,
    tab_index: u32,
    tab_id: String,
    tab_name: String,
    is_poe2: bool,
) -> Result<Vec<stash_service::StashItem>, String> {
    stash_service::fetch_tab_items(&app, &league, tab_index, &tab_id, &tab_name, is_poe2).await
}

/// Tauri command: Get all cached stash items above a minimum tier score
#[tauri::command]
async fn get_stash_cached_items(min_score: u32) -> Result<Vec<stash_service::StashItem>, String> {
    Ok(stash_service::get_cached_items(min_score).await)
}

/// Tauri command: Clear the stash item cache (e.g., on league change)
#[tauri::command]
async fn clear_stash_cache() -> Result<(), String> {
    stash_service::clear_cache().await;
    Ok(())
}

/// Tauri command: Load stash cache from disk (if in-memory is empty)
#[tauri::command]
async fn load_stash_cache(league: String) -> Result<Vec<stash_service::StashItem>, String> {
    Ok(stash_service::load_cache_from_disk(&league).await)
}

/// Tauri command: Save stash UI preferences
#[tauri::command]
async fn save_stash_preferences(
    monitored_tabs: Vec<String>,
    min_score: Option<u32>,
    view_mode: Option<String>,
    auto_poll: Option<bool>,
    item_filter: Option<String>,
) -> Result<(), String> {
    let prefs = config_service::StashPreferences {
        monitored_tabs,
        min_score,
        view_mode,
        auto_poll,
        item_filter,
    };
    config_service::save_stash_preferences(&prefs)
}

/// Tauri command: Get stash UI preferences
#[tauri::command]
async fn get_stash_preferences() -> Result<config_service::StashPreferences, String> {
    Ok(config_service::get_stash_preferences())
}

/// Tauri command: Save PoE session credentials
#[tauri::command]
async fn set_poe_session(session_id: String, account_name: String) -> Result<(), String> {
    config_service::set_poe_session(&session_id, &account_name)
}

/// Tauri command: Get PoE session status (returns whether session exists + account name)
#[tauri::command]
async fn get_poe_session() -> Result<(bool, Option<String>), String> {
    let has_session = config_service::get_poe_session_id().is_some();
    let account = config_service::get_poe_account_name();
    Ok((has_session, account))
}

/// What the stash can read with: is the user signed in on the Trade Site (its
/// POESESSID cookie, used first), is a POESESSID saved, and the account name.
/// Never returns a session id.
#[derive(serde::Serialize)]
struct PoeSessionStatus {
    trade_site: bool,
    saved: bool,
    account: Option<String>,
}

#[tauri::command]
async fn get_poe_session_status(app: tauri::AppHandle) -> Result<PoeSessionStatus, String> {
    Ok(PoeSessionStatus {
        trade_site: services::poe_session::trade_site_session(&app).is_some(),
        saved: config_service::get_poe_session_id().is_some(),
        account: config_service::get_poe_account_name().filter(|a| !a.trim().is_empty()),
    })
}

/// Tauri command: Clear PoE session credentials
#[tauri::command]
async fn clear_poe_session() -> Result<(), String> {
    config_service::clear_poe_session()
}

// ============================================================
// PoE2 Listings Commands (PoE2 has no stash API — see poe2_listings_service)
// ============================================================

/// Tauri command: Scan all of the account's PoE2 trade listings for a league.
/// Emits `poe2-listings-progress` events while fetching.
#[tauri::command]
async fn scan_poe2_listings(
    app: tauri::AppHandle,
    league: String,
) -> Result<poe2_listings_service::Poe2ListingsCache, String> {
    let emitter = app.clone();
    let result = poe2_listings_service::scan_listings(&league, move |p| {
        poe2_listings_service::set_current_progress(Some(p.clone()));
        let _ = emitter.emit("poe2-listings-progress", &p);
    })
    .await;
    // A re-mounted Stash view isn't the caller awaiting this result, so announce
    // completion (success or error) as an event too.
    poe2_listings_service::set_current_progress(None);
    let _ = app.emit("poe2-listings-done", serde_json::json!({
        "league": league,
        "ok": result.is_ok(),
        "error": result.as_ref().err(),
    }));
    result
}

/// Tauri command: check the releases endpoint for a newer Agora (manual
/// "Check for updates"). Ok(None) = up to date.
#[tauri::command]
async fn check_for_update(app: tauri::AppHandle) -> Result<Option<services::updater_service::UpdateInfo>, String> {
    services::updater_service::check(&app).await
}

/// Tauri command: current version, whether updates are configured, and the
/// update found by the last check (startup or manual), if any.
#[tauri::command]
async fn get_update_status(app: tauri::AppHandle) -> Result<services::updater_service::UpdateStatus, String> {
    Ok(services::updater_service::status(&app).await)
}

/// Tauri command: download, verify and install the pending update. On Windows
/// Agora exits when the installer starts (it relaunches Agora when done).
#[tauri::command]
async fn install_update(app: tauri::AppHandle) -> Result<(), String> {
    services::updater_service::install(&app).await
}

/// Tauri command: open the latest release's page in the browser, where a
/// portable copy downloads its new version. The address is fixed in the backend.
#[tauri::command]
fn open_download_page() -> Result<(), String> {
    open::that(services::updater_service::RELEASES_URL).map_err(|e| format!("Couldn't open the browser: {}", e))
}

/// Tauri command: the last few releases' notes, for Settings → Updates
#[tauri::command]
async fn get_release_history() -> Result<Vec<services::updater_service::ReleaseNotesEntry>, String> {
    services::updater_service::release_history().await
}

/// Tauri command: each game's data state for Settings → Updates (also sent as `game-data-status`)
#[tauri::command]
fn get_game_data_status() -> Vec<game_data_refresh::GameDataStatus> {
    game_data_refresh::status()
}

/// Tauri command: download the trade site's data and read the game files again now
/// (in the background; progress arrives as `game-data-status`)
#[tauri::command]
fn update_game_data_now(app: tauri::AppHandle) -> Result<(), String> {
    game_data_refresh::update_now(app)
}

/// Tauri command: new leagues found at startup that the user hasn't answered yet
#[tauri::command]
fn get_new_leagues(is_poe2: bool) -> Vec<league_service::LeagueResult> {
    league_service::get_new_leagues(is_poe2)
}

/// Tauri command: the user picked a league or dismissed the new-league offer
#[tauri::command]
fn dismiss_new_leagues(is_poe2: bool) -> Result<(), String> {
    league_service::dismiss_new_leagues(is_poe2)
}

/// Tauri command: progress of the PoE2 listings scan currently running (None if idle)
#[tauri::command]
async fn get_poe2_scan_progress() -> Result<Option<poe2_listings_service::Poe2ScanProgress>, String> {
    Ok(poe2_listings_service::current_progress())
}

/// Tauri command: Stop a running PoE2 listings scan before its next request
#[tauri::command]
async fn cancel_poe2_listings_scan() -> Result<(), String> {
    poe2_listings_service::cancel_scan();
    Ok(())
}

/// Tauri command: Last PoE2 listings scan for a league (from disk), if any
#[tauri::command]
async fn get_cached_poe2_listings(
    league: String,
) -> Result<Option<poe2_listings_service::Poe2ListingsCache>, String> {
    Ok(poe2_listings_service::get_cached_listings(&league))
}

/// Tauri command: Fetch PoE2 sold history (needs POESESSID). Without `force`,
/// a cache younger than 10 minutes is returned without a request.
#[tauri::command]
async fn fetch_poe2_sold_history(
    league: String,
    force: bool,
) -> Result<poe2_listings_service::Poe2SoldHistoryCache, String> {
    poe2_listings_service::fetch_sold_history(&league, force).await
}

/// Tauri command: Cached PoE2 sold history for a league (from disk), if any
#[tauri::command]
async fn get_cached_poe2_sold_history(
    league: String,
) -> Result<Option<poe2_listings_service::Poe2SoldHistoryCache>, String> {
    Ok(poe2_listings_service::get_cached_history(&league))
}

/// Tauri command: Search trade for an item
/// enabled_mod_indices: Optional list of mod indices to include in search (default: all mods)
/// mod_adjustments: Optional user-provided min/max overrides for specific mods
/// pseudo_filters: Optional pseudo-mod filter settings (total life, total res, etc.)
/// stat_filters: Optional item stat filter settings (iLvl, quality, armour, ES, etc.)
/// search_toggles: Optional toggles for category/base type/rarity filters
/// fractured_as_explicit_indices: Optional list of fractured mod indices to search as Explicit
/// Returns SearchResult with trade URL and query info for fetching item details
#[tauri::command]
async fn search_trade(
    item: Option<ItemData>,
    is_poe2: bool,
    league: String,
    enabled_mod_indices: Option<Vec<usize>>,
    mod_adjustments: Option<Vec<trade_api::ModAdjustment>>,
    additional_filters: Option<Vec<trade_api::AdditionalFilter>>,
    stat_filters: Option<trade_api::ItemStatFilters>,
    search_toggles: Option<trade_api::SearchToggles>,
    fractured_as_explicit_indices: Option<Vec<usize>>,
    filter_selections: Option<trade_api::FilterSelections>,
    stat_groups: Option<Vec<trade_api::StatGroupInput>>,
    main_stat_group: Option<trade_api::StatGroupInput>,
    compare_mod_indices: Option<Vec<usize>>,
    ticket: Option<u64>,
    reuse_recent: Option<bool>,
    from_hotkey: Option<bool>,
) -> Result<trade_api::SearchResult, String> {
    // Ensure filters are loaded for the correct game version
    if filter_service::get_cached_filter_data(is_poe2).is_none() {
        filter_service::load_filter_data(is_poe2).await?;
    }

    // Search trade API with optional mod filtering, adjustments, additional filters, stat filters, and search toggles
    trade_api::search_trade(
        item.as_ref(),
        is_poe2,
        &league,
        enabled_mod_indices.as_deref(),
        mod_adjustments.as_deref(),
        additional_filters.as_deref(),
        stat_filters.as_ref(),
        search_toggles.as_ref(),
        fractured_as_explicit_indices.as_deref(),
        filter_selections.as_ref(),
        stat_groups.as_deref(),
        main_stat_group.as_ref(),
        compare_mod_indices.as_deref(),
        trade_api::SearchOptions {
            ticket,
            // Quick price check (Ctrl+Shift+D): an identical recent search is reused
            reuse_within: reuse_recent.unwrap_or(false).then_some(trade_api::QUICK_CHECK_REUSE),
            // A quick check (hotkey): repeats of one search wait longer each time
            accidental: from_hotkey.unwrap_or(false),
        },
    ).await
}

/// Tauri command: the page moved on (new item, Clear, league change). Searches
/// it started with an older ticket give up while they wait in the rate limiter
/// instead of being sent (`trade_api::supersede_searches`).
#[tauri::command]
fn supersede_trade_searches(ticket: u64) {
    trade_api::supersede_searches(ticket);
}

/// Tauri command: the trade query a search with these inputs would send, without
/// sending it (used to save a search). Same parameters as `search_trade`.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn build_trade_query(
    item: Option<ItemData>,
    is_poe2: bool,
    league: String,
    enabled_mod_indices: Option<Vec<usize>>,
    mod_adjustments: Option<Vec<trade_api::ModAdjustment>>,
    additional_filters: Option<Vec<trade_api::AdditionalFilter>>,
    stat_filters: Option<trade_api::ItemStatFilters>,
    search_toggles: Option<trade_api::SearchToggles>,
    fractured_as_explicit_indices: Option<Vec<usize>>,
    filter_selections: Option<trade_api::FilterSelections>,
    stat_groups: Option<Vec<trade_api::StatGroupInput>>,
    main_stat_group: Option<trade_api::StatGroupInput>,
    compare_mod_indices: Option<Vec<usize>>,
) -> Result<serde_json::Value, String> {
    if filter_service::get_cached_filter_data(is_poe2).is_none() {
        filter_service::load_filter_data(is_poe2).await?;
    }
    let request = trade_api::build_full_request(
        item.as_ref(), is_poe2, &league, enabled_mod_indices.as_deref(), mod_adjustments.as_deref(),
        additional_filters.as_deref(), stat_filters.as_ref(), search_toggles.as_ref(),
        fractured_as_explicit_indices.as_deref(), filter_selections.as_ref(), stat_groups.as_deref(), main_stat_group.as_ref(),
        compare_mod_indices.as_deref(),
    );
    Ok(request["query"].clone())
}

/// Tauri command: run a stored trade query (saved search / imported URL) as-is,
/// sorted by price like Agora's own searches.
#[tauri::command]
async fn search_trade_query(
    query: serde_json::Value,
    is_poe2: bool,
    league: String,
) -> Result<trade_api::SearchResult, String> {
    if !query.is_object() {
        return Err("Not a trade query".into());
    }
    let request = serde_json::json!({ "query": query, "sort": { "price": "asc" } });
    trade_api::send_search_json(request, is_poe2, &league).await
}

/// Tauri command: re-run the results' search with another sort (a result
/// column header was clicked). 1 search; the new query id replaces the old one
/// for Load More and purchases, as any search does.
#[tauri::command]
async fn resort_last_search(
    sort_key: String,
    direction: String,
    is_poe2: bool,
    league: String,
    compare_ids: Option<Vec<String>>,
) -> Result<trade_api::SearchResult, String> {
    trade_api::resort_last_search(&sort_key, &direction, is_poe2, &league, compare_ids.as_deref()).await
}

/// Tauri command: saved searches
#[tauri::command]
fn list_saved_searches() -> Vec<services::saved_search_service::SavedSearch> {
    services::saved_search_service::list()
}

#[tauri::command]
fn save_search(search: services::saved_search_service::SavedSearch) -> Result<services::saved_search_service::SavedSearch, String> {
    services::saved_search_service::upsert(search)
}

#[tauri::command]
fn delete_saved_search(id: String) -> Result<(), String> {
    services::saved_search_service::delete(&id)
}

/// Rename a saved-search group (to = "" ungroups its searches)
#[tauri::command]
fn rename_saved_search_group(from: String, to: String) -> Result<(), String> {
    services::saved_search_service::rename_group(&from, &to)
}

/// The user's order of the saved-search groups
#[tauri::command]
fn get_saved_search_group_order() -> Vec<String> {
    services::saved_search_service::group_order()
}

/// Store a new order of the saved-search groups (dragged in the Saved view)
#[tauri::command]
fn set_saved_search_group_order(order: Vec<String>) -> Result<Vec<String>, String> {
    services::saved_search_service::set_group_order(order)
}

/// Tauri command: start a live search for a trade query (see live_search_service)
#[tauri::command]
async fn start_live_search(
    app: tauri::AppHandle,
    name: String,
    query: serde_json::Value,
    is_poe2: bool,
    league: String,
    saved_search_id: Option<String>,
) -> Result<services::live_search_service::LiveSearchInfo, String> {
    services::live_search_service::start(app, name, query, is_poe2, league, saved_search_id).await
}

/// Tauri command: change a live search's filters (Edit → Update live search)
#[tauri::command]
async fn update_live_search(
    app: tauri::AppHandle,
    id: String,
    name: Option<String>,
    query: serde_json::Value,
) -> Result<services::live_search_service::LiveSearchInfo, String> {
    services::live_search_service::update(app, &id, name, query).await
}

#[tauri::command]
fn stop_live_search(app: tauri::AppHandle, id: String) -> Result<(), String> {
    services::live_search_service::stop(&app, &id)
}

#[tauri::command]
fn restart_live_search(app: tauri::AppHandle, id: String) -> Result<services::live_search_service::LiveSearchInfo, String> {
    services::live_search_service::restart(app, &id)
}

#[tauri::command]
fn remove_live_search(id: String) -> Result<(), String> {
    services::live_search_service::remove(&id)
}

#[tauri::command]
fn list_live_searches() -> Vec<services::live_search_service::LiveSearchInfo> {
    services::live_search_service::list()
}

/// Tauri command: re-check up to 10 listings (still listed with their current
/// price, or gone). `live_search_id` set: listings in that live search's feed
/// (`background` = the feed's automatic check, idle-only priority); otherwise
/// listings of the Trade tab's search `query_id`.
#[tauri::command]
async fn refresh_listings(
    app: tauri::AppHandle,
    ids: Vec<String>,
    is_poe2: bool,
    query_id: Option<String>,
    live_search_id: Option<String>,
    background: Option<bool>,
) -> Result<services::trade_api::ListingRefresh, String> {
    if let Some(live) = live_search_id {
        return services::live_search_service::refresh(&app, &live, ids, background.unwrap_or(false)).await;
    }
    services::trade_api::valid_listing_ids(&ids)?;
    let query_id = query_id.filter(|q| !q.is_empty()).ok_or("No search to check the listing against")?;
    services::trade_api::refresh_trade_listings(&query_id, &ids, is_poe2).await
}

/// Tauri command: Cloudflare check state for the banner ("native" | "needed" |
/// "active"; see browser_bridge). Changes arrive as `cloudflare-check` events.
#[tauri::command]
fn get_cloudflare_check_state() -> &'static str {
    services::browser_bridge::state_name()
}

/// Tauri commands: the verified search view (search_view). State for the banner
/// ("off" | "unknown" | "verified" | "needed" | "paused"); changes arrive as
/// `search-check` events. Showing it lets the user pass Cloudflare's check.
#[tauri::command]
fn get_search_check_state() -> &'static str {
    services::search_view::state_name()
}

#[tauri::command]
async fn show_search_check(x: f64, y: f64, width: f64, height: f64) -> Result<(), String> {
    services::search_view::show(x, y, width, height).await
}

#[tauri::command]
async fn hide_search_check() {
    services::search_view::hide();
}

/// Do searches run as the user's account? (their choice, and what GGG said last;
/// changes arrive as `search-account` events)
#[tauri::command]
fn get_search_account() -> services::search_view::AccountState {
    services::search_view::account_state()
}

#[tauri::command]
async fn set_search_account(use_account: bool) -> Result<(), String> {
    services::search_view::set_account(use_account).await
}

#[tauri::command]
fn get_verified_searches() -> bool {
    config_service::get_verified_searches()
}

#[tauri::command]
fn set_verified_searches(enabled: bool) -> Result<(), String> {
    config_service::set_verified_searches(enabled)?;
    services::search_view::emit_state();
    Ok(())
}

/// Tauri commands: the user's own live-search alert sounds (alert_sound_service)
#[tauri::command]
fn list_alert_sounds() -> Vec<String> {
    services::alert_sound_service::list()
}

#[tauri::command]
fn import_alert_sound(path: String) -> Result<String, String> {
    services::alert_sound_service::import(&path)
}

/// The sound's bytes (raw, not JSON) for WebAudio to decode
#[tauri::command]
fn read_alert_sound(name: String) -> Result<tauri::ipc::Response, String> {
    services::alert_sound_service::read(&name).map(tauri::ipc::Response::new)
}

#[tauri::command]
fn delete_alert_sound(name: String) -> Result<(), String> {
    services::alert_sound_service::delete(&name)
}

/// Tauri command: decode a trade-site search URL into its query (offline)
#[tauri::command]
fn decode_trade_url(url: String) -> Result<services::saved_search_service::DecodedTradeUrl, String> {
    services::saved_search_service::decode_trade_url(&url)
}

/// Text + category for stat ids, to label stats when a stored query is loaded
/// into the filter editor. Unknown ids are returned with the id as text.
#[tauri::command]
async fn get_stat_texts(ids: Vec<String>, is_poe2: bool) -> Result<Vec<filter_service::FilterSearchResult>, String> {
    if filter_service::get_cached_filter_data(is_poe2).is_none() {
        filter_service::load_filter_data(is_poe2).await?;
    }
    Ok(ids
        .into_iter()
        .take(500)
        .map(|id| match filter_service::find_entry_by_id(&id, is_poe2) {
            Some(e) => {
                let mut cat = e.entry_type.clone();
                if let Some(first) = cat.get_mut(0..1) { first.make_ascii_uppercase(); }
                let text = if is_poe2 { services::trade_api::poe2_stat_display_text(&id, &e.text) } else { e.text };
                filter_service::FilterSearchResult { id, text, category: cat }
            }
            None => filter_service::FilterSearchResult { text: id.clone(), id, category: String::new() },
        })
        .collect())
}

/// Tauri command: Fetch item details for trade results
#[tauri::command]
async fn fetch_results(
    query_id: String,
    result_ids: Vec<String>,
    league: String,
    is_poe2: bool,
) -> Result<Vec<trade_api::TradeResultItem>, String> {
    trade_api::fetch_trade_results(&query_id, &result_ids, &league, is_poe2).await
}

/// Tauri command: Check which mods are searchable in the trade API filter database
/// Returns a Vec<bool> where true = mod is searchable, false = not in filter DB
#[tauri::command]
fn check_mod_searchability(item: ItemData) -> Vec<bool> {
    trade_api::check_mod_searchability(&item)
}

/// Tauri command: per mod, false when its trade stat has no number (a yes/no
/// stat: no Min / Max or Compare in the Filters tab)
#[tauri::command]
fn check_mod_value_kinds(item: ItemData) -> Vec<bool> {
    trade_api::mod_value_kinds(&item)
}

/// Tauri command: Search the filter database for stat mods matching a query string.
/// Returns up to 300 results in GGG's order, as the trade site lists them
/// (`filter_service::search_filter_entries`): every match, in a scrolling list
/// (it was 20, which hid e.g. "Adds # to # Fire Damage to Attacks" behind 20
/// other "fire dam" matches until more words were typed).
#[tauri::command]
async fn search_filters(query: String, is_poe2: bool) -> Result<Vec<filter_service::FilterSearchResult>, String> {
    if filter_service::get_cached_filter_data(is_poe2).is_none() {
        filter_service::load_filter_data(is_poe2).await?;
    }
    Ok(filter_service::search_filter_entries(&query, is_poe2, 300))
}

/// Tauri command: Resolve temple room names to trade API filter IDs.
/// Takes room names from the clipboard "Open Rooms:" section and returns matching
/// pseudo stat filter entries (e.g., "Hall of War (Tier 3)" → pseudo.pseudo_temple_breeding_room_3).
#[tauri::command]
async fn resolve_temple_rooms(rooms: Vec<String>, is_poe2: bool) -> Result<Vec<filter_service::FilterSearchResult>, String> {
    if filter_service::get_cached_filter_data(is_poe2).is_none() {
        filter_service::load_filter_data(is_poe2).await?;
    }
    let mut results = Vec::new();
    for room in &rooms {
        // The room's own stat, by its exact text (not the word search, whose order
        // is GGG's list order: its first match needn't be this room)
        if let Some(entry) = filter_service::find_entry_by_text(&format!("Has Room: {}", room), is_poe2) {
            results.push(entry);
        }
    }
    Ok(results)
}

/// Tauri command: Search base types by name with optional category filter.
/// Uses a higher limit when a category filter is set (to show the full category list).
#[tauri::command]
async fn search_bases(
    query: String,
    category_filter: String,
    is_poe2: bool,
) -> Result<Vec<base_service::BaseSearchResult>, String> {
    let limit = if category_filter.is_empty() { 50 } else { 500 };
    let results = base_service::search_base_entries(&query, &category_filter, is_poe2, limit);
    Ok(results)
}

/// One "Search Items" result: a unique (name + base type) or a base type.
#[derive(serde::Serialize)]
struct ItemSearchResult {
    /// Unique name; None for a base type
    name: Option<String>,
    #[serde(rename = "type")]
    item_type: String,
    category: String,
}

/// Tauri command: the in-game style "Search Items" box. Uniques (by name or
/// base) first, then base types.
#[tauri::command]
async fn search_items(query: String, category_filter: String, is_poe2: bool) -> Vec<ItemSearchResult> {
    let uniques = services::gem_data_service::search_uniques(&query, &category_filter, is_poe2, 25);
    let bases = base_service::search_base_entries(&query, &category_filter, is_poe2, 50);
    uniques
        .into_iter()
        .map(|u| ItemSearchResult { name: Some(u.name), item_type: u.item_type, category: u.category })
        .chain(bases.into_iter().map(|b| ItemSearchResult { name: None, item_type: b.name, category: b.category }))
        .take(60)
        .collect()
}

/// Trade site home page (no search query, so loading it makes no search/fetch API calls).
fn trade_home_url(is_poe2: bool) -> &'static str {
    if is_poe2 {
        "https://www.pathofexile.com/trade2"
    } else {
        "https://www.pathofexile.com/trade"
    }
}

/// Parse a URL destined for the trade webview and require it to be an https
/// pathofexile.com URL. Prevents the embedded webview being pointed elsewhere.
fn validate_trade_url(raw: &str) -> Result<tauri::Url, String> {
    let url: tauri::Url = raw.parse().map_err(|e| format!("Invalid URL: {}", e))?;
    let host_ok = matches!(url.host_str(), Some("www.pathofexile.com") | Some("pathofexile.com"));
    if url.scheme() != "https" || !host_ok {
        return Err(format!("Refusing to open non-pathofexile.com URL in trade webview: {}", raw));
    }
    Ok(url)
}

/// Account for the API calls the trade site makes when the webview loads a
/// search URL. The PoE trade site issues 1 search (re-fetches listing IDs for the
/// stored query) + 1 fetch (item details). Uses reserve_slot (not acquire_slot)
/// because no HTTP response comes back to our code — the webview makes the calls.
/// Call this before EVERY webview navigation to a /search/ URL.
async fn reserve_trade_page_load() -> Result<(), String> {
    services::rate_limit_service::reserve_slot(
        services::rate_limit_service::EndpointType::TradeSearch,
    ).await?;
    services::rate_limit_service::reserve_slot(
        services::rate_limit_service::EndpointType::TradeFetch,
    ).await?;
    Ok(())
}

/// Internal helper: Ensure the trade-browser webview exists.
/// Creates it with event handlers if it doesn't exist yet.
/// "AGORA_AUTH_TRUE@@1764633600000" → "AGORA_AUTH_TRUE": the injected scripts
/// add a unique "@@<time>" so every message is a title change.
fn strip_title_nonce(title: &str) -> String {
    match title.rfind("@@") {
        Some(i) if i + 2 < title.len() && title[i + 2..].bytes().all(|b| b.is_ascii_digit()) => title[..i].to_string(),
        _ => title.to_string(),
    }
}

/// Returns Ok(true) if a new webview was created, Ok(false) if it already existed.
fn ensure_trade_webview(
    app: &tauri::AppHandle,
    initial_url: tauri::Url,
    position: tauri::LogicalPosition<f64>,
    size: tauri::LogicalSize<f64>,
) -> Result<bool, String> {
    if app.get_webview("trade-browser").is_some() {
        return Ok(false);
    }

    let window = app.get_window("main")
        .ok_or("Main window not found")?;

    let app_handle_title = app.clone();
    let app_handle_load = app.clone();

    let webview = tauri::webview::WebviewBuilder::new(
        "trade-browser",
        tauri::WebviewUrl::External(initial_url),
    )
    // Only allow https (and about:blank) top-level navigations. Blocks file:,
    // custom protocol handlers, etc. Other https hosts stay allowed so the PoE
    // login flow (Steam/console sign-in) keeps working. IPC access from this
    // webview is separately blocked by the ACL (remote origin has no capability).
    .on_navigation(|url| matches!(url.scheme(), "https" | "about"))
    .on_document_title_changed(move |_webview, title| {
        // Detect AGORA_ prefixed title changes for purchase/auth feedback.
        // Messages end in "@@<time>" (unique, so a repeated answer is still a change)
        let title = strip_title_nonce(&title);
        if let Some(status) = title.strip_prefix("AGORA_PURCHASE_") {
            if let Some(reason) = status.strip_prefix("DIRECT_FAILED:") {
                // Direct hideout request rejected: fall back to the page-click method
                log_purchase(&format!("direct request failed: {}", reason));
                if let Some(ctx) = take_pending_fallback() {
                    let app = app_handle_title.clone();
                    tauri::async_runtime::spawn(async move {
                        // A known token skipped the page's fetch: check once
                        // whether the listing is gone before the slow fallback
                        if ctx.token_used && purchase_listing_gone(&ctx).await {
                            log_purchase("listing gone (sold or delisted), found after the direct request failed");
                            let _ = app.emit("purchase-result", "GONE".to_string());
                            return;
                        }
                        if let Err(e) = run_click_purchase(app.clone(), ctx).await {
                            let _ = app.emit("purchase-result", format!("ERROR:{}", e));
                        }
                    });
                }
                return;
            }
            if status == "GONE" {
                // The listing's fetch came back null: sold or delisted. The
                // click method can't find it either, so don't fall back.
                log_purchase("listing gone (sold or delisted)");
                take_pending_fallback();
                let _ = app_handle_title.emit("purchase-result", "GONE".to_string());
                return;
            }
            if status == "DIRECT_SUCCESS" {
                log_purchase("direct request succeeded");
                take_pending_fallback(); // answered: the watchdog must not fall back
                let _ = app_handle_title.emit("purchase-result", "SUCCESS".to_string());
                return;
            }
            let _ = app_handle_title.emit("purchase-result", status.to_string());
        } else if let Some(status) = title.strip_prefix("AGORA_AUTH_") {
            if status == "TRUE" {
                // Signed in on the Trade Site tab: searches may use that login
                tauri::async_runtime::spawn(async {
                    if let Err(e) = services::search_view::copy_login().await {
                        eprintln!("[SearchView] copying the login failed: {}", e);
                    }
                });
            }
            let _ = app_handle_title.emit("trade-auth-status", status.to_string());
        } else if let Some(diag) = title.strip_prefix("AGORA_DIAG_") {
            if diag.starts_with("PURCHASE_") {
                // What the trade site's own Travel to Hideout button sent/received
                log_purchase(diag);
            }
            let _ = app_handle_title.emit("trade-diag", diag.to_string());
        }
    })
    .on_page_load(move |webview, payload| {
        if matches!(payload.event(), tauri::webview::PageLoadEvent::Finished) {
            let _ = app_handle_load.emit("trade-page-loaded", payload.url().to_string());
            // Auth check waiting for the newly created webview's first page
            if let Some(js) = take_pending_auth_js() {
                let _ = webview.eval(&js);
            }
            // A purchase is waiting for this search page: click as soon as it has
            // loaded (the script itself polls until the listing row renders).
            if payload.url().path().contains("/search/") {
                if let Some(js) = take_pending_purchase_js() {
                    let _ = webview.eval(&js);
                }
            }
        }
    });

    window.add_child(webview, position, size)
        .map_err(|e| format!("Failed to create trade webview: {}", e))?;

    Ok(true)
}

/// Tauri command: Show trade website in a child webview embedded in the main window.
/// Creates the webview if it doesn't exist, or navigates + repositions if it does.
/// Position/size are logical pixels from the frontend's tab content bounding rect.
#[tauri::command]
async fn show_trade_webview(
    app: tauri::AppHandle,
    trade_url: String,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> Result<(), String> {
    let url = validate_trade_url(&trade_url)?;
    let position = tauri::LogicalPosition::new(x, y);
    let size = tauri::LogicalSize::new(width, height);

    reserve_trade_page_load().await?;

    // Try to create the webview (returns false if it already exists)
    let created = ensure_trade_webview(&app, url.clone(), position, size)?;

    if !created {
        // Webview already exists — navigate and reposition
        if let Some(existing) = app.get_webview("trade-browser") {
            existing.navigate(url).map_err(|e| format!("Failed to navigate: {}", e))?;
            existing.set_position(position).map_err(|e| format!("Failed to set position: {}", e))?;
            existing.set_size(size).map_err(|e| format!("Failed to set size: {}", e))?;
        }
    }

    Ok(())
}

/// Tauri command: Hide the trade webview by moving it off-screen.
/// Preserves login session and page state.
#[tauri::command]
async fn hide_trade_webview(app: tauri::AppHandle) -> Result<(), String> {
    if let Some(webview) = app.get_webview("trade-browser") {
        webview.set_position(tauri::LogicalPosition::new(-10000.0, -10000.0))
            .map_err(|e| format!("Failed to hide webview: {}", e))?;
    }
    Ok(())
}

/// Tauri command: Resize/reposition the trade webview (e.g., on window resize).
#[tauri::command]
async fn resize_trade_webview(
    app: tauri::AppHandle,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> Result<(), String> {
    if let Some(webview) = app.get_webview("trade-browser") {
        webview.set_position(tauri::LogicalPosition::new(x, y))
            .map_err(|e| format!("Failed to set position: {}", e))?;
        webview.set_size(tauri::LogicalSize::new(width, height))
            .map_err(|e| format!("Failed to set size: {}", e))?;
    }
    Ok(())
}

/// Build JavaScript for checking authentication on the PoE trade site.
/// Uses verified DOM selectors from diagnostic inspection:
///   - Logged in: .shopCurrentCoinValue.account (coin balance) or ul.nav.nav-tabs.account
///   - Logged out: a[href*="/login"]
fn build_auth_check_js(_is_poe2: bool) -> String {
    r#"
    (function() {
        var origTitle = document.title;
        var attempts = 0;
        var maxAttempts = 10;

        // The answer goes through document.title. Agora reads the title when its
        // handler runs on the (possibly busy) main thread, so the message stays
        // 3 s (it was 150 ms: answers got lost and "Checking..." never ended).
        // The "@@<time>" suffix makes every answer a title change, even a repeat.
        function report(answer) {
            document.title = 'AGORA_AUTH_' + answer + '@@' + Date.now();
            setTimeout(function() { document.title = origTitle; }, 3000);
        }

        function checkAuth() {
            attempts++;

            // If we're on a login page, not authenticated
            if (window.location.pathname.includes('/login')) {
                report('FALSE');
                return;
            }

            // Logged in: account-related elements are present (verified selectors)
            var accountEl = document.querySelector('.shopCurrentCoinValue.account, ul.nav.nav-tabs.account');
            if (accountEl) {
                report('TRUE');
                return;
            }

            // Not logged in: login link is present
            var loginLink = document.querySelector('a[href*="/login"]');
            if (loginLink) {
                report('FALSE');
                return;
            }

            // Page may still be loading, retry
            if (attempts < maxAttempts) {
                setTimeout(checkAuth, 500);
            } else {
                // Default to false if we can't determine
                report('FALSE');
            }
        }

        checkAuth();
    })();
    "#.to_string()
}

/// Build JavaScript for finding a listing and clicking "Travel to Hideout" on the PoE trade site.
/// Uses verified DOM selectors from diagnostic inspection:
///   - Listing row: div.row[data-id="LISTING_ID"]
///   - Travel button: button.direct-btn (text: "Travel to Hideout")
/// Everything needed to buy a listing the slow way (targeted search + page click).
#[derive(Clone)]
struct PurchaseCtx {
    trade_url: String,
    listing_id: String,
    is_poe2: bool,
    seller_account: String,
    league: String,
    /// The listing's search request when it isn't the Trade tab's last search
    /// (a live search); the click fallback searches by seller with it.
    base_request: Option<serde_json::Value>,
    /// The direct request used a known hideout token (no fetch in the page), so
    /// a failure doesn't yet say whether the listing is gone
    token_used: bool,
}

/// Set while a direct hideout request is in flight: the context to fall back to
/// if it fails or never answers. Taken (at most once) by the title handler or
/// the watchdog in `initiate_purchase`.
static PENDING_FALLBACK: Mutex<Option<PurchaseCtx>> = Mutex::new(None);

fn take_pending_fallback() -> Option<PurchaseCtx> {
    PENDING_FALLBACK.lock().ok().and_then(|mut p| p.take())
}

/// Purchase diagnostics: `%APPDATA%\Agora\purchase_log.txt` (capped)
fn log_purchase(line: &str) {
    if let Some(dir) = dirs::config_dir() {
        let stamp = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
        services::fs_util::append_capped_log(
            &dir.join("Agora").join("purchase_log.txt"),
            &format!("[{}] {}", stamp, line),
        );
    }
    println!("[Purchase] {}", line);
}

/// JS for the trade webview: do what the site's "Travel to Hideout" button does,
/// from the logged-in trade page (same origin, the user's own session):
/// 1. unless a token is already known, GET `/api/<base>/fetch/<listing>?query=<id>`.
///    The hideout token is only included for LOGGED-IN fetches (it is tied to
///    the buyer), so Agora's own anonymous fetches never carry it;
/// 2. POST `/api/<base>/whisper` `{"token": listing.hideout_token}` → `{"success":true}`
///    (format verified Nov 30 2026 from the real button, purchase_log.txt).
/// Reports AGORA_PURCHASE_DIRECT_SUCCESS, AGORA_PURCHASE_GONE (the fetch answered
/// `null`: sold or delisted) or AGORA_PURCHASE_DIRECT_FAILED:<why>.
fn build_direct_purchase_js(api_base: &str, listing_id: &str, query_id: &str, known_token: Option<&str>) -> String {
    format!(r#"
    (function() {{
        var origTitle = document.title;
        var BASE = '/api/' + {} + '/';
        var LISTING_ID = {};
        var QUERY_ID = {};
        var KNOWN_TOKEN = {};
        function report(s) {{
            // Kept 3 s with a unique suffix: see the auth check script
            document.title = 'AGORA_PURCHASE_' + s + '@@' + Date.now();
            setTimeout(function() {{ document.title = origTitle; }}, 3000);
        }}
        if (location.hostname !== 'www.pathofexile.com') {{
            report('DIRECT_FAILED:trade page not loaded (' + location.hostname + ')');
            return;
        }}
        var headers = {{ 'X-Requested-With': 'XMLHttpRequest' }};
        function getToken() {{
            if (KNOWN_TOKEN) return Promise.resolve(KNOWN_TOKEN);
            return fetch(BASE + 'fetch/' + encodeURIComponent(LISTING_ID) + '?query=' + encodeURIComponent(QUERY_ID), {{
                credentials: 'same-origin', headers: headers
            }}).then(function(r) {{
                if (!r.ok) throw new Error('fetch HTTP ' + r.status);
                return r.json();
            }}).then(function(j) {{
                // A sold / delisted listing comes back as null in its slot
                if (j && Array.isArray(j.result) && j.result.length === 1 && j.result[0] === null) {{
                    var gone = new Error('gone');
                    gone.agoraGone = true;
                    throw gone;
                }}
                var item = j && j.result && j.result[0];
                var listing = item && item.listing;
                if (!listing) throw new Error('listing not found (sold or delisted?)');
                if (listing.hideout_token) return listing.hideout_token;
                throw new Error('no hideout token; listing keys: ' + Object.keys(listing).join(','));
            }});
        }}
        getToken().then(function(token) {{
            return fetch(BASE + 'whisper', {{
                method: 'POST',
                credentials: 'same-origin',
                headers: {{ 'Content-Type': 'application/json', 'X-Requested-With': 'XMLHttpRequest' }},
                body: JSON.stringify({{ token: token }})
            }});
        }}).then(function(r) {{
            return r.text().then(function(t) {{ return {{ status: r.status, text: t }}; }});
        }}).then(function(res) {{
            var ok = false;
            try {{ var j = JSON.parse(res.text); ok = res.status === 200 && j && j.success === true; }} catch (e) {{}}
            report(ok ? 'DIRECT_SUCCESS' : 'DIRECT_FAILED:whisper HTTP ' + res.status + ' ' + res.text.substring(0, 200));
        }}).catch(function(e) {{
            if (e && e.agoraGone) {{ report('GONE'); return; }}
            report('DIRECT_FAILED:' + (e && e.message ? e.message : e));
        }});
    }})();
    "#,
        js_string(api_base),
        js_string(listing_id),
        js_string(query_id),
        known_token.map(js_string).unwrap_or_else(|| "null".to_string()),
    )
}

/// Query id of a trade search URL: `…/search/[poe2/]<League>/<queryId>`.
/// None for a league page without a query (`…/search/poe2/Standard`).
fn query_id_from_trade_url(trade_url: &str) -> Option<String> {
    let url: tauri::Url = trade_url.parse().ok()?;
    let segments: Vec<&str> = url.path_segments()?.filter(|s| !s.is_empty()).collect();
    let after_search = &segments[segments.iter().position(|s| *s == "search")? + 1..];
    let after_realm = match after_search.first() {
        Some(&"poe2") => &after_search[1..],
        _ => after_search,
    };
    match after_realm {
        // Ids are short alphanumerics or long URL-safe base64 ("H4sIAAAA…-…_…")
        [_league, id] if id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') => {
            Some(id.to_string())
        }
        _ => None,
    }
}

/// Auth-check script waiting for a newly created trade webview's first page
/// load (was a fixed 3 s sleep). Taken at most once: by the page-load handler or
/// the backstop timer in `check_trade_auth`.
static PENDING_AUTH_JS: Mutex<Option<String>> = Mutex::new(None);

fn take_pending_auth_js() -> Option<String> {
    PENDING_AUTH_JS.lock().ok().and_then(|mut p| p.take())
}

/// Purchase script waiting for the trade webview's next search-page load.
/// Taken (at most once) by the page-load handler, or by the backstop timer in
/// `initiate_purchase` if the load event never arrives.
static PENDING_PURCHASE_JS: Mutex<Option<String>> = Mutex::new(None);

fn set_pending_purchase_js(js: String) {
    if let Ok(mut p) = PENDING_PURCHASE_JS.lock() {
        *p = Some(js);
    }
}

fn take_pending_purchase_js() -> Option<String> {
    PENDING_PURCHASE_JS.lock().ok().and_then(|mut p| p.take())
}

fn build_purchase_js(listing_id: &str, _is_poe2: bool) -> String {
    format!(r#"
    (function() {{
        var origTitle = document.title;
        var LISTING_ID = {};
        // ~10 s in total; a short interval clicks as soon as the row renders
        var MAX_ATTEMPTS = 67;
        var POLL_INTERVAL = 150;
        var attempts = 0;

        // Diagnostics: report the API request(s) the site's own button sends
        // (method, URL, body with long values shortened) and the answer, so the
        // direct-request format can be checked against the real one.
        function diag(s) {{
            var t = document.title;
            document.title = 'AGORA_DIAG_' + s.substring(0, 400);
            setTimeout(function() {{ document.title = t; }}, 100);
        }}
        function shorten(body) {{
            return String(body || '').replace(/"([^"]{{40,}})"/g, function(m, v) {{ return '"<' + v.length + ' chars>"'; }});
        }}
        function isPurchaseCall(u) {{
            return u.indexOf('/api/') !== -1 && u.indexOf('/search') === -1 && u.indexOf('/fetch') === -1;
        }}
        function recordPurchaseRequests() {{
            if (window.__agoraRecording) return;
            window.__agoraRecording = true;
            var origFetch = window.fetch;
            window.fetch = function(input, init) {{
                var url = typeof input === 'string' ? input : (input && input.url) || '';
                var p = origFetch.apply(this, arguments);
                if (isPurchaseCall(url)) {{
                    diag('PURCHASE_REQ:fetch ' + ((init && init.method) || 'GET') + ' ' + url + ' ' + shorten(init && init.body));
                    p.then(function(r) {{ return r.clone().text().then(function(t) {{
                        diag('PURCHASE_RESP:' + r.status + ' ' + shorten(t).substring(0, 200));
                    }}); }}).catch(function() {{}});
                }}
                return p;
            }};
            var origOpen = XMLHttpRequest.prototype.open, origSend = XMLHttpRequest.prototype.send;
            XMLHttpRequest.prototype.open = function(m, u) {{ this.__agora = m + ' ' + u; return origOpen.apply(this, arguments); }};
            XMLHttpRequest.prototype.send = function(b) {{
                var x = this;
                if (x.__agora && isPurchaseCall(x.__agora)) {{
                    diag('PURCHASE_REQ:xhr ' + x.__agora + ' ' + shorten(b));
                    x.addEventListener('loadend', function() {{
                        diag('PURCHASE_RESP:' + x.status + ' ' + shorten(x.responseText).substring(0, 200));
                    }});
                }}
                return origSend.apply(this, arguments);
            }};
        }}

        function findAndClick() {{
            attempts++;

            // Find listing row by data-id attribute (verified selector)
            var row = document.querySelector('div.row[data-id="' + LISTING_ID + '"]');

            if (row) {{
                // Primary: button.direct-btn is the "Travel to Hideout" button (verified)
                var btn = row.querySelector('button.direct-btn');

                // Fallback: scan buttons for "Travel to Hideout" text
                if (!btn) {{
                    var buttons = row.querySelectorAll('button');
                    for (var j = 0; j < buttons.length; j++) {{
                        var text = (buttons[j].textContent || '').toLowerCase();
                        if (text.indexOf('travel') !== -1 || text.indexOf('hideout') !== -1) {{
                            btn = buttons[j];
                            break;
                        }}
                    }}
                }}

                if (btn) {{
                    recordPurchaseRequests();
                    btn.click();
                    // Delayed so the request diagnostics reach Agora first
                    setTimeout(function() {{
                        document.title = 'AGORA_PURCHASE_SUCCESS@@' + Date.now();
                        setTimeout(function() {{ document.title = origTitle; }}, 3000);
                    }}, 400);
                    return;
                }} else {{
                    if (attempts >= MAX_ATTEMPTS) {{
                        document.title = 'AGORA_PURCHASE_ERROR:Button not found in listing row@@' + Date.now();
                        setTimeout(function() {{ document.title = origTitle; }}, 3000);
                        return;
                    }}
                }}
            }}

            if (attempts >= MAX_ATTEMPTS) {{
                // Gather diagnostic info for the error
                var rows = document.querySelectorAll('div.row[data-id]');
                var ids = [];
                for (var k = 0; k < Math.min(rows.length, 5); k++) {{
                    ids.push(rows[k].getAttribute('data-id').substring(0, 12));
                }}
                var diag = 'Listing not found. URL=' + window.location.href
                    + ' rows=' + rows.length
                    + ' sample_ids=' + ids.join(';')
                    + ' wanted=' + LISTING_ID.substring(0, 12);
                document.title = 'AGORA_PURCHASE_ERROR:' + diag + '@@' + Date.now();
                setTimeout(function() {{ document.title = origTitle; }}, 3000);
                return;
            }}

            setTimeout(findAndClick, POLL_INTERVAL);
        }}

        findAndClick();
    }})();
    "#, js_string(listing_id))
}

/// Tauri command: Check if the user is authenticated on the PoE trade site.
/// Creates the trade webview hidden (on the trade home page) if it doesn't exist,
/// then injects JavaScript to check for login indicators on whatever trade page
/// is loaded. Result is emitted via the 'trade-auth-status' event (TRUE or FALSE).
///
/// IMPORTANT: this must NOT navigate to a search URL. Loading a search URL makes
/// the trade site issue its own search + fetch API calls from our IP, which the
/// rate limiter can't see. Doing that after every price check doubled real API
/// usage and caused 1800s penalties (see CLAUDE.md "Auth Check Untracked Search").
/// `trade_url` is accepted for frontend compatibility but intentionally unused.
#[tauri::command]
async fn check_trade_auth(
    app: tauri::AppHandle,
    trade_url: String,
    is_poe2: bool,
) -> Result<(), String> {
    let _ = trade_url;
    let home_url: tauri::Url = trade_home_url(is_poe2)
        .parse()
        .map_err(|e| format!("Invalid URL: {}", e))?;
    let offscreen_pos = tauri::LogicalPosition::new(-10000.0, -10000.0);
    let offscreen_size = tauri::LogicalSize::new(800.0, 600.0);

    // Create the webview on the trade home page if needed (no search API calls).
    // If it already exists, leave its current page alone — the account indicators
    // are present on every trade page, so we just re-check in place.
    let js = build_auth_check_js(is_poe2);
    // Queue first: a new webview runs it the moment its first page has loaded
    // (it used to wait a fixed 3 s). The script itself retries while the page
    // renders, so an existing webview can run it right away.
    if let Ok(mut p) = PENDING_AUTH_JS.lock() {
        *p = Some(js);
    }
    let created = ensure_trade_webview(&app, home_url, offscreen_pos, offscreen_size)?;

    if !created {
        if let (Some(js), Some(webview)) = (take_pending_auth_js(), app.get_webview("trade-browser")) {
            let _ = webview.eval(&js);
        }
    } else {
        // Backstop if the page-load event never arrives
        let app_clone = app.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(tokio::time::Duration::from_millis(8000)).await;
            if let Some(js) = take_pending_auth_js() {
                if let Some(webview) = app_clone.get_webview("trade-browser") {
                    let _ = webview.eval(&js);
                }
            }
        });
    }

    Ok(())
}

/// Tauri command: Navigate the trade webview to the PoE login page.
/// The frontend should switch to the Trade Site tab to show the login page.
#[tauri::command]
async fn navigate_trade_login(
    app: tauri::AppHandle,
    is_poe2: bool,
) -> Result<(), String> {
    let url: tauri::Url = trade_home_url(is_poe2)
        .parse()
        .map_err(|e| format!("Invalid URL: {}", e))?;
    let offscreen_pos = tauri::LogicalPosition::new(-10000.0, -10000.0);
    let offscreen_size = tauri::LogicalSize::new(800.0, 600.0);

    // Ensure webview exists
    let created = ensure_trade_webview(&app, url.clone(), offscreen_pos, offscreen_size)?;

    if !created {
        // Navigate existing webview to login page
        if let Some(webview) = app.get_webview("trade-browser") {
            webview.navigate(url).map_err(|e| format!("Failed to navigate: {}", e))?;
        }
    }

    Ok(())
}

/// Tauri command: buy a listing ("Travel to Hideout").
///
/// Fast path: if the hidden trade webview is on a pathofexile.com page (it is
/// logged in), fetch the listing there to get its hideout token and send the
/// button's request directly (1 fetch + 1 request; no search, no page load).
/// Any failure, or no answer within 8 s, falls back to the click method
/// (`run_click_purchase`).
/// Result is emitted via the 'purchase-result' event (SUCCESS, ERROR:reason, or TIMEOUT).
#[tauri::command]
async fn initiate_purchase(
    app: tauri::AppHandle,
    trade_url: String,
    listing_id: String,
    is_poe2: bool,
    seller_account: String,
    league: String,
    hideout_token: Option<String>,
    live_search_id: Option<String>,
) -> Result<(), String> {
    let known_token = hideout_token.filter(|t| !t.is_empty());
    let query_id = query_id_from_trade_url(&trade_url);
    let base_request = live_search_id.as_deref().and_then(services::live_search_service::request_of);
    let token_used = known_token.is_some();
    let ctx = PurchaseCtx { trade_url, listing_id, is_poe2, seller_account, league, base_request, token_used };

    if let Some(query_id) = query_id {
        let webview = app.get_webview("trade-browser").filter(|w| {
            w.url().ok().and_then(|u| u.host_str().map(|h| h == "www.pathofexile.com")).unwrap_or(false)
        });
        if let Some(webview) = webview {
            // The in-page fetch comes from our IP like any other: count it
            if known_token.is_none() {
                services::rate_limit_service::reserve_slot(
                    services::rate_limit_service::EndpointType::TradeFetch,
                ).await?;
            }
            if let Ok(mut p) = PENDING_FALLBACK.lock() {
                *p = Some(ctx.clone());
            }
            log_purchase("sending direct hideout request");
            let api_base = if ctx.is_poe2 { "trade2" } else { "trade" };
            let js = build_direct_purchase_js(api_base, &ctx.listing_id, &query_id, known_token.as_deref());
            if let Err(e) = webview.eval(&js) {
                log_purchase(&format!("direct request could not start: {}", e));
                if let Some(ctx) = take_pending_fallback() {
                    return run_click_purchase(app, ctx).await;
                }
                return Ok(());
            }
            // Watchdog: no answer at all (page navigating away, script blocked)
            let app_clone = app.clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(tokio::time::Duration::from_millis(8000)).await;
                if let Some(ctx) = take_pending_fallback() {
                    log_purchase("direct request: no answer after 8 s, using the click method");
                    if let Err(e) = run_click_purchase(app_clone.clone(), ctx).await {
                        let _ = app_clone.emit("purchase-result", format!("ERROR:{}", e));
                    }
                }
            });
            return Ok(());
        }
        log_purchase("trade page not loaded; using the click method");
    } else {
        log_purchase("no query id in the trade URL; using the click method");
    }
    run_click_purchase(app, ctx).await
}

/// Whether the listing being bought is gone: one fetch through the rate limiter
/// (`null` = sold or delisted). Errors count as "not known to be gone".
async fn purchase_listing_gone(ctx: &PurchaseCtx) -> bool {
    let Some(query_id) = query_id_from_trade_url(&ctx.trade_url) else { return false };
    if services::trade_api::valid_listing_ids(std::slice::from_ref(&ctx.listing_id)).is_err() {
        return false;
    }
    match services::trade_api::fetch_items_checked(
        &query_id,
        std::slice::from_ref(&ctx.listing_id),
        ctx.is_poe2,
        &Default::default(),
        None,
        None,
    )
    .await
    {
        Ok(r) => r.gone.contains(&ctx.listing_id),
        Err(e) => {
            log_purchase(&format!("couldn't check whether the listing is gone: {}", e));
            false
        }
    }
}

/// Slow purchase path: targeted search by seller (so the listing is on the
/// page), load that search page in the hidden trade webview, click the
/// listing's "Travel to Hideout" button.
async fn run_click_purchase(app: tauri::AppHandle, ctx: PurchaseCtx) -> Result<(), String> {
    let PurchaseCtx { trade_url, listing_id, is_poe2, seller_account, league, base_request, .. } = ctx;
    // Make a targeted search reusing the last search's filters + seller account
    let _ = app.emit("trade-diag", format!("PURCHASE_PARAMS:seller={},league={},poe2={}", seller_account, league, is_poe2));

    let purchase_url = match services::trade_api::search_for_purchase(
        &seller_account,
        &league,
        is_poe2,
        base_request,
    ).await {
        Ok(result) => {
            println!("[Purchase] Using targeted search URL: {}", result.trade_url);
            let _ = app.emit("trade-diag", format!("PURCHASE_URL:{} ({}results)", result.trade_url, result.total));
            result.trade_url
        }
        Err(e) => {
            println!("[Purchase] Targeted search failed: {}, falling back to original URL", e);
            let _ = app.emit("trade-diag", format!("PURCHASE_SEARCH_FAILED:{}", e));
            trade_url
        }
    };

    let url = validate_trade_url(&purchase_url)?;
    let offscreen_pos = tauri::LogicalPosition::new(-10000.0, -10000.0);
    let offscreen_size = tauri::LogicalSize::new(800.0, 600.0);

    // Loading a search URL makes the trade site issue its own search + fetch
    // requests from our IP — account for them in the rate limiter first.
    reserve_trade_page_load().await?;

    // Queue the click script BEFORE navigating: the page-load handler injects it
    // the moment the search page has loaded (was a fixed 3 s sleep).
    set_pending_purchase_js(build_purchase_js(&listing_id, is_poe2));

    // Ensure webview exists (create hidden if needed)
    let created = ensure_trade_webview(&app, url.clone(), offscreen_pos, offscreen_size)?;

    if !created {
        // Navigate existing webview to the targeted trade URL
        if let Some(webview) = app.get_webview("trade-browser") {
            webview.navigate(url).map_err(|e| format!("Failed to navigate: {}", e))?;
            // Keep it hidden off-screen
            webview.set_position(offscreen_pos)
                .map_err(|e| format!("Failed to position: {}", e))?;
        }
    }

    // Backstop: if no page-load event arrived (e.g. navigation failed silently),
    // inject anyway so the user gets SUCCESS or a clear error instead of nothing.
    let app_clone = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(tokio::time::Duration::from_millis(6000)).await;
        if let Some(js) = take_pending_purchase_js() {
            println!("[Purchase] No page-load event after 6 s; injecting purchase script anyway");
            if let Some(webview) = app_clone.get_webview("trade-browser") {
                let _ = webview.eval(&js);
            }
        }
    });

    Ok(())
}

/// Tauri command: Get available leagues for a game version
#[tauri::command]
async fn get_leagues(is_poe2: bool) -> Result<Vec<league_service::LeagueResult>, String> {
    league_service::get_leagues(is_poe2)
}

/// Tauri command: Get selected league from config
#[tauri::command]
fn get_selected_league(is_poe2: bool) -> Option<String> {
    config_service::get_selected_league(is_poe2)
}

/// Tauri command: Set selected league in config
#[tauri::command]
fn set_selected_league(league: String, is_poe2: bool) -> Result<(), String> {
    config_service::set_selected_league(&league, is_poe2)
}

/// Tauri command: Get the highlight tier for a mod
/// Returns tier as u8: 0=None, 1=Good, 2=Warning, 3=Dangerous
#[tauri::command]
fn get_mod_tier(stat_id: String, mod_text: String, is_poe1_map: bool) -> u8 {
    config_service::get_mod_tier(&stat_id, &mod_text, is_poe1_map) as u8
}

/// Tauri command: Set the highlight tier for a mod
/// tier: 0=None, 1=Good, 2=Warning, 3=Dangerous
#[tauri::command]
fn set_mod_tier(stat_id: String, mod_text: String, tier: u8, is_poe1_map: bool) -> Result<(), String> {
    let tier_enum = match tier {
        1 => config_service::ModHighlightTier::Good,
        2 => config_service::ModHighlightTier::Warning,
        3 => config_service::ModHighlightTier::Dangerous,
        _ => config_service::ModHighlightTier::None,
    };
    let result = config_service::set_mod_tier(&stat_id, &mod_text, tier_enum, is_poe1_map);
    map_popup::marks_changed();
    result
}

/// Tauri command: remember a checked map/waystone's mod lines that the mod
/// pool doesn't know yet (new league mods before RePoE has them). Returns true
/// when the pool list changed.
#[tauri::command]
fn record_area_mod_lines(lines: Vec<String>, is_poe2: bool) -> bool {
    let lines: Vec<String> = lines.into_iter().take(40).collect();
    area_mod_service::record_seen_lines(&lines, is_poe2)
}

/// Tauri command: GGG's trade filter definitions (groups → filters with labels,
/// Min/Max flags and dropdown options) for the data-driven filter UI.
#[tauri::command]
fn get_trade_filter_defs(is_poe2: bool) -> Option<serde_json::Value> {
    services::trade_filter_defs_service::get(is_poe2)
}

/// Tauri command: Get all area mods matched against filter database with tier info
#[tauri::command]
fn get_area_mods(is_poe2: bool) -> Vec<area_mod_service::AreaModEntry> {
    area_mod_service::get_area_mods(is_poe2)
}

/// Tauri command: PoE2 tablet mods (Mods view → Tablets) with the user's marks
#[tauri::command]
fn get_tablet_mods(is_poe2: bool) -> area_mod_service::TabletModList {
    area_mod_service::get_tablet_mods(is_poe2)
}

/// Tauri command: mark / unmark a PoE2 tablet mod as wanted
#[tauri::command]
fn set_tablet_mod_marked(id: String, text: String, marked: bool) -> Result<(), String> {
    if !id.starts_with("tablet.") || id.len() > 200 || text.len() > 500 {
        return Err("Invalid tablet mod".into());
    }
    let result = config_service::set_tablet_mod_marked(&id, &text, marked);
    map_popup::marks_changed();
    result
}

/// Tauri command: Get all hotkey configurations
#[tauri::command]
fn get_hotkeys() -> Vec<config_service::HotkeyConfig> {
    config_service::get_hotkeys()
}

/// Tauri command: Set a hotkey configuration
#[tauri::command]
fn set_hotkey(fonction: String, enabled: bool, modifier: u8, keycode: u32) -> Result<(), String> {
    config_service::set_hotkey(&fonction, enabled, modifier, keycode)
}

/// Tauri command: Apply hotkeys from config (re-register all hotkeys)
/// Call this after changing hotkey settings to apply changes immediately.
/// Returns the hotkeys that could NOT be registered, as "fonction: reason" strings
/// (empty when everything registered). Failures are also shown as a desktop toast.
#[tauri::command]
fn apply_hotkeys(app: tauri::AppHandle) -> Result<Vec<String>, String> {
    let failures = apply_hotkeys_internal(&app)?;
    if !failures.is_empty() {
        let app_for_toast = app.clone();
        let message = failures.join("\n");
        tauri::async_runtime::spawn(async move {
            show_toast_window(
                &app_for_toast,
                "Agora: Hotkey not registered".to_string(),
                message,
                "warning".to_string(),
                6000,
            ).await;
        });
    }
    Ok(failures)
}

/// Tauri command: Temporarily unregister all global hotkeys
/// Used during hotkey capture mode so key presses reach the webview input
#[tauri::command]
fn suspend_hotkeys() -> Result<(), String> {
    let manager = get_hotkey_manager()
        .ok_or("Hotkey manager not initialized")?;
    let registered = get_registered_hotkeys()
        .ok_or("Registered hotkeys not initialized")?;

    let mut guard = registered.lock()
        .map_err(|_| "Failed to lock registered hotkeys")?;

    // Unregister all hotkeys
    for (fonction, hotkey) in guard.drain() {
        if let Err(e) = manager.unregister(hotkey) {
            eprintln!("Warning: Failed to suspend hotkey for '{}': {:?}", fonction, e);
        }
        println!("Suspended hotkey for '{}'", fonction);
    }

    Ok(())
}

/// Tauri command: Get the UI transparency (percent, 0 = solid, max 90)
#[tauri::command]
fn get_ui_transparency() -> f64 {
    config_service::get_ui_transparency()
}

/// Tauri command: Set the UI transparency (percent, clamped to 0-90).
/// CSS-based: the frontend applies it as one `opacity` on the page (--ui-opacity)
#[tauri::command]
fn set_ui_transparency(transparency: f64) -> Result<(), String> {
    config_service::set_ui_transparency(transparency)
}

/// Tauri command: Is "solid while the mouse is over Agora" on? The frontend
/// combines it with the mouse tracker's `click-through-changed` event.
#[tauri::command]
fn get_ui_solid_on_hover() -> bool {
    config_service::get_ui_solid_on_hover()
}

/// Tauri command: Turn "solid while the mouse is over Agora" on or off
#[tauri::command]
fn set_ui_solid_on_hover(enabled: bool) -> Result<(), String> {
    config_service::set_ui_solid_on_hover(enabled)
}

/// Tauri command: Is "solid until you click elsewhere" on? (Settings → Display)
#[tauri::command]
fn get_ui_solid_on_show() -> bool {
    config_service::get_ui_solid_on_show()
}

/// Tauri command: Turn "solid until you click elsewhere" on or off
#[tauri::command]
fn set_ui_solid_on_show(enabled: bool) -> Result<(), String> {
    config_service::set_ui_solid_on_show(enabled)
}

/// Tauri command: report mouse clicks outside the main window as
/// `clicked-outside` events (on while the page holds Agora solid after showing
/// something; off otherwise, so clicks in the game cost nothing)
#[tauri::command]
fn watch_outside_clicks(enabled: bool) {
    overlay::mouse_tracker::WATCH_OUTSIDE_CLICKS.store(enabled, Ordering::SeqCst);
}

/// Tauri command: Help page facts only the backend knows (version, Windows,
/// WebView2). See services/support_service.rs.
#[tauri::command]
fn get_support_info(app: tauri::AppHandle) -> services::support_service::SupportInfo {
    services::support_service::support_info(app.package_info().version.to_string())
}

/// Tauri command: open a GitHub issue page of Agora's repo (Sweigh/Agora) in the
/// browser: "bug" / "feature" (a new issue, form fields pre-filled) or "list".
/// Only those pages: the URL is built here from a fixed base, never taken
/// from the page.
#[tauri::command]
async fn open_issue_page(kind: String, fields: std::collections::BTreeMap<String, String>) -> Result<(), String> {
    let url = services::support_service::issue_url(&kind, &fields)?;
    open::that(&url).map_err(|e| format!("Couldn't open the browser: {}", e))
}

/// Tauri command: send a report from the Help page's form to Agora's report
/// relay, which creates the GitHub issue (services/support_service.rs).
#[tauri::command]
async fn send_report(report: services::support_service::ReportInput) -> Result<services::support_service::ReportResult, String> {
    services::support_service::send_report(report).await
}

/// Tauri command: open %APPDATA%\Agora (the log files) in Explorer
#[tauri::command]
async fn open_logs_folder() -> Result<(), String> {
    let dir = dirs::config_dir().ok_or("No application data folder")?.join("Agora");
    if !dir.is_dir() {
        return Err("Agora's data folder doesn't exist yet".to_string());
    }
    open::that(&dir).map_err(|e| format!("Couldn't open the folder: {}", e))
}

/// Tauri command: Get the text size setting (percent, 80-150)
#[tauri::command]
fn get_text_scale() -> f64 {
    config_service::get_text_scale()
}

/// Tauri command: Set the text size (percent). CSS-based: the frontend applies
/// it as --text-scale.
#[tauri::command]
fn set_text_scale(scale: f64) -> Result<(), String> {
    config_service::set_text_scale(scale)
}

#[tauri::command]
fn get_auto_close_on_blur() -> bool {
    config_service::get_auto_close_on_blur()
}

#[tauri::command]
fn set_auto_close_on_blur(enabled: bool) -> Result<(), String> {
    config_service::set_auto_close_on_blur(enabled)
}

#[tauri::command]
fn get_window_pinned() -> bool {
    config_service::get_window_pinned()
}

/// Pin / unpin the window (title-bar pin, see AgoraTauriConfig::window_pinned).
/// Pinned: the global close hotkey is released so Escape reaches PoE; unpinned
/// while visible: it's registered again, as for any shown window.
#[tauri::command]
fn set_window_pinned(app: tauri::AppHandle, pinned: bool) -> Result<(), String> {
    config_service::set_window_pinned(pinned)?;
    let visible = is_main_window_visible(&app);
    let app2 = app.clone();
    let _ = app.run_on_main_thread(move || {
        if pinned {
            unregister_close_hotkey_internal(&app2);
        } else if visible {
            register_close_hotkey_internal(&app2);
        }
    });
    Ok(())
}

#[tauri::command]
fn get_descriptive_affix_labels() -> bool {
    config_service::get_descriptive_affix_labels()
}

#[tauri::command]
fn set_descriptive_affix_labels(enabled: bool) -> Result<(), String> {
    config_service::set_descriptive_affix_labels(enabled)
}

#[tauri::command]
fn get_theme() -> Option<String> {
    config_service::get_theme()
}

#[tauri::command]
fn set_theme(theme: String) -> Result<(), String> {
    config_service::set_theme(&theme)
}

#[tauri::command]
fn get_last_game_is_poe2() -> bool {
    config_service::get_last_game_is_poe2()
}

#[tauri::command]
fn set_last_game_is_poe2(is_poe2: bool) -> Result<(), String> {
    config_service::set_last_game_is_poe2(is_poe2)
}

#[tauri::command]
fn get_currency_history_timeframe() -> String {
    config_service::get_currency_history_timeframe()
}

#[tauri::command]
fn set_currency_history_timeframe(timeframe: String) -> Result<(), String> {
    config_service::set_currency_history_timeframe(&timeframe)
}

/// Tauri command: Save the current window position
#[tauri::command]
fn save_window_position(window: Window) -> Result<(), String> {
    // A minimized window sits at (-32000, -32000): never save that
    if window.is_minimized().unwrap_or(false) {
        return Ok(());
    }
    // (Maximized: the position still tells which monitor to maximize on)
    let position = window.outer_position().map_err(|e| e.to_string())?;
    config_service::set_window_position(position.x, position.y)
}

/// Tauri command: Save the current window size
#[tauri::command]
fn save_window_size(window: Window) -> Result<(), String> {
    if window.is_minimized().unwrap_or(false) {
        return Ok(());
    }
    // Maximized: remember that, but keep the normal size for un-maximizing
    if window.is_maximized().unwrap_or(false) {
        return config_service::set_window_maximized(true);
    }
    let size = window.outer_size().map_err(|e| e.to_string())?;
    config_service::set_window_size(size.width, size.height)?;
    config_service::set_window_maximized(false)
}

/// Tauri command: Get PoE1 install path
#[tauri::command]
fn get_poe1_install_path() -> Option<String> {
    config_service::get_poe1_install_path()
}

/// Tauri command: Set PoE1 install path
#[tauri::command]
fn set_poe1_install_path(path: Option<String>) -> Result<(), String> {
    config_service::set_poe1_install_path(path)
}

/// Tauri command: Get PoE2 install path
#[tauri::command]
fn get_poe2_install_path() -> Option<String> {
    config_service::get_poe2_install_path()
}

/// Tauri command: Set PoE2 install path
#[tauri::command]
fn set_poe2_install_path(path: Option<String>) -> Result<(), String> {
    config_service::set_poe2_install_path(path)
}

/// Tauri command: Get the search defaults settings
#[tauri::command]
fn get_search_defaults() -> config_service::SearchDefaults {
    config_service::get_search_defaults()
}

/// Tauri command: Set the search defaults settings
#[tauri::command]
fn set_search_defaults(defaults: config_service::SearchDefaults) -> Result<(), String> {
    config_service::set_search_defaults(defaults)
}

/// Tauri command: Get currency favorites for a game version
#[tauri::command]
fn get_currency_favorites(is_poe2: bool) -> Vec<String> {
    config_service::get_currency_favorites(is_poe2)
}

/// Tauri command: Toggle a currency favorite (add/remove)
#[tauri::command]
fn toggle_currency_favorite(name: String, is_poe2: bool) -> Result<Vec<String>, String> {
    config_service::toggle_currency_favorite(&name, is_poe2)
}

/// Tauri command: look for the game in the usual places (Steam libraries,
/// standalone / Epic), as the startup does; None when it isn't found. For
/// Settings → System's "Find" button. Doesn't save anything.
#[tauri::command]
async fn detect_install_path(is_poe2: bool) -> Option<String> {
    tauri::async_runtime::spawn_blocking(move || {
        services::game_data_service::auto_detect_poe_install_path(is_poe2)
    })
    .await
    .ok()
    .flatten()
}

/// Tauri command: Validate an install path (checks for game exe)
#[tauri::command]
fn validate_install_path(path: String, is_poe2: bool) -> Result<bool, String> {
    use std::path::Path;
    let install_dir = Path::new(&path);

    if !install_dir.exists() {
        return Ok(false);
    }

    // Check for game executables
    let exe_names: &[&str] = if is_poe2 {
        &["PathOfExile2.exe", "PathOfExileSteam.exe", "PathOfExile_x64Steam.exe"]
    } else {
        &["PathOfExile.exe", "PathOfExileSteam.exe", "PathOfExile_x64Steam.exe", "PathOfExile_x64.exe"]
    };

    for exe_name in exe_names {
        if install_dir.join(exe_name).exists() {
            return Ok(true);
        }
    }

    // Also valid if Content.ggpk or Bundles2 exists (game data folder)
    if install_dir.join("Content.ggpk").exists() {
        return Ok(true);
    }
    if install_dir.join("Bundles2").join("_.index.bin").exists() {
        return Ok(true);
    }

    Ok(false)
}

// =============================================================================
// Currency Exchange & Pricing Commands
// =============================================================================

/// Tauri command: Detect which PoE game is currently running/focused
#[tauri::command]
fn detect_active_game() -> Option<u8> {
    let game_state = detect_games();
    game_state.get_active_game()
}

/// Tauri command: Fetch currency pricing from poe.ninja
#[tauri::command]
async fn fetch_currency_pricing(
    app: tauri::AppHandle,
    league: String,
    is_poe2: bool,
    force: Option<bool>,
) -> Result<ninja_pricing_service::PricingSnapshot, String> {
    let progress: ninja_pricing_service::ProgressFn = std::sync::Arc::new(move |msg: &str| {
        let _ = app.emit("pricing-loading-status", msg);
    });

    let snapshot = if force.unwrap_or(false) {
        // Manual refresh: clear memory + disk cache and fetch fresh data
        ninja_pricing_service::force_clear_pricing_cache(&league, is_poe2).await;
        ninja_pricing_service::fetch_pricing_with_progress(&league, is_poe2, Some(progress)).await?
    } else {
        // Normal path (uses Moka cache as-is)
        ninja_pricing_service::fetch_pricing_with_progress(&league, is_poe2, Some(progress)).await?
    };

    // Capture hourly snapshot server-side (dedup prevents duplicate entries)
    let _ = price_history_service::capture_snapshot(&league, is_poe2, &snapshot.items, &snapshot.fetch_time);

    Ok(snapshot)
}

/// Tauri command: poe.ninja's price for a unique item (instant from the cached
/// table; see unique_pricing_service)
#[tauri::command]
async fn lookup_unique_price(
    item: ItemData,
    league: String,
) -> Result<services::unique_pricing_service::UniquePriceLookup, String> {
    services::unique_pricing_service::lookup(&item, &league).await
}

/// Tauri command: load a league's unique prices in the background (startup,
/// league change), so the first unique price check doesn't wait for poe.ninja
#[tauri::command]
fn prefetch_unique_prices(league: String, is_poe2: bool) {
    services::unique_pricing_service::prefetch(&league, is_poe2);
}

/// Command-line flag the autostart entry launches Agora with
const AUTOSTART_ARG: &str = "--autostart";

/// True when Windows started Agora at login (see AUTOSTART_ARG)
fn started_quietly() -> bool {
    static QUIET: once_cell::sync::Lazy<bool> =
        once_cell::sync::Lazy::new(|| std::env::args().any(|a| a == AUTOSTART_ARG));
    *QUIET
}

/// Tauri command: is "Start with Windows" on?
#[tauri::command]
fn get_autostart(app: tauri::AppHandle) -> Result<bool, String> {
    use tauri_plugin_autostart::ManagerExt;
    app.autolaunch().is_enabled().map_err(|e| e.to_string())
}

/// Tauri command: turn "Start with Windows" on / off (HKCU Run key). Release
/// builds only: a dev build would register target\debug\agoratauri.exe.
#[tauri::command]
fn set_autostart(app: tauri::AppHandle, enabled: bool) -> Result<bool, String> {
    use tauri_plugin_autostart::ManagerExt;
    if cfg!(debug_assertions) && enabled {
        return Err("Start with Windows is only available in the installed app, not in a development build.".to_string());
    }
    let launcher = app.autolaunch();
    let result = if enabled { launcher.enable() } else { launcher.disable() };
    result.map_err(|e| e.to_string())?;
    launcher.is_enabled().map_err(|e| e.to_string())
}

/// Tauri command: save a CSV export (the portfolio's trades). The backend asks
/// where with the system save dialog and writes the file itself, so the page
/// never chooses a path to write. Returns the saved path, or None if cancelled.
#[tauri::command]
async fn save_csv_export(app: tauri::AppHandle, default_name: String, content: String) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    const MAX_BYTES: usize = 20 * 1024 * 1024;
    if content.len() > MAX_BYTES {
        return Err("The export is too large".to_string());
    }
    let name: String = default_name
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' || c == '.' || c == ' ' { c } else { '_' })
        .take(80)
        .collect();
    let name = if name.to_lowercase().ends_with(".csv") { name } else { format!("{}.csv", name) };
    let picked = tauri::async_runtime::spawn_blocking(move || {
        app.dialog().file().set_file_name(&name).add_filter("CSV", &["csv"]).blocking_save_file()
    })
    .await
    .map_err(|e| e.to_string())?;
    let Some(picked) = picked else { return Ok(None) };
    let mut path = picked.into_path().map_err(|e| e.to_string())?;
    if path.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()) != Some("csv".to_string()) {
        path.set_extension("csv");
    }
    // UTF-8 BOM so Excel reads accented / special characters correctly
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    bytes.extend_from_slice(content.as_bytes());
    services::fs_util::write_atomic(&path, &bytes).map_err(|e| format!("Couldn't save {}: {}", path.display(), e))?;
    Ok(Some(path.display().to_string()))
}

/// Tauri command: the market tools' data (alerts, alert log, watchlists, ledger)
#[tauri::command]
fn get_market_data() -> services::market_service::MarketData {
    services::market_service::get()
}

/// Tauri command: save the market tools' data (the frontend sends it whole)
#[tauri::command]
fn save_market_data(data: services::market_service::MarketData) -> Result<(), String> {
    services::market_service::save(data)
}

/// Tauri command: the stackable items of one PoE1 stash tab, summed per type
/// (portfolio: value a currency tab). One account-limited stash request.
#[tauri::command]
async fn fetch_stash_tab_stacks(
    app: tauri::AppHandle,
    league: String,
    tab_index: u32,
    tab_id: String,
) -> Result<Vec<stash_service::StashStack>, String> {
    stash_service::fetch_tab_stacks(&app, &league, tab_index, &tab_id).await
}

/// Tauri command: in-game descriptions of currency-type items (Currency view
/// icon tooltips), from RePoE. A stale copy is returned at once and refreshed in
/// the background; `item-descriptions-updated` (is_poe2) fires if it changed.
#[tauri::command]
async fn get_item_descriptions(
    app: tauri::AppHandle,
    is_poe2: bool,
) -> Result<std::collections::HashMap<String, services::item_description_service::ItemDescription>, String> {
    services::item_description_service::get_descriptions(is_poe2, move || {
        let _ = app.emit_to("main", "item-descriptions-updated", is_poe2);
    })
    .await
}

/// Tauri command: Convert between two currencies using poe.ninja pricing data
#[tauri::command]
async fn convert_currency(
    from_currency: String,
    to_currency: String,
    amount: f64,
    league: String,
    is_poe2: bool,
) -> Result<Option<f64>, String> {
    ninja_pricing_service::convert_currency(&from_currency, &to_currency, amount, &league, is_poe2).await
}

#[tauri::command]
async fn fetch_currency_history(
    league: String,
    api_type: String,
    details_id: String,
    is_poe2: Option<bool>,
) -> Result<ninja_pricing_service::CurrencyHistoryResponse, String> {
    ninja_pricing_service::fetch_currency_history(&league, &api_type, &details_id, is_poe2.unwrap_or(false)).await
}

/// Tauri command: the recent local price history of every currency in a
/// league (last 50 h: signals and the 24h change). Charts load an item's full
/// series with `load_price_history_items`.
#[tauri::command]
fn load_hourly_price_history(
    league: String,
    is_poe2: bool,
) -> HashMap<String, Vec<price_history_service::HourlyPricePoint>> {
    price_history_service::load_recent(&league, is_poe2)
}

/// Tauri command: the full stored local price history of some currencies
/// (up to 150 days, thinned with age; see price_history_service)
#[tauri::command]
fn load_price_history_items(
    league: String,
    is_poe2: bool,
    names: Vec<String>,
) -> HashMap<String, Vec<price_history_service::HourlyPricePoint>> {
    price_history_service::load_items(&league, is_poe2, &names)
}

// =============================================================================
/// Decide whether a configured hotkey should be globally registered right now.
/// Returns Ok(false) to silently skip (disabled / unbound / close, which is
/// registered dynamically with window visibility), Err(reason) for a binding
/// that must not be registered. Pure — shared by startup and apply.
fn hotkey_registration_filter(hk: &config_service::HotkeyConfig) -> Result<bool, String> {
    if !hk.enabled || hk.keycode == 0 {
        return Ok(false);
    }
    // Close is handled dynamically based on window visibility
    if hk.fonction == "close" {
        return Ok(false);
    }
    // Bare Escape registered permanently would swallow Escape system-wide
    // (PoE's menu key). It is reserved for the close hotkey.
    if hk.keycode == 27 && hk.modifier == 0 {
        return Err("plain Escape is reserved for closing the overlay".to_string());
    }
    if keycode_to_code(hk.keycode).is_none() {
        return Err(format!("unsupported key code {}", hk.keycode));
    }
    Ok(true)
}

/// Register every configured (non-close) hotkey into `guard`.
/// Returns "fonction: reason" strings for hotkeys that could not be registered
/// (e.g. the combination is already owned by another application).
/// MUST run on the main thread, never from inside the hotkey event callback.
fn register_configured_hotkeys(
    manager: &GlobalHotKeyManager,
    guard: &mut HashMap<String, HotKey>,
) -> Vec<String> {
    let mut failures = Vec::new();
    let mut seen: HashMap<u32, String> = HashMap::new();
    // Hotkeys the keyboard hook takes over while PoE is focused: exactly the
    // ones that registered (never `close`, which is filtered out above).
    let mut guarded = Vec::new();

    for hk in config_service::get_hotkeys() {
        match hotkey_registration_filter(&hk) {
            Ok(true) => {}
            Ok(false) => continue,
            Err(reason) => {
                eprintln!("Not registering hotkey '{}': {}", hk.fonction, reason);
                failures.push(format!("{}: {}", hk.fonction, reason));
                continue;
            }
        }

        let code = match keycode_to_code(hk.keycode) {
            Some(c) => c,
            None => continue, // filtered above
        };
        let hotkey = HotKey::new(modifier_to_modifiers(hk.modifier), code);

        // Same combo bound to two functions (older configs): only the first works
        if let Some(first) = seen.get(&hotkey.id()) {
            let reason = format!("same key combination as '{}'", first);
            eprintln!("Not registering hotkey '{}': {}", hk.fonction, reason);
            failures.push(format!("{}: {}", hk.fonction, reason));
            continue;
        }

        match manager.register(hotkey) {
            Ok(_) => {
                println!("Registered hotkey for '{}': {:?}", hk.fonction, hotkey);
                seen.insert(hotkey.id(), hk.fonction.clone());
                guard.insert(hk.fonction.clone(), hotkey);
                guarded.push(services::key_guard::GuardedHotkey {
                    modifier: hk.modifier,
                    keycode: hk.keycode,
                    fonction: hk.fonction.clone(),
                });
            }
            Err(e) => {
                eprintln!("Failed to register hotkey for '{}': {:?}", hk.fonction, e);
                let reason = match e {
                    global_hotkey::Error::AlreadyRegistered(_) => {
                        "key combination is in use by another application".to_string()
                    }
                    other => other.to_string(),
                };
                failures.push(format!("{}: {}", hk.fonction, reason));
            }
        }
    }

    services::key_guard::set_hotkeys(guarded);
    failures
}

/// Internal function to apply hotkeys from config
/// Re-registers all hotkeys when user changes settings.
/// Returns the list of registration failures (empty on full success).
fn apply_hotkeys_internal(app: &tauri::AppHandle) -> Result<Vec<String>, String> {
    // Get global hotkey state
    let manager = get_hotkey_manager()
        .ok_or("Hotkey manager not initialized")?;
    let registered = get_registered_hotkeys()
        .ok_or("Registered hotkeys not initialized")?;

    let mut guard = registered.lock()
        .map_err(|_| "Failed to lock registered hotkeys")?;

    // Unregister all existing hotkeys (including close, which will be re-registered below)
    for (fonction, hotkey) in guard.drain() {
        if let Err(e) = manager.unregister(hotkey) {
            eprintln!("Warning: Failed to unregister hotkey for '{}': {:?}", fonction, e);
        }
        println!("Unregistered hotkey for '{}'", fonction);
    }

    // Re-register hotkeys from config
    let failures = register_configured_hotkeys(manager, &mut guard);

    // Drop the lock before calling register_close_hotkey_internal
    drop(guard);

    // Re-register close hotkey on main thread if window is visible
    if is_main_window_visible(app) {
        let app_for_register = app.clone();
        let _ = app.run_on_main_thread(move || {
            register_close_hotkey_internal(&app_for_register);
        });
    }

    Ok(failures)
}

/// Payload for item-copied event
#[derive(Clone, serde::Serialize)]
struct ItemCopiedPayload {
    clipboard_text: String,
    game_version: u8, // 0 = PoE1, 1 = PoE2
    hotkey: String,
    item: Option<ItemData>, // Parsed item data
}

/// Convert virtual keycode to global-hotkey Code enum
fn keycode_to_code(keycode: u32) -> Option<Code> {
    match keycode {
        // Letters A-Z (65-90)
        65 => Some(Code::KeyA), 66 => Some(Code::KeyB), 67 => Some(Code::KeyC),
        68 => Some(Code::KeyD), 69 => Some(Code::KeyE), 70 => Some(Code::KeyF),
        71 => Some(Code::KeyG), 72 => Some(Code::KeyH), 73 => Some(Code::KeyI),
        74 => Some(Code::KeyJ), 75 => Some(Code::KeyK), 76 => Some(Code::KeyL),
        77 => Some(Code::KeyM), 78 => Some(Code::KeyN), 79 => Some(Code::KeyO),
        80 => Some(Code::KeyP), 81 => Some(Code::KeyQ), 82 => Some(Code::KeyR),
        83 => Some(Code::KeyS), 84 => Some(Code::KeyT), 85 => Some(Code::KeyU),
        86 => Some(Code::KeyV), 87 => Some(Code::KeyW), 88 => Some(Code::KeyX),
        89 => Some(Code::KeyY), 90 => Some(Code::KeyZ),
        // Numbers 0-9 (48-57)
        48 => Some(Code::Digit0), 49 => Some(Code::Digit1), 50 => Some(Code::Digit2),
        51 => Some(Code::Digit3), 52 => Some(Code::Digit4), 53 => Some(Code::Digit5),
        54 => Some(Code::Digit6), 55 => Some(Code::Digit7), 56 => Some(Code::Digit8),
        57 => Some(Code::Digit9),
        // Function keys F1-F12 (112-123)
        112 => Some(Code::F1), 113 => Some(Code::F2), 114 => Some(Code::F3),
        115 => Some(Code::F4), 116 => Some(Code::F5), 117 => Some(Code::F6),
        118 => Some(Code::F7), 119 => Some(Code::F8), 120 => Some(Code::F9),
        121 => Some(Code::F10), 122 => Some(Code::F11), 123 => Some(Code::F12),
        // Special keys
        27 => Some(Code::Escape),
        13 => Some(Code::Enter),
        9 => Some(Code::Tab),
        32 => Some(Code::Space),
        8 => Some(Code::Backspace),
        46 => Some(Code::Delete),
        45 => Some(Code::Insert),
        36 => Some(Code::Home),
        35 => Some(Code::End),
        33 => Some(Code::PageUp),
        34 => Some(Code::PageDown),
        // Arrow keys
        37 => Some(Code::ArrowLeft),
        38 => Some(Code::ArrowUp),
        39 => Some(Code::ArrowRight),
        40 => Some(Code::ArrowDown),
        // Punctuation
        186 => Some(Code::Semicolon),    // ;
        187 => Some(Code::Equal),        // =
        188 => Some(Code::Comma),        // ,
        189 => Some(Code::Minus),        // -
        190 => Some(Code::Period),       // .
        191 => Some(Code::Slash),        // /
        192 => Some(Code::Backquote),    // `
        219 => Some(Code::BracketLeft),  // [
        220 => Some(Code::Backslash),    // \
        221 => Some(Code::BracketRight), // ]
        222 => Some(Code::Quote),        // '
        _ => None,
    }
}

/// Convert modifier byte to global-hotkey Modifiers
fn modifier_to_modifiers(modifier: u8) -> Option<Modifiers> {
    let mut mods = Modifiers::empty();

    if modifier & 0x2 != 0 { mods |= Modifiers::CONTROL; }
    if modifier & 0x1 != 0 { mods |= Modifiers::ALT; }
    if modifier & 0x4 != 0 { mods |= Modifiers::SHIFT; }

    if mods.is_empty() {
        None
    } else {
        Some(mods)
    }
}

/// Setup global hotkeys from config using global-hotkey crate
/// This properly "steals" the hotkey, preventing keys from passing through to the game
fn setup_hotkeys(app: &tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    // Initialize global hotkey state
    init_hotkey_globals()
        .map_err(|e| Box::<dyn std::error::Error>::from(e))?;

    // Get the global manager and registered map
    let manager = get_hotkey_manager()
        .ok_or("Failed to get hotkey manager")?;
    let registered = get_registered_hotkeys()
        .ok_or("Failed to get registered hotkeys")?;

    let mut guard = registered.lock()
        .map_err(|_| "Failed to lock registered hotkeys")?;

    // Same registration logic as apply_hotkeys (one helper — they used to disagree)
    let failures = register_configured_hotkeys(manager, &mut guard);
    if !failures.is_empty() {
        if let Ok(mut stored) = STARTUP_HOTKEY_FAILURES.lock() {
            *stored = failures;
        }
    }

    // Drop the lock before setting up event handler
    drop(guard);

    // While PoE is focused, the keyboard hook takes over these hotkeys so the key
    // (e.g. D = move right in PoE2's WASD) never reaches the game. Its presses are
    // dispatched to the same handler on the main thread.
    let app_for_guard = app.handle().clone();
    services::key_guard::start(move |fonction| {
        let app = app_for_guard.clone();
        let _ = app_for_guard.run_on_main_thread(move || dispatch_hotkey(&app, &fonction));
    });

    // Set up global event handler for hotkey events
    let app_handle = app.handle().clone();
    GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
        // Only handle key PRESS events, not release events
        // The global-hotkey crate fires events for both press and release
        if event.state != HotKeyState::Pressed {
            return;
        }

        // Look up which fonction this hotkey ID corresponds to
        // We need to check against all registered hotkeys
        let mut matched_fonction: Option<String> = None;

        if let Some(registered) = get_registered_hotkeys() {
            if let Ok(guard) = registered.lock() {
                for (fonction, hotkey) in guard.iter() {
                    if hotkey.id() == event.id {
                        matched_fonction = Some(fonction.clone());
                        break;
                    }
                }
            }
        }

        if let Some(fonction) = matched_fonction {
            dispatch_hotkey(&app_handle, &fonction);
        }
    }));

    Ok(())
}

/// Run the action bound to a hotkey. Called on the MAIN thread, both from the
/// RegisterHotKey event handler and (via run_on_main_thread) from the keyboard
/// hook (`key_guard`). Anything that sleeps (the Ctrl+Alt+C copy sequence, chat
/// commands) is handed to a worker thread so the UI/event loop isn't frozen;
/// window show/hide and hotkey (un)registration are marshalled back via
/// run_on_main_thread by the helpers.
fn dispatch_hotkey(app_handle: &tauri::AppHandle, fonction: &str) {
    match fonction {
        "run" | "mapcheck" | "quickcheck" | "mapquickcheck" => {
            if !DATA_READY.load(Ordering::Acquire) {
                println!("[Hotkey] '{}' pressed before startup data was loaded", fonction);
                let app_for_toast = app_handle.clone();
                tauri::async_runtime::spawn(async move {
                    show_toast_window(
                        &app_for_toast,
                        "Agora is still loading".to_string(),
                        "Trade data is still loading — try again in a moment.".to_string(),
                        "warning".to_string(),
                        3000,
                    ).await;
                });
                return;
            }
            let hotkey: &'static str = match fonction {
                "run" => "run",
                "quickcheck" => "quickcheck",
                "mapquickcheck" => "mapquickcheck",
                _ => "mapcheck",
            };
            let app = app_handle.clone();
            spawn_copy_worker(hotkey, move || handle_item_lookup(app, hotkey));
        }
        "config" => {
            // No sleeps; stays on the main thread because force_foreground's
            // AttachThreadInput must run on the window's own thread.
            handle_open_settings(app_handle.clone());
        }
        "wiki" => {
            let app = app_handle.clone();
            spawn_copy_worker("wiki", move || handle_open_wiki(app));
        }
        "ninja" => {
            let app = app_handle.clone();
            spawn_copy_worker("ninja", move || handle_open_ninja(app));
        }
        "coe" => {
            let app = app_handle.clone();
            spawn_copy_worker("coe", move || handle_open_coe(app));
        }
        "hideout" => {
            let app = app_handle.clone();
            spawn_copy_worker("hideout", move || handle_hideout(app));
        }
        "signal_summary" => {
            let _ = app_handle.emit("signal-summary-requested", ());
        }
        "live" => {
            // Main thread (like "config"): forcing the foreground needs it. Works
            // outside PoE too, since the hotkey is registered system-wide.
            open_live_view(app_handle, ShowMode::ForceForeground);
        }
        "close" => {
            // The quick map check's popup closes first (Agora's window, if
            // shown too, at the next press)
            if map_popup::is_visible() {
                map_popup::hide(app_handle);
                return;
            }
            // Hide via the shared path; it defers the close-hotkey
            // unregistration to run_on_main_thread (never inside this callback).
            hide_main_window(app_handle);
        }
        _ => {
            eprintln!("Unknown hotkey fonction in event handler: {}", fonction);
        }
    }
}

/// Handle opening settings panel
/// Note: Opacity is now CSS-based, no Win32 API calls needed
fn handle_open_settings(app: tauri::AppHandle) {
    // Check if PoE is focused
    let game_state = detect_games();

    if !game_state.is_any_poe_focused() {
        return;
    }

    // Show window (topmost + forced foreground so the user can type; registers the
    // close hotkey) and emit event to switch to settings view
    if app.get_window("main").is_some() {
        show_main_window(&app, ShowMode::ForceForeground);
        let _ = app.emit("open-settings", ());
    }
}

/// Windows clipboard sequence number — increments every time the clipboard
/// contents change. Used to detect whether PoE actually copied anything.
/// Returns None on non-Windows or if unavailable (0), in which case callers
/// assume the copy succeeded (previous behaviour).
fn clipboard_sequence() -> Option<u32> {
    #[cfg(windows)]
    {
        // SAFETY: GetClipboardSequenceNumber takes no arguments and has no preconditions.
        let seq = unsafe { windows::Win32::System::DataExchange::GetClipboardSequenceNumber() };
        if seq != 0 { Some(seq) } else { None }
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// Result of attempting to copy the hovered item from the game.
struct CopyResult {
    /// 0 = PoE1, 1 = PoE2
    game_version: u8,
    /// false when the clipboard did not change after Ctrl+Alt+C (cursor not over
    /// an item, game busy, etc.). The clipboard then still holds whatever was
    /// there before — callers must NOT parse or send it.
    copied: bool,
}

/// Common logic for hotkeys that need to copy an item from the game.
/// Checks PoE focus, releases the hotkey's main key, sends Ctrl+Alt+C, waits for modifiers,
/// then confirms the clipboard actually changed.
/// Returns None if PoE is not focused.
fn copy_item_from_game(hotkey_vk: u16) -> Option<CopyResult> {
    let game_state = detect_games();
    if !game_state.is_any_poe_focused() {
        return None;
    }

    // IMMEDIATELY release the hotkey's main key to cancel any movement
    if hotkey_vk != 0 {
        send_key_release(hotkey_vk);
    }
    // A Shift still held from the hotkey (Ctrl+Shift+D) would turn the copy
    // into Ctrl+Alt+Shift+C
    services::input_service::release_shift_if_held();

    let game_version = game_state.get_active_game().unwrap_or(1); // Default to PoE2

    // Snapshot the clipboard sequence before copying so we can tell whether
    // PoE wrote anything (previously the old clipboard was parsed blindly).
    let seq_before = clipboard_sequence();

    // Send CTRL+ALT+C to copy item details to clipboard
    send_ctrl_alt_c();

    // Wait for modifier keys (CTRL, ALT) to be fully released
    if !wait_for_modifiers_released(200) {
        thread::sleep(Duration::from_millis(100));
    }

    // Send explicit ALT release to ensure PoE2 dismisses the item tooltip
    send_alt_release();
    thread::sleep(Duration::from_millis(50));

    // Usually the clipboard has changed by now. If not, give a slow game
    // (low FPS, loading) a little longer before concluding nothing was copied.
    let copied = match seq_before {
        Some(before) => {
            let deadline = Instant::now() + Duration::from_millis(300);
            loop {
                if clipboard_sequence().map_or(true, |now| now != before) {
                    break true;
                }
                if Instant::now() >= deadline {
                    break false;
                }
                thread::sleep(Duration::from_millis(10));
            }
        }
        None => true,
    };

    if !copied {
        println!("[Copy] Clipboard unchanged after Ctrl+Alt+C — no item under cursor (or game busy)");
    }

    Some(CopyResult { game_version, copied })
}

/// Handle an item lookup hotkey: price check (Ctrl+D), quick price check
/// (Ctrl+Shift+D: the page searches right away) or map check (Ctrl+X)
fn handle_item_lookup(app: tauri::AppHandle, hotkey: &'static str) {
    // The hotkey's main key as configured (released before copying, so the
    // game doesn't act on it); the defaults if it can't be read
    let hotkey_vk = config_service::get_hotkeys()
        .iter()
        .find(|h| h.fonction == hotkey && h.keycode != 0)
        .and_then(|h| u16::try_from(h.keycode).ok())
        .unwrap_or(match hotkey {
            "run" | "quickcheck" => 0x44, // D key
            "mapcheck" | "mapquickcheck" => 0x58, // X key
            _ => 0,
        });
    let quick_map = hotkey == "mapquickcheck";
    // The popup goes beside the cursor as it was when the key was pressed
    let anchor = if quick_map { map_popup::cursor_now() } else { None };
    if quick_map {
        // If a click gave the popup the focus after all, the copy must still reach PoE
        map_popup::give_focus_back(&app);
    } else {
        map_popup::hide(&app);
    }

    // If Agora window is visible (e.g., user clicked on it, giving it focus),
    // hide it first so PoE regains focus for the copy command.
    // Runs on a worker thread (see spawn_copy_worker): hide() is dispatched to the
    // event loop, and the sleep gives it time to apply before we check focus.
    if is_main_window_visible(&app) {
        // The quick map check leaves Agora's window as it is (like pinned)
        if config_service::get_window_pinned() || quick_map {
            // Pinned: the window stays where it is (e.g. maximized on a second
            // monitor). Only if Agora has the focus (the user clicked into it),
            // hand the focus back to PoE so the copy reaches the game.
            #[cfg(windows)]
            {
                let agora_focused = app
                    .get_window("main")
                    .and_then(|w| w.hwnd().ok())
                    .is_some_and(|h| win32::is_foreground(h.0 as isize));
                if agora_focused && win32::focus_poe() {
                    thread::sleep(Duration::from_millis(50));
                }
            }
        } else {
            hide_main_window(&app);
            thread::sleep(Duration::from_millis(50));
        }
    }

    let (game_version, copied) = match copy_item_from_game(hotkey_vk) {
        Some(r) => (r.game_version, r.copied),
        None => return,
    };

    // Quick map check: the popup at the cursor instead of Agora's window.
    // Parsed right here on the copy worker (no async hop: speed matters when
    // going through a stash tab item after item).
    if quick_map {
        let text = if copied { app.clipboard().read_text().ok() } else { None };
        let item = text.map(|text| {
            let is_poe2 = game_version == 1;
            let mut item = ItemData::parse(&text, is_poe2);
            augment_parsed_item(&mut item, is_poe2);
            item
        });
        let item = item.filter(|i| i.is_valid());
        map_popup::present(&app, anchor, game_version, item, copied);
        return;
    }

    // Spawn async task to read clipboard and emit event
    let app_clone = app.clone();
    let hotkey_owned = hotkey.to_string();

    tauri::async_runtime::spawn(async move {
        // Nothing was copied: treat like an empty clipboard (opens blank trade
        // view for manual search) instead of re-parsing the previous item.
        let clipboard: Option<String> = if copied {
            app_clone.clipboard().read_text().ok()
        } else {
            None
        };
        match clipboard {
            Some(text) => {
                let is_poe2 = game_version == 1;
                let mut item = ItemData::parse(&text, is_poe2);
                augment_parsed_item(&mut item, is_poe2);
                let parsed_item = if item.is_valid() { Some(item) } else { None };

                let payload = ItemCopiedPayload {
                    clipboard_text: text,
                    game_version,
                    hotkey: hotkey_owned,
                    item: parsed_item,
                };
                let _ = app_clone.emit("item-copied", payload);
            }
            None => {
                // Nothing copied, or clipboard empty/non-text — emit with no item to open trade view for manual search
                let payload = ItemCopiedPayload {
                    clipboard_text: String::new(),
                    game_version,
                    hotkey: hotkey_owned,
                    item: None,
                };
                let _ = app_clone.emit("item-copied", payload);
            }
        }
    });
}

/// Handle Open Wiki hotkey - copies item from game and opens wiki page in browser
fn handle_open_wiki(app: tauri::AppHandle) {
    let game_version = match copy_item_from_game(0x44) { // D key (default binding)
        Some(r) if r.copied => r.game_version,
        _ => return,
    };

    tauri::async_runtime::spawn(async move {
        match app.clipboard().read_text() {
            Ok(text) => {
                let is_poe2 = game_version == 1;
                let item = ItemData::parse(&text, is_poe2);
                if item.is_valid() {
                    let base_url = if is_poe2 {
                        "https://www.poe2wiki.net/wiki/"
                    } else {
                        "https://www.poewiki.net/wiki/"
                    };
                    // Unique items → use name; otherwise → use base type
                    let name = if item.flag.unique && !item.name.is_empty() {
                        &item.name
                    } else {
                        &item.type_line
                    };
                    let url = format!("{}{}", base_url, name.replace(' ', "_"));
                    let _ = open::that(&url);
                }
            }
            Err(e) => {
                eprintln!("Failed to read clipboard for wiki: {}", e);
            }
        }
    });
}

/// Handle Open Ninja hotkey - copies item from game and opens poe.ninja page in browser
fn handle_open_ninja(app: tauri::AppHandle) {
    let game_version = match copy_item_from_game(0x44) { // D key (default binding)
        Some(r) if r.copied => r.game_version,
        _ => return,
    };

    tauri::async_runtime::spawn(async move {
        match app.clipboard().read_text() {
            Ok(text) => {
                let is_poe2 = game_version == 1;
                let item = ItemData::parse(&text, is_poe2);
                if item.is_valid() {
                    let league = config_service::get_selected_league(is_poe2)
                        .unwrap_or_else(|| "Standard".to_string());
                    let url = build_ninja_url(&item, &league);
                    let _ = open::that(&url);
                }
            }
            Err(e) => {
                eprintln!("Failed to read clipboard for ninja: {}", e);
            }
        }
    });
}

/// Build a poe.ninja URL for the given item and league.
/// Handles uniques (mapped by item class) and currency. Falls back to base page.
fn build_ninja_url(item: &ItemData, league: &str) -> String {
    let base = if item.is_poe2 {
        "https://poe2.ninja/economy/"
    } else {
        "https://poe.ninja/economy/"
    };
    let lg = normalize_for_ninja(league);

    if item.flag.currency {
        return format!("{}{}/currency/{}", base, lg, normalize_for_ninja(&item.type_line));
    }

    if item.flag.unique && !item.name.is_empty() {
        let cat = ninja_category_from_class(&item.item_class);
        return format!("{}{}/{}/{}", base, lg, cat, normalize_for_ninja(&item.name));
    }

    // Fallback: open base page for the league
    format!("{}{}", base, lg)
}

/// Normalize a string for poe.ninja URL: lowercase, spaces→hyphens, remove apostrophes/commas
fn normalize_for_ninja(s: &str) -> String {
    s.to_lowercase()
        .replace(' ', "-")
        .replace('\'', "")
        .replace(',', "")
}

/// Map item class to poe.ninja category for unique items
fn ninja_category_from_class(class: &str) -> &'static str {
    let c = class.to_lowercase();
    if c.contains("body armour") || c.contains("helmet") || c.contains("glove")
        || c.contains("boot") || c.contains("shield") {
        "unique-armours"
    } else if c.contains("sword") || c.contains("axe") || c.contains("mace")
        || c.contains("bow") || c.contains("wand") || c.contains("staff")
        || c.contains("dagger") || c.contains("claw") || c.contains("sceptre")
        || c.contains("weapon") || c.contains("crossbow") || c.contains("flail")
        || c.contains("spear") || c.contains("quarterstaff") || c.contains("trap") {
        "unique-weapons"
    } else if c.contains("amulet") || c.contains("ring") || c.contains("belt") {
        "unique-accessories"
    } else if c.contains("jewel") {
        "unique-jewels"
    } else if c.contains("flask") {
        "unique-flasks"
    } else {
        "unique-armours" // reasonable fallback for uniques
    }
}

/// Handle Craft of Exile hotkey - copies item from game and opens CoE import page
fn handle_open_coe(app: tauri::AppHandle) {
    let game_version = match copy_item_from_game(0x54) { // T key (default binding)
        Some(r) if r.copied => r.game_version,
        _ => return,
    };

    tauri::async_runtime::spawn(async move {
        match app.clipboard().read_text() {
            Ok(text) => {
                let is_poe2 = game_version == 1;
                // Only send real item text to an external site — never arbitrary
                // clipboard contents (passwords, messages, ...).
                if !ItemData::parse(&text, is_poe2).is_valid() {
                    println!("[CoE] Clipboard is not a valid item — not opening Craft of Exile");
                    return;
                }
                let base_url = if is_poe2 {
                    "https://craftofexile.com/?game=poe2&eimport="
                } else {
                    "https://craftofexile.com/?game=poe1&eimport="
                };
                // URL-encode the raw clipboard text and append (mirrors C# CoE class)
                let url = format!("{}{}", base_url, urlencoding::encode(&text));
                let _ = open::that(&url);
            }
            Err(e) => {
                eprintln!("Failed to read clipboard for CoE: {}", e);
            }
        }
    });
}

/// Handle Hideout hotkey - sends /hideout chat command to the game
fn handle_hideout(app: tauri::AppHandle) {
    let game_state = detect_games();
    if !game_state.is_any_poe_focused() {
        return;
    }

    // Set clipboard to /hideout command and send it via chat keystrokes.
    // Runs on a copy worker thread (spawn_copy_worker), so blocking sleeps are fine
    // here and no longer tie up the main thread or a tokio worker.
    // Preserve the user's clipboard text so the hotkey doesn't wipe it
    let previous = app.clipboard().read_text().ok();
    let _ = app.clipboard().write_text("/hideout");
    // Small delay to ensure clipboard is set before sending keystrokes
    thread::sleep(Duration::from_millis(30));
    send_chat_command();
    // Restore previous clipboard after command is sent
    thread::sleep(Duration::from_millis(200));
    let _ = app.clipboard().write_text(previous.unwrap_or_default());
}

/// Physical-pixel screen rectangle (window bounds or monitor work area).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ScreenRect {
    x: i64,
    y: i64,
    w: i64,
    h: i64,
}

impl ScreenRect {
    fn new(x: i32, y: i32, w: u32, h: u32) -> Self {
        Self { x: x as i64, y: y as i64, w: w as i64, h: h as i64 }
    }

    /// Width/height of the intersection with `other` (0 when disjoint).
    fn overlap(&self, other: &ScreenRect) -> (i64, i64) {
        let w = (self.x + self.w).min(other.x + other.w) - self.x.max(other.x);
        let h = (self.y + self.h).min(other.y + other.h) - self.y.max(other.y);
        (w.max(0), h.max(0))
    }
}

/// True when enough of `window` lies on some work area for the user to see and
/// grab it: at least 100x50 px (or the whole window if it is smaller).
fn is_rect_visible_on_any(window: &ScreenRect, work_areas: &[ScreenRect]) -> bool {
    let need_w = window.w.min(100).max(1);
    let need_h = window.h.min(50).max(1);
    work_areas.iter().any(|area| {
        let (w, h) = window.overlap(area);
        w >= need_w && h >= need_h
    })
}

/// Top-left position that centers a `w`x`h` window in `area`.
fn centered_position(area: &ScreenRect, w: u32, h: u32) -> (i32, i32) {
    let x = area.x + (area.w - w as i64).max(0) / 2;
    let y = area.y + (area.h - h as i64).max(0) / 2;
    (x as i32, y as i32)
}

/// Load mod tier + stat tier data for one game (both loaders cache their first load).
fn load_tier_data_for(is_poe2: bool) {
    let label = if is_poe2 { "PoE2" } else { "PoE1" };
    match mod_tier_service::load_tier_data(is_poe2) {
        Ok(count) => println!("[Startup] Loaded {} {} mod tier entries", count, label),
        Err(e) => println!("[Startup] {} mod tier data not available: {}", label, e),
    }
    // Exact trade stat -> game stat links (RePoE), before the bridge is built
    services::repoe_stats_service::load_from_disk(is_poe2);
    // Stat tier service for stash analyzer piggybacks on mod_tier_service
    match stat_tier_service::init(is_poe2) {
        Ok(count) => println!("[Startup] Loaded {} {} stat tier patterns", count, label),
        Err(e) => println!("[Startup] {} stat tier data not available: {}", label, e),
    }
    // Re-check RePoE in the background (at most daily); a changed map rebuilds the bridge
    tauri::async_runtime::spawn(async move {
        match services::repoe_stats_service::refresh(is_poe2).await {
            Ok(true) => {
                let rebuilt = tauri::async_runtime::spawn_blocking(move || stat_tier_service::rebuild_bridge(is_poe2)).await;
                println!("[Startup] {} exact stat links updated, bridge rebuilt: {:?}", label, rebuilt.map(|r| r.map_err(|e| e)));
            }
            Ok(false) => {}
            Err(e) => println!("[Startup] {} RePoE stat links not refreshed: {}", label, e),
        }
    });
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let context = tauri::generate_context!();
    // The updater plugin needs `plugins.updater` (pubkey + endpoints) in
    // tauri.conf.json. Without it Agora runs without in-app updates instead of
    // failing to start (the plugin's config is mandatory once registered).
    let updater_configured = context.config().plugins.0.contains_key("updater");
    services::updater_service::set_configured(updater_configured);

    let builder = tauri::Builder::default()
        // MUST be the first plugin registered (per tauri-plugin-single-instance docs).
        // A second instance would fail RegisterHotKey silently, add a second tray
        // icon and race on the same data files — it exits immediately and this
        // callback runs in the already-running instance instead.
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            println!("[SingleInstance] Second launch detected — keeping the running instance");
            let app_for_toast = app.clone();
            tauri::async_runtime::spawn(async move {
                show_toast_window(
                    &app_for_toast,
                    "Agora is already running".to_string(),
                    "Use the tray icon or your hotkeys.".to_string(),
                    "warning".to_string(),
                    4000,
                ).await;
            });
        }))
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_dialog::init())
        // Start with Windows: launched with AUTOSTART_ARG, Agora starts quietly
        // (no splash, no "ready" toast; the window stays hidden)
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec![AUTOSTART_ARG]),
        ));
    let builder = if updater_configured {
        builder.plugin(tauri_plugin_updater::Builder::new().build())
    } else {
        println!("[Updater] No plugins.updater config - in-app updates disabled");
        builder
    };
    builder
        .manage(AppState {
            mouse_tracker: Mutex::new(None),
        })
        .setup(|app| {
            // Initialize rate limiter with app handle for event emission
            rate_limit_service::init(app.handle().clone());
            services::browser_bridge::init(app.handle());

            // Started with Windows: no splash (it's always-on-top) at login
            if started_quietly() {
                if let Some(splash) = app.get_webview_window("splashscreen") {
                    let _ = splash.close();
                }
            }

            // Position splash screen at bottom-center of primary monitor, then show it
            if let Some(splash) = app.get_webview_window("splashscreen") {
                if let Ok(Some(monitor)) = splash.primary_monitor() {
                    let monitor_size = monitor.size();
                    let scale = monitor.scale_factor();
                    let monitor_w = monitor_size.width as f64 / scale;
                    let monitor_h = monitor_size.height as f64 / scale;
                    let win_w = 550.0;
                    let win_h = 550.0;
                    // Halfway between center and bottom, horizontally centered
                    let x = (monitor_w - win_w) / 2.0;
                    let y = (monitor_h + monitor_h / 2.0 - win_h) / 2.0; // midpoint of center and bottom
                    let _ = splash.set_position(tauri::Position::Logical(
                        tauri::LogicalPosition::new(x, y),
                    ));
                }
                let _ = splash.show();
            }

            // Splash watchdog: the splash is always-on-top; if any startup step
            // hangs (network, Agora.Json.exe) it used to cover the screen forever.
            let watchdog_handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(SPLASH_WATCHDOG).await;
                // Never leave price checks gated if the startup task died
                DATA_READY.store(true, Ordering::Release);
                if watchdog_handle.get_webview_window("splashscreen").is_some() {
                    println!(
                        "[Startup] Splash watchdog: startup still running after {}s, closing splash",
                        SPLASH_WATCHDOG.as_secs()
                    );
                    close_splash_with_fade(watchdog_handle).await;
                }
            });

            // Spawn async task for splash screen initialization and data loading
            let app_handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let start_time = Instant::now();
                let mut results = StartupResults::default();

                // Small delay to ensure splash screen DOM is loaded
                // We use eval() which only needs DOM ready, not Tauri event system
                tokio::time::sleep(tokio::time::Duration::from_millis(100)).await;

                // Status: Starting
                emit_splash_status(&app_handle, "Starting Agora...");

                // Auto-detect PoE install paths if not yet configured by the user (local, fast)
                if config_service::get_poe2_install_path().is_none() {
                    if let Some(detected) = game_data_service::auto_detect_poe_install_path(true) {
                        println!("[Startup] Auto-detected PoE2 install: {}", detected);
                        let _ = config_service::set_poe2_install_path(Some(detected));
                    }
                }
                if config_service::get_poe1_install_path().is_none() {
                    if let Some(detected) = game_data_service::auto_detect_poe_install_path(false) {
                        println!("[Startup] Auto-detected PoE1 install: {}", detected);
                        let _ = config_service::set_poe1_install_path(Some(detected));
                    }
                }
                let config = config_service::get_config();

                // Decide up front which games will regenerate game data, so their
                // tier files are loaded only after regeneration.
                // (is_game_running, needs_regen, earlier failure for this exact version)
                let game_state = |path: &Option<String>, is_poe2: bool| -> (bool, bool, Option<String>) {
                    match path {
                        Some(p) => {
                            let running = game_data_service::is_game_running(is_poe2, p);
                            if running {
                                return (true, false, None);
                            }
                            match game_data_service::data_status(is_poe2, p) {
                                game_data_service::DataStatus::UpToDate => (false, false, None),
                                game_data_service::DataStatus::NeedsUpdate => (false, true, None),
                                game_data_service::DataStatus::FailedForThisVersion(e) => (false, false, Some(e)),
                            }
                        }
                        None => (false, false, None),
                    }
                };
                let (poe2_running, poe2_regen, poe2_failed) = game_state(&config.poe2_install_path, true);
                let (poe1_running, poe1_regen, poe1_failed) = game_state(&config.poe1_install_path, false);
                // Still out of date from an earlier failed extraction: keep warning
                results.poe2_game_error = poe2_failed;
                results.poe1_game_error = poe1_failed;

                // ===== Phase 1: disk caches (no network) =====
                // Hotkeys are live from the moment setup() returns; load whatever is
                // already on disk first so Ctrl+D during the splash works.
                emit_splash_status(&app_handle, "Loading cached data...");
                let data_dir = dirs::config_dir().map(|p| p.join("Agora").join("Data"));
                let mut filters_cached = [false, false]; // [poe1, poe2]
                for is_poe2 in [true, false] {
                    let name = if is_poe2 { "FiltersTwo.json" } else { "Filters.json" };
                    let on_disk = data_dir.as_ref().map(|d| d.join(name).exists()).unwrap_or(false);
                    if on_disk
                        && startup_step("cached filters", filter_service::load_filter_data(is_poe2)).await.is_ok()
                    {
                        filters_cached[is_poe2 as usize] = true;
                        println!("[Startup] Loaded {} filters from disk cache", if is_poe2 { "PoE2" } else { "PoE1" });
                    }
                }

                // Base types for magic item parsing
                if let Err(e) = base_service::load_base_data() {
                    println!("[Startup] Base data not available yet: {}", e);
                }

                // Mod/stat tier data — skipped for a game about to be regenerated
                // (the loaders keep their first load; a mid-session reload goes through
                // stat_tier_service::reload, see game_data_refresh.rs) or whose filters
                // aren't cached yet (the stat tier bridge needs them)
                let mut tiers_loaded = [false, false];
                for (is_poe2, regen) in [(true, poe2_regen), (false, poe1_regen)] {
                    if !regen && filters_cached[is_poe2 as usize] {
                        load_tier_data_for(is_poe2);
                        tiers_loaded[is_poe2 as usize] = true;
                    }
                }

                // Currency from disk (refreshed from API below)
                for is_poe2 in [true, false] {
                    let _ = currency_service::load_currency_data(is_poe2);
                }

                // Trade filter definitions (data-driven filter UI): disk or bundled copy
                for is_poe2 in [true, false] {
                    services::trade_filter_defs_service::load_from_disk(is_poe2);
                }

                // Area mods (needs filter data for matching; uses its own disk cache)
                let mut area_mods_loaded = [false, false];
                for is_poe2 in [true, false] {
                    if filters_cached[is_poe2 as usize] {
                        let _ = startup_step("cached area mods", async {
                            area_mod_service::load_map_mod_data(is_poe2).await;
                            Ok(())
                        }).await;
                        area_mods_loaded[is_poe2 as usize] = true;
                    }
                }

                if filters_cached[0] || filters_cached[1] {
                    DATA_READY.store(true, Ordering::Release);
                    println!("[Startup] Cached data loaded — price checks enabled");
                }

                // Plain-text POESESSID from older versions -> Windows Credential Manager
                config_service::migrate_legacy_session();

                // Initialize tier validation service (truncate old log, reset counters)
                tier_validation_service::truncate_if_large();
                tier_validation_service::reset_summary();

                // ===== Phase 2: network refreshes (each step time-boxed) =====
                emit_splash_status(&app_handle, "Updating trade filters...");
                let (poe2_filters, poe1_filters, poe2_defs, poe1_defs) = tokio::join!(
                    startup_step("PoE2 filters", filter_service::refresh_filter_data(true)),
                    startup_step("PoE1 filters", filter_service::refresh_filter_data(false)),
                    startup_step("PoE2 filter definitions", services::trade_filter_defs_service::refresh(true)),
                    startup_step("PoE1 filter definitions", services::trade_filter_defs_service::refresh(false)),
                );
                // Definitions keep the disk/bundled copy on failure; nothing else depends on them
                for result in [poe2_defs, poe1_defs] {
                    if let Err(e) = result {
                        println!("[Startup] {}", e);
                    }
                }
                for (is_poe2, result) in [(true, poe2_filters), (false, poe1_filters)] {
                    let label = if is_poe2 { "PoE2" } else { "PoE1" };
                    match result {
                        Ok(_) => {
                            if is_poe2 {
                                results.filters_loaded = true;
                            }
                            println!("[Startup] {} trade filters refreshed successfully", label);
                        }
                        Err(e) => {
                            if is_poe2 {
                                results.filters_error = Some(e.clone());
                            }
                            println!("[Startup] {} trade filters refresh failed: {}", label, e);
                            // refresh clears the in-memory cache first — restore from disk
                            if startup_step("filters fallback", filter_service::load_filter_data(is_poe2)).await.is_ok() {
                                println!("[Startup] Loaded {} filters from cache", label);
                            }
                        }
                    }
                }
                // Filters are as good as they will get this session
                DATA_READY.store(true, Ordering::Release);

                emit_splash_status(&app_handle, "Updating leagues...");
                let (poe2_leagues, poe1_leagues) = tokio::join!(
                    startup_step("PoE2 leagues", league_service::refresh_leagues(true)),
                    startup_step("PoE1 leagues", league_service::refresh_leagues(false)),
                );
                match poe2_leagues {
                    Ok(_) => {
                        results.poe2_leagues_loaded = true;
                        println!("[Startup] PoE2 leagues refreshed successfully");
                    }
                    Err(e) => {
                        println!("[Startup] PoE2 leagues refresh failed: {}", e);
                        results.poe2_leagues_error = Some(e);
                    }
                }
                match poe1_leagues {
                    Ok(_) => {
                        results.poe1_leagues_loaded = true;
                        println!("[Startup] PoE1 leagues refreshed successfully");
                    }
                    Err(e) => {
                        println!("[Startup] PoE1 leagues refresh failed: {}", e);
                        results.poe1_leagues_error = Some(e);
                    }
                }
                // A saved league GGG no longer lists has ended: save the league that
                // takes over (only against a fresh list), before the pricing refresh
                // below reads it. Then the window, which may have shown the list cached
                // from the last session, reloads it (see "Ended League Stayed Selected").
                for (is_poe2, fresh, game) in [
                    (true, results.poe2_leagues_loaded, "PoE2"),
                    (false, results.poe1_leagues_loaded, "PoE1"),
                ] {
                    if fresh {
                        if let Some(change) = league_service::retire_ended_league(is_poe2) {
                            println!("[Startup] {} league {} ended: now {}", game, change.ended, change.now);
                            results.ended_leagues.push((game, change));
                        }
                        // Leagues listed for the first time: announced once, offered
                        // in the window until answered (see "New League Available")
                        let new = league_service::note_new_leagues(is_poe2);
                        if !new.is_empty() {
                            println!("[Startup] New {} leagues: {}", game, new.iter().map(|l| l.id.as_str()).collect::<Vec<_>>().join(", "));
                            results.new_leagues.push((game, is_poe2, new));
                        }
                    }
                }
                let _ = app_handle.emit_to("main", "leagues-updated", ());

                // ===== Phase 3: game data regeneration (Agora.Json.exe, has its own timeout) =====
                let mut any_game_updated = false;
                if let Some(ref poe2_path) = config.poe2_install_path {
                    if poe2_running {
                        results.poe2_game_skipped = true;
                        println!("[Startup] PoE2 game data skipped (game running)");
                    } else if poe2_regen {
                        emit_splash_status(&app_handle, "Updating PoE2 game data...");
                        let defs = current_dat_definitions(true).await;
                        match game_data_service::update_game_data_async(true, poe2_path.clone(), defs).await {
                            Ok(msg) => {
                                results.poe2_game_updated = true;
                                any_game_updated = true;
                                println!("[Startup] {}", msg);
                            }
                            Err(e) => {
                                results.poe2_game_error = Some(e.clone());
                                println!("[Startup] PoE2 game data update failed: {}", e);
                            }
                        }
                    } else {
                        println!("[Startup] PoE2 game data is up to date");
                    }
                }
                if let Some(ref poe1_path) = config.poe1_install_path {
                    if poe1_running {
                        results.poe1_game_skipped = true;
                        println!("[Startup] PoE1 game data skipped (game running)");
                    } else if poe1_regen {
                        emit_splash_status(&app_handle, "Updating PoE1 game data...");
                        let defs = current_dat_definitions(false).await;
                        match game_data_service::update_game_data_async(false, poe1_path.clone(), defs).await {
                            Ok(msg) => {
                                results.poe1_game_updated = true;
                                any_game_updated = true;
                                println!("[Startup] {}", msg);
                            }
                            Err(e) => {
                                results.poe1_game_error = Some(e.clone());
                                println!("[Startup] PoE1 game data update failed: {}", e);
                            }
                        }
                    } else {
                        println!("[Startup] PoE1 game data is up to date");
                    }
                }

                // Regenerated Bases*.json -> swap in the new base data.
                // Must happen BEFORE the gem refresh below, which re-populates the
                // trade-API base names that clear_cache() also resets.
                if any_game_updated {
                    emit_splash_status(&app_handle, "Loading base types...");
                    base_service::clear_cache();
                    if let Err(e) = base_service::load_base_data() {
                        println!("[Startup] Base data reload failed: {}", e);
                    }
                }
                // Tier data for games skipped in phase 1 (regenerated, or regeneration failed)
                for is_poe2 in [true, false] {
                    if !tiers_loaded[is_poe2 as usize] {
                        emit_splash_status(&app_handle, "Loading mod tier data...");
                        load_tier_data_for(is_poe2);
                    }
                }

                // ===== Phase 4: remaining network refreshes =====
                emit_splash_status(&app_handle, "Loading currency data...");
                let (poe2_currency, poe1_currency) = tokio::join!(
                    startup_step("PoE2 currency", currency_service::refresh_currency_data(true)),
                    startup_step("PoE1 currency", currency_service::refresh_currency_data(false)),
                );
                for (is_poe2, result) in [(true, poe2_currency), (false, poe1_currency)] {
                    let label = if is_poe2 { "PoE2" } else { "PoE1" };
                    match result {
                        Ok(_) => println!("[Startup] {} currency data refreshed from API", label),
                        Err(e) => {
                            println!("[Startup] {} currency API refresh failed: {}, trying disk cache", label, e);
                            if let Err(e2) = currency_service::load_currency_data(is_poe2) {
                                println!("[Startup] {} currency data load failed: {}", label, e2);
                            }
                        }
                    }
                }

                // Gem discriminator data (transfigured gem lookups) + trade-API base names
                emit_splash_status(&app_handle, "Loading gem data...");
                let (poe2_gems, poe1_gems) = tokio::join!(
                    startup_step("PoE2 gem data", gem_data_service::refresh_gem_data(true)),
                    startup_step("PoE1 gem data", gem_data_service::refresh_gem_data(false)),
                );
                match poe2_gems {
                    Ok(_) => println!("[Startup] PoE2 gem data refreshed from API"),
                    Err(e) => println!("[Startup] PoE2 gem data refresh failed: {}", e),
                }
                match poe1_gems {
                    Ok(_) => println!("[Startup] PoE1 gem data refreshed from API"),
                    Err(e) => println!("[Startup] PoE1 gem data refresh failed: {}", e),
                }

                // Area mod identification data from RePoE (depends on filter data for matching)
                emit_splash_status(&app_handle, "Identifying area mods...");
                let load_area = |is_poe2: bool, already: bool| {
                    let app_for_area = app_handle.clone();
                    async move {
                        if !already {
                            let _ = startup_step("area mods", async {
                                area_mod_service::load_map_mod_data(is_poe2).await;
                                Ok(())
                            }).await;
                        } else {
                            // Loaded from disk in phase 1: refresh a > 1 day old pool in
                            // the background (a 10-20 MB download must not hold the splash)
                            tauri::async_runtime::spawn(async move {
                                if area_mod_service::refresh_map_mod_data_if_stale(is_poe2).await {
                                    map_popup::marks_changed();
                                    let _ = app_for_area.emit("area-mods-updated", is_poe2);
                                }
                            });
                        }
                    }
                };
                tokio::join!(
                    load_area(true, area_mods_loaded[1]),
                    load_area(false, area_mods_loaded[0]),
                );

                // Keep re-checking the map/waystone mod pool while Agora runs, so a
                // new league's mods arrive without a restart. Conditional requests:
                // an unchanged pool costs a "304 Not Modified", not a download.
                let app_for_area_loop = app_handle.clone();
                tauri::async_runtime::spawn(async move {
                    loop {
                        tokio::time::sleep(Duration::from_secs(area_mod_service::MAX_CACHE_AGE_SECS)).await;
                        for is_poe2 in [true, false] {
                            if area_mod_service::refresh_map_mod_data_if_stale(is_poe2).await {
                                map_popup::marks_changed();
                                let _ = app_for_area_loop.emit("area-mods-updated", is_poe2);
                            }
                        }
                    }
                });

                // For the rest of the session: a game patch or a league starting or
                // ending is handled without a restart (features-app.md "Game Data Updates")
                game_data_refresh::start_watcher(app_handle.clone());

                // Status: Ready
                emit_splash_status(&app_handle, "Ready!");

                // Ensure minimum 2 seconds total display time for splash
                let elapsed = start_time.elapsed();
                let min_display = Duration::from_secs(2);
                if elapsed < min_display {
                    tokio::time::sleep(min_display - elapsed).await;
                }

                // Close splash with fade animation (no-op if the watchdog already did)
                close_splash_with_fade(app_handle.clone()).await;

                // Getting Started (Help → Guides): a fresh install, or no game
                // folder known for either game. Never on a quiet start (with Windows).
                let start_guide = !started_quietly() && config_service::should_autostart_getting_started();

                if start_guide {
                    // The window is otherwise hidden until a hotkey: a new user
                    // would only see a toast. Shown with the focus (they have to
                    // click and read), and the page starts the guide.
                    request_guide(&app_handle, config_service::GETTING_STARTED);
                    let app_for_show = app_handle.clone();
                    let _ = app_handle.run_on_main_thread(move || show_main_window(&app_for_show, ShowMode::Focus));
                } else if config_service::get_window_pinned() && !started_quietly() {
                    // A pinned window is meant to stay on screen: show it again
                    // (not when started with Windows: that start is meant to be quiet)
                    let app_for_show = app_handle.clone();
                    let _ = app_handle.run_on_main_thread(move || show_main_window(&app_for_show, ShowMode::NoActivate));
                }

                // Small delay to let the toast window initialize its JS
                tokio::time::sleep(tokio::time::Duration::from_millis(500)).await;

                // Send startup notification via toast window (system-level popup at screen corner)
                // Main window stays hidden until user triggers a hotkey
                let notification = results.build_notification();
                // Users from before the guides: offered once, in place of the
                // "ready" toast (one toast, nothing replaced early); after a
                // startup problem the problem is shown and the offer waits.
                let new_league_toast = results.new_league_notification(&notification, config_service::get_last_game_is_poe2());
                let offer_guides = !start_guide
                    && !started_quietly()
                    && new_league_toast.is_none()
                    && notification.notification_type == "success"
                    && config_service::should_offer_guides();
                if let Some((league_notification, action)) = new_league_toast {
                    // Once per new league, so a quiet start (with Windows) shows it too
                    emit_startup_notification_with_action(&app_handle, league_notification, Some(action), 12000);
                } else if offer_guides {
                    let _ = config_service::mark_guides_offered();
                    emit_startup_notification_with_action(
                        &app_handle,
                        StartupNotification {
                            title: "New in Agora: guided tours".to_string(),
                            message: "Help \u{2192} Guides walks you through setting up and pricing your first item. Click to open.".to_string(),
                            notification_type: "success".to_string(),
                        },
                        Some(GUIDES_TOAST_ACTION.to_string()),
                        12000,
                    );
                } else if !started_quietly() || notification.notification_type != "success" {
                    // A quiet start (with Windows) only speaks up when something went wrong
                    emit_startup_notification(&app_handle, notification);
                }

                // In-app updates: one check per launch, after the startup toast
                // has had its turn. Release builds only (a dev build would offer
                // to "update" itself to the installed release).
                if services::updater_service::is_configured() && !cfg!(debug_assertions) {
                    let update_app = app_handle.clone();
                    tokio::spawn(async move {
                        tokio::time::sleep(Duration::from_secs(8)).await;
                        match services::updater_service::check(&update_app).await {
                            Ok(Some(info)) => {
                                let _ = update_app.emit("update-available", &info);
                                show_toast_window(
                                    &update_app,
                                    format!("Agora {} is available", info.version),
                                    "Open Agora → Settings → Updates to install it.".to_string(),
                                    "success".to_string(),
                                    10000,
                                )
                                .await;
                            }
                            Ok(None) => {}
                            Err(e) => println!("[Updater] Startup check failed: {}", e),
                        }
                    });
                }

                // Background pricing refresh. Fetches at startup (T=0), then
                // checks poe.ninja every 10 minutes with a conditional request
                // (a 304 when nothing changed) and refetches as soon as it has
                // published new data; a full refresh also runs every hour
                // regardless. (Was a blind hourly refresh: rates could be up to an
                // hour behind poe.ninja.) Captures snapshots directly in the
                // backend so persistence doesn't depend on the frontend.
                let pricing_app_handle = app_handle.clone();
                tokio::spawn(async move {
                    const CHECK_EVERY: Duration = Duration::from_secs(600);
                    const FULL_EVERY: Duration = Duration::from_secs(3600);
                    let mut last_full: Option<std::time::Instant> = None;
                    loop {
                        let full_due = last_full.is_none_or(|t| t.elapsed() >= FULL_EVERY);
                        // Fetch pricing for each game version and capture snapshots
                        for is_poe2 in [true, false] {
                            // The saved league while it's listed, else the one taking over
                            let league = league_service::get_default_league(is_poe2);

                            if league.is_empty() {
                                continue;
                            }

                            let changed = ninja_pricing_service::currency_data_changed(&league, is_poe2)
                                .await
                                .unwrap_or(false);
                            if !full_due && !changed {
                                continue;
                            }
                            if changed {
                                // New data upstream: skip the disk cache too
                                println!("[PricingRefresh] poe.ninja has new data for {} ({})", league, if is_poe2 { "PoE2" } else { "PoE1" });
                                ninja_pricing_service::force_clear_pricing_cache(&league, is_poe2).await;
                            } else {
                                ninja_pricing_service::clear_pricing_cache(&league, is_poe2).await;
                            }
                            match ninja_pricing_service::fetch_pricing(&league, is_poe2).await {
                                Ok(snapshot) => {
                                    println!("[PricingRefresh] Updated pricing for {} ({})", league, if is_poe2 { "PoE2" } else { "PoE1" });

                                    // Capture hourly snapshot directly in backend (no frontend dependency)
                                    if let Err(e) = price_history_service::capture_snapshot(
                                        &league, is_poe2, &snapshot.items, &snapshot.fetch_time,
                                    ) {
                                        println!("[PricingRefresh] Failed to capture snapshot: {}", e);
                                    }

                                    let _ = pricing_app_handle.emit("currency-pricing-updated", &snapshot);
                                }
                                Err(e) => {
                                    println!("[PricingRefresh] Failed to refresh pricing for {}: {}", league, e);
                                }
                            }
                        }

                        if full_due {
                            last_full = Some(std::time::Instant::now());
                        }
                        // Sleep after fetching so the first snapshot is captured at startup
                        tokio::time::sleep(CHECK_EVERY).await;
                    }
                });
            });

            // Set up system tray
            if let Err(e) = setup_tray(app) {
                eprintln!("Failed to setup tray: {}", e);
            }

            // Get the main window
            if let Some(window) = app.get_webview_window("main") {
                // Restore the saved size and position, in physical pixels like
                // outer_size() / outer_position() (see restore_window_rect)
                let (saved_w, saved_h) = config_service::get_window_size();
                let (saved_x, saved_y) = config_service::get_window_position();
                let (win_w, win_h) = match (saved_w, saved_h) {
                    (Some(w), Some(h)) => (w, h),
                    _ => window.outer_size().map(|s| (s.width, s.height)).unwrap_or((800, 600)),
                };
                let position = match (saved_x, saved_y) {
                    (Some(x), Some(y)) => {
                        // Only if it is still on a connected monitor (monitors
                        // unplugged / layout changed since last run used to restore
                        // the overlay off-screen, invisible)
                        let work_areas: Vec<ScreenRect> = window
                            .available_monitors()
                            .unwrap_or_default()
                            .iter()
                            .map(|m| {
                                let wa = m.work_area();
                                ScreenRect::new(wa.position.x, wa.position.y, wa.size.width, wa.size.height)
                            })
                            .collect();
                        if work_areas.is_empty() || is_rect_visible_on_any(&ScreenRect::new(x, y, win_w, win_h), &work_areas) {
                            Some((x, y))
                        } else {
                            println!(
                                "Saved window position ({}, {}) is off-screen for the current monitors — centering on primary",
                                x, y
                            );
                            window.primary_monitor().ok().flatten().map(|m| {
                                let wa = m.work_area();
                                let area = ScreenRect::new(wa.position.x, wa.position.y, wa.size.width, wa.size.height);
                                centered_position(&area, win_w, win_h)
                            })
                        }
                    }
                    _ => None,
                };
                let size = saved_w.and(saved_h).map(|_| (win_w, win_h));
                restore_window_rect(&window, position, size);
                println!("Restored window: position {:?}, size {:?}", position, size);

                #[cfg(windows)]
                {
                    // Set up window for overlay mode with click-through enabled by default
                    if let Ok(hwnd) = window.hwnd() {
                        let hwnd_value = hwnd.0 as isize;
                        let _ = win32::setup_overlay_window(hwnd_value);
                        map_popup::setup(app.handle());
                        // Its edges don't resize this window; the page's handles do
                        let removed = win32::remove_tauri_resize_strip(hwnd_value);
                        println!("[Startup] Tauri resize strip removed: {}", removed);

                        // Start mouse tracking
                        let mut tracker = MouseTracker::new(hwnd_value);
                        tracker.start(app.handle().clone());
                        let state = app.state::<AppState>();
                        let mut guard = state.mouse_tracker.lock().unwrap();
                        *guard = Some(tracker);
                        drop(guard);
                    }
                }

                // Maximized last time: maximize on the restored position's monitor.
                // maximize() also shows the window, so hide it again unless pinned
                // (a pinned window is shown after the splash anyway). Later shows
                // use SW_SHOWNA ("current state"), which keeps it maximized.
                if config_service::get_window_maximized() {
                    let _ = window.maximize();
                    if !config_service::get_window_pinned() {
                        let _ = window.hide();
                    }
                }

                // Note: Opacity is now CSS-based - frontend loads and applies via CSS variables
                // Window stays hidden - will be shown via hotkey (show_without_focus)
            }

            // Register global hotkeys
            setup_hotkeys(app)?;

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            map_popup::map_check_show,
            map_popup::map_check_set_tier,
            map_popup::map_check_set_tablet_mark,
            map_popup::map_check_open_full,
            show_without_focus,
            hide_window,
            get_click_through_state,
            take_window_reveal,
            take_pending_guide,
            get_guide_state,
            set_guide_progress,
            get_example_item,
            start_window_resize,
            search_trade,
            supersede_trade_searches,
            fetch_results,
            check_mod_searchability,
            check_mod_value_kinds,
            search_filters,
            resolve_temple_rooms,
            search_bases,
            show_trade_webview,
            hide_trade_webview,
            resize_trade_webview,
            check_trade_auth,
            navigate_trade_login,
            initiate_purchase,
            get_leagues,
            get_selected_league,
            set_selected_league,
            get_mod_tier,
            set_mod_tier,
            get_area_mods,
            get_tablet_mods,
            set_tablet_mod_marked,
            get_trade_filter_defs,
            record_area_mod_lines,
            search_items,
            build_trade_query,
            search_trade_query,
            resort_last_search,
            list_saved_searches,
            save_search,
            delete_saved_search,
            rename_saved_search_group,
            get_saved_search_group_order,
            set_saved_search_group_order,
            decode_trade_url,
            update_live_search,
            list_alert_sounds,
            import_alert_sound,
            read_alert_sound,
            delete_alert_sound,
            get_window_pinned,
            set_window_pinned,
            get_cloudflare_check_state,
            get_search_check_state,
            show_search_check,
            hide_search_check,
            get_search_account,
            set_search_account,
            get_verified_searches,
            set_verified_searches,
            toast_clicked,
            start_live_search,
            stop_live_search,
            restart_live_search,
            remove_live_search,
            list_live_searches,
            refresh_listings,
            get_stat_texts,
            get_hotkeys,
            set_hotkey,
            apply_hotkeys,
            suspend_hotkeys,
            get_ui_transparency,
            set_ui_transparency,
            get_ui_solid_on_hover,
            set_ui_solid_on_hover,
            get_ui_solid_on_show,
            set_ui_solid_on_show,
            watch_outside_clicks,
            get_text_scale,
            get_support_info,
            open_issue_page,
            open_logs_folder,
            send_report,
            set_text_scale,
            get_auto_close_on_blur,
            set_auto_close_on_blur,
            get_descriptive_affix_labels,
            set_descriptive_affix_labels,
            get_theme,
            set_theme,
            save_window_position,
            save_window_size,
            get_poe1_install_path,
            set_poe1_install_path,
            get_poe2_install_path,
            set_poe2_install_path,
            get_search_defaults,
            set_search_defaults,
            get_currency_favorites,
            toggle_currency_favorite,
            validate_install_path,
            detect_install_path,
            detect_active_game,
            get_last_game_is_poe2,
            set_last_game_is_poe2,
            get_currency_history_timeframe,
            set_currency_history_timeframe,
            fetch_currency_pricing,
            lookup_unique_price,
            prefetch_unique_prices,
            get_item_descriptions,
            get_market_data,
            get_autostart,
            save_csv_export,
            set_autostart,
            save_market_data,
            fetch_stash_tab_stacks,
            fetch_currency_history,
            convert_currency,
            load_hourly_price_history,
            load_price_history_items,
            show_desktop_toast,
            fetch_stash_tabs,
            fetch_stash_tab_items,
            get_stash_cached_items,
            clear_stash_cache,
            load_stash_cache,
            save_stash_preferences,
            get_stash_preferences,
            set_poe_session,
            get_poe_session,
            clear_poe_session,
            get_poe_session_status,
            scan_poe2_listings,
            cancel_poe2_listings_scan,
            get_cached_poe2_listings,
            get_poe2_scan_progress,
            check_for_update,
            get_update_status,
            get_release_history,
            get_game_data_status,
            update_game_data_now,
            get_new_leagues,
            dismiss_new_leagues,
            install_update,
            open_download_page,
            fetch_poe2_sold_history,
            get_cached_poe2_sold_history
        ])
        .run(context)
        .expect("error while running tauri application");
}

#[cfg(test)]
mod lib_tests {
    use super::*;

    fn league(id: &str) -> league_service::LeagueResult {
        league_service::LeagueResult { id: id.to_string(), text: id.to_string() }
    }

    fn base(kind: &str, message: &str) -> StartupNotification {
        StartupNotification { title: "Agora".into(), message: message.into(), notification_type: kind.into() }
    }

    #[test]
    fn new_league_toast_names_the_leagues_and_opens_the_last_game() {
        let results = StartupResults {
            new_leagues: vec![
                ("PoE2", true, vec![league("Vaal"), league("HC Vaal")]),
                ("PoE1", false, vec![league("Covens")]),
            ],
            ..Default::default()
        };
        let (n, action) = results.new_league_notification(&base("success", "Trade filters updated"), false).unwrap();
        assert_eq!(n.title, "Agora: New leagues available");
        assert_eq!(n.message, "PoE2: Vaal, HC Vaal\nPoE1: Covens\nClick to choose one.");
        assert_eq!(n.notification_type, "success");
        assert_eq!(action, "leagues:1", "the game last played");
        let (_, action) = results.new_league_notification(&base("success", ""), true).unwrap();
        assert_eq!(action, "leagues:2");

        // A warning's lines stay; a failed startup keeps its own toast
        let (n, _) = results.new_league_notification(&base("warning", "Hotkeys not registered: x"), true).unwrap();
        assert!(n.message.ends_with("Click to choose one.\nHotkeys not registered: x"));
        assert_eq!(n.notification_type, "warning");
        assert!(results.new_league_notification(&base("error", "Filters failed"), true).is_none());

        let one = StartupResults { new_leagues: vec![("PoE2", true, vec![league("Vaal")])], ..Default::default() };
        assert_eq!(one.new_league_notification(&base("success", ""), false).unwrap().0.title, "Agora: New league available");
        assert!(StartupResults::default().new_league_notification(&base("success", ""), true).is_none());
    }

    #[test]
    fn title_messages_lose_only_their_nonce() {
        assert_eq!(strip_title_nonce("AGORA_AUTH_TRUE@@1764633600000"), "AGORA_AUTH_TRUE");
        assert_eq!(strip_title_nonce("AGORA_PURCHASE_DIRECT_FAILED:seller Name#1234@@17"), "AGORA_PURCHASE_DIRECT_FAILED:seller Name#1234");
        // Not a nonce: left alone
        assert_eq!(strip_title_nonce("AGORA_AUTH_TRUE"), "AGORA_AUTH_TRUE");
        assert_eq!(strip_title_nonce("Trade - Path of Exile@@"), "Trade - Path of Exile@@");
        assert_eq!(strip_title_nonce("a@@b12"), "a@@b12");
    }

    #[test]
    fn query_id_is_last_segment_of_trade_url() {
        assert_eq!(
            query_id_from_trade_url("https://www.pathofexile.com/trade2/search/poe2/Forbidden%20Rites/Ab3dE9fGh").as_deref(),
            Some("Ab3dE9fGh")
        );
        assert_eq!(
            query_id_from_trade_url("https://www.pathofexile.com/trade/search/Standard/Xy12Zq7/").as_deref(),
            Some("Xy12Zq7")
        );
        // Long URL-safe base64 ids (gzip'd queries) contain '-' and '_'
        assert_eq!(
            query_id_from_trade_url("https://www.pathofexile.com/trade2/search/poe2/Forbidden Rites/H4sIAAAAAAAAA3WO-XQuCMBiF_4q81xZ").as_deref(),
            Some("H4sIAAAAAAAAA3WO-XQuCMBiF_4q81xZ")
        );
        // No query id: a league page, or not a URL at all
        assert_eq!(query_id_from_trade_url("https://www.pathofexile.com/trade2/search/poe2/Standard"), None);
        assert_eq!(query_id_from_trade_url("not a url"), None);
    }

    fn rect(x: i32, y: i32, w: u32, h: u32) -> ScreenRect {
        ScreenRect::new(x, y, w, h)
    }

    #[test]
    fn window_on_primary_is_visible() {
        let monitors = [rect(0, 0, 1920, 1040)];
        assert!(is_rect_visible_on_any(&rect(100, 100, 800, 600), &monitors));
    }

    #[test]
    fn window_on_removed_secondary_is_not_visible() {
        // Saved on a monitor at x=1920.. that is no longer connected
        let monitors = [rect(0, 0, 1920, 1040)];
        assert!(!is_rect_visible_on_any(&rect(2200, 100, 800, 600), &monitors));
        // Negative coordinates (monitor that used to be on the left)
        assert!(!is_rect_visible_on_any(&rect(-1500, 200, 800, 600), &monitors));
    }

    #[test]
    fn window_on_negative_secondary_is_visible() {
        let monitors = [rect(0, 0, 1920, 1040), rect(-2560, -200, 2560, 1400)];
        assert!(is_rect_visible_on_any(&rect(-1500, 200, 800, 600), &monitors));
    }

    #[test]
    fn sliver_overlap_is_not_enough() {
        let monitors = [rect(0, 0, 1920, 1040)];
        // Only 20px of the window pokes onto the screen
        assert!(!is_rect_visible_on_any(&rect(1900, 100, 800, 600), &monitors));
        // 200px visible horizontally is fine
        assert!(is_rect_visible_on_any(&rect(1720, 100, 800, 600), &monitors));
        // Below the work area (e.g. behind the taskbar region / off the bottom)
        assert!(!is_rect_visible_on_any(&rect(100, 1030, 800, 600), &monitors));
    }

    #[test]
    fn spanning_two_monitors_is_visible() {
        let monitors = [rect(0, 0, 1920, 1040), rect(1920, 0, 1920, 1040)];
        assert!(is_rect_visible_on_any(&rect(1500, 100, 800, 600), &monitors));
    }

    #[test]
    fn centered_position_is_inside_area() {
        assert_eq!(centered_position(&rect(0, 0, 1920, 1040), 800, 600), (560, 220));
        assert_eq!(centered_position(&rect(-2560, 0, 2560, 1400), 800, 600), (-2560 + 880, 400));
        // Window larger than area: pinned to the area's top-left
        assert_eq!(centered_position(&rect(0, 0, 640, 480), 800, 600), (0, 0));
    }

    fn hk(fonction: &str, enabled: bool, modifier: u8, keycode: u32) -> config_service::HotkeyConfig {
        config_service::HotkeyConfig {
            enabled,
            modifier,
            keycode,
            fonction: fonction.to_string(),
            value: None,
        }
    }

    #[test]
    fn hotkey_filter_rules() {
        assert_eq!(hotkey_registration_filter(&hk("run", true, 0x2, 68)), Ok(true));
        assert_eq!(hotkey_registration_filter(&hk("run", false, 0x2, 68)), Ok(false));
        assert_eq!(hotkey_registration_filter(&hk("run", true, 0x2, 0)), Ok(false));
        // close is registered dynamically with window visibility
        assert_eq!(hotkey_registration_filter(&hk("close", true, 0, 27)), Ok(false));
        // plain Escape on another function would swallow Escape system-wide
        assert!(hotkey_registration_filter(&hk("hideout", true, 0, 27)).is_err());
        // Escape with a modifier is a normal combo
        assert_eq!(hotkey_registration_filter(&hk("hideout", true, 0x2, 27)), Ok(true));
        // Unsupported key code is reported
        assert!(hotkey_registration_filter(&hk("run", true, 0x2, 255)).is_err());
    }
}
