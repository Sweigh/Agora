use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};
use tauri::{Emitter, Manager, Window};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri_plugin_clipboard_manager::ClipboardExt;
use once_cell::sync::OnceCell;

// Global hotkey crate - provides proper key suppression (keys don't pass through to game)
use global_hotkey::{GlobalHotKeyManager, GlobalHotKeyEvent, HotKeyState, hotkey::{HotKey, Modifiers, Code}};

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
        GWL_EXSTYLE, WS_EX_TRANSPARENT, WS_EX_LAYERED, WS_EX_TOOLWINDOW,
        HWND_TOPMOST, SWP_NOMOVE, SWP_NOSIZE, SWP_NOACTIVATE, SWP_SHOWWINDOW,
        GetForegroundWindow, GetWindowThreadProcessId,
        SetForegroundWindow, BringWindowToTop, ShowWindow, SW_SHOWNOACTIVATE,
    };

    /// Make the window visible WITHOUT activating it.
    /// tao's `window.show()` uses ShowWindow(SW_SHOW), which activates the window —
    /// and right after a WM_HOTKEY our process holds foreground rights, so that
    /// actually stole focus from PoE. Calling this first makes the window visible
    /// non-activated; the subsequent `window.show()` (needed to keep tao's internal
    /// VISIBLE flag in sync, otherwise a later `hide()` is a no-op) then finds the
    /// window already visible and SW_SHOW does nothing.
    pub fn show_no_activate(hwnd: isize) {
        unsafe {
            let handle = HWND(hwnd as *mut core::ffi::c_void);
            let _ = ShowWindow(handle, SW_SHOWNOACTIVATE);
        }
    }
    use windows::Win32::System::Threading::{GetCurrentThreadId, AttachThreadInput};

    /// Enable click-through mode (WS_EX_TRANSPARENT)
    /// Mouse events pass through the window to whatever is below
    pub fn enable_click_through(hwnd: isize) -> Result<(), String> {
        unsafe {
            let handle = HWND(hwnd as *mut core::ffi::c_void);
            let style = GetWindowLongPtrW(handle, GWL_EXSTYLE);
            let new_style = style | WS_EX_TRANSPARENT.0 as isize | WS_EX_LAYERED.0 as isize;
            SetWindowLongPtrW(handle, GWL_EXSTYLE, new_style);
        }
        Ok(())
    }

    /// Disable click-through mode (remove WS_EX_TRANSPARENT)
    /// Window captures mouse events normally
    pub fn disable_click_through(hwnd: isize) -> Result<(), String> {
        unsafe {
            let handle = HWND(hwnd as *mut core::ffi::c_void);
            let style = GetWindowLongPtrW(handle, GWL_EXSTYLE);
            let new_style = (style & !(WS_EX_TRANSPARENT.0 as isize)) | WS_EX_LAYERED.0 as isize;
            SetWindowLongPtrW(handle, GWL_EXSTYLE, new_style);
        }
        Ok(())
    }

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
        }
        Ok(())
    }
}

/// Tauri command: Manual click-through toggle (for hotkey use)
/// Note: Normally the MouseTracker handles this automatically via polling
#[tauri::command]
fn set_click_through(window: Window, enabled: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        let hwnd = window.hwnd().map_err(|e| e.to_string())?.0 as isize;

        if enabled {
            win32::enable_click_through(hwnd)?;
        } else {
            win32::disable_click_through(hwnd)?;
        }
    }

    #[cfg(not(windows))]
    {
        window.set_ignore_cursor_events(enabled).map_err(|e| e.to_string())?;
    }

    Ok(())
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
    #[cfg(windows)]
    {
        let hwnd = window.hwnd().map_err(|e| e.to_string())?.0 as isize;
        if mode == ShowMode::NoActivate {
            win32::show_no_activate(hwnd);
        }
        // Show via Tauri to keep tao's VISIBLE state in sync (hide() is a no-op otherwise)
        window.show().map_err(|e| e.to_string())?;
        // Topmost without activation
        win32::show_without_focus(hwnd)?;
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
    let app_for_register = app.clone();
    let _ = app.run_on_main_thread(move || {
        register_close_hotkey_internal(&app_for_register);
    });

    Ok(())
}

