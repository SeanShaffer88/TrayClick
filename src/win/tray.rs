use super::*;

// ---------- tray icon ----------

// Resource IDs are passed to LoadIconW as integer-as-pointer values
// (the MAKEINTRESOURCE convention) — not a real, dangling pointer.
#[allow(clippy::manual_dangling_ptr)]
pub(crate) fn app_icon() -> HICON {
    unsafe {
        let instance = GetModuleHandleW(PCWSTR::null()).unwrap_or_default();
        // Resource ID 1 is the icon embedded by build.rs.
        if let Ok(icon) = LoadIconW(Some(instance.into()), PCWSTR(1 as *const u16)) {
            return icon;
        }
        LoadIconW(None, IDI_APPLICATION).unwrap_or_default()
    }
}

pub(crate) fn tray_add(hwnd: HWND) {
    unsafe {
        let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = TRAY_ID;
        nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        nid.uCallbackMessage = WM_TRAYICON;
        nid.hIcon = app_icon();
        let tip = wide("TrayClick");
        let n = tip.len().min(nid.szTip.len());
        nid.szTip[..n].copy_from_slice(&tip[..n]);
        let _ = Shell_NotifyIconW(NIM_ADD, &nid);
    }
}

pub(crate) fn tray_remove(hwnd: HWND) {
    unsafe {
        let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = TRAY_ID;
        let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
    }
}

/// The "clicking ON" icon (inverted red target), built once from the
/// embedded `assets/icon_active.ico` bytes. Falls back to the normal
/// icon if the embedded data ever fails to parse, so the worst case
/// is a steady icon, not a broken one.
pub(crate) fn active_icon() -> HICON {
    static ICON: OnceLock<isize> = OnceLock::new();
    let raw = *ICON.get_or_init(|| {
        let bytes = include_bytes!("../../assets/icon_active.ico");
        let desired = unsafe { GetSystemMetrics(SM_CXSMICON) }.max(16) as u32;
        let created = ico_image_for_size(bytes, desired).and_then(|image| unsafe {
            CreateIconFromResourceEx(
                image,
                true,
                0x0003_0000,
                desired as i32,
                desired as i32,
                LR_DEFAULTCOLOR,
            )
            .ok()
        });
        created.map(|h| h.0 as isize).unwrap_or(0)
    });
    if raw == 0 {
        app_icon()
    } else {
        HICON(raw as *mut c_void)
    }
}

/// Swap the tray icon and tooltip in place.
pub(crate) fn tray_modify(hwnd: HWND, icon: HICON, tip_text: &str) {
    unsafe {
        let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = TRAY_ID;
        nid.uFlags = NIF_ICON | NIF_TIP;
        nid.hIcon = icon;
        let tip = wide(tip_text);
        let n = tip.len().min(nid.szTip.len());
        nid.szTip[..n].copy_from_slice(&tip[..n]);
        let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
    }
}

/// The tooltip shown while active: the click count in click mode,
/// the held button in hold mode.
pub(crate) fn on_tooltip() -> String {
    if current_mode() == ClickMode::Hold {
        format!("TrayClick — holding {}", current_button().label())
    } else {
        format!(
            "TrayClick — clicking ON · {} clicks",
            format_count(CLICK_COUNT.load(Ordering::Relaxed))
        )
    }
}

/// Reflect the engine state in the tray. While clicking is on, the
/// icon blinks between the normal and active icons (see the
/// `WM_TIMER` handler) and the tooltip says so; when off, the timer
/// stops and the normal icon is restored. Called after every engine
/// state change, which all happen on the UI thread.
pub(crate) fn refresh_indicator(hwnd: HWND) {
    if lock_engine().is_clicking_now() {
        BLINK_NORMAL_SHOWN.store(false, Ordering::SeqCst);
        tray_modify(hwnd, active_icon(), &on_tooltip());
        unsafe {
            let _ = SetTimer(Some(hwnd), ID_BLINK_TIMER, BLINK_MS, None);
        }
    } else {
        unsafe {
            let _ = KillTimer(Some(hwnd), ID_BLINK_TIMER);
        }
        BLINK_NORMAL_SHOWN.store(true, Ordering::SeqCst);
        tray_modify(hwnd, app_icon(), "TrayClick");
    }
    sync_hold_state();
}
// ---------- tray menu ----------

/// Left-click on the tray icon: open the settings window by the
/// same path as the menu's Set Interval item. If the settings
/// window is already open, bring it to the foreground instead of
/// opening a second one (the open path itself no-ops while any
/// dialog is up).
pub(crate) fn open_settings_from_tray(hwnd: HWND) {
    let raw = INTERVAL_HWND.load(Ordering::SeqCst);
    if raw != 0 {
        let existing = HWND(raw as isize as *mut c_void);
        unsafe {
            if IsWindow(Some(existing)).as_bool() {
                let _ = SetForegroundWindow(existing);
                return;
            }
        }
    }
    open_interval_window(hwnd);
}

