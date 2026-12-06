pub(crate) use std::ffi::c_void;
pub(crate) use std::path::PathBuf;
pub(crate) use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, Ordering};
pub(crate) use std::sync::{Mutex, MutexGuard, OnceLock};
pub(crate) use std::time::{Duration, Instant};

pub(crate) use trayclick::{
    absolute_coord, auto_stop_reached, choose_config_file, colour_matches, effective_button,
    format_count, ico_image_for_size, in_failsafe_corner, is_extended_key, jittered_interval_ms,
    key_name, next_click_deadline, parse_cli_full, perform_press, ramped_interval_ms,
    rect_is_fullscreen, region_changed, validate_cli, wait_for_action, ActionClock, ActionInput,
    ActionRun, CliCommand, CliOptions, ClickAction, ClickButton, ClickMode, Config, ConfigChoice,
    Engine, InputOwner, KeyPressDetector, KeyReleaseDetector, PressBatch, TargetMode,
    DEFAULT_PIXEL_TOL, MAX_SLOT_NAME, USAGE,
};

pub(crate) use windows::core::{w, PCWSTR, PWSTR};
pub(crate) use windows::Win32::Foundation::{
    CloseHandle, GetLastError, COLORREF, ERROR_ALREADY_EXISTS, ERROR_FILE_NOT_FOUND, ERROR_SUCCESS,
    HWND, LPARAM, LRESULT, POINT, RECT, WPARAM,
};
pub(crate) use windows::Win32::Graphics::Gdi::{
    CreateSolidBrush, GetDC, GetMonitorInfoW, GetPixel, MonitorFromWindow, HBRUSH, HDC,
    MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
pub(crate) use windows::Win32::System::Console::{
    AttachConsole, GetStdHandle, ATTACH_PARENT_PROCESS, STD_OUTPUT_HANDLE,
};
pub(crate) use windows::Win32::System::DataExchange::COPYDATASTRUCT;
pub(crate) use windows::Win32::System::LibraryLoader::GetModuleHandleW;
pub(crate) use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_SZ, REG_VALUE_TYPE,
};
pub(crate) use windows::Win32::System::Threading::{
    CreateMutexW, OpenMutexW, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT,
    PROCESS_QUERY_LIMITED_INFORMATION, SYNCHRONIZATION_ACCESS_RIGHTS,
};
pub(crate) use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
pub(crate) use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, RegisterHotKey, SendInput, UnregisterHotKey, INPUT, INPUT_0, INPUT_KEYBOARD,
    INPUT_MOUSE, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP,
    MOD_NOREPEAT, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP,
    MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN,
    MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_VIRTUALDESK, MOUSEEVENTF_WHEEL, MOUSEINPUT, MOUSE_EVENT_FLAGS,
    VIRTUAL_KEY,
};
pub(crate) use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW,
};
pub(crate) use windows::Win32::UI::WindowsAndMessaging::*;

pub(crate) mod autostart;
pub(crate) mod cli;
pub(crate) mod config_io;
pub(crate) mod engine;
pub(crate) mod overlays;
pub(crate) mod run;
pub(crate) mod settings;
pub(crate) mod state;
pub(crate) mod theme;
pub(crate) mod tray;
pub(crate) mod update;
pub(crate) mod window;

pub(crate) use autostart::*;
pub(crate) use cli::*;
pub(crate) use config_io::*;
pub(crate) use engine::*;
pub use overlays::open_capture_window;
pub(crate) use overlays::*;
pub(crate) use run::run;
pub(crate) use settings::*;
pub use settings::{fg_label_caption, open_interval_window, INTERVAL_HWND};
pub(crate) use state::*;
pub(crate) use theme::*;
pub(crate) use tray::*;
pub use update::{open_update_window, update_check_thread};
pub(crate) use window::*;
