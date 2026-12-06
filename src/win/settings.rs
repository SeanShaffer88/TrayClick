//! The Set Keybind capture window, the drag and pick overlays, the app
//! picker, and the paged Set Interval window, with the brushes and
//! captions they draw with.
//!
//! Split out of `main.rs`; the program state they read and write
//! (atomics, mutexes, the control IDs) lives in the parent module and
//! is reached through `use super::*`.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::time::{Duration, Instant};
use trayclick::{
    is_valid_burst_clicks, is_valid_burst_gap, is_valid_delay_minutes, is_valid_interval,
    is_valid_limit, is_valid_limit_seconds, is_valid_offset, is_valid_pixel_tol, is_valid_press_ms,
    is_valid_ramp_seconds, is_valid_scroll_amount, key_name, sanitize_slot_name, ClickAction,
    ClickButton, ClickMode, TargetMode, MAX_INTERVAL_MS, MIN_INTERVAL_MS,
};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows::Win32::Graphics::Gdi::{
    CreateSolidBrush, DrawTextW, FillRect, FrameRect, InvalidateRect, SetBkColor, SetBkMode,
    SetTextColor, DT_CENTER, DT_SINGLELINE, DT_VCENTER, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::DRAWITEMSTRUCT;
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;

use super::*;

// ---------- Set Interval window ----------

pub static INTERVAL_HWND: AtomicI32 = AtomicI32::new(0);

pub(crate) unsafe extern "system" fn interval_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_COMMAND => {
            match wparam.0 & 0xFFFF {
                ID_IV_1MS => {
                    apply_interval(1);
                    let _ = DestroyWindow(hwnd);
                }
                ID_IV_100MS => {
                    apply_interval(100);
                    let _ = DestroyWindow(hwnd);
                }
                ID_IV_APPLY => {
                    // Read the custom value from the edit control.
                    let mut applied = false;
                    if let Ok(edit) = GetDlgItem(Some(hwnd), ID_IV_EDIT as i32) {
                        let mut buf = [0u16; 16];
                        let n = GetWindowTextW(edit, &mut buf);
                        if n > 0 {
                            let text = String::from_utf16_lossy(&buf[..n as usize]);
                            if let Ok(ms) = text.trim().parse::<u32>() {
                                if is_valid_interval(ms) {
                                    apply_interval(ms);
                                    applied = true;
                                }
                            }
                        }
                    }
                    if applied {
                        let _ = DestroyWindow(hwnd);
                    } else {
                        let text = wide(&format!(
                            "Enter a whole number from {MIN_INTERVAL_MS} to {MAX_INTERVAL_MS} (milliseconds)."
                        ));
                        let title = wide("TrayClick — Settings");
                        MessageBoxW(
                            Some(hwnd),
                            PCWSTR(text.as_ptr()),
                            PCWSTR(title.as_ptr()),
                            MB_OK | MB_ICONWARNING,
                        );
                    }
                }
                ID_IV_BTN_LEFT => apply_button(hwnd, ClickButton::Left),
                ID_IV_BTN_RIGHT => apply_button(hwnd, ClickButton::Right),
                ID_IV_BTN_MIDDLE => apply_button(hwnd, ClickButton::Middle),
                ID_IV_JITTER => apply_jitter(hwnd),
                ID_IV_MODE => apply_mode(hwnd),
                ID_IV_POS => apply_pos(hwnd),
                ID_IV_LIMIT_SET => apply_limit(hwnd),
                ID_IV_LIMIT_SEC_SET => apply_limit_seconds(hwnd),
                ID_IV_TOP_KEYBIND => {
                    // Mirror the repeat-key capture: close this
                    // window first, then open the keybind capture
                    // from the main window.
                    let parent = unsafe { GetParent(hwnd) }.unwrap_or_default();
                    let _ = DestroyWindow(hwnd);
                    open_capture(parent, 0);
                }
                ID_IV_TOP_START => {
                    // Start the run and close: a run started under
                    // an open dialog would click the dialog itself.
                    let parent = unsafe { GetParent(hwnd) }.unwrap_or_default();
                    engine_start(parent);
                    let _ = DestroyWindow(hwnd);
                }
                ID_IV_TOP_STOP => {
                    let parent = unsafe { GetParent(hwnd) }.unwrap_or_default();
                    engine_stop(parent);
                    relabel_interval_controls(hwnd);
                    let _ = unsafe { SetFocus(Some(hwnd)) };
                }
                ID_IV_LAUNCH => apply_launch(hwnd),
                ID_IV_STOPKEY => apply_stopkey(hwnd),
                ID_IV_HOTKEY => apply_hotkey(hwnd),
                ID_IV_DELAY => apply_delay(hwnd),
                ID_IV_FS => apply_fs(hwnd),
                ID_IV_UPDATE => apply_update(hwnd),
                ID_IV_PROF_SAVE => apply_prof_save(hwnd),
                ID_IV_PROF_LOAD => apply_prof_load(hwnd),
                ID_IV_FG => apply_fg(hwnd),
                ID_IV_FG_PICK => apply_fg_pick(hwnd),
                ID_IV_ACTION => apply_action(hwnd),
                ID_IV_ALT => apply_alt(hwnd),
                ID_IV_NUM_SET => apply_numbers(hwnd),
                ID_IV_RANDOM => apply_random(hwnd),
                ID_IV_RAMP => apply_ramp(hwnd),
                ID_IV_TIMING_SET => apply_timing(hwnd),
                ID_IV_REPEAT => {
                    // Capture windows open with no dialog up, so
                    // close this window first, then open the
                    // repeat-key capture from the main window.
                    let parent = unsafe { GetParent(hwnd) }.unwrap_or_default();
                    let _ = DestroyWindow(hwnd);
                    open_capture(parent, 1);
                }
                ID_IV_DRAG => {
                    let parent = unsafe { GetParent(hwnd) }.unwrap_or_default();
                    let _ = DestroyWindow(hwnd);
                    open_drag_overlay(parent);
                }
                ID_IV_PAGE_CLICK => show_page(hwnd, 0),
                ID_IV_PAGE_ACTION => show_page(hwnd, 1),
                ID_IV_PAGE_TARGET => show_page(hwnd, 2),
                ID_IV_PAGE_ADV => show_page(hwnd, 3),
                ID_IV_PICK_LOCK => {
                    let parent = unsafe { GetParent(hwnd) }.unwrap_or_default();
                    let _ = DestroyWindow(hwnd);
                    open_pick_overlay(parent, false);
                }
                ID_IV_SEQ_SET => {
                    let parent = unsafe { GetParent(hwnd) }.unwrap_or_default();
                    let _ = DestroyWindow(hwnd);
                    open_pick_overlay(parent, true);
                }
                ID_IV_OTHER_MON => lock_other_monitor(hwnd),
                ID_IV_WINREL => apply_winrel(hwnd),
                ID_IV_REGION => apply_region(hwnd),
                ID_IV_SEQ_CLEAR => apply_seq_clear(hwnd),
                ID_IV_SLOT1_SAVE => apply_slot_save(hwnd, 0),
                ID_IV_SLOT2_SAVE => apply_slot_save(hwnd, 1),
                ID_IV_SLOT3_SAVE => apply_slot_save(hwnd, 2),
                ID_IV_SLOT1_USE => apply_slot_use(hwnd, 0),
                ID_IV_SLOT2_USE => apply_slot_use(hwnd, 1),
                ID_IV_SLOT3_USE => apply_slot_use(hwnd, 2),
                ID_IV_OFF_SET => apply_offset(hwnd),
                ID_IV_PIXEL => apply_pixel(hwnd),
                ID_IV_PIXEL_SAMPLE => apply_pixel_sample(hwnd),
                ID_IV_TOL_SET => apply_tol(hwnd),
                // IDCANCEL (2) arrives when Esc is pressed via the
                // dialog message loop.
                2 => {
                    let _ = DestroyWindow(hwnd);
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
            // Charcoal theme: light text on the window's charcoal
            // background. Push buttons ignore the colours, but
            // group boxes take their caption and frame from them.
            let hdc = windows::Win32::Graphics::Gdi::HDC(wparam.0 as *mut c_void);
            SetTextColor(hdc, COLORREF(0x00F2F2F2));
            SetBkMode(hdc, TRANSPARENT);
            LRESULT(settings_bg_brush().0 as isize)
        }
        WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => {
            let hdc = windows::Win32::Graphics::Gdi::HDC(wparam.0 as *mut c_void);
            SetTextColor(hdc, COLORREF(0x00F2F2F2));
            SetBkColor(hdc, COLORREF(0x00262626));
            LRESULT(edit_bg_brush().0 as isize)
        }
        WM_DRAWITEM => {
            let dis = unsafe { &*(lparam.0 as *const DRAWITEMSTRUCT) };
            draw_run_button(dis);
            LRESULT(1)
        }
        WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            DIALOG_OPEN.store(false, Ordering::SeqCst);
            RESYNC_DETECTOR.store(true, Ordering::SeqCst);
            INTERVAL_HWND.store(0, Ordering::SeqCst);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

/// The caption of a mouse-button choice; the current one is ticked.
pub(crate) fn button_caption(b: ClickButton, current: ClickButton) -> String {
    if b == current {
        format!("✓ {}", b.label())
    } else {
        b.label().to_string()
    }
}

pub(crate) fn jitter_caption() -> &'static str {
    if JITTER_ON.load(Ordering::SeqCst) {
        "Jitter: On"
    } else {
        "Jitter: Off"
    }
}

pub(crate) fn mode_caption() -> String {
    format!("Mode: {}", current_mode().label())
}

pub(crate) fn stopkey_caption() -> String {
    let vk = STOP_VK.load(Ordering::SeqCst);
    if vk == 0 {
        "Stop key: none".to_string()
    } else {
        format!("Stop key: {}", key_name(vk))
    }
}

pub(crate) fn hotkey_caption() -> String {
    if HOTKEY_MODE.load(Ordering::SeqCst) {
        "Hotkeys: On".to_string()
    } else {
        "Hotkeys: Off".to_string()
    }
}

/// The top bar's Start button caption: ticked while a run is on.
pub(crate) fn top_start_caption() -> String {
    if lock_engine().is_clicking_now() {
        "Start ✓".to_string()
    } else {
        "Start".to_string()
    }
}

pub(crate) fn delay_caption() -> String {
    let end = *delay_end()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    match end {
        Some(end) => {
            let secs = end.saturating_duration_since(Instant::now()).as_secs();
            format!("Starts in ~{} min (cancel)", (secs / 60).max(1))
        }
        None => "Start timer".to_string(),
    }
}

pub(crate) fn update_caption() -> &'static str {
    if CHECK_UPDATES.load(Ordering::SeqCst) {
        "Check for updates at launch: On"
    } else {
        "Check for updates at launch: Off"
    }
}

pub(crate) fn fs_caption() -> String {
    if FS_PAUSE.load(Ordering::SeqCst) {
        "Fullscreen pause: On".to_string()
    } else {
        "Fullscreen pause: Off".to_string()
    }
}

pub(crate) fn fg_caption() -> String {
    if FG_RULE.load(Ordering::SeqCst) {
        "App rule: On".to_string()
    } else {
        "App rule: Off".to_string()
    }
}

pub fn fg_label_caption() -> String {
    let exe = fg_exe()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone();
    if exe.is_empty() {
        "Foreground app: (none picked)".to_string()
    } else {
        format!("Foreground app: {exe}")
    }
}

pub(crate) fn pos_caption() -> String {
    format!("Target: {}", target_mode().label())
}

pub(crate) fn launch_caption() -> &'static str {
    if START_ON_LAUNCH.load(Ordering::SeqCst) {
        "Start on launch: On"
    } else {
        "Start on launch: Off"
    }
}

