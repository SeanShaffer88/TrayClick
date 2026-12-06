//! The Set Keybind capture window, the drag and pick overlays, the app
//! picker, and the paged Set Interval window, with the brushes and
//! captions they draw with.
//!
//! Split out of `main.rs`; the program state they read and write
//! (atomics, mutexes, the control IDs) lives in the parent module and
//! is reached through `use super::*`.

use std::ffi::c_void;
use std::sync::{Mutex, OnceLock};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering};
use std::time::{Duration, Instant};
use trayclick::{
    ClickAction, ClickButton, ClickMode, MAX_INTERVAL_MS, MIN_INTERVAL_MS, TargetMode,
    VK_ESCAPE_CODE, is_valid_burst_clicks, is_valid_burst_gap, is_valid_delay_minutes,
    is_valid_interval, is_valid_keybind, is_valid_limit, is_valid_limit_seconds, is_valid_offset,
    is_valid_pixel_tol, is_valid_press_ms, is_valid_ramp_seconds, is_valid_repeat_key,
    is_valid_scroll_amount, key_name, other_monitor_centre, sanitize_slot_name,
};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    CreateSolidBrush, DT_CENTER, DT_SINGLELINE, DT_VCENTER, DrawTextW, EnumDisplayMonitors,
    FillRect, FrameRect, HDC, HMONITOR, InvalidateRect, SetBkColor, SetBkMode, SetTextColor,
    TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::DRAWITEMSTRUCT;
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::core::{PCWSTR, w};

use super::*;

// ---------- Set Keybind capture window ----------

