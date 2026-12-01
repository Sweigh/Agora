//! Low-level keyboard hook that keeps Agora's hotkeys away from Path of Exile.
//!
//! `RegisterHotKey` (global-hotkey crate) only stops the key's WM_KEYDOWN message.
//! That is not enough for a game:
//! - the key still updates the async key state / raw input, which games may read;
//! - once the copy sequence injects its Ctrl-up, keyboard auto-repeat of the still
//!   held key (D) no longer matches Ctrl+D and reaches PoE as a plain D. PoE2 uses
//!   WASD movement, so the character walked during price checks.
//!
//! While a PoE window is in the foreground this hook takes over every configured
//! hotkey (except `close`): the key-down is swallowed and dispatched to Agora, and
//! all repeats and the key-up of that key are swallowed until it is physically
//! released. Outside PoE the hook passes everything through and `RegisterHotKey`
//! works as before. A swallowed event never reaches `RegisterHotKey`, so a press
//! is never handled twice.
//!
//! The hook runs on its own thread with its own message loop. The callback only
//! does a few atomic/mutex operations and a `GetClassNameW`, then returns: Windows
//! silently removes low-level hooks that are too slow.

use std::sync::Mutex;
use std::time::{Duration, Instant};

/// A hotkey the hook should take over while PoE is focused.
#[derive(Clone, Debug, PartialEq)]
pub struct GuardedHotkey {
    /// Agora modifier bits: Alt 0x1, Ctrl 0x2, Shift 0x4
    pub modifier: u8,
    /// Windows virtual-key code
    pub keycode: u32,
    pub fonction: String,
}

type Dispatcher = Box<dyn Fn(String) + Send + Sync + 'static>;

static HOTKEYS: Mutex<Vec<GuardedHotkey>> = Mutex::new(Vec::new());
static DISPATCHER: Mutex<Option<Dispatcher>> = Mutex::new(None);

/// Keys whose press was taken over; their repeats and key-up are swallowed.
/// `Some(time of the last swallowed event)`.
static LATCHED: Mutex<[Option<Instant>; 256]> = Mutex::new([None; 256]);

/// A latch older than this is treated as stale (a key-up we never saw, e.g.
/// on the secure desktop). Typematic delay is at most 1 s and the slowest
/// repeat interval ~400 ms, so a held key refreshes the latch well within it.
const LATCH_STALE_AFTER: Duration = Duration::from_millis(1500);

/// Replace the set of hotkeys the hook takes over (called whenever hotkeys are
/// (re-)registered).
pub fn set_hotkeys(hotkeys: Vec<GuardedHotkey>) {
    if let Ok(mut guard) = HOTKEYS.lock() {
        *guard = hotkeys;
    }
}

/// Find the hotkey bound to exactly this key + modifier combination.
pub fn match_hotkey(hotkeys: &[GuardedHotkey], keycode: u32, modifier: u8) -> Option<String> {
    hotkeys
        .iter()
        .find(|h| h.keycode == keycode && h.modifier == modifier)
        .map(|h| h.fonction.clone())
}

/// Latch decision for a key-down of a key that may already be latched.
/// Returns true when the event is a repeat of a taken-over key (swallow it).
fn latched_repeat(latch: &mut Option<Instant>, now: Instant) -> bool {
    match *latch {
        Some(last) if now.duration_since(last) < LATCH_STALE_AFTER => {
            *latch = Some(now);
            true
        }
        Some(_) => {
            *latch = None; // stale: the key-up was missed
            false
        }
        None => false,
    }
}

/// Install the hook on a dedicated thread. `dispatch` receives the hotkey's
/// `fonction` and must return quickly (hand off to another thread).
#[cfg(windows)]
pub fn start(dispatch: impl Fn(String) + Send + Sync + 'static) {
    if let Ok(mut d) = DISPATCHER.lock() {
        *d = Some(Box::new(dispatch));
    }
    let spawned = std::thread::Builder::new()
        .name("key-guard".to_string())
        .spawn(|| unsafe { hook_thread() });
    if let Err(e) = spawned {
        eprintln!("[KeyGuard] failed to start hook thread: {}", e);
    }
}

#[cfg(not(windows))]
pub fn start(_dispatch: impl Fn(String) + Send + Sync + 'static) {}

#[cfg(windows)]
unsafe fn hook_thread() {
    use windows::Win32::Foundation::{HINSTANCE, HWND};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, GetMessageW, SetWindowsHookExW, TranslateMessage, MSG, WH_KEYBOARD_LL,
    };

    let module = match GetModuleHandleW(windows::core::PCWSTR::null()) {
        Ok(m) => HINSTANCE(m.0),
        Err(e) => {
            eprintln!("[KeyGuard] GetModuleHandleW failed: {:?}", e);
            return;
        }
    };
    match SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook_proc), module, 0) {
        Ok(_) => println!("[KeyGuard] keyboard hook installed"),
        Err(e) => {
            // Hotkeys still work through RegisterHotKey; only the key suppression is lost.
            eprintln!("[KeyGuard] SetWindowsHookExW failed: {:?}", e);
            return;
        }
    }

    // Low-level hooks are called through this thread's message loop.
    let mut msg = MSG::default();
    while GetMessageW(&mut msg, HWND::default(), 0, 0).as_bool() {
        let _ = TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
}

