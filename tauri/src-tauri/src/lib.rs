use std::sync::Mutex;
use std::thread;
use std::time::Duration;
use tauri::{Emitter, Manager, Window};
use tauri_plugin_clipboard_manager::ClipboardExt;
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

mod overlay;
mod parser;
mod services;

use overlay::MouseTracker;
use parser::ItemData;
use services::{detect_games, send_ctrl_alt_c, filter_service, trade_api, league_service, config_service};

// Store the mouse tracker in app state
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
    };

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
/// Also registers ESC hotkey so it can close the window
#[tauri::command]
fn show_without_focus(app: tauri::AppHandle, window: Window) -> Result<(), String> {
    #[cfg(windows)]
    {
        let hwnd = window.hwnd().map_err(|e| e.to_string())?.0 as isize;
        win32::show_without_focus(hwnd)?;
    }

    window.show().map_err(|e| e.to_string())?;

    // Register ESC hotkey when window is shown
    register_esc_hotkey_internal(&app);

    Ok(())
}

/// Tauri command: Hide the window
/// Also unregisters ESC hotkey so game receives it
#[tauri::command]
fn hide_window(app: tauri::AppHandle, window: Window) -> Result<(), String> {
    // Unregister ESC hotkey before hiding so game can use ESC
    unregister_esc_hotkey_internal(&app);

    window.hide().map_err(|e| e.to_string())
}

/// Internal: Register ESC hotkey
fn register_esc_hotkey_internal(app: &tauri::AppHandle) {
    let esc = Shortcut::new(None, Code::Escape);

    // Check if already registered to avoid errors
    if app.global_shortcut().is_registered(esc.clone()) {
        return;
    }

    let app_handle = app.clone();
    let _ = app.global_shortcut().on_shortcut(esc, move |_app, _shortcut, event| {
        if event.state == ShortcutState::Pressed {
            // Hide window first
            if let Some(window) = app_handle.get_webview_window("main") {
                let _ = window.hide();
            }

            // Defer unregistration to avoid deadlock (can't unregister from within handler)
            let app_for_unregister = app_handle.clone();
            tauri::async_runtime::spawn(async move {
                // Small delay to ensure we're out of the handler
                tokio::time::sleep(tokio::time::Duration::from_millis(10)).await;
                let esc = Shortcut::new(None, Code::Escape);
                let _ = app_for_unregister.global_shortcut().unregister(esc);
            });
        }
    });
}

/// Internal: Unregister ESC hotkey (safe to call from outside handler)
fn unregister_esc_hotkey_internal(app: &tauri::AppHandle) {
    let esc = Shortcut::new(None, Code::Escape);
    let _ = app.global_shortcut().unregister(esc);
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

/// Tauri command: Parse clipboard item text
#[tauri::command]
fn parse_item(text: &str, is_poe2: bool) -> Option<ItemData> {
    let item = ItemData::parse(text, is_poe2);
    if item.is_valid() {
        Some(item)
    } else {
        None
    }
}

/// Tauri command: Load filter database (call on startup or when refreshing)
#[tauri::command]
async fn load_filters() -> Result<String, String> {
    let data = filter_service::load_filter_data().await?;
    let (categories, entries) = filter_service::get_filter_stats();
    Ok(format!("Loaded {} categories with {} entries", categories, entries))
}

/// Tauri command: Search trade for an item
/// enabled_mod_indices: Optional list of mod indices to include in search (default: all mods)
#[tauri::command]
async fn search_trade(
    item: ItemData,
    league: String,
    enabled_mod_indices: Option<Vec<usize>>,
) -> Result<String, String> {
    // Ensure filters are loaded
    if filter_service::get_cached_filter_data().is_none() {
        filter_service::load_filter_data().await?;
    }

    // Search trade API with optional mod filtering
    trade_api::search_trade(&item, &league, enabled_mod_indices.as_deref()).await
}

/// Tauri command: Open URL in default browser
#[tauri::command]
async fn open_url(url: String) -> Result<(), String> {
    open::that(&url).map_err(|e| format!("Failed to open URL: {}", e))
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

/// Payload for item-copied event
#[derive(Clone, serde::Serialize)]
struct ItemCopiedPayload {
    clipboard_text: String,
    game_version: u8, // 0 = PoE1, 1 = PoE2
    hotkey: String,
    item: Option<ItemData>, // Parsed item data
}

/// Setup global hotkeys for item lookup
fn setup_hotkeys(app: &tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    // CTRL+D - Item lookup (price check)
    let ctrl_d = Shortcut::new(Some(Modifiers::CONTROL), Code::KeyD);

    // CTRL+X - Map check (waystones/maps only)
    let ctrl_x = Shortcut::new(Some(Modifiers::CONTROL), Code::KeyX);

    // NOTE: ESC is dynamically registered/unregistered based on window visibility.
    // - When window is shown: ESC is registered to close the window
    // - When window is hidden: ESC is unregistered so game receives it
    // See: register_esc_hotkey_internal() and unregister_esc_hotkey_internal()

    // Register CTRL+D handler
    let app_handle = app.handle().clone();
    app.global_shortcut().on_shortcut(ctrl_d, move |_app, _shortcut, event| {
        if event.state == ShortcutState::Pressed {
            handle_item_lookup(app_handle.clone(), "ctrl+d");
        }
    })?;

    // Register CTRL+X handler
    let app_handle = app.handle().clone();
    app.global_shortcut().on_shortcut(ctrl_x, move |_app, _shortcut, event| {
        if event.state == ShortcutState::Pressed {
            handle_item_lookup(app_handle.clone(), "ctrl+x");
        }
    })?;

    Ok(())
}

/// Handle item lookup hotkey (CTRL+D or CTRL+X)
fn handle_item_lookup(app: tauri::AppHandle, hotkey: &'static str) {
    // Check if PoE is focused
    let game_state = detect_games();

    if !game_state.is_any_poe_focused() {
        // PoE is not focused, don't intercept the hotkey
        // (Let it pass through to whatever app is focused)
        return;
    }

    let game_version = game_state.get_active_game().unwrap_or(1); // Default to PoE2

    // Send CTRL+ALT+C to copy item details to clipboard
    // (CTRL+ALT+C gives extended item info in PoE)
    send_ctrl_alt_c();

    // Wait a bit for clipboard to populate
    thread::sleep(Duration::from_millis(50));

    // Spawn async task to read clipboard and emit event
    let app_clone = app.clone();
    let hotkey_owned = hotkey.to_string();

    tauri::async_runtime::spawn(async move {
        // Read clipboard using the plugin
        match app_clone.clipboard().read_text() {
            Ok(text) => {
                // Parse the item from clipboard
                let is_poe2 = game_version == 1;
                let item = ItemData::parse(&text, is_poe2);
                let parsed_item = if item.is_valid() { Some(item) } else { None };

                // Emit event to frontend with clipboard content and parsed item
                let payload = ItemCopiedPayload {
                    clipboard_text: text,
                    game_version,
                    hotkey: hotkey_owned,
                    item: parsed_item,
                };
                let _ = app_clone.emit("item-copied", payload);
            }
            Err(e) => {
                eprintln!("Failed to read clipboard: {}", e);
            }
        }
    });
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_clipboard_manager::init())
        .manage(AppState {
            mouse_tracker: Mutex::new(None),
        })
        .setup(|app| {
            // Get the main window
            if let Some(window) = app.get_webview_window("main") {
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

                // Show the window
                let _ = window.show();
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
            open_url,
            get_leagues,
            get_selected_league,
            set_selected_league,
            get_default_league
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