unsafe extern "system" fn capture_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            let vk = wparam.0 as u32;
            if vk == VK_ESCAPE_CODE || assign_capture_key(hwnd, vk) {
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        WM_XBUTTONDOWN => {
            // Mouse side buttons can be the keybind or the stop
            // key (never the repeat key — it must be sendable as
            // a keyboard event). GET_XBUTTON_WPARAM: 1 = X1,
            // 2 = X2, mapping to VK 0x05 / 0x06.
            let xb = (wparam.0 >> 16) & 0xFFFF;
            let vk = 0x04 + xb as u32;
            if (vk == 0x05 || vk == 0x06) && assign_capture_key(hwnd, vk) {
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        WM_CTLCOLORSTATIC => {
            let hdc = windows::Win32::Graphics::Gdi::HDC(wparam.0 as *mut c_void);
            SetTextColor(hdc, COLORREF(0x00F2F2F2));
            SetBkMode(hdc, TRANSPARENT);
            LRESULT(dialog_bg_brush().0 as isize)
        }
        WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            DIALOG_OPEN.store(false, Ordering::SeqCst);
            // The assigning keypress is still physically held; make
            // the poll thread treat it as the baseline, not a press.
            RESYNC_DETECTOR.store(true, Ordering::SeqCst);
            // A new assignment may change what needs registering.
            post_main(WM_APP_REHOTKEY);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

/// Assign a captured key to the capture window's current target
/// (0 = keybind, 1 = repeat key, 2 = stop key), when the key is
/// valid for that target. Returns whether it assigned.
fn assign_capture_key(_hwnd: HWND, vk: u32) -> bool {
    match CAPTURE_FOR.load(Ordering::SeqCst) {
        1 => {
            if !is_valid_repeat_key(vk) {
                return false;
            }
            REPEAT_VK.store(vk, Ordering::SeqCst);
        }
        2 => {
            if !is_valid_keybind(vk) {
                return false;
            }
            STOP_VK.store(vk, Ordering::SeqCst);
        }
        _ => {
            if !is_valid_keybind(vk) {
                return false;
            }
            KEYBIND_VK.store(vk, Ordering::SeqCst);
        }
    }
    save_config(current_config());
    true
}

pub fn open_capture_window(parent: HWND) {
    open_capture(parent, 0);
}

/// Open the key capture window for a target: 0 = the toggle
/// keybind, 1 = the Key action's repeat key, 2 = the stop-only
/// key. The capture mechanics (and the resync-on-close that
/// keeps the assigning press from counting as a use) are
/// identical for all three.
fn open_capture(parent: HWND, target: u32) {
    if DIALOG_OPEN.swap(true, Ordering::SeqCst) {
        return; // already open
    }
    CAPTURE_FOR.store(target, Ordering::SeqCst);
    // Stop any clicking in progress so stray clicks can't hit the dialog.
    lock_engine().clicking = false;
    refresh_indicator(parent);
    unsafe {
        let instance = GetModuleHandleW(PCWSTR::null()).unwrap_or_default();
        static REGISTERED: AtomicBool = AtomicBool::new(false);
        if !REGISTERED.swap(true, Ordering::SeqCst) {
            let wc = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(capture_wndproc),
                hInstance: instance.into(),
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                hbrBackground: CreateSolidBrush(COLORREF(0x00181818)),
                lpszClassName: w!("TrayClickCapture"),
                ..Default::default()
            };
            RegisterClassW(&wc);
        }
        let width = 360;
        let height = 150;
        let x = (GetSystemMetrics(SM_CXSCREEN) - width) / 2;
        let y = (GetSystemMetrics(SM_CYSCREEN) - height) / 2;
        let title = wide(match target {
            1 => "TrayClick — Set Repeat Key",
            2 => "TrayClick — Set Stop Key",
            _ => "TrayClick — Set Keybind",
        });
        let hwnd = match CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("TrayClickCapture"),
            PCWSTR(title.as_ptr()),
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
        let current = key_name(match target {
            1 => REPEAT_VK.load(Ordering::SeqCst),
            2 => STOP_VK.load(Ordering::SeqCst),
            _ => KEYBIND_VK.load(Ordering::SeqCst),
        });
        let what = match target {
            1 => "the key repeated by the Key action",
            2 => "the stop-only key",
            _ => "the toggle keybind",
        };
        let hint = if target == 1 {
            ""
        } else {
            " A mouse side button works too."
        };
        let label = wide(&format!(
            "Press a key to set {what}.{hint}\r\n\r\nCurrent: {current}\r\nEsc to cancel."
        ));
        let _ = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("STATIC"),
            PCWSTR(label.as_ptr()),
            // WS_CHILD | WS_VISIBLE | SS_CENTER (0x0001 static style)
            WS_CHILD | WS_VISIBLE | WINDOW_STYLE(0x0000_0001),
            16,
            24,
            width - 48,
            height - 80,
            Some(hwnd),
            None,
            Some(instance.into()),
            None,
        );
        let _ = SetFocus(Some(hwnd));
    }
}

// ---------- Drag-point capture overlay ----------

/// Which drag point the overlay is waiting for (0 = A, 1 = B), and
/// its instruction label (so the text can change after point A).
static DRAG_STEP: AtomicU32 = AtomicU32::new(0);
static DRAG_LABEL: AtomicI32 = AtomicI32::new(0);

unsafe extern "system" fn drag_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_LBUTTONDOWN => {
            unsafe {
                let mut pt = POINT::default();
                if GetCursorPos(&mut pt).is_ok() {
                    if DRAG_STEP.load(Ordering::SeqCst) == 0 {
                        DRAG_AX.store(pt.x, Ordering::SeqCst);
                        DRAG_AY.store(pt.y, Ordering::SeqCst);
                        DRAG_STEP.store(1, Ordering::SeqCst);
                        let label_raw = DRAG_LABEL.load(Ordering::SeqCst);
                        if label_raw != 0 {
                            let label = HWND(label_raw as isize as *mut c_void);
                            let t = wide(
                                "Point A set. Now click point B — where the drag ends. Esc cancels.",
                            );
                            let _ = SetWindowTextW(label, PCWSTR(t.as_ptr()));
                        }
                    } else {
                        DRAG_BX.store(pt.x, Ordering::SeqCst);
                        DRAG_BY.store(pt.y, Ordering::SeqCst);
                        DRAG_SET.store(true, Ordering::SeqCst);
                        save_config(current_config());
                        let _ = DestroyWindow(hwnd);
                    }
                }
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            if wparam.0 as u32 == VK_ESCAPE_CODE {
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        WM_CTLCOLORSTATIC => {
            let hdc = windows::Win32::Graphics::Gdi::HDC(wparam.0 as *mut c_void);
            SetTextColor(hdc, COLORREF(0x00F2F2F2));
            SetBkMode(hdc, TRANSPARENT);
            LRESULT(dialog_bg_brush().0 as isize)
        }
        WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            DIALOG_OPEN.store(false, Ordering::SeqCst);
            RESYNC_DETECTOR.store(true, Ordering::SeqCst);
            DRAG_LABEL.store(0, Ordering::SeqCst);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

/// Cover the virtual screen with a dark overlay and record the
/// user's next two clicks as the Drag action's points A and B.
/// Opened from the settings window (which closes first, so no
/// dialog is up); Esc cancels without changing the points.
fn open_drag_overlay(parent: HWND) {
    if DIALOG_OPEN.swap(true, Ordering::SeqCst) {
        return; // a dialog is already open
    }
    DRAG_STEP.store(0, Ordering::SeqCst);
    unsafe {
        let instance = GetModuleHandleW(PCWSTR::null()).unwrap_or_default();
        static REGISTERED: AtomicBool = AtomicBool::new(false);
        if !REGISTERED.swap(true, Ordering::SeqCst) {
            let wc = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(drag_wndproc),
                hInstance: instance.into(),
                hCursor: LoadCursorW(None, IDC_CROSS).unwrap_or_default(),
                hbrBackground: CreateSolidBrush(COLORREF(0x00181818)),
                lpszClassName: w!("TrayClickDragPick"),
                ..Default::default()
            };
            RegisterClassW(&wc);
        }
        let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN);
        let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN);
        let hwnd = match CreateWindowExW(
            WINDOW_EX_STYLE(0x0000_0008), // WS_EX_TOPMOST
            w!("TrayClickDragPick"),
            w!("TrayClick — Set Drag Points"),
            WS_POPUP | WS_VISIBLE,
            vx,
            vy,
            vw,
            vh,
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
        let label = wide("Click point A — where the drag starts. Esc cancels.");
        if let Ok(lh) = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("STATIC"),
            PCWSTR(label.as_ptr()),
            WS_CHILD | WS_VISIBLE,
            32,
            32,
            900,
            30,
            Some(hwnd),
            None,
            Some(instance.into()),
            None,
        ) {
            DRAG_LABEL.store(lh.0 as i32, Ordering::SeqCst);
        }
        let _ = SetFocus(Some(hwnd));
    }
}

// ---------- Crosshair point-pick overlay ----------

/// What the pick overlay is capturing: 0 = one lock point,
/// 1 = a multi-point sequence (up to 4 clicks).
static PICK_MODE: AtomicU32 = AtomicU32::new(0);
/// Points picked so far in this overlay session (sequence mode).
static PICK_POINTS: OnceLock<Mutex<Vec<(i32, i32)>>> = OnceLock::new();
static PICK_LABEL: AtomicI32 = AtomicI32::new(0);

fn pick_points() -> &'static Mutex<Vec<(i32, i32)>> {
    PICK_POINTS.get_or_init(|| Mutex::new(Vec::new()))
}

