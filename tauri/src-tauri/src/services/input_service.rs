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

/// Send CTRL+C keystroke to copy item to clipboard
/// This is the basic copy command
///
/// IMPORTANT: Sends each key event individually with delays between them.
/// This mimics how C# SendKeys.SendWait processes keys sequentially.
#[cfg(windows)]
pub fn send_ctrl_c() {
    use std::thread;
    use std::time::Duration;

    const KEY_DELAY_MS: u64 = 10; // Delay between key events

    // CTRL down
    send_inputs(&[create_key_input(VK_CONTROL, false)]);
    thread::sleep(Duration::from_millis(KEY_DELAY_MS));

    // C down
    send_inputs(&[create_key_input(VK_C, false)]);
    thread::sleep(Duration::from_millis(KEY_DELAY_MS));

    // C up
    send_inputs(&[create_key_input(VK_C, true)]);
    thread::sleep(Duration::from_millis(KEY_DELAY_MS));

    // CTRL up
    send_inputs(&[create_key_input(VK_CONTROL, true)]);
    thread::sleep(Duration::from_millis(KEY_DELAY_MS));
}

/// Send CTRL+ALT+C keystroke for advanced item copy
/// This copies extended item details in PoE
///
/// IMPORTANT: Sends each key event individually with delays between them.
/// This mimics how C# SendKeys.SendWait processes keys sequentially.
/// Sending all keys in a single batch causes PoE2 to miss the ALT keyup,
/// leaving the tooltip stuck on screen.
#[cfg(windows)]
pub fn send_ctrl_alt_c() {
    use std::thread;
    use std::time::Duration;

    const KEY_DELAY_MS: u64 = 10; // Delay between key events

    // CTRL down
    send_inputs(&[create_key_input(VK_CONTROL, false)]);
    thread::sleep(Duration::from_millis(KEY_DELAY_MS));

    // ALT down
    send_inputs(&[create_key_input(VK_MENU, false)]);
    thread::sleep(Duration::from_millis(KEY_DELAY_MS));

    // C down
    send_inputs(&[create_key_input(VK_C, false)]);
    thread::sleep(Duration::from_millis(KEY_DELAY_MS));

    // C up
    send_inputs(&[create_key_input(VK_C, true)]);
    thread::sleep(Duration::from_millis(KEY_DELAY_MS));

    // ALT up - CRITICAL: Give PoE2 time to process this
    send_inputs(&[create_key_input(VK_MENU, true)]);
    thread::sleep(Duration::from_millis(KEY_DELAY_MS));

    // CTRL up
    send_inputs(&[create_key_input(VK_CONTROL, true)]);
    thread::sleep(Duration::from_millis(KEY_DELAY_MS));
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

// Non-Windows stubs
#[cfg(not(windows))]
pub fn send_ctrl_c() {
    // No-op on non-Windows platforms
}

#[cfg(not(windows))]
pub fn send_ctrl_alt_c() {
    // No-op on non-Windows platforms
}
