//! Quick map check (Ctrl+Shift+X): the mods of the map / waystone / tablet under
//! the cursor in a small popup beside the cursor, instead of the full Agora
//! window. Ctrl+X still opens the Mods view.
//!
//! Speed is the point (users run it across a stash tab item after item), so:
//! - the popup window (label `mapcheck`, `mapcheck.html`) is created hidden at
//!   startup and kept, so its page is loaded before the first check;
//! - the backend sends ONE event with everything the page needs (the parsed
//!   item, each line's saved mark, theme, text size); the page renders, measures
//!   itself and calls `map_check_show` once, which places and shows the window;
//! - tablet marks are matched in the page against a cached copy of the tablet
//!   list, refetched only when `MARKS_REV` says the marks or the pool changed.
//!
//! The window never takes the focus (WS_EX_NOACTIVATE), so the game keeps the
//! keyboard and the next hotkey press copies the next item. It stays until a
//! mouse press outside it, Escape (the close hotkey, registered while it's
//! shown), the next check, or Agora's main window showing.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager};

use crate::parser::ItemData;
use crate::services::{area_mod_service, config_service};

/// The popup window's label (tauri.conf.json, capabilities/mapcheck.json)
pub const LABEL: &str = "mapcheck";

/// Shown right now (set by `map_check_show`, cleared by `hide`)
static VISIBLE: AtomicBool = AtomicBool::new(false);
/// The current check. The page echoes it back, so an answer for an older check
/// (a fast run through a stash) never shows the window.
static SEQ: AtomicU64 = AtomicU64::new(0);
/// Where the cursor was when the hotkey was pressed (physical pixels)
static ANCHOR: Mutex<Option<(i32, i32)>> = Mutex::new(None);
/// The last checked item and game, for "Open in Agora"
static LAST: Mutex<Option<(ItemData, u8)>> = Mutex::new(None);
/// The outside-click watcher thread is running
static WATCHING: AtomicBool = AtomicBool::new(false);
/// Bumped whenever map / waystone / tablet marks or the mod pool change, so the
/// page knows when its cached tablet list is stale
static MARKS_REV: AtomicU64 = AtomicU64::new(1);

/// Gap between the cursor and the popup (logical pixels)
const CURSOR_GAP: f64 = 14.0;

/// Marks or the mod pool changed: the page's cached tablet list is stale
pub fn marks_changed() {
    MARKS_REV.fetch_add(1, Ordering::SeqCst);
}

pub fn is_visible() -> bool {
    VISIBLE.load(Ordering::SeqCst)
}

#[derive(Clone, serde::Serialize)]
struct MapCheckPayload {
    seq: u64,
    is_poe2: bool,
    /// None with a `note`: nothing to show but the note
    item: Option<ItemData>,
    /// The saved mark of each of `item.all_mods` (0 none, 1 Good, 2 Warning,
    /// 3 Dangerous); empty for tablets (matched in the page)
    tiers: Vec<u8>,
    note: Option<String>,
    theme: Option<String>,
    /// Text size in percent (Settings → Display)
    text_scale: f64,
    marks_rev: u64,
}

/// The cursor position now (physical pixels)
pub fn cursor_now() -> Option<(i32, i32)> {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::Foundation::POINT;
        use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;
        let mut p = POINT::default();
        if GetCursorPos(&mut p).is_ok() {
            return Some((p.x, p.y));
        }
    }
    None
}

/// The window's handle, if it exists
#[cfg(windows)]
fn hwnd(app: &AppHandle) -> Option<isize> {
    app.get_webview_window(LABEL)
        .and_then(|w| w.hwnd().ok())
        .map(|h| h.0 as isize)
}

/// Called once at startup: the popup never takes the focus from the game
pub fn setup(app: &AppHandle) {
    #[cfg(windows)]
    if let Some(h) = hwnd(app) {
        crate::win32::set_no_activate(h);
    }
    #[cfg(not(windows))]
    let _ = app;
}

