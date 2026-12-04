// Input service for simulating keyboard input
// Uses Win32 SendInput API to send CTRL+C and CTRL+ALT+C to the game

#[cfg(windows)]
use std::mem::size_of;
#[cfg(windows)]
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS,
    KEYEVENTF_KEYUP, VIRTUAL_KEY,
};

// Virtual key codes
#[cfg(windows)]
const VK_CONTROL: u16 = 0x11;
#[cfg(windows)]
const VK_MENU: u16 = 0x12; // ALT key
#[cfg(windows)]
const VK_C: u16 = 0x43;
#[cfg(windows)]
const VK_LSHIFT: u16 = 0xA0;
#[cfg(windows)]
const VK_RSHIFT: u16 = 0xA1;

/// Send CTRL+ALT+C keystroke for advanced item copy
/// This copies extended item details in PoE.
///
/// Keys are sent sequentially with delays to ensure PoE2 properly registers
/// each key state change. PoE2 runs at 60 FPS (~16ms per frame), so batch
/// sending all keys at once can cause the ALT keyup to be missed, leaving
/// the in-game tooltip stuck on screen.
#[cfg(windows)]
pub fn send_ctrl_alt_c() {
    use std::time::Duration;
    use std::thread::sleep;

    // Send key downs with small delays
    send_inputs(&[create_key_input(VK_CONTROL, false)]); // CTRL down
    sleep(Duration::from_millis(10));

    send_inputs(&[create_key_input(VK_MENU, false)]);    // ALT down
    sleep(Duration::from_millis(10));

    send_inputs(&[create_key_input(VK_C, false)]);       // C down
    sleep(Duration::from_millis(10));

    // Send key ups with longer delays for modifier releases
    // This is critical - PoE2 needs time to register ALT release to dismiss tooltip
    send_inputs(&[create_key_input(VK_C, true)]);        // C up
    sleep(Duration::from_millis(20));

    send_inputs(&[create_key_input(VK_MENU, true)]);     // ALT up - critical for tooltip
    sleep(Duration::from_millis(20));

    send_inputs(&[create_key_input(VK_CONTROL, true)]);  // CTRL up
}

/// Send an explicit ALT key release
/// This ensures PoE2 registers that ALT is no longer held,
/// which dismisses the item tooltip that appears when ALT is pressed.
/// Called after CTRL+ALT+C to ensure the tooltip is dismissed.
#[cfg(windows)]
pub fn send_alt_release() {
    let input = create_key_input(VK_MENU, true); // ALT keyup
    send_inputs(&[input]);
}

/// Send a key release for a specific virtual key code
/// This is used to immediately cancel any key press that might have slipped through
/// before our hotkey handler could process it.
#[cfg(windows)]
pub fn send_key_release(vk: u16) {
    let input = create_key_input(vk, true); // keyup
    send_inputs(&[input]);
}

/// Release Shift if it is still held (a hotkey with Shift, such as the quick
/// price check's Ctrl+Shift+D): otherwise the game would receive
/// Ctrl+Alt+Shift+C instead of its advanced-copy key Ctrl+Alt+C. Each side is
/// released separately, so a held right Shift is released too.
#[cfg(windows)]
pub fn release_shift_if_held() {
    for vk in [VK_LSHIFT, VK_RSHIFT] {
        // SAFETY: GetAsyncKeyState takes a virtual-key code and has no preconditions.
        if unsafe { GetAsyncKeyState(vk as i32) } < 0 {
            send_inputs(&[create_key_input(vk, true)]);
        }
    }
}

#[cfg(not(windows))]
pub fn release_shift_if_held() {}

/// Non-Windows stub for send_key_release
#[cfg(not(windows))]
pub fn send_key_release(_vk: u16) {
    // No-op on non-Windows platforms
}

/// Non-Windows stub for send_alt_release
#[cfg(not(windows))]
pub fn send_alt_release() {
    // No-op on non-Windows platforms
}