#[cfg(windows)]
fn key_down(vk: i32) -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    // Inside a low-level hook this reflects every event before the current one.
    (unsafe { GetAsyncKeyState(vk) }) < 0
}

/// Current modifiers in Agora's bit encoding; None if a Windows key is held
/// (RegisterHotKey would not match Ctrl+D while Win is down either).
#[cfg(windows)]
fn current_modifiers() -> Option<u8> {
    const VK_SHIFT: i32 = 0x10;
    const VK_CONTROL: i32 = 0x11;
    const VK_MENU: i32 = 0x12;
    const VK_LWIN: i32 = 0x5B;
    const VK_RWIN: i32 = 0x5C;
    if key_down(VK_LWIN) || key_down(VK_RWIN) {
        return None;
    }
    let mut m = 0u8;
    if key_down(VK_MENU) { m |= 0x1; }
    if key_down(VK_CONTROL) { m |= 0x2; }
    if key_down(VK_SHIFT) { m |= 0x4; }
    Some(m)
}

/// True if the foreground window is a Path of Exile (1 or 2) window.
#[cfg(windows)]
fn poe_in_foreground() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{GetClassNameW, GetForegroundWindow};
    const POE_CLASS: &[u16] = &[
        b'P' as u16, b'O' as u16, b'E' as u16, b'W' as u16, b'i' as u16, b'n' as u16, b'd' as u16,
        b'o' as u16, b'w' as u16, b'C' as u16, b'l' as u16, b'a' as u16, b's' as u16, b's' as u16,
    ];
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return false;
        }
        let mut buf = [0u16; 32];
        let len = GetClassNameW(hwnd, &mut buf);
        len > 0 && &buf[..len as usize] == POE_CLASS
    }
}

#[cfg(windows)]
unsafe extern "system" fn hook_proc(
    code: i32,
    wparam: windows::Win32::Foundation::WPARAM,
    lparam: windows::Win32::Foundation::LPARAM,
) -> windows::Win32::Foundation::LRESULT {
    use windows::Win32::Foundation::LRESULT;
    use windows::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, HC_ACTION, HHOOK, KBDLLHOOKSTRUCT, LLKHF_INJECTED, WM_KEYDOWN, WM_KEYUP,
        WM_SYSKEYDOWN, WM_SYSKEYUP,
    };

    if code == HC_ACTION as i32 {
        let kb = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
        // Never touch injected input: that includes Agora's own Ctrl+Alt+C.
        if kb.flags.0 & LLKHF_INJECTED.0 == 0 && kb.vkCode < 256 {
            let msg = wparam.0 as u32;
            let is_down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
            let is_up = msg == WM_KEYUP || msg == WM_SYSKEYUP;
            if (is_down || is_up) && should_swallow(kb.vkCode, is_down) {
                return LRESULT(1);
            }
        }
    }
    CallNextHookEx(HHOOK::default(), code, wparam, lparam)
}

#[cfg(windows)]
fn should_swallow(vk: u32, is_down: bool) -> bool {
    let now = Instant::now();
    let mut latched = match LATCHED.lock() {
        Ok(l) => l,
        Err(_) => return false,
    };
    let slot = &mut latched[vk as usize];

    if !is_down {
        // Key-up of a taken-over key: PoE never saw it go down.
        return slot.take().is_some();
    }
    if latched_repeat(slot, now) {
        return true;
    }

    let Some(modifier) = current_modifiers() else { return false };
    let fonction = match HOTKEYS.lock() {
        Ok(h) => match match_hotkey(&h, vk, modifier) {
            Some(f) => f,
            None => return false,
        },
        Err(_) => return false,
    };
    if !poe_in_foreground() {
        return false; // RegisterHotKey handles it as usual
    }

    *slot = Some(now);
    drop(latched);
    if let Ok(d) = DISPATCHER.lock() {
        if let Some(dispatch) = d.as_ref() {
            dispatch(fonction);
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hk(modifier: u8, keycode: u32, f: &str) -> GuardedHotkey {
        GuardedHotkey { modifier, keycode, fonction: f.to_string() }
    }

    #[test]
    fn matches_exact_modifiers_only() {
        let list = vec![hk(0x2, 0x44, "run"), hk(0x2 | 0x4, 0x44, "other")];
        assert_eq!(match_hotkey(&list, 0x44, 0x2).as_deref(), Some("run"));
        assert_eq!(match_hotkey(&list, 0x44, 0x6).as_deref(), Some("other"));
        assert_eq!(match_hotkey(&list, 0x44, 0x0), None); // plain D = movement
        assert_eq!(match_hotkey(&list, 0x44, 0x3), None); // Ctrl+Alt+D
    }

    #[test]
    fn repeats_are_swallowed_until_latch_goes_stale() {
        let t0 = Instant::now();
        let mut latch = Some(t0);
        assert!(latched_repeat(&mut latch, t0 + Duration::from_millis(500)));
        // refreshed by the repeat
        assert!(latched_repeat(&mut latch, t0 + Duration::from_millis(1900)));
        // nothing for > 1.5 s: the key-up was missed, stop swallowing
        assert!(!latched_repeat(&mut latch, t0 + Duration::from_millis(3500)));
        assert!(latch.is_none());
        assert!(!latched_repeat(&mut latch, t0));
    }
}
