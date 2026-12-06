// Mouse position tracker for click-through toggling
//
// CRITICAL: Browser mouse events (mouseenter/mouseleave) DO NOT WORK when
// WS_EX_TRANSPARENT is enabled because mouse events pass through the window.
// This module polls the mouse position directly via Win32 API to detect
// when the cursor enters/leaves the window bounds.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

#[cfg(windows)]
use windows::Win32::Foundation::{HWND, POINT, RECT};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetForegroundWindow, GetWindowLongPtrW, GetWindowRect,
    GetWindowThreadProcessId, IsWindowVisible, SetWindowLongPtrW,
    GWL_EXSTYLE, WS_EX_LAYERED, WS_EX_TRANSPARENT,
};
#[cfg(windows)]
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON};

/// While true, a mouse button pressed with the cursor outside the window emits
/// `clicked-outside` to the main window ("Solid until you click elsewhere":
/// set by the page through `watch_outside_clicks` only while it holds Agora
/// solid, so ordinary clicks in the game send nothing while Agora is hidden).
///
/// It is also emitted for every new press outside while Agora is VISIBLE and
/// another app is in front ("Hide When You Click the Game"): a price check
/// shows Agora without the focus, so it never got a blur to hide on and stayed
/// over the game after a click there (user report, Dec 5 2026). The page
/// decides (setting, pin, guide). Not when one of Agora's own windows is in
/// front (the blur covers it, and a dialog of Agora's sits outside its rect),
/// nor for a press on the quick map check's popup.
pub static WATCH_OUTSIDE_CLICKS: AtomicBool = AtomicBool::new(false);

/// Mouse tracker that polls cursor position and toggles click-through
pub struct MouseTracker {
    hwnd: isize,
    is_click_through: Arc<AtomicBool>,
    shutdown: Arc<AtomicBool>,
}