/// Commit the lock point just picked: store it, and remember the
/// window it was picked on when window-relative is on, so later
/// cycles can follow that window. Callers destroy the overlay
/// first, so `WindowFromPoint` sees the real window under the
/// point, not the overlay.
fn commit_lock_point(x: i32, y: i32) {
    LOCK_X.store(x, Ordering::SeqCst);
    LOCK_Y.store(y, Ordering::SeqCst);
    LOCK_SET.store(true, Ordering::SeqCst);
    if LOCK_REL.load(Ordering::SeqCst) {
        unsafe {
            let pt = POINT { x, y };
            let hwnd = WindowFromPoint(pt);
            if !hwnd.is_invalid() {
                let root = GetAncestor(hwnd, GET_ANCESTOR_FLAGS(2)); // GA_ROOT
                if !root.is_invalid() {
                    let mut rc = RECT::default();
                    if GetWindowRect(root, &mut rc).is_ok() {
                        LOCK_HWND.store(root.0 as i32, Ordering::SeqCst);
                        LOCK_RX.store(x - rc.left, Ordering::SeqCst);
                        LOCK_RY.store(y - rc.top, Ordering::SeqCst);
                    }
                }
            }
        }
    }
    save_config(current_config());
}

/// Commit the sequence points picked so far (at least one).
fn commit_sequence() {
    let points = pick_points()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone();
    let n = points.len().min(4);
    for i in 0..n {
        SEQ_X[i].store(points[i].0, Ordering::SeqCst);
        SEQ_Y[i].store(points[i].1, Ordering::SeqCst);
    }
    SEQ_COUNT.store(n as u32, Ordering::SeqCst);
    save_config(current_config());
}

