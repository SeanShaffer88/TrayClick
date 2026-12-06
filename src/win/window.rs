use trayclick::sanitize_slot_name;

use super::*;

// ---------- main (hidden) window ----------

pub(crate) unsafe extern "system" fn wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // Explorer (re)created the taskbar: re-add the tray icon, which
    // does not survive an Explorer restart on its own.
    let taskbar_msg = TASKBAR_CREATED_MSG.load(Ordering::SeqCst);
    if taskbar_msg != 0 && msg == taskbar_msg {
        tray_add(hwnd);
        refresh_indicator(hwnd);
        return LRESULT(0);
    }
    match msg {
        m if m == WM_APP_FAILSAFE => {
            // The clicker already stopped; just settle the icon.
            refresh_indicator(hwnd);
            LRESULT(0)
        }
        m if m == WM_APP_LIMIT => {
            // The clicker stopped at the auto-stop limit; settle.
            refresh_indicator(hwnd);
            LRESULT(0)
        }
        m if m == WM_APP_REGION => {
            // The region guard stopped the run; settle the icon.
            refresh_indicator(hwnd);
            LRESULT(0)
        }
        WM_TRAYICON => {
            // Left-click opens the settings window; right-click
            // opens the menu (0.11.0 — before, both opened it).
            let event = lparam.0 as u32;
            if event == WM_RBUTTONUP {
                show_menu(hwnd);
            } else if event == WM_LBUTTONUP {
                open_settings_from_tray(hwnd);
            }
            LRESULT(0)
        }
        m if m == WM_APP_TOGGLE => {
            handle_keybind_press(hwnd);
            LRESULT(0)
        }
        m if m == WM_APP_STOP => {
            engine_stop(hwnd);
            LRESULT(0)
        }
        m if m == WM_APP_COMMAND => {
            // A forwarded CLI command: 1 = start, 2 = stop, 3 = toggle.
            match wparam.0 {
                1 => engine_start(hwnd),
                2 => engine_stop(hwnd),
                3 => handle_keybind_press(hwnd),
                _ => {}
            }
            LRESULT(0)
        }
        m if m == WM_APP_GATE => {
            // The run gate flipped; settle the held button + icon.
            refresh_indicator(hwnd);
            LRESULT(0)
        }
        m if m == WM_APP_REHOTKEY => {
            register_hotkeys(hwnd);
            LRESULT(0)
        }
        m if m == WM_APP_UPDATE => {
            // The launch-time check found a newer release.
            open_update_window(hwnd);
            LRESULT(0)
        }
        WM_HOTKEY => {
            if wparam.0 as i32 == ID_HOTKEY_KEYBIND {
                handle_keybind_press(hwnd);
            } else if wparam.0 as i32 == ID_HOTKEY_STOP {
                engine_stop(hwnd);
            }
            LRESULT(0)
        }
        WM_COPYDATA => {
            // A forwarded CLI --profile: remember the name.
            // (Profiles themselves arrive in v1.0.0.) The payload
            // is a slot name (at most 20 characters, at most four
            // bytes each), so anything larger is not a profile
            // name — and the length comes from the sender, so it
            // is never trusted past that bound.
            const MAX_PROFILE_BYTES: u32 = (MAX_SLOT_NAME as u32) * 4;
            let cds = unsafe { &*(lparam.0 as *const COPYDATASTRUCT) };
            if cds.dwData == 1
                && cds.cbData > 0
                && cds.cbData <= MAX_PROFILE_BYTES
                && !cds.lpData.is_null()
            {
                let bytes = unsafe {
                    std::slice::from_raw_parts(cds.lpData as *const u8, cds.cbData as usize)
                };
                let name = String::from_utf8_lossy(bytes).into_owned();
                if !name.trim().is_empty() {
                    *pending_profile()
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner()) = name.clone();
                    match apply_profile(&name) {
                        Ok(()) => {
                            let t = wide(&format!(
                                "Profile \"{}\" loaded.",
                                sanitize_slot_name(&name)
                            ));
                            let title = wide("TrayClick — Profile");
                            MessageBoxW(
                                Some(hwnd),
                                PCWSTR(t.as_ptr()),
                                PCWSTR(title.as_ptr()),
                                MB_OK | MB_ICONINFORMATION,
                            );
                        }
                        Err(e) => {
                            let t = wide(&e);
                            let title = wide("TrayClick — Profile");
                            MessageBoxW(
                                Some(hwnd),
                                PCWSTR(t.as_ptr()),
                                PCWSTR(title.as_ptr()),
                                MB_OK | MB_ICONWARNING,
                            );
                        }
                    }
                    let raw = INTERVAL_HWND.load(Ordering::SeqCst);
                    if raw != 0 {
                        relabel_interval_controls(HWND(raw as isize as *mut std::ffi::c_void));
                    }
                }
            }
            LRESULT(1)
        }
        WM_TIMER if wparam.0 == ID_DELAY_TIMER => {
            // The delayed start fires: kill the one-shot timer
            // and start clicking.
            unsafe {
                let _ = KillTimer(Some(hwnd), ID_DELAY_TIMER);
            }
            *delay_end()
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
            engine_start(hwnd);
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == ID_BLINK_TIMER => {
            if lock_engine().is_clicking_now() {
                // Alternate normal <-> active icon.
                let show_normal = !BLINK_NORMAL_SHOWN.load(Ordering::SeqCst);
                BLINK_NORMAL_SHOWN.store(show_normal, Ordering::SeqCst);
                let icon = if show_normal {
                    app_icon()
                } else {
                    active_icon()
                };
                tray_modify(hwnd, icon, &on_tooltip());
            } else {
                // State changed without a refresh; settle the icon.
                refresh_indicator(hwnd);
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            match wparam.0 & 0xFFFF {
                ID_PAUSE_RESUME => {
                    lock_engine().toggle_pause();
                    refresh_indicator(hwnd);
                }
                ID_SET_KEYBIND => open_capture_window(hwnd),
                ID_SET_INTERVAL => open_interval_window(hwnd),
                ID_START_WITH_WINDOWS => set_autostart(!autostart_enabled()),
                ID_CREDITS => show_credits(hwnd),
                ID_EXIT => {
                    release_inputs_on_exit();
                    tray_remove(hwnd);
                    let _ = DestroyWindow(hwnd);
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            // Finish accepted input cleanup before the worker can be terminated.
            release_inputs_on_exit();
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