pub(crate) fn action_caption() -> String {
    format!("Action: {}", current_action().label())
}

pub(crate) fn alt_caption() -> &'static str {
    if ALTERNATE.load(Ordering::SeqCst) {
        "Alternate buttons: On"
    } else {
        "Alternate buttons: Off"
    }
}

pub(crate) fn repeat_caption() -> String {
    format!("Repeat key: {}", key_name(REPEAT_VK.load(Ordering::SeqCst)))
}

pub(crate) fn drag_caption() -> &'static str {
    if DRAG_SET.load(Ordering::SeqCst) {
        "Drag points set ✓"
    } else {
        "Set drag points"
    }
}

pub(crate) fn random_caption() -> &'static str {
    if RANDOM_ON.load(Ordering::SeqCst) {
        "Random: On"
    } else {
        "Random: Off"
    }
}

pub(crate) fn ramp_caption() -> &'static str {
    if RAMP_ON.load(Ordering::SeqCst) {
        "Ramp: On"
    } else {
        "Ramp: Off"
    }
}

/// The settings window's outer width on every page.
pub(crate) const SETTINGS_WIDTH: i32 = 440;

/// The settings window's outer height for a page (Clicking is the
/// everyday view, Targeting the targeting rows, Advanced the
/// automation rows moved off the first page).
pub(crate) fn page_outer_height(page: u32) -> i32 {
    match page {
        0 => 530,
        2 => 610,
        3 => 510,
        _ => 428,
    }
}

pub(crate) fn page_caption(page: u32) -> String {
    let name = match page {
        0 => "Clicking",
        1 => "Action",
        2 => "Targeting",
        _ => "Advanced",
    };
    if CURRENT_PAGE.load(Ordering::SeqCst) == page {
        format!("✓ {name}")
    } else {
        name.to_string()
    }
}

pub(crate) fn pick_caption() -> String {
    if LOCK_SET.load(Ordering::SeqCst) {
        format!(
            "Pick lock point ✓ ({}, {})",
            LOCK_X.load(Ordering::SeqCst),
            LOCK_Y.load(Ordering::SeqCst)
        )
    } else {
        "Pick lock point…".to_string()
    }
}

pub(crate) fn winrel_caption() -> &'static str {
    if LOCK_REL.load(Ordering::SeqCst) {
        "Window-relative: On"
    } else {
        "Window-relative: Off"
    }
}

pub(crate) fn region_caption() -> &'static str {
    if REGION_GUARD.load(Ordering::SeqCst) {
        "Region guard: On"
    } else {
        "Region guard: Off"
    }
}

pub(crate) fn seq_caption() -> String {
    let n = SEQ_COUNT.load(Ordering::SeqCst);
    if n > 0 {
        format!("Set sequence ✓ ({n} points)")
    } else {
        "Set sequence points".to_string()
    }
}

pub(crate) fn slot_coords_caption(i: usize) -> String {
    if SLOT_SET[i].load(Ordering::SeqCst) {
        format!(
            "{}, {}",
            SLOT_X[i].load(Ordering::SeqCst),
            SLOT_Y[i].load(Ordering::SeqCst)
        )
    } else {
        "— empty —".to_string()
    }
}

pub(crate) fn pixel_caption() -> &'static str {
    if PIXEL_CHECK.load(Ordering::SeqCst) {
        "Pixel check: On"
    } else {
        "Pixel check: Off"
    }
}

pub(crate) fn sample_caption() -> String {
    if PIXEL_SET.load(Ordering::SeqCst) {
        format!("Sampled #{:06X}", PIXEL_RGB.load(Ordering::SeqCst))
    } else {
        "Sample colour".to_string()
    }
}

