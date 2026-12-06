//! The launch-time update check and its prompt window.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use trayclick::{is_newer_version, parse_latest_release, LATEST_RELEASE_URL};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows::Win32::Graphics::Gdi::{
    CreateSolidBrush, DrawTextW, FillRect, FrameRect, SetBkMode, SetTextColor, DT_CENTER,
    DT_SINGLELINE, DT_VCENTER, TRANSPARENT,
};
use windows::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryDataAvailable,
    WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest,
    WinHttpSetTimeouts, INTERNET_DEFAULT_HTTPS_PORT, WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
    WINHTTP_FLAG_SECURE, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{
    GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
};
use windows::Win32::UI::Controls::DRAWITEMSTRUCT;
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::Shell::ShellExecuteW;

use super::*;

// ---------- update check (1.0.0) ----------

/// The launch-time update check, on its own thread so startup
/// never waits for the network. It runs at every launch unless the
/// user turned `check_updates` off in the settings (persisted in
/// config.json), and its only visible trace
/// is the prompt window when GitHub's latest release is newer
/// than this build. Every failure along the way (offline, DNS,
/// TLS, a non-200 reply, a body that does not parse) simply ends
/// the thread: no window, no retry, nothing written anywhere.
/// This check is the program's only network use.
pub fn update_check_thread() {
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
    }
    let Some(body) = fetch_latest_release() else {
        return;
    };
    let Some((tag, url)) = parse_latest_release(&body) else {
        return;
    };
    if !is_newer_version(env!("CARGO_PKG_VERSION"), &tag) {
        return;
    }
    *update_offer()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some((tag, url));
    post_main(WM_APP_UPDATE);
}