unsafe extern "system" fn pick_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_LBUTTONDOWN => {
            unsafe {
                let mut pt = POINT::default();
                if GetCursorPos(&mut pt).is_ok() {
                    if PICK_MODE.load(Ordering::SeqCst) == 0 {
                        // Destroy first: the window-relative
                        // commit below looks through the point,
                        // and it must not find this overlay.
                        let _ = DestroyWindow(hwnd);
                        commit_lock_point(pt.x, pt.y);
                    } else {
                        let mut points = pick_points()
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner());
                        if points.len() < 4 {
                            points.push((pt.x, pt.y));
                            let count = points.len();
                            let label_raw = PICK_LABEL.load(Ordering::SeqCst);
                            if label_raw != 0 {
                                let label = HWND(label_raw as isize as *mut c_void);
                                let t = wide(&format!(
                                    "Point {count} set. Click another (up to 4), or right-click to finish. Esc cancels."
                                ));
                                let _ = SetWindowTextW(label, PCWSTR(t.as_ptr()));
                            }
                            if count >= 4 {
                                drop(points);
                                commit_sequence();
                                let _ = DestroyWindow(hwnd);
                            }
                        }
                    }
                }
            }
            LRESULT(0)
        }
        WM_RBUTTONDOWN => {
            if PICK_MODE.load(Ordering::SeqCst) == 1 {
                let has_points = !pick_points()
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .is_empty();
                if has_points {
                    commit_sequence();
                    unsafe {
                        let _ = DestroyWindow(hwnd);
                    }
                }
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            if wparam.0 as u32 == VK_ESCAPE_CODE {
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        WM_CTLCOLORSTATIC => {
            let hdc = windows::Win32::Graphics::Gdi::HDC(wparam.0 as *mut c_void);
            SetTextColor(hdc, COLORREF(0x00F2F2F2));
            SetBkMode(hdc, TRANSPARENT);
            LRESULT(dialog_bg_brush().0 as isize)
        }
        WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            DIALOG_OPEN.store(false, Ordering::SeqCst);
            RESYNC_DETECTOR.store(true, Ordering::SeqCst);
            PICK_LABEL.store(0, Ordering::SeqCst);
            let mut points = pick_points()
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            points.clear();
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

/// Cover the virtual screen with a dark crosshair overlay and
/// record the user's clicks as the lock point (one click) or the
/// multi-point sequence (up to four, right-click finishes early).
/// Opened from the settings window (which closes first, so no
/// dialog is up); Esc cancels without changing anything.
fn open_pick_overlay(parent: HWND, for_sequence: bool) {
    if DIALOG_OPEN.swap(true, Ordering::SeqCst) {
        return; // a dialog is already open
    }
    PICK_MODE.store(if for_sequence { 1 } else { 0 }, Ordering::SeqCst);
    pick_points()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clear();
    unsafe {
        let instance = GetModuleHandleW(PCWSTR::null()).unwrap_or_default();
        static REGISTERED: AtomicBool = AtomicBool::new(false);
        if !REGISTERED.swap(true, Ordering::SeqCst) {
            let wc = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(pick_wndproc),
                hInstance: instance.into(),
                hCursor: LoadCursorW(None, IDC_CROSS).unwrap_or_default(),
                hbrBackground: CreateSolidBrush(COLORREF(0x00181818)),
                lpszClassName: w!("TrayClickPointPick"),
                ..Default::default()
            };
            RegisterClassW(&wc);
        }
        let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN);
        let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN);
        let title = if for_sequence {
            w!("TrayClick — Set Sequence Points")
        } else {
            w!("TrayClick — Pick Lock Point")
        };
        let hwnd = match CreateWindowExW(
            WINDOW_EX_STYLE(0x0000_0008), // WS_EX_TOPMOST
            w!("TrayClickPointPick"),
            title,
            WS_POPUP | WS_VISIBLE,
            vx,
            vy,
            vw,
            vh,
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
        let label = wide(if for_sequence {
            "Click point 1 of up to 4 — right-click to finish. Esc cancels."
        } else {
            "Click anywhere to set the lock point. Esc cancels."
        });
        if let Ok(lh) = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("STATIC"),
            PCWSTR(label.as_ptr()),
            WS_CHILD | WS_VISIBLE,
            32,
            32,
            900,
            30,
            Some(hwnd),
            None,
            Some(instance.into()),
            None,
        ) {
            PICK_LABEL.store(lh.0 as i32, Ordering::SeqCst);
        }
        let _ = SetFocus(Some(hwnd));
    }
}

// ---------- Other-monitor quick lock ----------

/// Collect this process's monitor rects (left, top, right, bottom).
fn monitor_rects() -> Vec<(i32, i32, i32, i32)> {
    let mut rects: Vec<(i32, i32, i32, i32)> = Vec::new();
    unsafe extern "system" fn cb(
        _mon: HMONITOR,
        _hdc: HDC,
        rect: *mut RECT,
        data: LPARAM,
    ) -> windows::core::BOOL {
        if rect.is_null() {
            return windows::core::BOOL(1);
        }
        let rects = &mut *(data.0 as *mut Vec<(i32, i32, i32, i32)>);
        let r = &*rect;
        rects.push((r.left, r.top, r.right, r.bottom));
        windows::core::BOOL(1)
    }
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(cb),
            LPARAM(&mut rects as *mut Vec<(i32, i32, i32, i32)> as isize),
        );
    }
    rects
}

/// Set the lock point to the centre of the first monitor that
/// does not contain the current lock point (or the cursor, when
/// no point is set), and switch the target to Locked. With one
/// monitor there is nowhere to jump — that just shows a note.
fn lock_other_monitor(hwnd: HWND) {
    let current = if LOCK_SET.load(Ordering::SeqCst) {
        (LOCK_X.load(Ordering::SeqCst), LOCK_Y.load(Ordering::SeqCst))
    } else {
        match cursor_pos() {
            Some(p) => p,
            None => return,
        }
    };
    match other_monitor_centre(&monitor_rects(), current) {
        Some((x, y)) => {
            LOCK_X.store(x, Ordering::SeqCst);
            LOCK_Y.store(y, Ordering::SeqCst);
            LOCK_SET.store(true, Ordering::SeqCst);
            TARGET_MODE.store(target_u32(TargetMode::Locked), Ordering::SeqCst);
            save_config(current_config());
            relabel_interval_controls(hwnd);
        }
        None => unsafe {
            let text =
                wide("Only one monitor was found, so there is no other monitor to lock to.");
            let title = wide("TrayClick — Set Interval");
            MessageBoxW(
                Some(hwnd),
                PCWSTR(text.as_ptr()),
                PCWSTR(title.as_ptr()),
                MB_OK | MB_ICONINFORMATION,
            );
        },
    }
}