/// Repaint the button-row and jitter captions after a change.
pub(crate) fn relabel_interval_controls(hwnd: HWND) {
    unsafe {
        for (id, b) in [
            (ID_IV_BTN_LEFT, ClickButton::Left),
            (ID_IV_BTN_RIGHT, ClickButton::Right),
            (ID_IV_BTN_MIDDLE, ClickButton::Middle),
        ] {
            if let Ok(btn) = GetDlgItem(Some(hwnd), id as i32) {
                let t = wide(&button_caption(b, current_button()));
                let _ = SetWindowTextW(btn, PCWSTR(t.as_ptr()));
            }
        }
        if let Ok(jb) = GetDlgItem(Some(hwnd), ID_IV_JITTER as i32) {
            let t = wide(jitter_caption());
            let _ = SetWindowTextW(jb, PCWSTR(t.as_ptr()));
        }
        if let Ok(mb) = GetDlgItem(Some(hwnd), ID_IV_MODE as i32) {
            let t = wide(&mode_caption());
            let _ = SetWindowTextW(mb, PCWSTR(t.as_ptr()));
        }
        if let Ok(pb) = GetDlgItem(Some(hwnd), ID_IV_POS as i32) {
            let t = wide(&pos_caption());
            let _ = SetWindowTextW(pb, PCWSTR(t.as_ptr()));
        }
        if let Ok(lb) = GetDlgItem(Some(hwnd), ID_IV_LAUNCH as i32) {
            let t = wide(launch_caption());
            let _ = SetWindowTextW(lb, PCWSTR(t.as_ptr()));
        }
        if let Ok(sb) = GetDlgItem(Some(hwnd), ID_IV_STOPKEY as i32) {
            let t = wide(&stopkey_caption());
            let _ = SetWindowTextW(sb, PCWSTR(t.as_ptr()));
        }
        if let Ok(hb) = GetDlgItem(Some(hwnd), ID_IV_HOTKEY as i32) {
            let t = wide(&hotkey_caption());
            let _ = SetWindowTextW(hb, PCWSTR(t.as_ptr()));
        }
        if let Ok(db) = GetDlgItem(Some(hwnd), ID_IV_DELAY as i32) {
            let t = wide(&delay_caption());
            let _ = SetWindowTextW(db, PCWSTR(t.as_ptr()));
        }
        if let Ok(ub) = GetDlgItem(Some(hwnd), ID_IV_UPDATE as i32) {
            let t = wide(update_caption());
            let _ = SetWindowTextW(ub, PCWSTR(t.as_ptr()));
        }
        if let Ok(fb) = GetDlgItem(Some(hwnd), ID_IV_FS as i32) {
            let t = wide(&fs_caption());
            let _ = SetWindowTextW(fb, PCWSTR(t.as_ptr()));
        }
        if let Ok(fb) = GetDlgItem(Some(hwnd), ID_IV_FG as i32) {
            let t = wide(&fg_caption());
            let _ = SetWindowTextW(fb, PCWSTR(t.as_ptr()));
        }
        if let Ok(fl) = GetDlgItem(Some(hwnd), ID_IV_FG_LABEL as i32) {
            let t = wide(&fg_label_caption());
            let _ = SetWindowTextW(fl, PCWSTR(t.as_ptr()));
        }
        if let Ok(ab) = GetDlgItem(Some(hwnd), ID_IV_ACTION as i32) {
            let t = wide(&action_caption());
            let _ = SetWindowTextW(ab, PCWSTR(t.as_ptr()));
        }
        if let Ok(tb) = GetDlgItem(Some(hwnd), ID_IV_ALT as i32) {
            let t = wide(alt_caption());
            let _ = SetWindowTextW(tb, PCWSTR(t.as_ptr()));
        }
        if let Ok(rb) = GetDlgItem(Some(hwnd), ID_IV_REPEAT as i32) {
            let t = wide(&repeat_caption());
            let _ = SetWindowTextW(rb, PCWSTR(t.as_ptr()));
        }
        if let Ok(db) = GetDlgItem(Some(hwnd), ID_IV_DRAG as i32) {
            let t = wide(drag_caption());
            let _ = SetWindowTextW(db, PCWSTR(t.as_ptr()));
        }
        if let Ok(rb) = GetDlgItem(Some(hwnd), ID_IV_RANDOM as i32) {
            let t = wide(random_caption());
            let _ = SetWindowTextW(rb, PCWSTR(t.as_ptr()));
        }
        if let Ok(rb) = GetDlgItem(Some(hwnd), ID_IV_RAMP as i32) {
            let t = wide(ramp_caption());
            let _ = SetWindowTextW(rb, PCWSTR(t.as_ptr()));
        }
        for (id, page) in [
            (ID_IV_PAGE_CLICK, 0),
            (ID_IV_PAGE_ACTION, 1),
            (ID_IV_PAGE_TARGET, 2),
            (ID_IV_PAGE_ADV, 3),
        ] {
            if let Ok(pb) = GetDlgItem(Some(hwnd), id as i32) {
                let t = wide(&page_caption(page));
                let _ = SetWindowTextW(pb, PCWSTR(t.as_ptr()));
            }
        }
        if let Ok(kn) = GetDlgItem(Some(hwnd), ID_IV_TOP_KEYNAME as i32) {
            let t = wide(&key_name(KEYBIND_VK.load(Ordering::SeqCst)));
            let _ = SetWindowTextW(kn, PCWSTR(t.as_ptr()));
        }
        if let Ok(sb) = GetDlgItem(Some(hwnd), ID_IV_TOP_START as i32) {
            let t = wide(&top_start_caption());
            let _ = SetWindowTextW(sb, PCWSTR(t.as_ptr()));
            let _ = InvalidateRect(Some(sb), None, true);
        }
        if let Ok(sb) = GetDlgItem(Some(hwnd), ID_IV_TOP_STOP as i32) {
            let _ = InvalidateRect(Some(sb), None, true);
        }
        if let Ok(pb) = GetDlgItem(Some(hwnd), ID_IV_PICK_LOCK as i32) {
            let t = wide(&pick_caption());
            let _ = SetWindowTextW(pb, PCWSTR(t.as_ptr()));
        }
        if let Ok(wb) = GetDlgItem(Some(hwnd), ID_IV_WINREL as i32) {
            let t = wide(winrel_caption());
            let _ = SetWindowTextW(wb, PCWSTR(t.as_ptr()));
        }
        if let Ok(gb) = GetDlgItem(Some(hwnd), ID_IV_REGION as i32) {
            let t = wide(region_caption());
            let _ = SetWindowTextW(gb, PCWSTR(t.as_ptr()));
        }
        if let Ok(sb) = GetDlgItem(Some(hwnd), ID_IV_SEQ_SET as i32) {
            let t = wide(&seq_caption());
            let _ = SetWindowTextW(sb, PCWSTR(t.as_ptr()));
        }
        for (id, i) in [
            (ID_IV_SLOT1_COORDS, 0),
            (ID_IV_SLOT2_COORDS, 1),
            (ID_IV_SLOT3_COORDS, 2),
        ] {
            if let Ok(cb) = GetDlgItem(Some(hwnd), id as i32) {
                let t = wide(&slot_coords_caption(i));
                let _ = SetWindowTextW(cb, PCWSTR(t.as_ptr()));
            }
        }
        if let Ok(xb) = GetDlgItem(Some(hwnd), ID_IV_PIXEL as i32) {
            let t = wide(pixel_caption());
            let _ = SetWindowTextW(xb, PCWSTR(t.as_ptr()));
        }
        if let Ok(sb) = GetDlgItem(Some(hwnd), ID_IV_PIXEL_SAMPLE as i32) {
            let t = wide(&sample_caption());
            let _ = SetWindowTextW(sb, PCWSTR(t.as_ptr()));
        }
    }
}

/// Apply a mouse-button choice: persists at once, the window stays
/// open (unlike the interval presets, which close it).
pub(crate) fn apply_button(hwnd: HWND, b: ClickButton) {
    BUTTON.store(button_u32(b), Ordering::SeqCst);
    save_config(current_config());
    relabel_interval_controls(hwnd);
    unsafe {
        let _ = SetFocus(Some(hwnd));
    }
}

pub(crate) fn apply_jitter(hwnd: HWND) {
    let on = !JITTER_ON.load(Ordering::SeqCst);
    JITTER_ON.store(on, Ordering::SeqCst);
    save_config(current_config());
    relabel_interval_controls(hwnd);
    unsafe {
        let _ = SetFocus(Some(hwnd));
    }
}

pub(crate) fn apply_mode(hwnd: HWND) {
    let next = match current_mode() {
        ClickMode::Click => ClickMode::Hold,
        ClickMode::Hold => ClickMode::Momentary,
        ClickMode::Momentary => ClickMode::Click,
    };
    MODE.store(mode_u32(next), Ordering::SeqCst);
    save_config(current_config());
    relabel_interval_controls(hwnd);
    unsafe {
        let _ = SetFocus(Some(hwnd));
    }
}

/// Cycle the target mode: Follow → Locked → Sequence → Follow.
pub(crate) fn apply_pos(hwnd: HWND) {
    let next = match target_mode() {
        TargetMode::Follow => TargetMode::Locked,
        TargetMode::Locked => TargetMode::Sequence,
        TargetMode::Sequence => TargetMode::Follow,
    };
    TARGET_MODE.store(target_u32(next), Ordering::SeqCst);
    save_config(current_config());
    relabel_interval_controls(hwnd);
    unsafe {
        let _ = SetFocus(Some(hwnd));
    }
}

pub(crate) fn apply_launch(hwnd: HWND) {
    let on = !START_ON_LAUNCH.load(Ordering::SeqCst);
    START_ON_LAUNCH.store(on, Ordering::SeqCst);
    save_config(current_config());
    relabel_interval_controls(hwnd);
    unsafe {
        let _ = SetFocus(Some(hwnd));
    }
}

/// Stop key: capture a key (or mouse side button) for it, using
/// the same capture window as the keybind.
pub(crate) fn apply_stopkey(hwnd: HWND) {
    unsafe {
        let parent = GetParent(hwnd).unwrap_or(hwnd);
        let _ = DestroyWindow(hwnd);
        open_capture(parent, 2);
    }
}

pub(crate) fn apply_hotkey(hwnd: HWND) {
    HOTKEY_MODE.fetch_not(Ordering::SeqCst);
    save_config(current_config());
    if let Some(main) = main_hwnd() {
        register_hotkeys(main);
    }
    relabel_interval_controls(hwnd);
    unsafe {
        let _ = SetFocus(Some(hwnd));
    }
}

/// Delayed start: arm the one-shot timer from the minutes edit,
/// or cancel it when one is already counting down.
pub(crate) fn apply_delay(hwnd: HWND) {
    let armed = delay_end()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .is_some();
    if armed {
        cancel_delay();
        relabel_interval_controls(hwnd);
        unsafe {
            let _ = SetFocus(Some(hwnd));
        }
        return;
    }
    let parsed = read_edit_u32(hwnd, ID_IV_DELAY_EDIT);
    match parsed {
        Some(mins) if is_valid_delay_minutes(mins) => {
            *delay_end()
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()) =
                Some(Instant::now() + Duration::from_secs(u64::from(mins) * 60));
            if let Some(main) = main_hwnd() {
                unsafe {
                    let _ = SetTimer(
                        Some(main),
                        ID_DELAY_TIMER,
                        mins.saturating_mul(60_000),
                        None,
                    );
                }
            }
            relabel_interval_controls(hwnd);
            unsafe {
                let _ = SetFocus(Some(hwnd));
            }
        }
        _ => {
            warn(
                hwnd,
                "Enter a delay of 1 to 1440 minutes (whole numbers only).",
            );
            unsafe {
                let _ = SetFocus(Some(hwnd));
            }
        }
    }
}

pub(crate) fn apply_update(hwnd: HWND) {
    CHECK_UPDATES.fetch_not(Ordering::SeqCst);
    save_config(current_config());
    relabel_interval_controls(hwnd);
    unsafe {
        let _ = SetFocus(Some(hwnd));
    }
}

