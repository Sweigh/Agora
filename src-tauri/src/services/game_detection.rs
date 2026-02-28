// Game detection service for Path of Exile
// Uses EnumWindows to find PoE1 and PoE2 windows by class name and title

#[cfg(windows)]
use std::ffi::OsString;
#[cfg(windows)]
use std::os::windows::ffi::OsStringExt;
#[cfg(windows)]
use windows::Win32::Foundation::{BOOL, HWND, LPARAM};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetForegroundWindow, GetWindowTextW,
};

const POE_CLASS: &str = "POEWindowClass";
const POE2_TITLE_PREFIX: &str = "Path of Exile 2";
const POE1_TITLE_PREFIX: &str = "Path of Exile";

/// Game detection state
#[derive(Debug, Clone, Default)]
pub struct GameState {
    pub poe1_hwnd: Option<isize>,
    pub poe2_hwnd: Option<isize>,
    pub is_poe1_focused: bool,
    pub is_poe2_focused: bool,
}

impl GameState {
    /// Check if any PoE game is running
    #[allow(dead_code)]
    pub fn is_any_poe_running(&self) -> bool {
        self.poe1_hwnd.is_some() || self.poe2_hwnd.is_some()
    }

    /// Check if any PoE game is focused
    pub fn is_any_poe_focused(&self) -> bool {
        self.is_poe1_focused || self.is_poe2_focused
    }

    /// Get the active game version (0 = PoE1, 1 = PoE2, None if neither focused)
    pub fn get_active_game(&self) -> Option<u8> {
        if self.is_poe2_focused {
            Some(1)
        } else if self.is_poe1_focused {
            Some(0)
        } else if self.poe2_hwnd.is_some() {
            Some(1) // Default to PoE2 if running but not focused
        } else if self.poe1_hwnd.is_some() {
            Some(0) // Default to PoE1 if running but not focused
        } else {
            None
        }
    }

    /// Get the focused game's window handle
    #[allow(dead_code)]
    pub fn get_focused_hwnd(&self) -> Option<isize> {
        if self.is_poe2_focused {
            self.poe2_hwnd
        } else if self.is_poe1_focused {
            self.poe1_hwnd
        } else {
            None
        }
    }
}

/// Detect running PoE games by enumerating windows
#[cfg(windows)]
pub fn detect_games() -> GameState {
    let mut state = GameState::default();
    let foreground = unsafe { GetForegroundWindow() };
    let foreground_ptr = foreground.0 as isize;

    // Callback data to collect found windows
    struct CallbackData {
        poe1_hwnd: Option<isize>,
        poe2_hwnd: Option<isize>,
    }

    let mut data = CallbackData {
        poe1_hwnd: None,
        poe2_hwnd: None,
    };

    unsafe extern "system" fn enum_callback(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let data = &mut *(lparam.0 as *mut CallbackData);

        // Get window class name
        let mut class_name = [0u16; 256];
        let len = GetClassNameW(hwnd, &mut class_name);
        if len == 0 {
            return BOOL(1); // Continue enumeration
        }

        let class_str = OsString::from_wide(&class_name[..len as usize])
            .to_string_lossy()
            .to_string();

        // Check if this is a PoE window
        if class_str != POE_CLASS {
            return BOOL(1); // Continue enumeration
        }

        // Get window title
        let mut title = [0u16; 256];
        let title_len = GetWindowTextW(hwnd, &mut title);
        if title_len == 0 {
            return BOOL(1); // Continue enumeration
        }

        let title_str = OsString::from_wide(&title[..title_len as usize])
            .to_string_lossy()
            .to_string();

        // CRITICAL: Check "Path of Exile 2" BEFORE "Path of Exile"
        // because PoE2 title starts with "Path of Exile"
        if title_str.starts_with(POE2_TITLE_PREFIX) {
            data.poe2_hwnd = Some(hwnd.0 as isize);
        } else if title_str.starts_with(POE1_TITLE_PREFIX) {
            data.poe1_hwnd = Some(hwnd.0 as isize);
        }

        BOOL(1) // Continue enumeration
    }

    unsafe {
        let _ = EnumWindows(
            Some(enum_callback),
            LPARAM(&mut data as *mut CallbackData as isize),
        );
    }

    state.poe1_hwnd = data.poe1_hwnd;
    state.poe2_hwnd = data.poe2_hwnd;

    // Check focus state
    if let Some(poe1_hwnd) = state.poe1_hwnd {
        state.is_poe1_focused = poe1_hwnd == foreground_ptr;
    }
    if let Some(poe2_hwnd) = state.poe2_hwnd {
        state.is_poe2_focused = poe2_hwnd == foreground_ptr;
    }

    state
}

#[cfg(not(windows))]
pub fn detect_games() -> GameState {
    GameState::default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_game_state_default() {
        let state = GameState::default();
        assert!(!state.is_any_poe_running());
        assert!(!state.is_any_poe_focused());
        assert_eq!(state.get_active_game(), None);
    }
}