/// If a click into the popup gave it the focus after all, hand it back to the
/// game, so the next hotkey press copies from PoE
pub fn give_focus_back(app: &AppHandle) {
    #[cfg(windows)]
    if let Some(h) = hwnd(app) {
        if crate::win32::is_foreground(h) {
            crate::win32::focus_poe();
        }
    }
    #[cfg(not(windows))]
    let _ = app;
}

/// Send a check to the popup page. `copied` false = nothing under the cursor.
/// Runs on the copy worker thread.
pub fn present(app: &AppHandle, anchor: Option<(i32, i32)>, game_version: u8, item: Option<ItemData>, copied: bool) {
    let is_poe2 = game_version == 1;
    let seq = SEQ.fetch_add(1, Ordering::SeqCst) + 1;
    if let Ok(mut a) = ANCHOR.lock() {
        *a = anchor.or_else(cursor_now);
    }

    let checkable = item.as_ref().filter(|i| i.flag.map || i.flag.waystones || (i.flag.tablet && is_poe2));
    let (item, tiers, note) = match checkable {
        Some(item) => {
            let item = item.clone();
            let tiers = if item.flag.tablet {
                Vec::new()
            } else {
                let texts: Vec<String> = item
                    .all_mods
                    .iter()
                    .map(|m| if m.parsed_text.is_empty() { m.raw_text.clone() } else { m.parsed_text.clone() })
                    .collect();
                let is_poe1_map = item.flag.map && !is_poe2;
                config_service::get_mod_tiers(&texts, is_poe1_map).into_iter().map(|t| t as u8).collect()
            };
            record_new_lines(app, &item, is_poe2);
            // The Maps guide waits for a quick check
            let _ = app.emit_to("main", "map-quick-checked", ());
            if let Ok(mut last) = LAST.lock() {
                *last = Some((item.clone(), game_version));
            }
            (Some(item), tiers, None)
        }
        None => {
            let note = if !copied || item.is_none() {
                "No item under the cursor"
            } else {
                "Not a map, waystone or tablet"
            };
            (None, Vec::new(), Some(note.to_string()))
        }
    };

    let payload = MapCheckPayload {
        seq,
        is_poe2,
        item,
        tiers,
        note,
        theme: config_service::get_theme(),
        text_scale: config_service::get_text_scale(),
        marks_rev: MARKS_REV.load(Ordering::SeqCst),
    };
    let _ = app.emit_to(LABEL, "map-check", payload);
}

/// A checked map / waystone's lines the mod pool doesn't know yet (new league
/// mods) are remembered, as the full check does (`recordUnknownAreaLines`).
/// In the background: it may write a file.
fn record_new_lines(app: &AppHandle, item: &ItemData, is_poe2: bool) {
    if item.flag.tablet {
        return;
    }
    let lines: Vec<String> = item
        .all_mods
        .iter()
        .filter(|m| !m.affix_flag.augmented && !m.affix_flag.implicit && !m.affix_flag.enchant && !m.affix_flag.rune)
        .map(|m| if m.parsed_text.is_empty() { m.raw_text.clone() } else { m.parsed_text.clone() })
        .filter(|t| !t.trim().is_empty())
        .take(40)
        .collect();
    if lines.is_empty() {
        return;
    }
    let app = app.clone();
    thread::spawn(move || {
        if area_mod_service::record_seen_lines(&lines, is_poe2) {
            marks_changed();
            let _ = app.emit_to("main", "area-mods-updated", is_poe2);
        }
    });
}

/// Where the popup goes: beside the cursor (below right, flipped left / up at
/// the work area's edges), kept inside the work area. Pure; physical pixels.
pub fn place(cursor: (i32, i32), size: (i32, i32), gap: i32, area: (i32, i32, i32, i32)) -> (i32, i32) {
    let (cx, cy) = cursor;
    let (w, h) = size;
    let (ax, ay, aw, ah) = area;
    let (right, bottom) = (ax + aw, ay + ah);
    let mut x = cx + gap;
    if x + w > right {
        x = cx - gap - w;
    }
    let mut y = cy + gap;
    if y + h > bottom {
        y = cy - gap - h;
    }
    (x.clamp(ax, (right - w).max(ax)), y.clamp(ay, (bottom - h).max(ay)))
}