/// Save the current settings under the name in the profile box.
pub(crate) fn apply_prof_save(hwnd: HWND) {
    let name = sanitize_slot_name(&read_edit_text(hwnd, ID_IV_PROF_NAME));
    match save_profile(&name) {
        Some(_) if !name.is_empty() => unsafe {
            if let Ok(edit) = GetDlgItem(Some(hwnd), ID_IV_PROF_NAME as i32) {
                let t = wide(&name);
                let _ = SetWindowTextW(edit, PCWSTR(t.as_ptr()));
            }
            let _ = SetFocus(Some(hwnd));
        },
        _ => warn(
            hwnd,
            "Enter a profile name (letters, numbers, spaces) to save under.",
        ),
    }
}

/// Load the profile named in the profile box into the live settings.
pub(crate) fn apply_prof_load(hwnd: HWND) {
    let name = sanitize_slot_name(&read_edit_text(hwnd, ID_IV_PROF_NAME));
    match apply_profile(&name) {
        Ok(()) => {
            relabel_interval_controls(hwnd);
            unsafe {
                let _ = SetFocus(Some(hwnd));
            }
        }
        Err(e) => warn(hwnd, &e),
    }
}

pub(crate) fn apply_fs(hwnd: HWND) {
    FS_PAUSE.fetch_not(Ordering::SeqCst);
    save_config(current_config());
    relabel_interval_controls(hwnd);
    unsafe {
        let _ = SetFocus(Some(hwnd));
    }
}

pub(crate) fn apply_fg(hwnd: HWND) {
    FG_RULE.fetch_not(Ordering::SeqCst);
    save_config(current_config());
    relabel_interval_controls(hwnd);
    unsafe {
        let _ = SetFocus(Some(hwnd));
    }
}

/// Pick the foreground-rule app from the running windows.
pub(crate) fn apply_fg_pick(hwnd: HWND) {
    unsafe {
        let parent = GetParent(hwnd).unwrap_or(hwnd);
        let _ = DestroyWindow(hwnd);
        open_app_picker(parent);
    }
}

pub(crate) fn apply_action(hwnd: HWND) {
    let next = match current_action() {
        ClickAction::Single => ClickAction::Double,
        ClickAction::Double => ClickAction::Burst,
        ClickAction::Burst => ClickAction::Scroll,
        ClickAction::Scroll => ClickAction::Key,
        ClickAction::Key => ClickAction::Drag,
        ClickAction::Drag => ClickAction::Single,
    };
    ACTION.store(action_u32(next), Ordering::SeqCst);
    save_config(current_config());
    relabel_interval_controls(hwnd);
    unsafe {
        let _ = SetFocus(Some(hwnd));
    }
}

pub(crate) fn apply_alt(hwnd: HWND) {
    let on = !ALTERNATE.load(Ordering::SeqCst);
    ALTERNATE.store(on, Ordering::SeqCst);
    save_config(current_config());
    relabel_interval_controls(hwnd);
    unsafe {
        let _ = SetFocus(Some(hwnd));
    }
}

/// Read one numeric edit control in the settings window.
pub(crate) fn read_edit_u32(hwnd: HWND, id: usize) -> Option<u32> {
    let edit = unsafe { GetDlgItem(Some(hwnd), id as i32) }.ok()?;
    let mut buf = [0u16; 16];
    let n = unsafe { GetWindowTextW(edit, &mut buf) };
    if n <= 0 {
        return None;
    }
    String::from_utf16_lossy(&buf[..n as usize])
        .trim()
        .parse::<u32>()
        .ok()
}

/// Read one signed numeric edit control (for the scroll amount,
/// which may be negative).
pub(crate) fn read_edit_i32(hwnd: HWND, id: usize) -> Option<i32> {
    let edit = unsafe { GetDlgItem(Some(hwnd), id as i32) }.ok()?;
    let mut buf = [0u16; 16];
    let n = unsafe { GetWindowTextW(edit, &mut buf) };
    if n <= 0 {
        return None;
    }
    String::from_utf16_lossy(&buf[..n as usize])
        .trim()
        .parse::<i32>()
        .ok()
}

/// Apply the four numeric action fields (burst clicks, burst gap,
/// button-down time, scroll notches) at once; all must be valid,
/// or nothing changes and a warning explains the ranges.
pub(crate) fn apply_numbers(hwnd: HWND) {
    let burst = read_edit_u32(hwnd, ID_IV_BURST_EDIT);
    let gap = read_edit_u32(hwnd, ID_IV_GAP_EDIT);
    let press = read_edit_u32(hwnd, ID_IV_PRESS_EDIT);
    let scroll = read_edit_i32(hwnd, ID_IV_SCROLL_EDIT);
    let valid = matches!(burst, Some(n) if is_valid_burst_clicks(n))
        && matches!(gap, Some(n) if is_valid_burst_gap(n))
        && matches!(press, Some(n) if is_valid_press_ms(n))
        && matches!(scroll, Some(n) if is_valid_scroll_amount(n));
    if valid {
        BURST_CLICKS.store(burst.unwrap_or_default(), Ordering::SeqCst);
        BURST_GAP_MS.store(gap.unwrap_or_default(), Ordering::SeqCst);
        PRESS_MS.store(press.unwrap_or_default(), Ordering::SeqCst);
        SCROLL_AMT.store(scroll.unwrap_or_default(), Ordering::SeqCst);
        save_config(current_config());
        unsafe {
            let _ = SetFocus(Some(hwnd));
        }
    } else {
        let text = wide(
            "Burst: 1 to 100 clicks. Gap: 1 to 1000 ms. Down: 0 to 1000 ms (0 = instant). Scroll: -10 to 10 notches, not 0.",
        );
        let title = wide("TrayClick — Settings");
        unsafe {
            MessageBoxW(
                Some(hwnd),
                PCWSTR(text.as_ptr()),
                PCWSTR(title.as_ptr()),
                MB_OK | MB_ICONWARNING,
            );
        }
    }
}

pub(crate) fn apply_random(hwnd: HWND) {
    let on = !RANDOM_ON.load(Ordering::SeqCst);
    RANDOM_ON.store(on, Ordering::SeqCst);
    save_config(current_config());
    relabel_interval_controls(hwnd);
    unsafe {
        let _ = SetFocus(Some(hwnd));
    }
}

pub(crate) fn apply_ramp(hwnd: HWND) {
    let on = !RAMP_ON.load(Ordering::SeqCst);
    RAMP_ON.store(on, Ordering::SeqCst);
    save_config(current_config());
    relabel_interval_controls(hwnd);
    unsafe {
        let _ = SetFocus(Some(hwnd));
    }
}

/// Apply the timing fields (random-range max, ramp target, ramp
/// duration) at once; all must be valid, or nothing changes.
pub(crate) fn apply_timing(hwnd: HWND) {
    let max = read_edit_u32(hwnd, ID_IV_MAX_EDIT);
    let to = read_edit_u32(hwnd, ID_IV_RAMP_TO_EDIT);
    let secs = read_edit_u32(hwnd, ID_IV_RAMP_SECS_EDIT);
    let valid = matches!(max, Some(n) if n == 0 || is_valid_interval(n))
        && matches!(to, Some(n) if n == 0 || is_valid_interval(n))
        && matches!(secs, Some(n) if is_valid_ramp_seconds(n));
    if valid {
        INTERVAL_MAX_MS.store(max.unwrap_or_default(), Ordering::SeqCst);
        RAMP_TO_MS.store(to.unwrap_or_default(), Ordering::SeqCst);
        RAMP_SECONDS.store(secs.unwrap_or_default(), Ordering::SeqCst);
        save_config(current_config());
        unsafe {
            let _ = SetFocus(Some(hwnd));
        }
    } else {
        let text =
            wide("Max and Ramp-to: 0 (unset) or 1 to 60000 ms. Ramp duration: 1 to 86400 seconds.");
        let title = wide("TrayClick — Settings");
        unsafe {
            MessageBoxW(
                Some(hwnd),
                PCWSTR(text.as_ptr()),
                PCWSTR(title.as_ptr()),
                MB_OK | MB_ICONWARNING,
            );
        }
    }
}

/// Set the auto-stop limit from the edit control (0 = no limit).
/// Like the other toggles this applies at once and keeps the
/// window open; only a bad value interrupts, with a warning.
pub(crate) fn apply_limit(hwnd: HWND) {
    let mut ok = false;
    if let Ok(edit) = unsafe { GetDlgItem(Some(hwnd), ID_IV_LIMIT_EDIT as i32) } {
        let mut buf = [0u16; 16];
        let n = unsafe { GetWindowTextW(edit, &mut buf) };
        if n > 0 {
            let text = String::from_utf16_lossy(&buf[..n as usize]);
            if let Ok(v) = text.trim().parse::<u32>() {
                if is_valid_limit(v) {
                    LIMIT_CLICKS.store(v, Ordering::SeqCst);
                    save_config(current_config());
                    ok = true;
                }
            }
        }
    }
    if ok {
        unsafe {
            let _ = SetFocus(Some(hwnd));
        }
    } else {
        let text = wide("Enter a whole number of clicks from 0 (no limit) to 100000000.");
        let title = wide("TrayClick — Settings");
        unsafe {
            MessageBoxW(
                Some(hwnd),
                PCWSTR(text.as_ptr()),
                PCWSTR(title.as_ptr()),
                MB_OK | MB_ICONWARNING,
            );
        }
    }
}