// ---------- Set Interval window ----------

pub static INTERVAL_HWND: AtomicI32 = AtomicI32::new(0);

unsafe extern "system" fn interval_wndproc(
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
                        let title = wide("TrayClick — Set Interval");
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
fn button_caption(b: ClickButton, current: ClickButton) -> String {
    if b == current {
        format!("✓ {}", b.label())
    } else {
        b.label().to_string()
    }
}

fn jitter_caption() -> &'static str {
    if JITTER_ON.load(Ordering::SeqCst) {
        "Jitter: On"
    } else {
        "Jitter: Off"
    }
}

fn mode_caption() -> String {
    format!("Mode: {}", current_mode().label())
}

fn stopkey_caption() -> String {
    let vk = STOP_VK.load(Ordering::SeqCst);
    if vk == 0 {
        "Stop key: none".to_string()
    } else {
        format!("Stop key: {}", key_name(vk))
    }
}

fn hotkey_caption() -> String {
    if HOTKEY_MODE.load(Ordering::SeqCst) {
        "Hotkeys: On".to_string()
    } else {
        "Hotkeys: Off".to_string()
    }
}

/// The top bar's Start button caption: ticked while a run is on.
fn top_start_caption() -> String {
    if lock_engine().is_clicking_now() {
        "Start ✓".to_string()
    } else {
        "Start".to_string()
    }
}

fn delay_caption() -> String {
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

fn fs_caption() -> String {
    if FS_PAUSE.load(Ordering::SeqCst) {
        "Fullscreen pause: On".to_string()
    } else {
        "Fullscreen pause: Off".to_string()
    }
}

fn fg_caption() -> String {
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

fn pos_caption() -> String {
    format!("Target: {}", target_mode().label())
}

fn launch_caption() -> &'static str {
    if START_ON_LAUNCH.load(Ordering::SeqCst) {
        "Start on launch: On"
    } else {
        "Start on launch: Off"
    }
}

fn action_caption() -> String {
    format!("Action: {}", current_action().label())
}

fn alt_caption() -> &'static str {
    if ALTERNATE.load(Ordering::SeqCst) {
        "Alternate buttons: On"
    } else {
        "Alternate buttons: Off"
    }
}

fn repeat_caption() -> String {
    format!("Repeat key: {}", key_name(REPEAT_VK.load(Ordering::SeqCst)))
}

fn drag_caption() -> &'static str {
    if DRAG_SET.load(Ordering::SeqCst) {
        "Drag points set ✓"
    } else {
        "Set drag points"
    }
}

fn random_caption() -> &'static str {
    if RANDOM_ON.load(Ordering::SeqCst) {
        "Random: On"
    } else {
        "Random: Off"
    }
}

fn ramp_caption() -> &'static str {
    if RAMP_ON.load(Ordering::SeqCst) {
        "Ramp: On"
    } else {
        "Ramp: Off"
    }
}

/// The settings window's outer width on every page.
const SETTINGS_WIDTH: i32 = 440;

/// The settings window's outer height for a page (Clicking
/// carries the trigger controls, Targeting the targeting rows).
fn page_outer_height(page: u32) -> i32 {
    match page {
        0 => 690,
        2 => 610,
        _ => 428,
    }
}

fn page_caption(page: u32) -> String {
    let name = match page {
        0 => "Clicking",
        1 => "Action",
        _ => "Targeting",
    };
    if CURRENT_PAGE.load(Ordering::SeqCst) == page {
        format!("✓ {name}")
    } else {
        name.to_string()
    }
}

fn pick_caption() -> String {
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

fn winrel_caption() -> &'static str {
    if LOCK_REL.load(Ordering::SeqCst) {
        "Window-relative: On"
    } else {
        "Window-relative: Off"
    }
}

fn region_caption() -> &'static str {
    if REGION_GUARD.load(Ordering::SeqCst) {
        "Region guard: On"
    } else {
        "Region guard: Off"
    }
}

fn seq_caption() -> String {
    let n = SEQ_COUNT.load(Ordering::SeqCst);
    if n > 0 {
        format!("Set sequence ✓ ({n} points)")
    } else {
        "Set sequence points".to_string()
    }
}

fn slot_coords_caption(i: usize) -> String {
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

fn pixel_caption() -> &'static str {
    if PIXEL_CHECK.load(Ordering::SeqCst) {
        "Pixel check: On"
    } else {
        "Pixel check: Off"
    }
}

fn sample_caption() -> String {
    if PIXEL_SET.load(Ordering::SeqCst) {
        format!("Sampled #{:06X}", PIXEL_RGB.load(Ordering::SeqCst))
    } else {
        "Sample colour".to_string()
    }
}