/// Tauri command (popup page): the page has drawn check `seq` and measured it
/// (CSS pixels). Places the window beside the cursor and shows it without
/// taking the focus. `resize` = the content changed size while shown (a late
/// font): only applied while it's still shown. A note hides itself after
/// `auto_hide_ms`. Runs on the main thread (sync command).
#[tauri::command]
pub fn map_check_show(app: AppHandle, seq: u64, width: f64, height: f64, resize: bool, auto_hide_ms: Option<u32>) {
    if seq != SEQ.load(Ordering::SeqCst) || (resize && !is_visible()) {
        return;
    }
    if !(width.is_finite() && height.is_finite()) || width <= 0.0 || height <= 0.0 {
        return;
    }
    let Some(window) = app.get_webview_window(LABEL) else { return };
    let cursor = ANCHOR.lock().ok().and_then(|a| *a).or_else(cursor_now).unwrap_or((0, 0));
    let monitor = app
        .monitor_from_point(cursor.0 as f64, cursor.1 as f64)
        .ok()
        .flatten()
        .or_else(|| window.primary_monitor().ok().flatten());
    let (scale, area) = match &monitor {
        Some(m) => {
            let wa = m.work_area();
            (m.scale_factor(), (wa.position.x, wa.position.y, wa.size.width as i32, wa.size.height as i32))
        }
        None => (1.0, (0, 0, 1920, 1080)),
    };
    let w = ((width * scale).ceil() as i32).clamp(1, area.2.max(1));
    let h = ((height * scale).ceil() as i32).clamp(1, area.3.max(1));
    let (x, y) = place(cursor, (w, h), (CURSOR_GAP * scale).round() as i32, area);

    // Position first: moving onto a monitor with another DPI makes Windows
    // resize the window for it (WM_DPICHANGED), so the size is set after
    let _ = window.set_position(tauri::Position::Physical(tauri::PhysicalPosition::new(x, y)));
    let _ = window.set_size(tauri::Size::Physical(tauri::PhysicalSize::new(w as u32, h as u32)));

    if !resize {
        #[cfg(windows)]
        if let Ok(handle) = window.hwnd() {
            let h = handle.0 as isize;
            crate::win32::show_no_activate(h);
            let _ = window.show();
            let _ = crate::win32::show_without_focus(h);
        }
        #[cfg(not(windows))]
        let _ = window.show();

        let was_visible = VISIBLE.swap(true, Ordering::SeqCst);
        if !was_visible {
            crate::register_close_hotkey_internal(&app);
        }
        start_watching(&app);
    }

    if let Some(ms) = auto_hide_ms {
        let app = app.clone();
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(ms.min(10_000) as u64));
            if SEQ.load(Ordering::SeqCst) == seq {
                hide(&app);
            }
        });
    }
}

/// Hide the popup (no-op if hidden). The page clears its content first, so the
/// next show never flashes the previous item; the window hides a moment later
/// unless a new check showed it meanwhile. Any thread.
pub fn hide(app: &AppHandle) {
    if !VISIBLE.swap(false, Ordering::SeqCst) {
        return;
    }
    let _ = app.emit_to(LABEL, "map-check-clear", ());
    let app_for_close = app.clone();
    let _ = app.run_on_main_thread(move || {
        if !crate::close_hotkey_needed_by_main(&app_for_close) {
            crate::unregister_close_hotkey_internal(&app_for_close);
        }
    });
    let app = app.clone();
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(40));
        if !is_visible() {
            if let Some(w) = app.get_webview_window(LABEL) {
                let _ = w.hide();
            }
        }
    });
}

/// Watch for a mouse press outside the popup while it's shown (physical
/// buttons; a button already down when it appears doesn't count)
fn start_watching(app: &AppHandle) {
    if WATCHING.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    thread::spawn(move || {
        let mut was_down = any_button_down();
        loop {
            if !is_visible() {
                WATCHING.store(false, Ordering::SeqCst);
                // Shown again between the check and the store: keep watching
                if is_visible() && !WATCHING.swap(true, Ordering::SeqCst) {
                    continue;
                }
                break;
            }
            let down = any_button_down();
            if down && !was_down && !cursor_inside(&app) {
                hide(&app);
            }
            was_down = down;
            thread::sleep(Duration::from_millis(16));
        }
    });
}