/// Wait for modifier keys (CTRL, ALT) to be fully released
/// Returns true if keys released within timeout, false if timed out
///
/// This is necessary because SendInput() is non-blocking - it queues keystrokes
/// and returns immediately. Without this verification, we may proceed before
/// PoE has fully processed the key releases, causing the tooltip to get stuck.
#[cfg(windows)]
pub fn wait_for_modifiers_released(timeout_ms: u64) -> bool {
    let start = std::time::Instant::now();
    while start.elapsed().as_millis() < timeout_ms as u128 {
        let ctrl_pressed = unsafe { GetAsyncKeyState(VK_CONTROL as i32) } < 0;
        let alt_pressed = unsafe { GetAsyncKeyState(VK_MENU as i32) } < 0;

        if !ctrl_pressed && !alt_pressed {
            return true; // Keys released
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    false // Timed out
}

/// Non-Windows stub for wait_for_modifiers_released
#[cfg(not(windows))]
pub fn wait_for_modifiers_released(_timeout_ms: u64) -> bool {
    true // Always return true on non-Windows
}

#[cfg(windows)]
fn create_key_input(vk: u16, key_up: bool) -> INPUT {
    let flags = if key_up {
        KEYEVENTF_KEYUP
    } else {
        KEYBD_EVENT_FLAGS(0)
    };

    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(vk),
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

#[cfg(windows)]
fn send_inputs(inputs: &[INPUT]) {
    unsafe {
        SendInput(inputs, size_of::<INPUT>() as i32);
    }
}

/// Virtual key codes for chat command input
#[cfg(windows)]
const VK_RETURN: u16 = 0x0D;
#[cfg(windows)]
const VK_SHIFT: u16 = 0x10;
#[cfg(windows)]
const VK_HOME: u16 = 0x24;
#[cfg(windows)]
const VK_DELETE: u16 = 0x2E;
#[cfg(windows)]
const VK_V: u16 = 0x56;

/// Send a chat command to the game.
/// Assumes clipboard already contains the command text.
/// Sequence: Enter (open chat) → Shift+Home (select all) → Delete (clear) → Ctrl+V (paste) → Enter (submit)
/// Mirrors C# CleanChatAndPasteClipboard() + PasteClipboard()
#[cfg(windows)]
pub fn send_chat_command() {
    use std::time::Duration;
    use std::thread::sleep;

    // Enter - open chat
    send_inputs(&[create_key_input(VK_RETURN, false)]);
    send_inputs(&[create_key_input(VK_RETURN, true)]);
    sleep(Duration::from_millis(50));

    // Shift+Home - select all text in chat input
    send_inputs(&[create_key_input(VK_SHIFT, false)]);
    send_inputs(&[create_key_input(VK_HOME, false)]);
    send_inputs(&[create_key_input(VK_HOME, true)]);
    send_inputs(&[create_key_input(VK_SHIFT, true)]);
    sleep(Duration::from_millis(20));

    // Delete - clear selected text
    send_inputs(&[create_key_input(VK_DELETE, false)]);
    send_inputs(&[create_key_input(VK_DELETE, true)]);
    sleep(Duration::from_millis(30));

    // Ctrl+V - paste command from clipboard
    send_inputs(&[create_key_input(VK_CONTROL, false)]);
    send_inputs(&[create_key_input(VK_V, false)]);
    send_inputs(&[create_key_input(VK_V, true)]);
    send_inputs(&[create_key_input(VK_CONTROL, true)]);
    sleep(Duration::from_millis(30));

    // Enter - submit command
    send_inputs(&[create_key_input(VK_RETURN, false)]);
    send_inputs(&[create_key_input(VK_RETURN, true)]);
}

/// Non-Windows stub for send_chat_command
#[cfg(not(windows))]
pub fn send_chat_command() {
    // No-op on non-Windows platforms
}

// Non-Windows stubs
#[cfg(not(windows))]
pub fn send_ctrl_alt_c() {
    // No-op on non-Windows platforms
}
