//! The Set Keybind capture window, the drag and pick overlays, the app
//! picker, and the paged Set Interval window, with the brushes and
//! captions they draw with.
//!
//! Split out of `main.rs`; the program state they read and write
//! (atomics, mutexes, the control IDs) lives in the parent module and
//! is reached through `use super::*`.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};
use trayclick::{
    is_valid_keybind, is_valid_repeat_key, key_name, other_monitor_centre, TargetMode,
    VK_ESCAPE_CODE,
};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateSolidBrush, EnumDisplayMonitors, SetBkMode, SetTextColor, HDC, HMONITOR, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;

use super::*;

// ---------- Set Keybind capture window ----------

pub(crate) unsafe extern "system" fn capture_wndproc(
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
pub(crate) fn assign_capture_key(_hwnd: HWND, vk: u32) -> bool {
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
pub(crate) fn open_capture(parent: HWND, target: u32) {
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
pub(crate) static DRAG_STEP: AtomicU32 = AtomicU32::new(0);
pub(crate) static DRAG_LABEL: AtomicI32 = AtomicI32::new(0);

pub(crate) unsafe extern "system" fn drag_wndproc(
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
pub(crate) fn open_drag_overlay(parent: HWND) {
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
pub(crate) static PICK_MODE: AtomicU32 = AtomicU32::new(0);
/// Points picked so far in this overlay session (sequence mode).
pub(crate) static PICK_POINTS: OnceLock<Mutex<Vec<(i32, i32)>>> = OnceLock::new();
pub(crate) static PICK_LABEL: AtomicI32 = AtomicI32::new(0);

pub(crate) fn pick_points() -> &'static Mutex<Vec<(i32, i32)>> {
    PICK_POINTS.get_or_init(|| Mutex::new(Vec::new()))
}

/// Commit the lock point just picked: store it, and remember the
/// window it was picked on when window-relative is on, so later
/// cycles can follow that window. Callers destroy the overlay
/// first, so `WindowFromPoint` sees the real window under the
/// point, not the overlay.
pub(crate) fn commit_lock_point(x: i32, y: i32) {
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
pub(crate) fn commit_sequence() {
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

pub(crate) unsafe extern "system" fn pick_wndproc(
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
pub(crate) fn open_pick_overlay(parent: HWND, for_sequence: bool) {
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
pub(crate) fn monitor_rects() -> Vec<(i32, i32, i32, i32)> {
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
pub(crate) fn lock_other_monitor(hwnd: HWND) {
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
            let text = wide("Only one monitor was found, so there is no other monitor to lock to.");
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

// ---------- App picker (foreground-rule target) ----------

/// EnumWindows callback: collect (title, exe) for visible,
/// titled windows belonging to other processes.
pub(crate) unsafe extern "system" fn app_pick_enum(
    hwnd: HWND,
    lparam: LPARAM,
) -> windows::core::BOOL {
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

pub(crate) unsafe extern "system" fn app_pick_wndproc(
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
pub(crate) fn open_app_picker(parent: HWND) {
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