fn any_button_down() -> bool {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON};
        return [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON].iter().any(|vk| GetAsyncKeyState(vk.0 as i32) < 0);
    }
    #[allow(unreachable_code)]
    false
}

fn cursor_inside(app: &AppHandle) -> bool {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::{HWND, RECT};
        use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;
        let (Some(h), Some((x, y))) = (hwnd(app), cursor_now()) else { return false };
        let mut r = RECT::default();
        unsafe {
            if GetWindowRect(HWND(h as *mut core::ffi::c_void), &mut r).is_ok() {
                return x >= r.left && x < r.right && y >= r.top && y < r.bottom;
            }
        }
    }
    #[cfg(not(windows))]
    let _ = app;
    false
}

/// Tauri command (popup page): cycle a map / waystone line's mark. Same storage
/// as the Mods view (`set_mod_tier`); the main window reloads its marks.
#[tauri::command]
pub fn map_check_set_tier(app: AppHandle, mod_text: String, tier: u8, is_poe1_map: bool, is_poe2: bool) -> Result<(), String> {
    if mod_text.len() > 500 {
        return Err("Invalid mod".into());
    }
    let tier_enum = match tier {
        1 => config_service::ModHighlightTier::Good,
        2 => config_service::ModHighlightTier::Warning,
        3 => config_service::ModHighlightTier::Dangerous,
        _ => config_service::ModHighlightTier::None,
    };
    let result = config_service::set_mod_tier("", &mod_text, tier_enum, is_poe1_map);
    after_mark(&app, is_poe2);
    result
}

/// Tauri command (popup page): mark / unmark a tablet mod as wanted
#[tauri::command]
pub fn map_check_set_tablet_mark(app: AppHandle, id: String, text: String, marked: bool) -> Result<(), String> {
    if !id.starts_with("tablet.") || id.len() > 200 || text.len() > 500 {
        return Err("Invalid tablet mod".into());
    }
    let result = config_service::set_tablet_mod_marked(&id, &text, marked);
    after_mark(&app, true);
    result
}

fn after_mark(app: &AppHandle, is_poe2: bool) {
    marks_changed();
    let _ = app.emit_to("main", "map-marks-changed", is_poe2);
    give_focus_back(app);
}

/// Tauri command (popup page): open the checked item in Agora's Mods view
/// (what Ctrl+X does), closing the popup
#[tauri::command]
pub fn map_check_open_full(app: AppHandle) {
    let Some((item, game_version)) = LAST.lock().ok().and_then(|l| l.clone()) else { return };
    hide(&app);
    give_focus_back(&app);
    crate::emit_item_copied(&app, item, game_version, "mapcheck");
}

#[cfg(test)]
mod tests {
    use super::place;

    const AREA: (i32, i32, i32, i32) = (0, 0, 1920, 1040);

    #[test]
    fn popup_sits_below_right_of_the_cursor() {
        assert_eq!(place((500, 400), (300, 200), 14, AREA), (514, 414));
    }

    #[test]
    fn popup_flips_left_and_up_at_the_edges() {
        assert_eq!(place((1800, 1000), (300, 200), 14, AREA), (1486, 786));
    }

    #[test]
    fn popup_stays_inside_the_work_area() {
        // Too tall to fit above or below the cursor: kept on screen
        assert_eq!(place((500, 500), (300, 1000), 14, AREA), (514, 0));
        // Another monitor left of the primary (negative coordinates)
        assert_eq!(place((-100, 300), (300, 200), 14, (-1920, 0, 1920, 1080)), (-414, 314));
        // Larger than the work area: pinned to its top left
        assert_eq!(place((10, 10), (4000, 3000), 14, AREA), (0, 0));
    }
}