/// Shared hide path: unregisters the close hotkey (so Escape reaches PoE again) and hides.
fn hide_window_internal(app: &tauri::AppHandle, window: &Window) -> Result<(), String> {
    let app_for_unregister = app.clone();
    let _ = app.run_on_main_thread(move || {
        unregister_close_hotkey_internal(&app_for_unregister);
    });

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
    // Each toast takes a generation number; only the latest toast may hide the window
    let generation = TOAST_GENERATION.fetch_add(1, Ordering::SeqCst) + 1;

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
    println!("[Startup] Emitting notification: {} - {}", notification.title, notification.message);

    // Emit to main webview so frontend can react (e.g., reload area mods)
    if let Some(main_window) = app.get_webview_window("main") {
        let _ = main_window.emit("startup-notification", &notification);
    }

    let app_clone = app.clone();
    tauri::async_runtime::spawn(async move {
        show_toast_window(
            &app_clone,
            notification.title,
            notification.message,
            notification.notification_type,
            5000,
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
) -> Result<(), String> {
    let duration = duration_ms.unwrap_or(5000);
    tauri::async_runtime::spawn(async move {
        show_toast_window(&app, title, message, toast_type, duration).await;
    });
    Ok(())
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
    let settings_item = MenuItem::with_id(app, "settings", "Settings", true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, "quit", "Exit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&settings_item, &quit_item])?;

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

/// Tauri command: Simple greet (for testing)
#[tauri::command]
fn greet(name: &str) -> String {
    format!("Hello, {}! You've been greeted from Rust!", name)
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
        // implicit, unique, fractured etc. come from different mod pools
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
                let result = try_augment_with_group(m, &group, &name, pos, item.flag.mirrored);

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
                        let alt_result = try_augment_with_group(m, alt_group, &name, pos, item.flag.mirrored);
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

/// Tauri command: Parse clipboard item text
#[tauri::command]
fn parse_item(text: &str, is_poe2: bool) -> Option<ItemData> {
    let mut item = ItemData::parse(text, is_poe2);
    augment_parsed_item(&mut item, is_poe2);

    if item.is_valid() {
        Some(item)
    } else {
        None
    }
}

/// Tauri command: Get tier validation summary for the current session
#[tauri::command]
fn get_tier_validation_summary() -> tier_validation_service::TierValidationSummary {
    tier_validation_service::get_summary()
}

// ============================================================
// Stash Tab Analyzer Commands
// ============================================================

/// Tauri command: Fetch stash tab list using POESESSID cookie auth
#[tauri::command]
async fn fetch_stash_tabs(league: String) -> Result<Vec<stash_service::StashTab>, String> {
    stash_service::fetch_tabs(&league).await
}

/// Tauri command: Fetch items from a specific stash tab by index
#[tauri::command]
async fn fetch_stash_tab_items(
    league: String,
    tab_index: u32,
    tab_id: String,
    tab_name: String,
    is_poe2: bool,
) -> Result<Vec<stash_service::StashItem>, String> {
    stash_service::fetch_tab_items(&league, tab_index, &tab_id, &tab_name, is_poe2).await
}

/// Tauri command: Get all cached stash items above a minimum tier score
#[tauri::command]
async fn get_stash_cached_items(min_score: u32) -> Result<Vec<stash_service::StashItem>, String> {
    Ok(stash_service::get_cached_items(min_score).await)
}

/// Tauri command: Get current scan status
#[tauri::command]
async fn get_stash_scan_status() -> Result<stash_service::StashScanStatus, String> {
    Ok(stash_service::get_scan_status().await)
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

/// Tauri command: Load filter database (call on startup or when refreshing)
#[tauri::command]
async fn load_filters() -> Result<String, String> {
    // Load both PoE1 and PoE2 filter databases
    let _data_poe2 = filter_service::load_filter_data(true).await?;
    let (cat2, ent2) = filter_service::get_filter_stats(true);
    let _data_poe1 = filter_service::load_filter_data(false).await?;
    let (cat1, ent1) = filter_service::get_filter_stats(false);
    Ok(format!("Loaded PoE2: {} categories/{} entries, PoE1: {} categories/{} entries", cat2, ent2, cat1, ent1))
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
    ).await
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

/// Tauri command: Search the filter database for stat mods matching a query string.
/// Returns up to 20 results sorted by relevance, with Pseudo stats shown first.
#[tauri::command]
async fn search_filters(query: String, is_poe2: bool) -> Result<Vec<filter_service::FilterSearchResult>, String> {
    if filter_service::get_cached_filter_data(is_poe2).is_none() {
        filter_service::load_filter_data(is_poe2).await?;
    }
    Ok(filter_service::search_filter_entries(&query, is_poe2, 20))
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
        let query = format!("Has Room: {}", room);
        let matches = filter_service::search_filter_entries(&query, is_poe2, 1);
        if let Some(first) = matches.into_iter().next() {
            // Verify it's an exact match (the search is fuzzy, so check the text matches)
            if first.text.eq_ignore_ascii_case(&query) {
                results.push(first);
            }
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
        // Detect AGORA_ prefixed title changes for purchase/auth feedback
        if let Some(status) = title.strip_prefix("AGORA_PURCHASE_") {
            let _ = app_handle_title.emit("purchase-result", status.to_string());
        } else if let Some(status) = title.strip_prefix("AGORA_AUTH_") {
            let _ = app_handle_title.emit("trade-auth-status", status.to_string());
        } else if let Some(diag) = title.strip_prefix("AGORA_DIAG_") {
            let _ = app_handle_title.emit("trade-diag", diag.to_string());
        }
    })
    .on_page_load(move |_webview, payload| {
        if matches!(payload.event(), tauri::webview::PageLoadEvent::Finished) {
            let _ = app_handle_load.emit("trade-page-loaded", payload.url().to_string());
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

        function checkAuth() {
            attempts++;

            // If we're on a login page, not authenticated
            if (window.location.pathname.includes('/login')) {
                document.title = 'AGORA_AUTH_FALSE';
                setTimeout(function() { document.title = origTitle; }, 150);
                return;
            }

            // Logged in: account-related elements are present (verified selectors)
            var accountEl = document.querySelector('.shopCurrentCoinValue.account, ul.nav.nav-tabs.account');
            if (accountEl) {
                document.title = 'AGORA_AUTH_TRUE';
                setTimeout(function() { document.title = origTitle; }, 150);
                return;
            }

            // Not logged in: login link is present
            var loginLink = document.querySelector('a[href*="/login"]');
            if (loginLink) {
                document.title = 'AGORA_AUTH_FALSE';
                setTimeout(function() { document.title = origTitle; }, 150);
                return;
            }

            // Page may still be loading, retry
            if (attempts < maxAttempts) {
                setTimeout(checkAuth, 500);
            } else {
                // Default to false if we can't determine
                document.title = 'AGORA_AUTH_FALSE';
                setTimeout(function() { document.title = origTitle; }, 150);
            }
        }

        checkAuth();
    })();
    "#.to_string()
}

/// Build JavaScript for diagnosing the trade webview DOM state.
/// Reports: current URL, page readiness, listing row count, first 5 listing IDs,
/// and whether key containers (div.results, div.resultset) exist.
/// Results are sent via sequential document.title changes with AGORA_DIAG_ prefix.
fn build_diagnostic_js() -> String {
    r#"
    (function() {
        var origTitle = document.title;
        var msgs = [];

        // 1. Current URL
        msgs.push('URL:' + window.location.href);

        // 2. Page state
        msgs.push('READY:' + document.readyState);

        // 3. Key containers
        var hasResults = !!document.querySelector('div.results');
        var hasResultset = !!document.querySelector('div.resultset');
        msgs.push('CONTAINERS:results=' + hasResults + ',resultset=' + hasResultset);

        // 4. Listing rows
        var rows = document.querySelectorAll('div.row[data-id]');
        msgs.push('ROWS:' + rows.length);

        // 5. First 10 listing IDs
        var ids = [];
        for (var i = 0; i < Math.min(rows.length, 10); i++) {
            ids.push(rows[i].getAttribute('data-id'));
        }
        if (ids.length > 0) {
            msgs.push('IDS:' + ids.join(','));
        }

        // 6. Check for buttons in first row
        if (rows.length > 0) {
            var firstRow = rows[0];
            var btns = firstRow.querySelectorAll('button');
            var btnInfo = [];
            for (var j = 0; j < btns.length; j++) {
                var cls = btns[j].className || 'no-class';
                var txt = (btns[j].textContent || '').trim().substring(0, 30);
                btnInfo.push(cls + '|' + txt);
            }
            msgs.push('BTNS:' + btnInfo.join(';'));
        }

        msgs.push('DONE');

        // Send messages sequentially via title changes
        var idx = 0;
        function sendNext() {
            if (idx < msgs.length) {
                document.title = 'AGORA_DIAG_' + msgs[idx];
                idx++;
                setTimeout(sendNext, 100);
            } else {
                document.title = origTitle;
            }
        }
        sendNext();
    })();
    "#.to_string()
}

/// Tauri command: Run DOM diagnostics on the trade webview without navigating.
/// Injects diagnostic JS into the current state of the webview.
/// Results emitted via 'trade-diag' events.
#[tauri::command]
async fn diagnose_trade_dom(app: tauri::AppHandle) -> Result<(), String> {
    let webview = app.get_webview("trade-browser")
        .ok_or("Trade webview not found. Run a search first.")?;
    let js = build_diagnostic_js();
    webview.eval(&js).map_err(|e| format!("Failed to inject diagnostic JS: {}", e))?;
    Ok(())
}

/// Build JavaScript for finding a listing and clicking "Travel to Hideout" on the PoE trade site.
/// Uses verified DOM selectors from diagnostic inspection:
///   - Listing row: div.row[data-id="LISTING_ID"]
///   - Travel button: button.direct-btn (text: "Travel to Hideout")
fn build_purchase_js(listing_id: &str, _is_poe2: bool) -> String {
    format!(r#"
    (function() {{
        var origTitle = document.title;
        var LISTING_ID = {};
        var MAX_ATTEMPTS = 20;
        var POLL_INTERVAL = 500;
        var attempts = 0;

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
                    btn.click();
                    document.title = 'AGORA_PURCHASE_SUCCESS';
                    setTimeout(function() {{ document.title = origTitle; }}, 150);
                    return;
                }} else {{
                    if (attempts >= MAX_ATTEMPTS) {{
                        document.title = 'AGORA_PURCHASE_ERROR:Button not found in listing row';
                        setTimeout(function() {{ document.title = origTitle; }}, 150);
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
                document.title = 'AGORA_PURCHASE_ERROR:' + diag;
                setTimeout(function() {{ document.title = origTitle; }}, 150);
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
    let created = ensure_trade_webview(&app, home_url, offscreen_pos, offscreen_size)?;
    let delay_ms = if created { 3000 } else { 300 };

    // Wait for page to load before injecting auth check JS (the JS also retries)
    let app_clone = app.clone();
    let is_poe2_clone = is_poe2;
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(tokio::time::Duration::from_millis(delay_ms)).await;
        if let Some(webview) = app_clone.get_webview("trade-browser") {
            let js = build_auth_check_js(is_poe2_clone);
            let _ = webview.eval(&js);
        }
    });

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

/// Tauri command: Initiate a purchase by navigating to the trade URL and clicking
/// the "Travel to Hideout" button for a specific listing.
/// Makes a targeted search filtered by seller account to ensure the listing is on the page.
/// Result is emitted via the 'purchase-result' event (SUCCESS, ERROR:reason, or TIMEOUT).
#[tauri::command]
async fn initiate_purchase(
    app: tauri::AppHandle,
    trade_url: String,
    listing_id: String,
    is_poe2: bool,
    seller_account: String,
    league: String,
) -> Result<(), String> {
    // Make a targeted search reusing the last search's filters + seller account
    let _ = app.emit("trade-diag", format!("PURCHASE_PARAMS:seller={},league={},poe2={}", seller_account, league, is_poe2));

    let purchase_url = match services::trade_api::search_for_purchase(
        &seller_account,
        &league,
        is_poe2,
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

    // Wait for SPA to render results, then inject purchase JS
    let app_clone = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(tokio::time::Duration::from_millis(3000)).await;
        if let Some(webview) = app_clone.get_webview("trade-browser") {
            let js = build_purchase_js(&listing_id, is_poe2);
            let _ = webview.eval(&js);
        }
    });

    Ok(())
}

/// Tauri command: Get current rate limit status
#[tauri::command]
async fn get_rate_limit_status() -> rate_limit_service::RateLimitStatus {
    rate_limit_service::get_status().await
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

/// Tauri command: Get the default league (respects saved preference or first in list)
#[tauri::command]
fn get_default_league(is_poe2: bool) -> String {
    league_service::get_default_league(is_poe2)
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
    config_service::set_mod_tier(&stat_id, &mod_text, tier_enum, is_poe1_map)
}

/// Tauri command: Get all configured mod tiers for a game version
#[tauri::command]
fn get_all_mod_tiers(is_poe1_map: bool) -> Vec<config_service::TieredModConfig> {
    config_service::get_all_mod_tiers(is_poe1_map)
}

/// Tauri command: Get all area mods matched against filter database with tier info
#[tauri::command]
fn get_area_mods(is_poe2: bool) -> Vec<area_mod_service::AreaModEntry> {
    area_mod_service::get_area_mods(is_poe2)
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

/// Tauri command: Get the current background opacity setting (0-100)
#[tauri::command]
fn get_background_opacity() -> f64 {
    config_service::get_background_opacity()
}

/// Tauri command: Set the background opacity (0-100)
/// CSS-based - no Win32 API, frontend applies via CSS variables
#[tauri::command]
fn set_background_opacity(opacity: f64) -> Result<(), String> {
    config_service::set_background_opacity(opacity)
}

/// Tauri command: Get the current text opacity setting (0-100)
#[tauri::command]
fn get_text_opacity() -> f64 {
    config_service::get_text_opacity()
}

/// Tauri command: Set the text opacity (0-100)
/// CSS-based - no Win32 API, frontend applies via CSS variables
#[tauri::command]
fn set_text_opacity(opacity: f64) -> Result<(), String> {
    config_service::set_text_opacity(opacity)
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
fn get_descriptive_affix_labels() -> bool {
    config_service::get_descriptive_affix_labels()
}

#[tauri::command]
fn set_descriptive_affix_labels(enabled: bool) -> Result<(), String> {
    config_service::set_descriptive_affix_labels(enabled)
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

/// Tauri command: Get the saved window position
/// Returns (x, y) or (null, null) if not previously saved
#[tauri::command]
fn get_window_position() -> (Option<i32>, Option<i32>) {
    config_service::get_window_position()
}

/// Tauri command: Save the current window position
#[tauri::command]
fn save_window_position(window: Window) -> Result<(), String> {
    let position = window.outer_position().map_err(|e| e.to_string())?;
    config_service::set_window_position(position.x, position.y)
}

/// Tauri command: Get the saved window size
/// Returns (width, height) or (null, null) if not previously saved
#[tauri::command]
fn get_window_size() -> (Option<u32>, Option<u32>) {
    config_service::get_window_size()
}

/// Tauri command: Save the current window size
#[tauri::command]
fn save_window_size(window: Window) -> Result<(), String> {
    let size = window.outer_size().map_err(|e| e.to_string())?;
    config_service::set_window_size(size.width, size.height)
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

/// Tauri command: Get the trade tag for a currency item by display name
#[tauri::command]
fn get_currency_trade_tag(item_name: String, is_poe2: bool) -> Option<String> {
    currency_service::find_trade_tag(&item_name, is_poe2)
}

/// Tauri command: Get all currency entries for a game version (for dropdowns, converter)
#[tauri::command]
fn get_currency_entries(is_poe2: bool) -> Vec<currency_service::CurrencyEntry> {
    currency_service::get_all_currency_entries(is_poe2)
}

/// Tauri command: Detect which PoE game is currently running/focused
#[tauri::command]
fn detect_active_game() -> Option<u8> {
    let game_state = detect_games();
    game_state.get_active_game()
}

/// Tauri command: Fetch currency pricing from poe.ninja / Poe2Scout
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
) -> Result<ninja_pricing_service::CurrencyHistoryResponse, String> {
    ninja_pricing_service::fetch_currency_history(&league, &api_type, &details_id).await
}

/// Tauri command: Load persisted hourly price history for a league/game.
/// Returns a map of currency name -> array of price points.
/// Trims entries older than 14 days before returning.
#[tauri::command]
fn load_hourly_price_history(
    league: String,
    is_poe2: bool,
) -> HashMap<String, Vec<price_history_service::HourlyPricePoint>> {
    price_history_service::load_price_history(&league, is_poe2)
}

/// Tauri command: Save hourly price history for a league/game to disk.
/// Called after each captureHourlySnapshot in the frontend.
#[tauri::command]
fn save_hourly_price_history(
    league: String,
    is_poe2: bool,
    data: HashMap<String, Vec<price_history_service::HourlyPricePoint>>,
) -> Result<(), String> {
    price_history_service::save_price_history(&league, is_poe2, data)
}

// =============================================================================
// Popup Window Management Commands
// =============================================================================

/// Tauri command: Show the item popup window at specified position
/// Creates or reuses the hover-popup window and displays item data
#[tauri::command]
async fn show_popup(
    app: tauri::AppHandle,
    item_json: String,
    x: i32,
    y: i32,
    is_pinned: bool,
    label: Option<String>,  // Optional label - if not provided, uses default logic
) -> Result<String, String> {
    use tauri::WebviewWindowBuilder;
    use tauri::WebviewUrl;

    // Use provided label, or generate one based on pinned state
    let popup_label = label.unwrap_or_else(|| {
        if is_pinned {
            format!("pinned-popup-{}", uuid::Uuid::new_v4())
        } else {
            "hover-popup".to_string()
        }
    });

    // Get or create the popup window
    let window = if let Some(w) = app.get_webview_window(&popup_label) {
        w
    } else {
        // Build new popup window
        let builder = WebviewWindowBuilder::new(
            &app,
            &popup_label,
            WebviewUrl::App("popup.html".into())
        )
        .title("")
        .inner_size(400.0, 500.0)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .visible(false)
        .resizable(false)
        .focused(false);

        builder.build().map_err(|e| format!("Failed to create popup window: {}", e))?
    };

    // Position the window
    window.set_position(tauri::Position::Physical(
        tauri::PhysicalPosition::new(x, y)
    )).map_err(|e| format!("Failed to set popup position: {}", e))?;

    // Show the window
    window.show().map_err(|e| format!("Failed to show popup: {}", e))?;

    // On Windows, ensure popup is on top and doesn't steal focus
    #[cfg(windows)]
    {
        if let Ok(hwnd) = window.hwnd() {
            use windows::Win32::UI::WindowsAndMessaging::{SetWindowPos, HWND_TOPMOST, SWP_NOMOVE, SWP_NOSIZE, SWP_NOACTIVATE, SWP_SHOWWINDOW};
            use windows::Win32::Foundation::HWND;
            unsafe {
                // Bring to topmost without activating
                let _ = SetWindowPos(
                    HWND(hwnd.0 as *mut _),
                    HWND_TOPMOST,
                    0, 0, 0, 0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW
                );
            }
        }
    }

    // Evaluate JavaScript to populate and show the popup content
    let js = format!(
        "showPopup({}, {});",
        item_json,  // Already JSON, pass directly
        is_pinned
    );
    window.eval(&js).map_err(|e| format!("Failed to eval showPopup: {}", e))?;

    Ok(popup_label)
}

/// Tauri command: Hide the popup window (for hover mode)
/// Since pinning is now handled by the frontend (creating a new pinned window),
/// this command always hides the hover popup window.
#[tauri::command]
async fn hide_popup(app: tauri::AppHandle, label: String) -> Result<(), String> {
    if let Some(window) = app.get_webview_window(&label) {
        // Reset JavaScript state and hide the window
        let _ = window.eval("isPinned = false; document.getElementById('item-popup').classList.remove('visible');");
        // Actually hide the window
        window.hide().map_err(|e| format!("Failed to hide popup: {}", e))?;
    }
    Ok(())
}

/// Tauri command: Pin the hover popup in place (triggers JS to create new pinned window)
/// NOTE: This is the OLD approach - kept for backward compatibility with popup.html's pin button
#[tauri::command]
async fn pin_popup(app: tauri::AppHandle) -> Result<(), String> {
    // Get the hover-popup window
    if let Some(window) = app.get_webview_window("hover-popup") {
        // Call pinPopup() in the window - this will call create_pinned_popup with item data
        window.eval("pinPopup();").map_err(|e| format!("Failed to eval pinPopup: {}", e))?;
        Ok(())
    } else {
        Err("No hover popup to pin".to_string())
    }
}

/// Tauri command: Pin the popup in place by converting it to pinned mode (no new window)
/// This just updates the UI to show pinned state - the window stays where it is
#[tauri::command]
async fn pin_popup_in_place(app: tauri::AppHandle, label: String) -> Result<(), String> {
    if let Some(window) = app.get_webview_window(&label) {
        // First check if the popup has content (window.currentItem is set)
        // This prevents pinning an empty/uninitialized popup
        // The JS will only call setPinned if currentItem exists
        window.eval(r#"
            if (window.currentItem) {
                window.setPinned(true);
                console.log('[popup] Pinned in place via Rust');
            } else {
                console.error('[popup] Cannot pin - no currentItem set yet');
            }
        "#)
            .map_err(|e| format!("Failed to eval pin_popup_in_place: {}", e))?;
        Ok(())
    } else {
        Err(format!("No popup window with label: {}", label))
    }
}

/// Tauri command: Create a new pinned popup window (called from popup.html when pinning)
#[tauri::command]
async fn create_pinned_popup(app: tauri::AppHandle, item_json: String, x: i32, y: i32) -> Result<String, String> {
    use tauri::WebviewWindowBuilder;
    use tauri::WebviewUrl;

    // Generate unique label for this pinned popup
    let popup_label = format!("pinned-popup-{}", uuid::Uuid::new_v4());

    // Create a new window for the pinned popup
    let window = WebviewWindowBuilder::new(
        &app,
        &popup_label,
        WebviewUrl::App("popup.html".into())
    )
        .title("")
        .inner_size(400.0, 500.0)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .visible(false)
        .resizable(false)
        .focused(false)
        .build()
        .map_err(|e| format!("Failed to create pinned popup window: {}", e))?;

    // Position the window at the same location as the hover popup was
    window.set_position(tauri::Position::Physical(
        tauri::PhysicalPosition::new(x, y)
    )).map_err(|e| format!("Failed to set pinned popup position: {}", e))?;

    // Show the window
    window.show().map_err(|e| format!("Failed to show pinned popup: {}", e))?;

    // On Windows, ensure popup is on top and doesn't steal focus
    #[cfg(windows)]
    {
        if let Ok(hwnd) = window.hwnd() {
            use windows::Win32::UI::WindowsAndMessaging::{SetWindowPos, HWND_TOPMOST, SWP_NOMOVE, SWP_NOSIZE, SWP_NOACTIVATE, SWP_SHOWWINDOW};
            use windows::Win32::Foundation::HWND;
            unsafe {
                let _ = SetWindowPos(
                    HWND(hwnd.0 as *mut _),
                    HWND_TOPMOST,
                    0, 0, 0, 0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW
                );
            }
        }
    }

    // Show the popup content in pinned mode (true = pinned)
    let js = format!(
        "showPopup({}, true);",
        item_json
    );
    window.eval(&js).map_err(|e| format!("Failed to eval showPopup in pinned window: {}", e))?;

    Ok(popup_label)
}

/// Tauri command: Move the popup window to a new position (for dragging)
#[tauri::command]
async fn move_popup(app: tauri::AppHandle, label: String, x: i32, y: i32) -> Result<(), String> {
    if let Some(window) = app.get_webview_window(&label) {
        window.set_position(tauri::Position::Physical(
            tauri::PhysicalPosition::new(x, y)
        )).map_err(|e| format!("Failed to move popup: {}", e))?;
    }
    Ok(())
}

/// Tauri command: Close a popup window (for pinned popups)
#[tauri::command]
async fn close_popup(app: tauri::AppHandle, label: String) -> Result<(), String> {
    if let Some(window) = app.get_webview_window(&label) {
        window.close().map_err(|e| format!("Failed to close popup: {}", e))?;
    }
    Ok(())
}

// =============================================================================
// End Popup Window Management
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

        // This callback runs on the MAIN thread. Anything that sleeps (the
        // Ctrl+Alt+C copy sequence, chat commands) is handed to a worker thread so
        // the UI/event loop isn't frozen; window show/hide and hotkey
        // (un)registration are marshalled back via run_on_main_thread by the helpers.
        if let Some(fonction) = matched_fonction {
            match fonction.as_str() {
                "run" | "mapcheck" => {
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
                    let hotkey: &'static str = if fonction == "run" { "run" } else { "mapcheck" };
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
                "close" => {
                    // Hide via the shared path; it defers the close-hotkey
                    // unregistration to run_on_main_thread (never inside this callback).
                    hide_main_window(&app_handle);
                }
                _ => {
                    eprintln!("Unknown hotkey fonction in event handler: {}", fonction);
                }
            }
        }
    }));

    Ok(())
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

/// Handle item lookup hotkey (CTRL+D or CTRL+X)
fn handle_item_lookup(app: tauri::AppHandle, hotkey: &'static str) {
    let hotkey_vk = match hotkey {
        "run" => 0x44,      // D key
        "mapcheck" => 0x58, // X key
        _ => 0,
    };

    // If Agora window is visible (e.g., user clicked on it, giving it focus),
    // hide it first so PoE regains focus for the copy command.
    // Runs on a worker thread (see spawn_copy_worker): hide() is dispatched to the
    // event loop, and the sleep gives it time to apply before we check focus.
    if is_main_window_visible(&app) {
        hide_main_window(&app);
        thread::sleep(Duration::from_millis(50));
    }

    let (game_version, copied) = match copy_item_from_game(hotkey_vk) {
        Some(r) => (r.game_version, r.copied),
        None => return,
    };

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
    // Stat tier service for stash analyzer piggybacks on mod_tier_service
    match stat_tier_service::init(is_poe2) {
        Ok(count) => println!("[Startup] Loaded {} {} stat tier patterns", count, label),
        Err(e) => println!("[Startup] {} stat tier data not available: {}", label, e),
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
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
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState {
            mouse_tracker: Mutex::new(None),
        })
        .setup(|app| {
            // Initialize rate limiter with app handle for event emission
            rate_limit_service::init(app.handle().clone());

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
                // (is_game_running, needs_regen)
                let game_state = |path: &Option<String>, is_poe2: bool| -> (bool, bool) {
                    match path {
                        Some(p) => {
                            let running = game_data_service::is_game_running(is_poe2, p);
                            let needs = !running && !game_data_service::is_data_up_to_date(is_poe2, p);
                            (running, needs)
                        }
                        None => (false, false),
                    }
                };
                let (poe2_running, poe2_regen) = game_state(&config.poe2_install_path, true);
                let (poe1_running, poe1_regen) = game_state(&config.poe1_install_path, false);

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
                // (those loaders cache the first load and cannot be refreshed in place)
                // or whose filters aren't cached yet (the stat tier bridge needs them)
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

                // Initialize tier validation service (truncate old log, reset counters)
                tier_validation_service::truncate_if_large();
                tier_validation_service::reset_summary();

                // ===== Phase 2: network refreshes (each step time-boxed) =====
                emit_splash_status(&app_handle, "Updating trade filters...");
                let (poe2_filters, poe1_filters) = tokio::join!(
                    startup_step("PoE2 filters", filter_service::refresh_filter_data(true)),
                    startup_step("PoE1 filters", filter_service::refresh_filter_data(false)),
                );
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

                // ===== Phase 3: game data regeneration (Agora.Json.exe, has its own timeout) =====
                let mut any_game_updated = false;
                if let Some(ref poe2_path) = config.poe2_install_path {
                    if poe2_running {
                        results.poe2_game_skipped = true;
                        println!("[Startup] PoE2 game data skipped (game running)");
                    } else if poe2_regen {
                        emit_splash_status(&app_handle, "Updating PoE2 game data...");
                        match game_data_service::update_game_data_async(true, poe2_path.clone()).await {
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
                        match game_data_service::update_game_data_async(false, poe1_path.clone()).await {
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
                let load_area = |is_poe2: bool, already: bool| async move {
                    if !already {
                        let _ = startup_step("area mods", async {
                            area_mod_service::load_map_mod_data(is_poe2).await;
                            Ok(())
                        }).await;
                    }
                };
                tokio::join!(
                    load_area(true, area_mods_loaded[1]),
                    load_area(false, area_mods_loaded[0]),
                );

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

                // Small delay to let the toast window initialize its JS
                tokio::time::sleep(tokio::time::Duration::from_millis(500)).await;

                // Send startup notification via toast window (system-level popup at screen corner)
                // Main window stays hidden until user triggers a hotkey
                let notification = results.build_notification();
                emit_startup_notification(&app_handle, notification);

                // Spawn background pricing refresh task (every 60 minutes, matching poe.ninja update cycle)
                // Fetches immediately on startup (T=0) then every 60 minutes after.
                // Captures hourly snapshots directly in the backend so persistence
                // doesn't depend on the frontend WebView processing events.
                let pricing_app_handle = app_handle.clone();
                tokio::spawn(async move {
                    loop {
                        // Fetch pricing for each game version and capture snapshots
                        for is_poe2 in [true, false] {
                            let league = config_service::get_selected_league(is_poe2)
                                .unwrap_or_else(|| league_service::get_default_league(is_poe2));

                            if league.is_empty() {
                                continue;
                            }

                            ninja_pricing_service::clear_pricing_cache(&league, is_poe2).await;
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

                        // Sleep after fetching so the first snapshot is captured at startup
                        tokio::time::sleep(tokio::time::Duration::from_secs(3600)).await;
                    }
                });
            });

            // Set up system tray
            if let Err(e) = setup_tray(app) {
                eprintln!("Failed to setup tray: {}", e);
            }

            // Get the main window
            if let Some(window) = app.get_webview_window("main") {
                // Restore saved window size first (if any), so the position check
                // below uses the real window rectangle.
                // Note: outer_size() returns PhysicalSize, so we restore with Physical too
                let (saved_w, saved_h) = config_service::get_window_size();
                if let (Some(w), Some(h)) = (saved_w, saved_h) {
                    let _ = window.set_size(tauri::Size::Physical(
                        tauri::PhysicalSize::new(w, h)
                    ));
                    println!("Restored window size: ({}x{})", w, h);
                }

                // Restore saved window position (if any) — only if it is still on a
                // connected monitor (monitors unplugged / layout changed since last run
                // used to restore the overlay off-screen, invisible).
                // Note: outer_position() returns PhysicalPosition, so we restore with Physical too
                let (saved_x, saved_y) = config_service::get_window_position();
                if let (Some(x), Some(y)) = (saved_x, saved_y) {
                    let (win_w, win_h) = match (saved_w, saved_h) {
                        (Some(w), Some(h)) => (w, h),
                        _ => window
                            .outer_size()
                            .map(|s| (s.width, s.height))
                            .unwrap_or((800, 600)),
                    };
                    let work_areas: Vec<ScreenRect> = window
                        .available_monitors()
                        .unwrap_or_default()
                        .iter()
                        .map(|m| {
                            let wa = m.work_area();
                            ScreenRect::new(wa.position.x, wa.position.y, wa.size.width, wa.size.height)
                        })
                        .collect();
                    let saved_rect = ScreenRect::new(x, y, win_w, win_h);

                    if work_areas.is_empty() || is_rect_visible_on_any(&saved_rect, &work_areas) {
                        let _ = window.set_position(tauri::Position::Physical(
                            tauri::PhysicalPosition::new(x, y)
                        ));
                        println!("Restored window position: ({}, {})", x, y);
                    } else {
                        println!(
                            "Saved window position ({}, {}) is off-screen for the current monitors — centering on primary",
                            x, y
                        );
                        let primary = window.primary_monitor().ok().flatten().map(|m| {
                            let wa = m.work_area();
                            ScreenRect::new(wa.position.x, wa.position.y, wa.size.width, wa.size.height)
                        });
                        match primary {
                            Some(area) => {
                                let (cx, cy) = centered_position(&area, win_w, win_h);
                                let _ = window.set_position(tauri::Position::Physical(
                                    tauri::PhysicalPosition::new(cx, cy)
                                ));
                            }
                            None => {
                                let _ = window.center();
                            }
                        }
                    }
                }

                #[cfg(windows)]
                {
                    // Set up window for overlay mode with click-through enabled by default
                    if let Ok(hwnd) = window.hwnd() {
                        let hwnd_value = hwnd.0 as isize;
                        let _ = win32::setup_overlay_window(hwnd_value);

                        // Start mouse tracking
                        let mut tracker = MouseTracker::new(hwnd_value);
                        tracker.start(app.handle().clone());
                        let state = app.state::<AppState>();
                        let mut guard = state.mouse_tracker.lock().unwrap();
                        *guard = Some(tracker);
                        drop(guard);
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
            greet,
            set_click_through,
            show_without_focus,
            hide_window,
            get_click_through_state,
            parse_item,
            load_filters,
            search_trade,
            fetch_results,
            check_mod_searchability,
            search_filters,
            resolve_temple_rooms,
            search_bases,
            show_trade_webview,
            hide_trade_webview,
            resize_trade_webview,
            check_trade_auth,
            navigate_trade_login,
            initiate_purchase,
            diagnose_trade_dom,
            get_rate_limit_status,
            get_leagues,
            get_selected_league,
            set_selected_league,
            get_default_league,
            get_mod_tier,
            set_mod_tier,
            get_all_mod_tiers,
            get_area_mods,
            get_hotkeys,
            set_hotkey,
            apply_hotkeys,
            suspend_hotkeys,
            get_background_opacity,
            set_background_opacity,
            get_text_opacity,
            set_text_opacity,
            get_auto_close_on_blur,
            set_auto_close_on_blur,
            get_descriptive_affix_labels,
            set_descriptive_affix_labels,
            get_window_position,
            save_window_position,
            get_window_size,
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
            get_currency_trade_tag,
            get_currency_entries,
            detect_active_game,
            get_last_game_is_poe2,
            set_last_game_is_poe2,
            get_currency_history_timeframe,
            set_currency_history_timeframe,
            fetch_currency_pricing,
            fetch_currency_history,
            convert_currency,
            load_hourly_price_history,
            save_hourly_price_history,
            show_popup,
            hide_popup,
            pin_popup,
            pin_popup_in_place,
            create_pinned_popup,
            move_popup,
            close_popup,
            show_desktop_toast,
            get_tier_validation_summary,
            fetch_stash_tabs,
            fetch_stash_tab_items,
            get_stash_cached_items,
            get_stash_scan_status,
            clear_stash_cache,
            load_stash_cache,
            save_stash_preferences,
            get_stash_preferences,
            set_poe_session,
            get_poe_session,
            clear_poe_session,
            scan_poe2_listings,
            cancel_poe2_listings_scan,
            get_cached_poe2_listings,
            get_poe2_scan_progress,
            fetch_poe2_sold_history,
            get_cached_poe2_sold_history
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod lib_tests {
    use super::*;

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