/// Set the auto-stop time limit from the edit control (0 = no
/// limit). Mirrors `apply_limit`: applies at once and keeps the
/// window open; only a bad value interrupts, with a warning.
pub(crate) fn apply_limit_seconds(hwnd: HWND) {
    let mut ok = false;
    if let Ok(edit) = unsafe { GetDlgItem(Some(hwnd), ID_IV_LIMIT_SEC_EDIT as i32) } {
        let mut buf = [0u16; 16];
        let n = unsafe { GetWindowTextW(edit, &mut buf) };
        if n > 0 {
            let text = String::from_utf16_lossy(&buf[..n as usize]);
            if let Ok(v) = text.trim().parse::<u32>() {
                if is_valid_limit_seconds(v) {
                    LIMIT_SECONDS.store(v, Ordering::SeqCst);
                    save_config(current_config());
                    ok = true;
                }
            }
        }
    }
    if ok {
        unsafe {
            let _ = SetFocus(Some(hwnd));
        }
    } else {
        let text = wide("Enter a whole number of seconds from 0 (no limit) to 604800.");
        let title = wide("TrayClick — Settings");
        unsafe {
            MessageBoxW(
                Some(hwnd),
                PCWSTR(text.as_ptr()),
                PCWSTR(title.as_ptr()),
                MB_OK | MB_ICONWARNING,
            );
        }
    }
}

/// Owner-draw the top bar's Start/Stop buttons: Start is a red
/// fill with a brighter red border and white text; Stop is the
/// charcoal background with a red border and red text.
pub(crate) fn draw_run_button(dis: &DRAWITEMSTRUCT) {
    let start = dis.CtlID as usize == ID_IV_TOP_START;
    unsafe {
        let hdc = dis.hDC;
        let rc = dis.rcItem;
        if start {
            FillRect(hdc, &rc, start_fill_brush());
        } else {
            FillRect(hdc, &rc, settings_bg_brush());
        }
        FrameRect(hdc, &rc, accent_brush());
        let mut buf = [0u16; 32];
        let n = GetWindowTextW(dis.hwndItem, &mut buf);
        if n > 0 {
            SetBkMode(hdc, TRANSPARENT);
            SetTextColor(
                hdc,
                if start {
                    COLORREF(0x00FF_FFFF)
                } else {
                    COLORREF(0x004D_48E5)
                },
            );
            let mut text_rc = rc;
            DrawTextW(
                hdc,
                &mut buf[..n as usize],
                &mut text_rc,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
        }
    }
}

/// Read a free-text edit control (slot names allow letters and
/// spaces, so the numeric readers do not apply).
pub(crate) fn read_edit_text(hwnd: HWND, id: usize) -> String {
    let Ok(edit) = (unsafe { GetDlgItem(Some(hwnd), id as i32) }) else {
        return String::new();
    };
    let mut buf = [0u16; 40];
    let n = unsafe { GetWindowTextW(edit, &mut buf) };
    if n <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..n as usize])
}

pub(crate) fn warn(hwnd: HWND, msg: &str) {
    let text = wide(msg);
    let title = wide("TrayClick — Settings");
    unsafe {
        MessageBoxW(
            Some(hwnd),
            PCWSTR(text.as_ptr()),
            PCWSTR(title.as_ptr()),
            MB_OK | MB_ICONWARNING,
        );
    }
}

pub(crate) fn apply_winrel(hwnd: HWND) {
    let on = !LOCK_REL.load(Ordering::SeqCst);
    LOCK_REL.store(on, Ordering::SeqCst);
    save_config(current_config());
    relabel_interval_controls(hwnd);
    unsafe {
        let _ = SetFocus(Some(hwnd));
    }
}

pub(crate) fn apply_region(hwnd: HWND) {
    let on = !REGION_GUARD.load(Ordering::SeqCst);
    REGION_GUARD.store(on, Ordering::SeqCst);
    save_config(current_config());
    relabel_interval_controls(hwnd);
    unsafe {
        let _ = SetFocus(Some(hwnd));
    }
}

pub(crate) fn apply_pixel(hwnd: HWND) {
    let on = !PIXEL_CHECK.load(Ordering::SeqCst);
    PIXEL_CHECK.store(on, Ordering::SeqCst);
    save_config(current_config());
    relabel_interval_controls(hwnd);
    unsafe {
        let _ = SetFocus(Some(hwnd));
    }
}

/// Sample the colour the pixel check watches: the pixel at the
/// lock point when one is resolved, else at the cursor. The
/// settings window is up when this runs, so in practice the
/// cursor is over this window — pick a lock point first, then
/// sample (the sample reads the lock point, under the window).
pub(crate) fn apply_pixel_sample(hwnd: HWND) {
    let (x, y) = if LOCK_SET.load(Ordering::SeqCst) || target_mode() != TargetMode::Follow {
        locked_point()
    } else {
        cursor_pos().unwrap_or((0, 0))
    };
    match sample_pixel(x, y) {
        Some(rgb) => {
            PIXEL_RGB.store(rgb, Ordering::SeqCst);
            PIXEL_SET.store(true, Ordering::SeqCst);
            save_config(current_config());
            relabel_interval_controls(hwnd);
            unsafe {
                let _ = SetFocus(Some(hwnd));
            }
        }
        None => warn(hwnd, "Could not read a pixel at that point."),
    }
}

pub(crate) fn apply_tol(hwnd: HWND) {
    match read_edit_u32(hwnd, ID_IV_TOL_EDIT) {
        Some(n) if is_valid_pixel_tol(n) => {
            PIXEL_TOL.store(n, Ordering::SeqCst);
            save_config(current_config());
            unsafe {
                let _ = SetFocus(Some(hwnd));
            }
        }
        _ => warn(hwnd, "Tolerance: a whole number from 0 to 64."),
    }
}

pub(crate) fn apply_offset(hwnd: HWND) {
    let x = read_edit_i32(hwnd, ID_IV_OFF_X_EDIT);
    let y = read_edit_i32(hwnd, ID_IV_OFF_Y_EDIT);
    let valid =
        matches!(x, Some(v) if is_valid_offset(v)) && matches!(y, Some(v) if is_valid_offset(v));
    if valid {
        OFFSET_X.store(x.unwrap_or_default(), Ordering::SeqCst);
        OFFSET_Y.store(y.unwrap_or_default(), Ordering::SeqCst);
        save_config(current_config());
        unsafe {
            let _ = SetFocus(Some(hwnd));
        }
    } else {
        warn(hwnd, "Offset: whole numbers from -200 to 200 on each axis.");
    }
}

pub(crate) fn apply_seq_clear(hwnd: HWND) {
    SEQ_COUNT.store(0, Ordering::SeqCst);
    save_config(current_config());
    relabel_interval_controls(hwnd);
    unsafe {
        let _ = SetFocus(Some(hwnd));
    }
}

pub(crate) const SLOT_NAME_IDS: [usize; 3] = [ID_IV_SLOT1_NAME, ID_IV_SLOT2_NAME, ID_IV_SLOT3_NAME];

/// Save a slot: the current lock point when one is set, else the
/// cursor position, under the (sanitized) name in its edit box.
pub(crate) fn apply_slot_save(hwnd: HWND, i: usize) {
    let point = if LOCK_SET.load(Ordering::SeqCst) {
        Some((LOCK_X.load(Ordering::SeqCst), LOCK_Y.load(Ordering::SeqCst)))
    } else {
        cursor_pos()
    };
    let Some((x, y)) = point else { return };
    let name = sanitize_slot_name(&read_edit_text(hwnd, SLOT_NAME_IDS[i]));
    SLOT_X[i].store(x, Ordering::SeqCst);
    SLOT_Y[i].store(y, Ordering::SeqCst);
    SLOT_SET[i].store(true, Ordering::SeqCst);
    {
        let mut names = slot_names()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        names[i] = name.clone();
    }
    save_config(current_config());
    // Show the sanitized name back, so the box always matches
    // what is stored.
    unsafe {
        if let Ok(edit) = GetDlgItem(Some(hwnd), SLOT_NAME_IDS[i] as i32) {
            let t = wide(&name);
            let _ = SetWindowTextW(edit, PCWSTR(t.as_ptr()));
        }
        let _ = SetFocus(Some(hwnd));
    }
    relabel_interval_controls(hwnd);
}

/// Use a slot: it becomes the lock point and the target switches
/// to Locked. An empty slot just explains itself.
pub(crate) fn apply_slot_use(hwnd: HWND, i: usize) {
    if !SLOT_SET[i].load(Ordering::SeqCst) {
        warn(
            hwnd,
            "That slot is empty. Save the lock point (or the cursor position) into it first.",
        );
        return;
    }
    LOCK_X.store(SLOT_X[i].load(Ordering::SeqCst), Ordering::SeqCst);
    LOCK_Y.store(SLOT_Y[i].load(Ordering::SeqCst), Ordering::SeqCst);
    LOCK_SET.store(true, Ordering::SeqCst);
    LOCK_REL.store(false, Ordering::SeqCst);
    LOCK_HWND.store(0, Ordering::SeqCst);
    TARGET_MODE.store(target_u32(TargetMode::Locked), Ordering::SeqCst);
    save_config(current_config());
    relabel_interval_controls(hwnd);
    unsafe {
        let _ = SetFocus(Some(hwnd));
    }
}