/// GET the latest-release JSON from GitHub over WinHTTP, with the
/// user agent GitHub's API requires. `None` on any failure.
fn fetch_latest_release() -> Option<String> {
    let (_, after_scheme) = LATEST_RELEASE_URL.split_once("://")?;
    let (host, path) = after_scheme.split_once('/')?;
    let agent = wide("TrayClick");
    let host_w = wide(host);
    let path_w = wide(&format!("/{path}"));
    unsafe {
        let session = WinHttpOpen(
            PCWSTR(agent.as_ptr()),
            WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        );
        if session.is_null() {
            return None;
        }
        // Resolve/connect/send/receive each get ~10 s; an
        // unreachable network must not linger past that.
        let _ = WinHttpSetTimeouts(session, 10_000, 10_000, 10_000, 10_000);
        let connect = WinHttpConnect(
            session,
            PCWSTR(host_w.as_ptr()),
            INTERNET_DEFAULT_HTTPS_PORT,
            0,
        );
        if connect.is_null() {
            let _ = WinHttpCloseHandle(session);
            return None;
        }
        let request = WinHttpOpenRequest(
            connect,
            w!("GET"),
            PCWSTR(path_w.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        );
        if request.is_null() {
            let _ = WinHttpCloseHandle(connect);
            let _ = WinHttpCloseHandle(session);
            return None;
        }
        let body = send_and_read_release(request);
        let _ = WinHttpCloseHandle(request);
        let _ = WinHttpCloseHandle(connect);
        let _ = WinHttpCloseHandle(session);
        body
    }
}

/// Send the prepared request and read its body, requiring an
/// HTTP 200. Split out of `fetch_latest_release` so that function
/// only juggles handle lifetimes.
fn send_and_read_release(request: *mut c_void) -> Option<String> {
    unsafe {
        WinHttpSendRequest(request, None, None, 0, 0, 0).ok()?;
        WinHttpReceiveResponse(request, std::ptr::null_mut()).ok()?;
        // The status code is a pseudo-header: it is queried
        // with no header name (NULL) and no header index
        // (WINHTTP_NO_HEADER_INDEX, which is NULL) — passing
        // any other pointer value here makes WinHTTP read from
        // that address and crash inside winhttp.dll (field
        // report 2026-11-02: 1.0.0 died at launch, exception
        // 0xc0000005 in winhttp.dll).
        let mut status: u32 = 0;
        let mut len = std::mem::size_of::<u32>() as u32;
        WinHttpQueryHeaders(
            request,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some(&mut status as *mut u32 as *mut c_void),
            &mut len,
            std::ptr::null_mut(),
        )
        .ok()?;
        if status != 200 {
            return None;
        }
        let mut bytes: Vec<u8> = Vec::new();
        loop {
            let mut available: u32 = 0;
            WinHttpQueryDataAvailable(request, &mut available).ok()?;
            if available == 0 {
                break;
            }
            // The release JSON is a few KB; anything past 1 MiB
            // is not it, whatever answered.
            if bytes.len() + available as usize > 1_048_576 {
                return None;
            }
            let mut chunk = vec![0u8; available as usize];
            let mut read: u32 = 0;
            WinHttpReadData(
                request,
                chunk.as_mut_ptr() as *mut c_void,
                available,
                &mut read,
            )
            .ok()?;
            if read == 0 {
                break;
            }
            chunk.truncate(read as usize);
            bytes.extend_from_slice(&chunk);
        }
        String::from_utf8(bytes).ok()
    }
}

/// Owner-draw the prompt's Download button, matching the settings
/// window's Start button: red fill, brighter red border, white
/// text (see `draw_run_button`).
fn draw_download_button(dis: &DRAWITEMSTRUCT) {
    unsafe {
        let hdc = dis.hDC;
        let rc = dis.rcItem;
        FillRect(hdc, &rc, start_fill_brush());
        FrameRect(hdc, &rc, accent_brush());
        let mut buf = [0u16; 32];
        let n = GetWindowTextW(dis.hwndItem, &mut buf);
        if n > 0 {
            SetBkMode(hdc, TRANSPARENT);
            SetTextColor(hdc, COLORREF(0x00FF_FFFF));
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

unsafe extern "system" fn update_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_COMMAND => {
            match wparam.0 & 0xFFFF {
                ID_UP_DOWNLOAD => {
                    // Open the release page in the browser; the
                    // download and install stay the user's own
                    // steps — nothing is fetched or run for them.
                    let url = update_offer()
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .as_ref()
                        .map(|(_, url)| url.clone());
                    if let Some(url) = url {
                        let url_w = wide(&url);
                        let _ = ShellExecuteW(
                            Some(hwnd),
                            w!("open"),
                            PCWSTR(url_w.as_ptr()),
                            PCWSTR::null(),
                            PCWSTR::null(),
                            SW_SHOWNORMAL,
                        );
                    }
                    let _ = DestroyWindow(hwnd);
                }
                // Later — and IDCANCEL (2), which the dialog
                // message loop sends for Esc — just closes.
                ID_UP_LATER | 2 => {
                    let _ = DestroyWindow(hwnd);
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
            // The settings window's charcoal theme.
            let hdc = windows::Win32::Graphics::Gdi::HDC(wparam.0 as *mut c_void);
            SetTextColor(hdc, COLORREF(0x00F2F2F2));
            SetBkMode(hdc, TRANSPARENT);
            LRESULT(settings_bg_brush().0 as isize)
        }
        WM_DRAWITEM => {
            let dis = unsafe { &*(lparam.0 as *const DRAWITEMSTRUCT) };
            draw_download_button(dis);
            LRESULT(1)
        }
        WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            UPDATE_HWND.store(0, Ordering::SeqCst);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

/// Open the update prompt, or raise it if it is somehow already
/// open. Called from the main window on `WM_APP_UPDATE`; styled
/// exactly like the settings window (charcoal background, dark
/// title bar, red accent on the primary button).
pub fn open_update_window(parent: HWND) {
    let raw = UPDATE_HWND.load(Ordering::SeqCst);
    if raw != 0 {
        let existing = HWND(raw as isize as *mut c_void);
        unsafe {
            if IsWindow(Some(existing)).as_bool() {
                let _ = SetForegroundWindow(existing);
                return;
            }
        }
    }
    let Some((tag, _url)) = update_offer()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone()
    else {
        return;
    };
    unsafe {
        let instance = GetModuleHandleW(PCWSTR::null()).unwrap_or_default();
        static REGISTERED: AtomicBool = AtomicBool::new(false);
        if !REGISTERED.swap(true, Ordering::SeqCst) {
            let wc = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(update_wndproc),
                hInstance: instance.into(),
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                hbrBackground: CreateSolidBrush(COLORREF(0x001B_1B1B)),
                lpszClassName: w!("TrayClickUpdate"),
                ..Default::default()
            };
            RegisterClassW(&wc);
        }
        // Fixed layout in physical pixels, like the settings
        // window (the process is per-monitor DPI aware, so no
        // scaling helper exists to reuse), centred on the screen.
        let width = 440;
        let height = 172;
        let x = (GetSystemMetrics(SM_CXSCREEN) - width) / 2;
        let y = (GetSystemMetrics(SM_CYSCREEN) - height) / 2;
        let hwnd = match CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("TrayClickUpdate"),
            w!("TrayClick — Update available"),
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
            Err(_) => return,
        };
        UPDATE_HWND.store(hwnd.0 as i32, Ordering::SeqCst);
        // Dark title bar to match the charcoal client area.
        let dark: i32 = 1;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark as *const i32 as *const c_void,
            std::mem::size_of::<i32>() as u32,
        );
        let label_style = WS_CHILD | WS_VISIBLE;
        let btn_style = WS_CHILD | WS_VISIBLE | WS_TABSTOP;
        // BS_OWNERDRAW (0xB) for the Download button.
        let owner_style = btn_style | WINDOW_STYLE(0x0000_000B);
        let version = tag.strip_prefix('v').unwrap_or(&tag);
        let line1 = wide(&format!("TrayClick {version} is available."));
        let _ = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("STATIC"),
            PCWSTR(line1.as_ptr()),
            label_style,
            20,
            18,
            384,
            20,
            Some(hwnd),
            None,
            Some(instance.into()),
            None,
        );
        let line2 = wide(&format!(
            "You have {}. Download it from the release page?",
            env!("CARGO_PKG_VERSION")
        ));
        let _ = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("STATIC"),
            PCWSTR(line2.as_ptr()),
            label_style,
            20,
            44,
            384,
            20,
            Some(hwnd),
            None,
            Some(instance.into()),
            None,
        );
        let _ = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("BUTTON"),
            w!("Download"),
            owner_style,
            192,
            84,
            108,
            32,
            Some(hwnd),
            Some(HMENU(ID_UP_DOWNLOAD as *mut c_void)),
            Some(instance.into()),
            None,
        );
        let later = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("BUTTON"),
            w!("Later"),
            btn_style,
            308,
            84,
            108,
            32,
            Some(hwnd),
            Some(HMENU(ID_UP_LATER as *mut c_void)),
            Some(instance.into()),
            None,
        );
        // Focus rests on Later, so a stray keypress while the
        // prompt appears can only dismiss it, never open a page.
        if let Ok(later) = later {
            let _ = SetFocus(Some(later));
        }
    }
}

// ---------- main (hidden) window ----------