/// Repaint the button-row and jitter captions after a change.
fn relabel_interval_controls(hwnd: HWND) {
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
fn apply_button(hwnd: HWND, b: ClickButton) {
    BUTTON.store(button_u32(b), Ordering::SeqCst);
    save_config(current_config());
    relabel_interval_controls(hwnd);
    unsafe {
        let _ = SetFocus(Some(hwnd));
    }
}

fn apply_jitter(hwnd: HWND) {
    let on = !JITTER_ON.load(Ordering::SeqCst);
    JITTER_ON.store(on, Ordering::SeqCst);
    save_config(current_config());
    relabel_interval_controls(hwnd);
    unsafe {
        let _ = SetFocus(Some(hwnd));
    }
}

fn apply_mode(hwnd: HWND) {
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
fn apply_pos(hwnd: HWND) {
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

fn apply_launch(hwnd: HWND) {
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
fn apply_stopkey(hwnd: HWND) {
    unsafe {
        let parent = GetParent(hwnd).unwrap_or(hwnd);
        let _ = DestroyWindow(hwnd);
        open_capture(parent, 2);
    }
}

fn apply_hotkey(hwnd: HWND) {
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
fn apply_delay(hwnd: HWND) {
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

fn apply_fs(hwnd: HWND) {
    FS_PAUSE.fetch_not(Ordering::SeqCst);
    save_config(current_config());
    relabel_interval_controls(hwnd);
    unsafe {
        let _ = SetFocus(Some(hwnd));
    }
}

fn apply_fg(hwnd: HWND) {
    FG_RULE.fetch_not(Ordering::SeqCst);
    save_config(current_config());
    relabel_interval_controls(hwnd);
    unsafe {
        let _ = SetFocus(Some(hwnd));
    }
}

/// Pick the foreground-rule app from the running windows.
fn apply_fg_pick(hwnd: HWND) {
    unsafe {
        let parent = GetParent(hwnd).unwrap_or(hwnd);
        let _ = DestroyWindow(hwnd);
        open_app_picker(parent);
    }
}

fn apply_action(hwnd: HWND) {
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

fn apply_alt(hwnd: HWND) {
    let on = !ALTERNATE.load(Ordering::SeqCst);
    ALTERNATE.store(on, Ordering::SeqCst);
    save_config(current_config());
    relabel_interval_controls(hwnd);
    unsafe {
        let _ = SetFocus(Some(hwnd));
    }
}

/// Read one numeric edit control in the settings window.
fn read_edit_u32(hwnd: HWND, id: usize) -> Option<u32> {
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
fn read_edit_i32(hwnd: HWND, id: usize) -> Option<i32> {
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
fn apply_numbers(hwnd: HWND) {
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
        let title = wide("TrayClick — Set Interval");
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

fn apply_random(hwnd: HWND) {
    let on = !RANDOM_ON.load(Ordering::SeqCst);
    RANDOM_ON.store(on, Ordering::SeqCst);
    save_config(current_config());
    relabel_interval_controls(hwnd);
    unsafe {
        let _ = SetFocus(Some(hwnd));
    }
}

fn apply_ramp(hwnd: HWND) {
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
fn apply_timing(hwnd: HWND) {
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
        let text = wide(
            "Max and Ramp-to: 0 (unset) or 1 to 60000 ms. Ramp duration: 1 to 86400 seconds.",
        );
        let title = wide("TrayClick — Set Interval");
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
fn apply_limit(hwnd: HWND) {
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
        let title = wide("TrayClick — Set Interval");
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
fn apply_limit_seconds(hwnd: HWND) {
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
        let title = wide("TrayClick — Set Interval");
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
fn draw_run_button(dis: &DRAWITEMSTRUCT) {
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
fn read_edit_text(hwnd: HWND, id: usize) -> String {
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

fn warn(hwnd: HWND, msg: &str) {
    let text = wide(msg);
    let title = wide("TrayClick — Set Interval");
    unsafe {
        MessageBoxW(
            Some(hwnd),
            PCWSTR(text.as_ptr()),
            PCWSTR(title.as_ptr()),
            MB_OK | MB_ICONWARNING,
        );
    }
}

fn apply_winrel(hwnd: HWND) {
    let on = !LOCK_REL.load(Ordering::SeqCst);
    LOCK_REL.store(on, Ordering::SeqCst);
    save_config(current_config());
    relabel_interval_controls(hwnd);
    unsafe {
        let _ = SetFocus(Some(hwnd));
    }
}

fn apply_region(hwnd: HWND) {
    let on = !REGION_GUARD.load(Ordering::SeqCst);
    REGION_GUARD.store(on, Ordering::SeqCst);
    save_config(current_config());
    relabel_interval_controls(hwnd);
    unsafe {
        let _ = SetFocus(Some(hwnd));
    }
}

fn apply_pixel(hwnd: HWND) {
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
fn apply_pixel_sample(hwnd: HWND) {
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

fn apply_tol(hwnd: HWND) {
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

fn apply_offset(hwnd: HWND) {
    let x = read_edit_i32(hwnd, ID_IV_OFF_X_EDIT);
    let y = read_edit_i32(hwnd, ID_IV_OFF_Y_EDIT);
    let valid = matches!(x, Some(v) if is_valid_offset(v))
        && matches!(y, Some(v) if is_valid_offset(v));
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

fn apply_seq_clear(hwnd: HWND) {
    SEQ_COUNT.store(0, Ordering::SeqCst);
    save_config(current_config());
    relabel_interval_controls(hwnd);
    unsafe {
        let _ = SetFocus(Some(hwnd));
    }
}

const SLOT_NAME_IDS: [usize; 3] = [ID_IV_SLOT1_NAME, ID_IV_SLOT2_NAME, ID_IV_SLOT3_NAME];

/// Save a slot: the current lock point when one is set, else the
/// cursor position, under the (sanitized) name in its edit box.
fn apply_slot_save(hwnd: HWND, i: usize) {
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
fn apply_slot_use(hwnd: HWND, i: usize) {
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
fn show_page(hwnd: HWND, page: u32) {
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
                (ID_IV_PAGE_CLICK, 16, 120),
                (ID_IV_PAGE_ACTION, 142, 120),
                (ID_IV_PAGE_TARGET, 268, 140),
            ] {
                if let Ok(btn) = GetDlgItem(Some(hwnd), id as i32) {
                    let _ = SetWindowPos(btn, None, x, rc.bottom - 34, w, 26, SWP_NOZORDER);
                }
            }
        }
    }
    relabel_interval_controls(hwnd);
}

// ---------- App picker (foreground-rule target) ----------

/// EnumWindows callback: collect (title, exe) for visible,
/// titled windows belonging to other processes.
unsafe extern "system" fn app_pick_enum(hwnd: HWND, lparam: LPARAM) -> windows::core::BOOL {
    let out = &mut *(lparam.0 as *mut Vec<(String, String)>);
    let keep = windows::core::BOOL(1);
    if !unsafe { IsWindowVisible(hwnd) }.as_bool() {
        return keep;
    }
    let len = unsafe { GetWindowTextLengthW(hwnd) };
    if len <= 0 {
        return keep;
    }
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    if pid == 0 || pid == std::process::id() {
        return keep;
    }
    let mut tbuf = vec![0u16; len as usize + 1];
    let n = unsafe { GetWindowTextW(hwnd, &mut tbuf) };
    if n <= 0 {
        return keep;
    }
    let title = String::from_utf16_lossy(&tbuf[..n as usize]);
    if title == "Program Manager" {
        return keep;
    }
    if let Some(exe) = process_exe_name(pid) {
        out.push((title, exe));
    }
    keep
}

unsafe extern "system" fn app_pick_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    const LB_GETCURSEL: usize = 0x0188;
    const LBN_DBLCLK: usize = 2;
    match msg {
        WM_COMMAND => {
            let id = wparam.0 & 0xFFFF;
            let code = (wparam.0 >> 16) & 0xFFFF;
            if id == ID_AP_SELECT || (id == ID_AP_LIST && code == LBN_DBLCLK) {
                let list = GetDlgItem(Some(hwnd), ID_AP_LIST as i32).unwrap_or_default();
                let idx =
                    SendMessageW(list, LB_GETCURSEL as u32, Some(WPARAM(0)), Some(LPARAM(0))).0;
                if idx >= 0 {
                    let exes = app_pick_exes()
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .clone();
                    if let Some(exe) = exes.get(idx as usize) {
                        *fg_exe()
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner()) = exe.clone();
                        FG_RULE.store(true, Ordering::SeqCst);
                        save_config(current_config());
                    }
                }
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        WM_CTLCOLORSTATIC => {
            let hdc = windows::Win32::Graphics::Gdi::HDC(wparam.0 as *mut c_void);
            SetTextColor(hdc, COLORREF(0x00F2F2F2));
            SetBkMode(hdc, TRANSPARENT);
            LRESULT(dialog_bg_brush().0 as isize)
        }
        WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            DIALOG_OPEN.store(false, Ordering::SeqCst);
            RESYNC_DETECTOR.store(true, Ordering::SeqCst);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

/// List the running apps' windows; picking one sets it as the
/// foreground-rule app (and turns the rule on).
fn open_app_picker(parent: HWND) {
    if DIALOG_OPEN.swap(true, Ordering::SeqCst) {
        return; // already open
    }
    // Stop any clicking in progress so stray clicks can't hit it.
    lock_engine().clicking = false;
    refresh_indicator(parent);
    unsafe {
        let instance = GetModuleHandleW(PCWSTR::null()).unwrap_or_default();
        static REGISTERED: AtomicBool = AtomicBool::new(false);
        if !REGISTERED.swap(true, Ordering::SeqCst) {
            let wc = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(app_pick_wndproc),
                hInstance: instance.into(),
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                hbrBackground: CreateSolidBrush(COLORREF(0x00181818)),
                lpszClassName: w!("TrayClickAppPick"),
                ..Default::default()
            };
            RegisterClassW(&wc);
        }
        let mut found: Vec<(String, String)> = Vec::new();
        let _ = EnumWindows(
            Some(app_pick_enum),
            LPARAM(&mut found as *mut Vec<(String, String)> as isize),
        );
        found.sort_by(|a, b| {
            a.1.to_lowercase()
                .cmp(&b.1.to_lowercase())
                .then_with(|| a.0.cmp(&b.0))
        });
        found.dedup();
        let width = 480;
        let height = 400;
        let x = (GetSystemMetrics(SM_CXSCREEN) - width) / 2;
        let y = (GetSystemMetrics(SM_CYSCREEN) - height) / 2;
        let hwnd = match CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("TrayClickAppPick"),
            w!("TrayClick — Pick Foreground App"),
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
        let label = wide("Pick the app the clicks should follow:");
        let _ = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("STATIC"),
            PCWSTR(label.as_ptr()),
            WS_CHILD | WS_VISIBLE,
            12,
            10,
            440,
            20,
            Some(hwnd),
            None,
            Some(instance.into()),
            None,
        );
        // LISTBOX with LBS_NOTIFY (0x0001) + border + vscroll.
        let list = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("LISTBOX"),
            PCWSTR::null(),
            WS_CHILD | WS_VISIBLE | WS_BORDER | WS_VSCROLL | WINDOW_STYLE(0x0000_0001),
            12,
            36,
            440,
            288,
            Some(hwnd),
            Some(HMENU(ID_AP_LIST as *mut c_void)),
            Some(instance.into()),
            None,
        );
        const LB_ADDSTRING: usize = 0x0180;
        let mut exes: Vec<String> = Vec::new();
        if let Ok(list) = list {
            for (title, exe) in &found {
                let row = wide(&format!("{title}  —  {exe}"));
                let _ = SendMessageW(
                    list,
                    LB_ADDSTRING as u32,
                    Some(WPARAM(0)),
                    Some(LPARAM(row.as_ptr() as isize)),
                );
                exes.push(exe.clone());
            }
        }
        *app_pick_exes()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = exes;
        let _ = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("BUTTON"),
            w!("Choose"),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP,
            332,
            330,
            120,
            30,
            Some(hwnd),
            Some(HMENU(ID_AP_SELECT as *mut c_void)),
            Some(instance.into()),
            None,
        );
    }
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
            w!("TrayClick — Set Interval"),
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

        // Group: Click options.
        let _ = child_p(
            0,
            w!("BUTTON"),
            "Click options",
            group_style,
            16,
            152,
            392,
            346,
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
        let _ = child_p(
            0,
            w!("BUTTON"),
            launch_caption(),
            btn_style,
            32,
            322,
            360,
            28,
            ID_IV_LAUNCH,
        );
        let sk_cap = stopkey_caption();
        let _ = child_p(
            0,
            w!("BUTTON"),
            &sk_cap,
            btn_style,
            32,
            356,
            176,
            28,
            ID_IV_STOPKEY,
        );
        let hk_cap = hotkey_caption();
        let _ = child_p(
            0,
            w!("BUTTON"),
            &hk_cap,
            btn_style,
            216,
            356,
            176,
            28,
            ID_IV_HOTKEY,
        );
        let _ = child_p(
            0,
            w!("STATIC"),
            "Start in (min):",
            label_style,
            32,
            396,
            104,
            18,
            0,
        );
        let _ = child_p(
            0,
            w!("EDIT"),
            "10",
            edit_signed_style,
            140,
            390,
            52,
            28,
            ID_IV_DELAY_EDIT,
        );
        let dl_cap = delay_caption();
        let _ = child_p(
            0,
            w!("BUTTON"),
            &dl_cap,
            btn_style,
            200,
            390,
            192,
            28,
            ID_IV_DELAY,
        );
        let fs_cap = fs_caption();
        let _ = child_p(
            0,
            w!("BUTTON"),
            &fs_cap,
            btn_style,
            32,
            424,
            176,
            28,
            ID_IV_FS,
        );
        let fg_cap = fg_caption();
        let _ = child_p(
            0,
            w!("BUTTON"),
            &fg_cap,
            btn_style,
            216,
            424,
            176,
            28,
            ID_IV_FG,
        );
        let _ = child_p(
            0,
            w!("BUTTON"),
            "Pick app...",
            btn_style,
            32,
            458,
            140,
            28,
            ID_IV_FG_PICK,
        );
        let fgl_cap = fg_label_caption();
        let _ = child_p(
            0,
            w!("STATIC"),
            &fgl_cap,
            label_style,
            180,
            463,
            212,
            18,
            ID_IV_FG_LABEL,
        );

        // Group: Cursor position.
        let _ = child_p(
            0,
            w!("BUTTON"),
            "Cursor position",
            group_style,
            16,
            508,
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
            528,
            360,
            28,
            ID_IV_POS,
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
            "Pages group the settings. Presets and toggles apply at once; numbers apply with their Set buttons. Esc closes.",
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