pub(crate) fn show_menu(hwnd: HWND) {
    unsafe {
        let menu = match CreatePopupMenu() {
            Ok(m) => m,
            Err(_) => return,
        };
        let (paused, vk) = {
            let e = lock_engine();
            (e.paused, KEYBIND_VK.load(Ordering::SeqCst))
        };
        let pause_label = if paused { "Resume" } else { "Pause" };
        let pause_w = wide(pause_label);
        let keybind_label = format!("Set Keybind [{}]", key_name(vk));
        let keybind_w = wide(&keybind_label);
        let interval_label = format!("Set Interval [{} ms]", INTERVAL_MS.load(Ordering::SeqCst));
        let interval_w = wide(&interval_label);
        let credits_w = wide("Credits");
        let exit_w = wide("Exit");
        let _ = AppendMenuW(menu, MF_STRING, ID_PAUSE_RESUME, PCWSTR(pause_w.as_ptr()));
        let _ = AppendMenuW(menu, MF_STRING, ID_SET_KEYBIND, PCWSTR(keybind_w.as_ptr()));
        let _ = AppendMenuW(
            menu,
            MF_STRING,
            ID_SET_INTERVAL,
            PCWSTR(interval_w.as_ptr()),
        );
        let sw_w = wide("Start with Windows");
        let sw_flags = MF_STRING
            | if autostart_enabled() {
                MF_CHECKED
            } else {
                MF_UNCHECKED
            };
        let _ = AppendMenuW(menu, sw_flags, ID_START_WITH_WINDOWS, PCWSTR(sw_w.as_ptr()));
        let _ = AppendMenuW(menu, MF_STRING, ID_CREDITS, PCWSTR(credits_w.as_ptr()));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(menu, MF_STRING, ID_EXIT, PCWSTR(exit_w.as_ptr()));

        let mut pt = windows::Win32::Foundation::POINT::default();
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(hwnd);
        let _ = TrackPopupMenu(menu, TPM_RIGHTBUTTON, pt.x, pt.y, Some(0), hwnd, None);
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
    }
}

pub(crate) fn show_credits(hwnd: HWND) {
    let keybind = key_name(KEYBIND_VK.load(Ordering::SeqCst));
    let interval = INTERVAL_MS.load(Ordering::SeqCst);
    let button = current_button().label();
    let jitter = if JITTER_ON.load(Ordering::SeqCst) {
        "on (±10%)"
    } else {
        "off"
    };
    let clicks = format_count(CLICK_COUNT.load(Ordering::Relaxed));
    let mode = current_mode().label();
    let action = match current_action() {
        ClickAction::Burst => format!("Burst ×{}", BURST_CLICKS.load(Ordering::SeqCst)),
        ClickAction::Scroll => {
            format!("Scroll ({:+} notches)", SCROLL_AMT.load(Ordering::SeqCst))
        }
        ClickAction::Key => {
            format!("Key [{}]", key_name(REPEAT_VK.load(Ordering::SeqCst)))
        }
        a => a.label().to_string(),
    };
    let target = match target_mode() {
        TargetMode::Locked => "Locked position".to_string(),
        TargetMode::Sequence => {
            format!("Sequence ({} points)", SEQ_COUNT.load(Ordering::SeqCst))
        }
        TargetMode::Follow => "Follow cursor".to_string(),
    };
    let stop_vk = STOP_VK.load(Ordering::SeqCst);
    let stop = if stop_vk == 0 {
        "not set".to_string()
    } else {
        key_name(stop_vk)
    };
    let mut rules = String::new();
    if FG_RULE.load(Ordering::SeqCst) {
        let exe = fg_label_caption();
        rules.push_str(&format!("\r\n{exe}"));
    }
    if FS_PAUSE.load(Ordering::SeqCst) {
        rules.push_str("\r\nFullscreen pause: on");
    }
    let text = wide(&format!(
        "TrayClick {}\r\n\r\n\
         Created by SEAN (SeanShaffer88).\r\n\
         Built with Rust and the Windows API.\r\n\r\n\
         Keybind: {keybind} — start or stop auto clicking at the cursor.\r\n\
         Stop key: {stop}\r\n\
         Interval: {interval} ms (set it from the tray menu).\r\n\
         Button: {button}\r\n\
         Mode: {mode}\r\n\
         Action: {action}\r\n\
         Target: {target}{rules}\r\n\
         Jitter: {jitter}\r\n\
         Clicks this session: {clicks}\r\n\r\n\
         Safety: while clicking, slam the mouse into the top-left corner\
         of the screen to stop instantly.\r\n\r\n\
         MIT License — see LICENSE.",
        env!("CARGO_PKG_VERSION")
    ));
    let title = wide("TrayClick — Credits");
    unsafe {
        MessageBoxW(
            Some(hwnd),
            PCWSTR(text.as_ptr()),
            PCWSTR(title.as_ptr()),
            MB_OK | MB_ICONINFORMATION,
        );
    }
}