/// Show one settings page: hide the other pages' controls, size
/// the window for the page, and park the footer text and the
/// page buttons at the bottom. The window remembers its page
/// across opens (item 49, partial — remembering the window
/// position itself lands in slice 7).
pub(crate) fn show_page(hwnd: HWND, page: u32) {
    CURRENT_PAGE.store(page, Ordering::SeqCst);
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            None,
            0,
            0,
            SETTINGS_WIDTH,
            page_outer_height(page),
            SWP_NOMOVE | SWP_NOZORDER,
        );
        {
            let controls = page_controls()
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            for (raw, p) in controls.iter() {
                let h = HWND(*raw as isize as *mut c_void);
                let _ = ShowWindow(h, if *p == page { SW_SHOW } else { SW_HIDE });
            }
        }
        let mut rc = RECT::default();
        if GetClientRect(hwnd, &mut rc).is_ok() {
            if let Ok(footer) = GetDlgItem(Some(hwnd), ID_IV_FOOTER as i32) {
                let _ = SetWindowPos(footer, None, 16, rc.bottom - 70, 392, 28, SWP_NOZORDER);
            }
            // The page buttons form a footer row (0.11.0; they
            // were tabs at the top before).
            for (id, x, w) in [
                (ID_IV_PAGE_CLICK, 16, 93),
                (ID_IV_PAGE_ACTION, 115, 93),
                (ID_IV_PAGE_TARGET, 214, 93),
                (ID_IV_PAGE_ADV, 313, 95),
            ] {
                if let Ok(btn) = GetDlgItem(Some(hwnd), id as i32) {
                    let _ = SetWindowPos(btn, None, x, rc.bottom - 34, w, 26, SWP_NOZORDER);
                }
            }
        }
    }
    relabel_interval_controls(hwnd);
}

