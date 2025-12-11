// Input service for simulating keyboard input
// Uses Win32 SendInput API to send CTRL+C and CTRL+ALT+C to the game

#[cfg(windows)]
use std::mem::size_of;
#[cfg(windows)]
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS,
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
#[cfg(windows)]
pub fn send_ctrl_c() {
    let inputs = create_ctrl_c_inputs();
    send_inputs(&inputs);
}

/// Send CTRL+ALT+C keystroke for advanced item copy
/// This copies extended item details in PoE
#[cfg(windows)]
pub fn send_ctrl_alt_c() {
    let inputs = create_ctrl_alt_c_inputs();
    send_inputs(&inputs);
}

#[cfg(windows)]
fn create_ctrl_c_inputs() -> [INPUT; 4] {
    [
        // CTRL down
        create_key_input(VK_CONTROL, false),
        // C down
        create_key_input(VK_C, false),
        // C up
        create_key_input(VK_C, true),
        // CTRL up
        create_key_input(VK_CONTROL, true),
    ]
}

#[cfg(windows)]
fn create_ctrl_alt_c_inputs() -> [INPUT; 6] {
    [
        // CTRL down
        create_key_input(VK_CONTROL, false),
        // ALT down
        create_key_input(VK_MENU, false),
        // C down
        create_key_input(VK_C, false),
        // C up
        create_key_input(VK_C, true),
        // ALT up
        create_key_input(VK_MENU, true),
        // CTRL up
        create_key_input(VK_CONTROL, true),
    ]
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