impl MouseTracker {
    /// Create a new mouse tracker for the given window handle
    pub fn new(hwnd: isize) -> Self {
        Self {
            hwnd,
            is_click_through: Arc::new(AtomicBool::new(true)),
            shutdown: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Start the mouse tracking loop
    /// This spawns a background thread that polls every ~16ms
    pub fn start(&mut self, app: AppHandle) {
        let hwnd = self.hwnd;
        let is_click_through = Arc::clone(&self.is_click_through);
        let shutdown = Arc::clone(&self.shutdown);

        thread::spawn(move || {
            let mut was_inside = false;
            let mut was_button_down = false;

            while !shutdown.load(Ordering::SeqCst) {
                let is_inside = Self::is_cursor_in_window(hwnd);

                // A new press (any button) outside the window = "clicked elsewhere".
                // Tracked on every poll, so a button already held when watching
                // starts doesn't count.
                let button_down = Self::any_mouse_button_down();
                if button_down && !was_button_down && !is_inside
                    && (WATCH_OUTSIDE_CLICKS.load(Ordering::SeqCst)
                        || Self::pressed_beside_visible_agora(&app, hwnd))
                {
                    let _ = app.emit_to("main", "clicked-outside", ());
                }
                was_button_down = button_down;

                if is_inside != was_inside {
                    was_inside = is_inside;

                    // Toggle click-through based on cursor position
                    // Inside window -> disable click-through (interactive)
                    // Outside window -> enable click-through (passthrough)
                    let click_through_enabled = !is_inside;

                    if click_through_enabled {
                        Self::enable_click_through(hwnd);
                    } else {
                        Self::disable_click_through(hwnd);
                    }

                    is_click_through.store(click_through_enabled, Ordering::SeqCst);

                    // Emit event to frontend
                    let _ = app.emit("click-through-changed", click_through_enabled);
                }

                // Sleep for ~16ms (~60fps polling)
                thread::sleep(Duration::from_millis(16));
            }
        });
    }

    /// Stop the mouse tracking loop
    pub fn stop(&mut self) {
        self.shutdown.store(true, Ordering::SeqCst);
    }

    /// Get current click-through state
    pub fn is_click_through(&self) -> bool {
        self.is_click_through.load(Ordering::SeqCst)
    }

    /// Agora's window is visible, another process's window is in front, and
    /// the cursor isn't over the quick map check's popup
    #[cfg(windows)]
    fn pressed_beside_visible_agora(app: &AppHandle, hwnd: isize) -> bool {
        unsafe {
            if !IsWindowVisible(HWND(hwnd as *mut core::ffi::c_void)).as_bool() {
                return false;
            }
            let front = GetForegroundWindow();
            if !front.0.is_null() {
                let mut pid = 0u32;
                GetWindowThreadProcessId(front, Some(&mut pid));
                if pid == std::process::id() {
                    return false;
                }
            }
        }
        if let Some(popup) = app.get_webview_window("mapcheck") {
            if let Ok(h) = popup.hwnd() {
                let h = h.0 as isize;
                let shown = unsafe { IsWindowVisible(HWND(h as *mut core::ffi::c_void)).as_bool() };
                if shown && Self::is_cursor_in_window(h) {
                    return false;
                }
            }
        }
        true
    }

    #[cfg(not(windows))]
    fn pressed_beside_visible_agora(_app: &AppHandle, _hwnd: isize) -> bool {
        false
    }

    /// Check if cursor is within window bounds
    #[cfg(windows)]
    fn is_cursor_in_window(hwnd: isize) -> bool {
        unsafe {
            let handle = HWND(hwnd as *mut core::ffi::c_void);
            let mut cursor = POINT::default();
            let mut rect = RECT::default();

            if GetCursorPos(&mut cursor).is_ok() && GetWindowRect(handle, &mut rect).is_ok() {
                cursor.x >= rect.left
                    && cursor.x <= rect.right
                    && cursor.y >= rect.top
                    && cursor.y <= rect.bottom
            } else {
                false
            }
        }
    }

    #[cfg(not(windows))]
    fn is_cursor_in_window(_hwnd: isize) -> bool {
        false
    }

    /// Any of the left / right / middle mouse buttons held (physical buttons,
    /// so swapped buttons don't matter here)
    #[cfg(windows)]
    fn any_mouse_button_down() -> bool {
        unsafe {
            [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON]
                .iter()
                .any(|vk| GetAsyncKeyState(vk.0 as i32) < 0)
        }
    }

    #[cfg(not(windows))]
    fn any_mouse_button_down() -> bool {
        false
    }

    /// Enable click-through (WS_EX_TRANSPARENT) - mouse events pass through
    #[cfg(windows)]
    fn enable_click_through(hwnd: isize) {
        unsafe {
            let handle = HWND(hwnd as *mut core::ffi::c_void);
            let style = GetWindowLongPtrW(handle, GWL_EXSTYLE);
            let new_style = style | WS_EX_TRANSPARENT.0 as isize | WS_EX_LAYERED.0 as isize;
            SetWindowLongPtrW(handle, GWL_EXSTYLE, new_style);
        }
    }

    #[cfg(not(windows))]
    fn enable_click_through(_hwnd: isize) {}

    /// Disable click-through (remove WS_EX_TRANSPARENT) - window captures events
    #[cfg(windows)]
    fn disable_click_through(hwnd: isize) {
        unsafe {
            let handle = HWND(hwnd as *mut core::ffi::c_void);
            let style = GetWindowLongPtrW(handle, GWL_EXSTYLE);
            let new_style = (style & !(WS_EX_TRANSPARENT.0 as isize)) | WS_EX_LAYERED.0 as isize;
            SetWindowLongPtrW(handle, GWL_EXSTYLE, new_style);
        }
    }

    #[cfg(not(windows))]
    fn disable_click_through(_hwnd: isize) {}
}

impl Drop for MouseTracker {
    fn drop(&mut self) {
        self.stop();
    }
}