pub fn open_interval_window(parent: HWND) {
    if DIALOG_OPEN.swap(true, Ordering::SeqCst) {
        return; // a dialog is already open
    }
    // Stop any clicking in progress so stray clicks can't hit the dialog.
    lock_engine().clicking = false;
    refresh_indicator(parent);
    unsafe {
        let instance = GetModuleHandleW(PCWSTR::null()).unwrap_or_default();
        static REGISTERED: AtomicBool = AtomicBool::new(false);
        if !REGISTERED.swap(true, Ordering::SeqCst) {
            let wc = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(interval_wndproc),
                hInstance: instance.into(),
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                hbrBackground: CreateSolidBrush(COLORREF(0x001B_1B1B)),
                lpszClassName: w!("TrayClickInterval"),
                ..Default::default()
            };
            RegisterClassW(&wc);
        }
        let width = SETTINGS_WIDTH;
        let height = page_outer_height(CURRENT_PAGE.load(Ordering::SeqCst));
        let x = (GetSystemMetrics(SM_CXSCREEN) - width) / 2;
        let y = (GetSystemMetrics(SM_CYSCREEN) - height) / 2;
        let hwnd = match CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("TrayClickInterval"),
            w!("TrayClick — Settings"),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
            x,
            y,
            width,
            height,
            Some(parent),
            None,
            Some(instance.into()),
            None,
        ) {
            Ok(h) => h,
            Err(_) => {
                DIALOG_OPEN.store(false, Ordering::SeqCst);
                return;
            }
        };
        INTERVAL_HWND.store(hwnd.0 as i32, Ordering::SeqCst);
        // Dark title bar to match the charcoal client area
        // (Windows 10 1903+; ignored where unsupported).
        let dark: i32 = 1;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark as *const i32 as *const c_void,
            std::mem::size_of::<i32>() as u32,
        );

        page_controls()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clear();
        let child = |class: PCWSTR,
                     text: &str,
                     style: WINDOW_STYLE,
                     cx: i32,
                     cy: i32,
                     cw: i32,
                     ch: i32,
                     id: usize|
         -> windows::core::Result<HWND> {
            let t = wide(text);
            CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                class,
                PCWSTR(t.as_ptr()),
                style,
                cx,
                cy,
                cw,
                ch,
                Some(hwnd),
                Some(HMENU(id as *mut c_void)),
                Some(instance.into()),
                None,
            )
        };
        // A child that belongs to one settings page: registered
        // so `show_page` can show/hide it with its page.
        let child_p = |page: u32,
                       class: PCWSTR,
                       text: &str,
                       style: WINDOW_STYLE,
                       cx: i32,
                       cy: i32,
                       cw: i32,
                       ch: i32,
                       id: usize|
         -> windows::core::Result<HWND> {
            let r = child(class, text, style, cx, cy, cw, ch, id);
            if let Ok(h) = &r {
                page_controls()
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .push((h.0 as i32, page));
            }
            r
        };
        let label_style = WS_CHILD | WS_VISIBLE;
        let btn_style = WS_CHILD | WS_VISIBLE;
        // WS_BORDER | ES_CENTER | ES_NUMBER on top of child/visible.
        let edit_style =
            WS_CHILD | WS_VISIBLE | WINDOW_STYLE(0x0080_0000 | 0x0000_0001 | 0x0000_2000);
        // Signed edits (scroll notches, click offsets) cannot use
        // ES_NUMBER — it refuses the minus key.
        let edit_signed_style = WS_CHILD | WS_VISIBLE | WINDOW_STYLE(0x0080_0000 | 0x0000_0001);
        // Free-text edits (slot names): border only.
        let edit_text_style = WS_CHILD | WS_VISIBLE | WINDOW_STYLE(0x0080_0000);
        // BS_DEFPUSHBUTTON (0x1) so Enter applies via the dialog loop.
        let apply_style = WS_CHILD | WS_VISIBLE | WINDOW_STYLE(0x0000_0001);

        // BS_GROUPBOX (0x7) for the page group frames, and
        // BS_OWNERDRAW (0xB) for the top bar's Start/Stop buttons.
        let group_style = WS_CHILD | WS_VISIBLE | WINDOW_STYLE(0x0000_0007);
        let owner_style = WS_CHILD | WS_VISIBLE | WINDOW_STYLE(0x0000_000B);

        // Top control bar (always visible, 0.11.0): the keybind
        // and its Change button, the interval edit (moved up from
        // page 0; Apply and the presets stay on that page), and
        // the owner-drawn Start/Stop run buttons.
        let _ = child(w!("STATIC"), "Hotkey", label_style, 16, 13, 40, 20, 0);
        let keyname_now = key_name(KEYBIND_VK.load(Ordering::SeqCst)).to_string();
        let _ = child(
            w!("STATIC"),
            &keyname_now,
            label_style,
            58,
            13,
            34,
            20,
            ID_IV_TOP_KEYNAME,
        );
        let _ = child(
            w!("BUTTON"),
            "Change",
            btn_style,
            96,
            8,
            58,
            28,
            ID_IV_TOP_KEYBIND,
        );
        let _ = child(w!("STATIC"), "Interval", label_style, 160, 13, 44, 20, 0);
        let current = INTERVAL_MS.load(Ordering::SeqCst).to_string();
        let _ = child(w!("EDIT"), &current, edit_style, 206, 8, 50, 28, ID_IV_EDIT);
        let _ = child(w!("STATIC"), "ms", label_style, 260, 13, 18, 20, 0);
        let _ = child(
            w!("BUTTON"),
            &top_start_caption(),
            owner_style,
            284,
            8,
            58,
            28,
            ID_IV_TOP_START,
        );
        let _ = child(
            w!("BUTTON"),
            "Stop",
            owner_style,
            348,
            8,
            58,
            28,
            ID_IV_TOP_STOP,
        );

        // Page buttons (always visible). They live in a footer
        // row now; `show_page` parks them at the window's bottom,
        // so these coordinates are only a starting point.
        let _ = child(
            w!("BUTTON"),
            &page_caption(0),
            btn_style,
            16,
            8,
            108,
            28,
            ID_IV_PAGE_CLICK,
        );
        let _ = child(
            w!("BUTTON"),
            &page_caption(1),
            btn_style,
            132,
            8,
            108,
            28,
            ID_IV_PAGE_ACTION,
        );
        let _ = child(
            w!("BUTTON"),
            &page_caption(2),
            btn_style,
            248,
            8,
            116,
            28,
            ID_IV_PAGE_TARGET,
        );
        let _ = child(
            w!("BUTTON"),
            &page_caption(3),
            btn_style,
            368,
            8,
            60,
            28,
            ID_IV_PAGE_ADV,
        );

        // ----- Page 0: Clicking -----
        // Group: Auto-stop — the click limit and (0.11.0) the
        // elapsed-seconds limit; whichever is reached first
        // stops the run.
        let _ = child_p(
            0,
            w!("BUTTON"),
            "Auto-stop",
            group_style,
            16,
            46,
            392,
            96,
            0,
        );
        let _ = child_p(
            0,
            w!("STATIC"),
            "Stop after (clicks, 0 = no limit):",
            label_style,
            32,
            73,
            200,
            20,
            0,
        );
        let limit_now = LIMIT_CLICKS.load(Ordering::SeqCst).to_string();
        let _ = child_p(
            0,
            w!("EDIT"),
            &limit_now,
            edit_style,
            238,
            67,
            62,
            30,
            ID_IV_LIMIT_EDIT,
        );
        let _ = child_p(
            0,
            w!("BUTTON"),
            "Set",
            btn_style,
            308,
            67,
            56,
            30,
            ID_IV_LIMIT_SET,
        );
        let _ = child_p(
            0,
            w!("STATIC"),
            "Stop after (seconds, 0 = no limit):",
            label_style,
            32,
            109,
            200,
            20,
            0,
        );
        let limit_sec_now = LIMIT_SECONDS.load(Ordering::SeqCst).to_string();
        let _ = child_p(
            0,
            w!("EDIT"),
            &limit_sec_now,
            edit_style,
            238,
            103,
            62,
            30,
            ID_IV_LIMIT_SEC_EDIT,
        );
        let _ = child_p(
            0,
            w!("BUTTON"),
            "Set",
            btn_style,
            308,
            103,
            56,
            30,
            ID_IV_LIMIT_SEC_SET,
        );

        // Group: Click options — the everyday controls (interval,
        // button, jitter, mode). The automation rows live on the
        // Advanced page.
        let _ = child_p(
            0,
            w!("BUTTON"),
            "Click options",
            group_style,
            16,
            152,
            392,
            184,
            0,
        );
        let _ = child_p(
            0,
            w!("STATIC"),
            "Interval presets:",
            label_style,
            32,
            176,
            180,
            18,
            0,
        );
        let _ = child_p(
            0,
            w!("BUTTON"),
            "1 ms",
            btn_style,
            32,
            196,
            80,
            28,
            ID_IV_1MS,
        );
        let _ = child_p(
            0,
            w!("BUTTON"),
            "100 ms",
            btn_style,
            120,
            196,
            80,
            28,
            ID_IV_100MS,
        );
        let _ = child_p(
            0,
            w!("BUTTON"),
            "Apply",
            apply_style,
            208,
            196,
            96,
            28,
            ID_IV_APPLY,
        );
        let _ = child_p(
            0,
            w!("STATIC"),
            "Mouse button:",
            label_style,
            32,
            232,
            200,
            18,
            0,
        );
        let cur_btn = current_button();
        let left_cap = button_caption(ClickButton::Left, cur_btn);
        let _ = child_p(
            0,
            w!("BUTTON"),
            &left_cap,
            btn_style,
            32,
            252,
            80,
            28,
            ID_IV_BTN_LEFT,
        );
        let right_cap = button_caption(ClickButton::Right, cur_btn);
        let _ = child_p(
            0,
            w!("BUTTON"),
            &right_cap,
            btn_style,
            120,
            252,
            80,
            28,
            ID_IV_BTN_RIGHT,
        );
        let middle_cap = button_caption(ClickButton::Middle, cur_btn);
        let _ = child_p(
            0,
            w!("BUTTON"),
            &middle_cap,
            btn_style,
            208,
            252,
            80,
            28,
            ID_IV_BTN_MIDDLE,
        );
        let _ = child_p(
            0,
            w!("BUTTON"),
            jitter_caption(),
            btn_style,
            296,
            252,
            96,
            28,
            ID_IV_JITTER,
        );
        let mode_cap = mode_caption();
        let _ = child_p(
            0,
            w!("BUTTON"),
            &mode_cap,
            btn_style,
            32,
            288,
            360,
            28,
            ID_IV_MODE,
        );

        // Group: Cursor position.
        let _ = child_p(
            0,
            w!("BUTTON"),
            "Cursor position",
            group_style,
            16,
            352,
            392,
            62,
            0,
        );
        let _ = child_p(
            0,
            w!("BUTTON"),
            &pos_caption(),
            btn_style,
            32,
            372,
            360,
            28,
            ID_IV_POS,
        );

        // ----- Page 3: Advanced -----
        // The automation and app-behaviour rows that used to sit on
        // the Clicking page: they stay available, one page back.
        let _ = child_p(
            3,
            w!("BUTTON"),
            "Automation",
            group_style,
            16,
            46,
            392,
            200,
            0,
        );
        let sk_cap = stopkey_caption();
        let _ = child_p(
            3,
            w!("BUTTON"),
            &sk_cap,
            btn_style,
            32,
            72,
            176,
            28,
            ID_IV_STOPKEY,
        );
        let hk_cap = hotkey_caption();
        let _ = child_p(
            3,
            w!("BUTTON"),
            &hk_cap,
            btn_style,
            216,
            72,
            176,
            28,
            ID_IV_HOTKEY,
        );
        let _ = child_p(
            3,
            w!("STATIC"),
            "Start in (min):",
            label_style,
            32,
            106,
            104,
            18,
            0,
        );
        let _ = child_p(
            3,
            w!("EDIT"),
            "10",
            edit_signed_style,
            140,
            100,
            52,
            28,
            ID_IV_DELAY_EDIT,
        );
        let dl_cap = delay_caption();
        let _ = child_p(
            3,
            w!("BUTTON"),
            &dl_cap,
            btn_style,
            200,
            100,
            192,
            28,
            ID_IV_DELAY,
        );
        let _ = child_p(
            3,
            w!("BUTTON"),
            launch_caption(),
            btn_style,
            32,
            138,
            360,
            28,
            ID_IV_LAUNCH,
        );
        let fs_cap = fs_caption();
        let _ = child_p(
            3,
            w!("BUTTON"),
            &fs_cap,
            btn_style,
            32,
            172,
            176,
            28,
            ID_IV_FS,
        );
        let fg_cap = fg_caption();
        let _ = child_p(
            3,
            w!("BUTTON"),
            &fg_cap,
            btn_style,
            216,
            172,
            176,
            28,
            ID_IV_FG,
        );
        let _ = child_p(
            3,
            w!("BUTTON"),
            "Pick app...",
            btn_style,
            32,
            206,
            140,
            28,
            ID_IV_FG_PICK,
        );
        let fgl_cap = fg_label_caption();
        let _ = child_p(
            3,
            w!("STATIC"),
            &fgl_cap,
            label_style,
            180,
            211,
            212,
            18,
            ID_IV_FG_LABEL,
        );
        // Group: App behaviour (Advanced page).
        let _ = child_p(3, w!("BUTTON"), "App", group_style, 16, 262, 392, 64, 0);
        let _ = child_p(
            3,
            w!("BUTTON"),
            update_caption(),
            btn_style,
            32,
            288,
            360,
            28,
            ID_IV_UPDATE,
        );
        let _ = child_p(3, w!("STATIC"), "Profile:", label_style, 32, 328, 52, 18, 0);
        let _ = child_p(
            3,
            w!("EDIT"),
            "",
            edit_text_style,
            88,
            322,
            140,
            28,
            ID_IV_PROF_NAME,
        );
        let _ = child_p(
            3,
            w!("BUTTON"),
            "Save",
            btn_style,
            236,
            322,
            64,
            28,
            ID_IV_PROF_SAVE,
        );
        let _ = child_p(
            3,
            w!("BUTTON"),
            "Load",
            btn_style,
            308,
            322,
            64,
            28,
            ID_IV_PROF_LOAD,
        );

        // ----- Page 1: Action -----
        let _ = child_p(
            1,
            w!("STATIC"),
            "Click action:",
            label_style,
            16,
            48,
            360,
            20,
            0,
        );
        let act_cap = action_caption();
        let _ = child_p(
            1,
            w!("BUTTON"),
            &act_cap,
            btn_style,
            16,
            72,
            150,
            30,
            ID_IV_ACTION,
        );
        let _ = child_p(
            1,
            w!("BUTTON"),
            alt_caption(),
            btn_style,
            176,
            72,
            188,
            30,
            ID_IV_ALT,
        );
        let rep_cap = repeat_caption();
        let _ = child_p(
            1,
            w!("BUTTON"),
            &rep_cap,
            btn_style,
            16,
            110,
            170,
            30,
            ID_IV_REPEAT,
        );
        let _ = child_p(
            1,
            w!("BUTTON"),
            drag_caption(),
            btn_style,
            196,
            110,
            168,
            30,
            ID_IV_DRAG,
        );
        let _ = child_p(
            1,
            w!("STATIC"),
            "Burst count / gap / down (ms) / scroll notches:",
            label_style,
            16,
            152,
            360,
            20,
            0,
        );
        let burst_now = BURST_CLICKS.load(Ordering::SeqCst).to_string();
        let _ = child_p(
            1,
            w!("EDIT"),
            &burst_now,
            edit_style,
            16,
            176,
            52,
            30,
            ID_IV_BURST_EDIT,
        );
        let gap_now = BURST_GAP_MS.load(Ordering::SeqCst).to_string();
        let _ = child_p(
            1,
            w!("EDIT"),
            &gap_now,
            edit_style,
            76,
            176,
            52,
            30,
            ID_IV_GAP_EDIT,
        );
        let press_now = PRESS_MS.load(Ordering::SeqCst).to_string();
        let _ = child_p(
            1,
            w!("EDIT"),
            &press_now,
            edit_style,
            136,
            176,
            52,
            30,
            ID_IV_PRESS_EDIT,
        );
        let scroll_now = SCROLL_AMT.load(Ordering::SeqCst).to_string();
        let _ = child_p(
            1,
            w!("EDIT"),
            &scroll_now,
            edit_signed_style,
            196,
            176,
            52,
            30,
            ID_IV_SCROLL_EDIT,
        );
        let _ = child_p(
            1,
            w!("BUTTON"),
            "Set",
            btn_style,
            256,
            176,
            108,
            30,
            ID_IV_NUM_SET,
        );
        let _ = child_p(
            1,
            w!("STATIC"),
            "Random interval and speed ramp:",
            label_style,
            16,
            218,
            360,
            20,
            0,
        );
        let _ = child_p(
            1,
            w!("BUTTON"),
            random_caption(),
            btn_style,
            16,
            242,
            120,
            30,
            ID_IV_RANDOM,
        );
        let _ = child_p(1, w!("STATIC"), "Max ms:", label_style, 144, 248, 52, 20, 0);
        let max_now = INTERVAL_MAX_MS.load(Ordering::SeqCst).to_string();
        let _ = child_p(
            1,
            w!("EDIT"),
            &max_now,
            edit_style,
            200,
            242,
            56,
            30,
            ID_IV_MAX_EDIT,
        );
        let _ = child_p(
            1,
            w!("BUTTON"),
            ramp_caption(),
            btn_style,
            264,
            242,
            100,
            30,
            ID_IV_RAMP,
        );
        let _ = child_p(
            1,
            w!("STATIC"),
            "Ramp to ms:",
            label_style,
            16,
            286,
            68,
            20,
            0,
        );
        let to_now = RAMP_TO_MS.load(Ordering::SeqCst).to_string();
        let _ = child_p(
            1,
            w!("EDIT"),
            &to_now,
            edit_style,
            88,
            280,
            56,
            30,
            ID_IV_RAMP_TO_EDIT,
        );
        let _ = child_p(
            1,
            w!("STATIC"),
            "over secs:",
            label_style,
            152,
            286,
            60,
            20,
            0,
        );
        let secs_now = RAMP_SECONDS.load(Ordering::SeqCst).to_string();
        let _ = child_p(
            1,
            w!("EDIT"),
            &secs_now,
            edit_style,
            216,
            280,
            52,
            30,
            ID_IV_RAMP_SECS_EDIT,
        );
        let _ = child_p(
            1,
            w!("BUTTON"),
            "Set",
            btn_style,
            276,
            280,
            88,
            30,
            ID_IV_TIMING_SET,
        );

        // ----- Page 2: Targeting -----
        let _ = child_p(
            2,
            w!("STATIC"),
            "Lock point (crosshair pick):",
            label_style,
            16,
            48,
            360,
            20,
            0,
        );
        let _ = child_p(
            2,
            w!("BUTTON"),
            &pick_caption(),
            btn_style,
            16,
            72,
            176,
            30,
            ID_IV_PICK_LOCK,
        );
        let _ = child_p(
            2,
            w!("BUTTON"),
            "Other monitor centre",
            btn_style,
            196,
            72,
            168,
            30,
            ID_IV_OTHER_MON,
        );
        let _ = child_p(
            2,
            w!("BUTTON"),
            winrel_caption(),
            btn_style,
            16,
            110,
            176,
            30,
            ID_IV_WINREL,
        );
        let _ = child_p(
            2,
            w!("BUTTON"),
            region_caption(),
            btn_style,
            196,
            110,
            168,
            30,
            ID_IV_REGION,
        );
        let _ = child_p(
            2,
            w!("STATIC"),
            "Multi-point sequence (clicks rotate through the points):",
            label_style,
            16,
            148,
            348,
            20,
            0,
        );
        let _ = child_p(
            2,
            w!("BUTTON"),
            &seq_caption(),
            btn_style,
            16,
            172,
            240,
            30,
            ID_IV_SEQ_SET,
        );
        let _ = child_p(
            2,
            w!("BUTTON"),
            "Clear",
            btn_style,
            264,
            172,
            100,
            30,
            ID_IV_SEQ_CLEAR,
        );
        let _ = child_p(
            2,
            w!("STATIC"),
            "Click offset in pixels (cursor and lock points):",
            label_style,
            16,
            210,
            348,
            20,
            0,
        );
        let _ = child_p(2, w!("STATIC"), "X:", label_style, 16, 240, 20, 20, 0);
        let off_x_now = OFFSET_X.load(Ordering::SeqCst).to_string();
        let _ = child_p(
            2,
            w!("EDIT"),
            &off_x_now,
            edit_signed_style,
            40,
            234,
            52,
            30,
            ID_IV_OFF_X_EDIT,
        );
        let _ = child_p(2, w!("STATIC"), "Y:", label_style, 100, 240, 20, 20, 0);
        let off_y_now = OFFSET_Y.load(Ordering::SeqCst).to_string();
        let _ = child_p(
            2,
            w!("EDIT"),
            &off_y_now,
            edit_signed_style,
            124,
            234,
            52,
            30,
            ID_IV_OFF_Y_EDIT,
        );
        let _ = child_p(
            2,
            w!("BUTTON"),
            "Set",
            btn_style,
            184,
            234,
            80,
            30,
            ID_IV_OFF_SET,
        );
        let _ = child_p(
            2,
            w!("STATIC"),
            "-200..200",
            label_style,
            272,
            240,
            92,
            20,
            0,
        );
        let _ = child_p(
            2,
            w!("STATIC"),
            "Named slots - Save stores the lock point (or cursor):",
            label_style,
            16,
            272,
            348,
            20,
            0,
        );
        let slot_name_ids = [ID_IV_SLOT1_NAME, ID_IV_SLOT2_NAME, ID_IV_SLOT3_NAME];
        let slot_save_ids = [ID_IV_SLOT1_SAVE, ID_IV_SLOT2_SAVE, ID_IV_SLOT3_SAVE];
        let slot_use_ids = [ID_IV_SLOT1_USE, ID_IV_SLOT2_USE, ID_IV_SLOT3_USE];
        let slot_coords_ids = [ID_IV_SLOT1_COORDS, ID_IV_SLOT2_COORDS, ID_IV_SLOT3_COORDS];
        let names_now = slot_names()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        for i in 0..3 {
            let sy = 296 + (i as i32) * 32;
            let _ = child_p(
                2,
                w!("EDIT"),
                &names_now[i],
                edit_text_style,
                16,
                sy,
                128,
                28,
                slot_name_ids[i],
            );
            let _ = child_p(
                2,
                w!("STATIC"),
                &slot_coords_caption(i),
                label_style,
                152,
                sy + 5,
                100,
                20,
                slot_coords_ids[i],
            );
            let _ = child_p(
                2,
                w!("BUTTON"),
                "Save",
                btn_style,
                258,
                sy,
                50,
                28,
                slot_save_ids[i],
            );
            let _ = child_p(
                2,
                w!("BUTTON"),
                "Use",
                btn_style,
                312,
                sy,
                52,
                28,
                slot_use_ids[i],
            );
        }
        let _ = child_p(
            2,
            w!("STATIC"),
            "Pixel check - click only while the target pixel keeps its colour:",
            label_style,
            16,
            400,
            348,
            20,
            0,
        );
        let _ = child_p(
            2,
            w!("BUTTON"),
            pixel_caption(),
            btn_style,
            16,
            424,
            176,
            30,
            ID_IV_PIXEL,
        );
        let _ = child_p(
            2,
            w!("BUTTON"),
            &sample_caption(),
            btn_style,
            196,
            424,
            168,
            30,
            ID_IV_PIXEL_SAMPLE,
        );
        let _ = child_p(
            2,
            w!("STATIC"),
            "Tolerance (0-64):",
            label_style,
            16,
            468,
            118,
            20,
            0,
        );
        let tol_now = PIXEL_TOL.load(Ordering::SeqCst).to_string();
        let _ = child_p(
            2,
            w!("EDIT"),
            &tol_now,
            edit_style,
            140,
            462,
            52,
            30,
            ID_IV_TOL_EDIT,
        );
        let _ = child_p(
            2,
            w!("BUTTON"),
            "Set",
            btn_style,
            200,
            462,
            88,
            30,
            ID_IV_TOL_SET,
        );

        // Footer (always visible; show_page parks it and the
        // page buttons at the bottom).
        let _ = child(
            w!("STATIC"),
            "Clicking is the everyday view; Action, Targeting, and Advanced hold the rest. Toggles apply at once; numbers apply with their Set buttons. Esc closes.",
            label_style,
            16,
            380,
            392,
            28,
            ID_IV_FOOTER,
        );
        show_page(hwnd, CURRENT_PAGE.load(Ordering::SeqCst));
        let _ = SetFocus(Some(hwnd));
    }
}
