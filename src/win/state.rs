use super::*;

/// Tray icon callback message.
pub(crate) const WM_TRAYICON: u32 = WM_USER + 1;
/// Posted by the keybind polling thread on a keybind press edge.
pub(crate) const WM_APP_TOGGLE: u32 = WM_APP + 1;
/// Posted by the click thread when the corner failsafe trips, so the
/// UI thread can settle the tray indicator.
pub(crate) const WM_APP_FAILSAFE: u32 = WM_APP + 2;
/// Posted by the click thread when the auto-stop limit is reached.
pub(crate) const WM_APP_LIMIT: u32 = WM_APP + 3;
/// Posted by the click thread when the region guard stops a run.
pub(crate) const WM_APP_REGION: u32 = WM_APP + 4;
/// Posted when the stop-only key is pressed (poll thread or the
/// CLI forwarder): stop clicking, whatever started it.
pub(crate) const WM_APP_STOP: u32 = WM_APP + 5;
/// Posted by a second launch carrying a CLI command; `wparam` is
/// 1 = start, 2 = stop, 3 = toggle.
pub(crate) const WM_APP_COMMAND: u32 = WM_APP + 6;
/// Posted when the run gate (foreground-app rule / fullscreen
/// pause) flips, so the UI thread can settle the held button.
pub(crate) const WM_APP_GATE: u32 = WM_APP + 7;
/// Posted after a capture assigns a key, to (re)register hotkeys.
pub(crate) const WM_APP_REHOTKEY: u32 = WM_APP + 8;
/// Posted by the launch-time update check when a newer release
/// exists; the tag and release URL wait in `update_offer`.
pub(crate) const WM_APP_UPDATE: u32 = WM_APP + 9;
/// The delayed-start countdown timer on the main window.
pub(crate) const ID_DELAY_TIMER: usize = 2;
/// RegisterHotKey ids (their own numbering space).
pub(crate) const ID_HOTKEY_KEYBIND: i32 = 1;
pub(crate) const ID_HOTKEY_STOP: i32 = 2;

pub(crate) const TRAY_ID: u32 = 1;

/// Timer that blinks the tray icon while clicking is on.
pub(crate) const ID_BLINK_TIMER: usize = 1;
pub(crate) const BLINK_MS: u32 = 500;

pub(crate) const ID_PAUSE_RESUME: usize = 1001;
pub(crate) const ID_SET_KEYBIND: usize = 1002;
pub(crate) const ID_SET_INTERVAL: usize = 1003;
pub(crate) const ID_START_WITH_WINDOWS: usize = 1006;
pub(crate) const ID_CREDITS: usize = 1004;
pub(crate) const ID_EXIT: usize = 1005;

// Control IDs inside the Set Interval window.
pub(crate) const ID_IV_1MS: usize = 2001;
pub(crate) const ID_IV_100MS: usize = 2002;
pub(crate) const ID_IV_APPLY: usize = 2003;
pub(crate) const ID_IV_EDIT: usize = 2004;
pub(crate) const ID_IV_BTN_LEFT: usize = 2005;
pub(crate) const ID_IV_BTN_RIGHT: usize = 2006;
pub(crate) const ID_IV_BTN_MIDDLE: usize = 2007;
pub(crate) const ID_IV_JITTER: usize = 2008;
pub(crate) const ID_IV_MODE: usize = 2009;
pub(crate) const ID_IV_POS: usize = 2010;
pub(crate) const ID_IV_LIMIT_EDIT: usize = 2011;
pub(crate) const ID_IV_LIMIT_SET: usize = 2012;
pub(crate) const ID_IV_LAUNCH: usize = 2013;
pub(crate) const ID_IV_ACTION: usize = 2014;
pub(crate) const ID_IV_ALT: usize = 2015;
pub(crate) const ID_IV_BURST_EDIT: usize = 2016;
pub(crate) const ID_IV_GAP_EDIT: usize = 2017;
pub(crate) const ID_IV_PRESS_EDIT: usize = 2018;
pub(crate) const ID_IV_NUM_SET: usize = 2019;
pub(crate) const ID_IV_REPEAT: usize = 2020;
pub(crate) const ID_IV_DRAG: usize = 2021;
pub(crate) const ID_IV_SCROLL_EDIT: usize = 2022;
pub(crate) const ID_IV_RANDOM: usize = 2023;
pub(crate) const ID_IV_MAX_EDIT: usize = 2024;
pub(crate) const ID_IV_RAMP: usize = 2025;
pub(crate) const ID_IV_RAMP_TO_EDIT: usize = 2026;
pub(crate) const ID_IV_RAMP_SECS_EDIT: usize = 2027;
pub(crate) const ID_IV_TIMING_SET: usize = 2028;
// Settings-window page buttons (0.8.0 — the window is paged).
pub(crate) const ID_IV_PAGE_CLICK: usize = 2101;
pub(crate) const ID_IV_PAGE_ACTION: usize = 2102;
pub(crate) const ID_IV_PAGE_TARGET: usize = 2103;
// Targeting page controls (0.8.0).
pub(crate) const ID_IV_PICK_LOCK: usize = 2104;
pub(crate) const ID_IV_OTHER_MON: usize = 2105;
pub(crate) const ID_IV_WINREL: usize = 2106;
pub(crate) const ID_IV_REGION: usize = 2107;
pub(crate) const ID_IV_SEQ_SET: usize = 2108;
pub(crate) const ID_IV_SEQ_CLEAR: usize = 2109;
pub(crate) const ID_IV_SLOT1_NAME: usize = 2110;
pub(crate) const ID_IV_SLOT1_SAVE: usize = 2111;
pub(crate) const ID_IV_SLOT1_USE: usize = 2112;
pub(crate) const ID_IV_SLOT1_COORDS: usize = 2113;
pub(crate) const ID_IV_SLOT2_NAME: usize = 2114;
pub(crate) const ID_IV_SLOT2_SAVE: usize = 2115;
pub(crate) const ID_IV_SLOT2_USE: usize = 2116;
pub(crate) const ID_IV_SLOT2_COORDS: usize = 2117;
pub(crate) const ID_IV_SLOT3_NAME: usize = 2118;
pub(crate) const ID_IV_SLOT3_SAVE: usize = 2119;
pub(crate) const ID_IV_SLOT3_USE: usize = 2120;
pub(crate) const ID_IV_SLOT3_COORDS: usize = 2121;
pub(crate) const ID_IV_OFF_X_EDIT: usize = 2122;
pub(crate) const ID_IV_OFF_Y_EDIT: usize = 2123;
pub(crate) const ID_IV_OFF_SET: usize = 2124;
pub(crate) const ID_IV_PIXEL: usize = 2125;
pub(crate) const ID_IV_PIXEL_SAMPLE: usize = 2126;
pub(crate) const ID_IV_TOL_EDIT: usize = 2127;
pub(crate) const ID_IV_TOL_SET: usize = 2128;
pub(crate) const ID_IV_FOOTER: usize = 2129;
// Clicking-page trigger controls (0.9.0).
pub(crate) const ID_IV_STOPKEY: usize = 2130;
pub(crate) const ID_IV_HOTKEY: usize = 2131;
pub(crate) const ID_IV_DELAY_EDIT: usize = 2132;
pub(crate) const ID_IV_DELAY: usize = 2133;
pub(crate) const ID_IV_FS: usize = 2134;
pub(crate) const ID_IV_FG: usize = 2135;
pub(crate) const ID_IV_FG_LABEL: usize = 2136;
pub(crate) const ID_IV_FG_PICK: usize = 2137;
// Auto-stop seconds row and the top control bar (0.11.0).
pub(crate) const ID_IV_LIMIT_SEC_EDIT: usize = 2138;
pub(crate) const ID_IV_LIMIT_SEC_SET: usize = 2139;
pub(crate) const ID_IV_TOP_KEYNAME: usize = 2140;
pub(crate) const ID_IV_TOP_KEYBIND: usize = 2141;
pub(crate) const ID_IV_TOP_START: usize = 2142;
pub(crate) const ID_IV_TOP_STOP: usize = 2143;
pub(crate) const ID_IV_PAGE_ADV: usize = 2144;
pub(crate) const ID_IV_UPDATE: usize = 2145;
pub(crate) const ID_IV_PROF_NAME: usize = 2146;
pub(crate) const ID_IV_PROF_SAVE: usize = 2147;
pub(crate) const ID_IV_PROF_LOAD: usize = 2148;
// App-picker window controls (0.9.0).
pub(crate) const ID_AP_LIST: usize = 3001;
pub(crate) const ID_AP_SELECT: usize = 3002;
// Update prompt window controls (1.0.0).
pub(crate) const ID_UP_DOWNLOAD: usize = 3101;
pub(crate) const ID_UP_LATER: usize = 3102;

pub(crate) static ENGINE: OnceLock<Mutex<Engine>> = OnceLock::new();
pub(crate) static KEYBIND_VK: AtomicU32 = AtomicU32::new(trayclick::DEFAULT_KEYBIND_VK);
pub(crate) static INTERVAL_MS: AtomicU32 = AtomicU32::new(trayclick::DEFAULT_INTERVAL_MS);
/// Which mouse button is clicked: 0 = left, 1 = right, 2 = middle.
pub(crate) static BUTTON: AtomicU32 = AtomicU32::new(0);
/// Whether interval jitter (±10%) is on.
pub(crate) static JITTER_ON: AtomicBool = AtomicBool::new(false);
/// Clicks sent since the process started (shown in the tooltip and
/// in Credits).
pub(crate) static CLICK_COUNT: AtomicU64 = AtomicU64::new(0);
/// The mode: 0 = Click, 1 = Hold.
pub(crate) static MODE: AtomicU32 = AtomicU32::new(0);
/// The target mode: 0 = Follow cursor, 1 = Locked point,
/// 2 = Sequence of points (0.8.0; replaces the pre-0.8 lock flag).
pub(crate) static TARGET_MODE: AtomicU32 = AtomicU32::new(0);
/// The persistent lock point (crosshair-picked, a slot, or the
/// other-monitor preset) and whether one is set. Persisted.
pub(crate) static LOCK_X: AtomicI32 = AtomicI32::new(0);
pub(crate) static LOCK_Y: AtomicI32 = AtomicI32::new(0);
pub(crate) static LOCK_SET: AtomicBool = AtomicBool::new(false);
/// Window-relative lock: while on and the picked window is alive,
/// the lock point follows it at this offset from its top-left.
/// The window handle itself is matched live, never persisted.
pub(crate) static LOCK_REL: AtomicBool = AtomicBool::new(false);
pub(crate) static LOCK_RX: AtomicI32 = AtomicI32::new(0);
pub(crate) static LOCK_RY: AtomicI32 = AtomicI32::new(0);
pub(crate) static LOCK_HWND: AtomicI32 = AtomicI32::new(0);
/// The fallback lock point captured when a run starts with no
/// persistent point set (the pre-0.8 behaviour), per run only.
pub(crate) static RUN_X: AtomicI32 = AtomicI32::new(0);
pub(crate) static RUN_Y: AtomicI32 = AtomicI32::new(0);
pub(crate) static RUN_SET: AtomicBool = AtomicBool::new(false);
/// The multi-point sequence: points and how many are in use,
/// plus the rotation index (reset when a run starts).
pub(crate) static SEQ_COUNT: AtomicU32 = AtomicU32::new(0);
pub(crate) static SEQ_X: [AtomicI32; 4] = [
    AtomicI32::new(0),
    AtomicI32::new(0),
    AtomicI32::new(0),
    AtomicI32::new(0),
];
pub(crate) static SEQ_Y: [AtomicI32; 4] = [
    AtomicI32::new(0),
    AtomicI32::new(0),
    AtomicI32::new(0),
    AtomicI32::new(0),
];
pub(crate) static SEQ_IDX: AtomicU32 = AtomicU32::new(0);
/// Three named target slots (points + names; names behind a lock
/// because they are Strings).
pub(crate) static SLOT_X: [AtomicI32; 3] =
    [AtomicI32::new(0), AtomicI32::new(0), AtomicI32::new(0)];
pub(crate) static SLOT_Y: [AtomicI32; 3] =
    [AtomicI32::new(0), AtomicI32::new(0), AtomicI32::new(0)];
pub(crate) static SLOT_SET: [AtomicBool; 3] = [
    AtomicBool::new(false),
    AtomicBool::new(false),
    AtomicBool::new(false),
];
pub(crate) static SLOT_NAMES: OnceLock<Mutex<[String; 3]>> = OnceLock::new();
/// Click offset from the cursor/lock point, in pixels.
pub(crate) static OFFSET_X: AtomicI32 = AtomicI32::new(0);
pub(crate) static OFFSET_Y: AtomicI32 = AtomicI32::new(0);
/// The pixel check: click only while the pixel at the click
/// point matches the sampled colour (packed 0xRRGGBB).
pub(crate) static PIXEL_CHECK: AtomicBool = AtomicBool::new(false);
pub(crate) static PIXEL_SET: AtomicBool = AtomicBool::new(false);
pub(crate) static PIXEL_RGB: AtomicU32 = AtomicU32::new(0);
pub(crate) static PIXEL_TOL: AtomicU32 = AtomicU32::new(DEFAULT_PIXEL_TOL);
/// The region guard: stop the run when the patch of screen
/// around the click point changes. The baseline signature is
/// sampled at the run's first cycle.
pub(crate) static REGION_GUARD: AtomicBool = AtomicBool::new(false);
pub(crate) static REGION_BASE: OnceLock<Mutex<Option<[u32; 64]>>> = OnceLock::new();
/// Where the region baseline was sampled in Follow mode (the
/// region is a fixed patch of screen, even when clicks follow
/// the cursor).
pub(crate) static REGION_AX: AtomicI32 = AtomicI32::new(0);
pub(crate) static REGION_AY: AtomicI32 = AtomicI32::new(0);
pub(crate) static REGION_ANCHOR_SET: AtomicBool = AtomicBool::new(false);
/// The settings window's current page (0 = Clicking, 1 = Action,
/// 2 = Targeting) and its paged controls' handles.
pub(crate) static CURRENT_PAGE: AtomicU32 = AtomicU32::new(0);
pub(crate) static PAGE_CONTROLS: OnceLock<Mutex<Vec<(i32, u32)>>> = OnceLock::new();
/// The stop-only key's virtual-key code (0 = unset), and whether
/// RegisterHotKey mode is on. The OK flags record which bindings
/// are actually registered right now (registration can fail, and
/// mouse buttons can't register at all — those keep polling).
pub(crate) static STOP_VK: AtomicU32 = AtomicU32::new(0);
pub(crate) static HOTKEY_MODE: AtomicBool = AtomicBool::new(false);
pub(crate) static KB_HOTKEY_OK: AtomicBool = AtomicBool::new(false);
pub(crate) static STOP_HOTKEY_OK: AtomicBool = AtomicBool::new(false);
/// The run gate: cycles and the held button are live only while
/// this is open. The click thread recomputes it from the
/// foreground-app rule and the fullscreen pause.
pub(crate) static GATE_OPEN: AtomicBool = AtomicBool::new(true);
pub(crate) static FG_RULE: AtomicBool = AtomicBool::new(false);
pub(crate) static FG_EXE: OnceLock<Mutex<String>> = OnceLock::new();
pub(crate) static FS_PAUSE: AtomicBool = AtomicBool::new(false);
/// Check GitHub for a newer release at launch (the only network
/// use); persisted as `check_updates`, default on.
pub(crate) static CHECK_UPDATES: AtomicBool = AtomicBool::new(true);
/// When a delayed start fires (one-shot, never persisted).
pub(crate) static DELAY_END: OnceLock<Mutex<Option<Instant>>> = OnceLock::new();
/// A profile name forwarded by a CLI launch. Profiles land in
/// v1.0.0; until then the name is only remembered here.
pub(crate) static PENDING_PROFILE: OnceLock<Mutex<String>> = OnceLock::new();
/// The app picker's process names, parallel to its listbox rows.
pub(crate) static APP_PICK_EXES: OnceLock<Mutex<Vec<String>>> = OnceLock::new();
/// The update on offer, when the launch-time check found one:
/// (release tag, release page URL), written by the check thread
/// before it posts `WM_APP_UPDATE`, read by the prompt window.
pub(crate) static UPDATE_OFFER: OnceLock<Mutex<Option<(String, String)>>> = OnceLock::new();
/// Auto-stop limit in clicks per run; 0 = no limit.
pub(crate) static LIMIT_CLICKS: AtomicU32 = AtomicU32::new(0);
/// Auto-stop limit in seconds per run; 0 = no limit (0.11.0).
pub(crate) static LIMIT_SECONDS: AtomicU32 = AtomicU32::new(0);
/// Clicks sent in the current run (reset on every activation).
pub(crate) static RUN_COUNT: AtomicU64 = AtomicU64::new(0);
/// Whether clicking starts when TrayClick launches (click mode).
pub(crate) static START_ON_LAUNCH: AtomicBool = AtomicBool::new(false);
/// The click action: 0 = Single, 1 = Double, 2 = Burst.
pub(crate) static ACTION: AtomicU32 = AtomicU32::new(0);
/// Clicks per burst (burst action) and the gap between them.
pub(crate) static BURST_CLICKS: AtomicU32 = AtomicU32::new(trayclick::DEFAULT_BURST_CLICKS);
pub(crate) static BURST_GAP_MS: AtomicU32 = AtomicU32::new(trayclick::DEFAULT_BURST_GAP_MS);
/// How long each click holds its button down (0 = instant).
pub(crate) static PRESS_MS: AtomicU32 = AtomicU32::new(0);
/// Whether consecutive clicks alternate between button partners.
pub(crate) static ALTERNATE: AtomicBool = AtomicBool::new(false);
/// Wheel notches per Scroll cycle (negative = down).
pub(crate) static SCROLL_AMT: AtomicI32 = AtomicI32::new(1);
/// The keystroke the Key action repeats.
pub(crate) static REPEAT_VK: AtomicU32 = AtomicU32::new(trayclick::DEFAULT_REPEAT_VK);
/// The Drag action's two points and whether they have been set.
pub(crate) static DRAG_AX: AtomicI32 = AtomicI32::new(0);
pub(crate) static DRAG_AY: AtomicI32 = AtomicI32::new(0);
pub(crate) static DRAG_BX: AtomicI32 = AtomicI32::new(0);
pub(crate) static DRAG_BY: AtomicI32 = AtomicI32::new(0);
pub(crate) static DRAG_SET: AtomicBool = AtomicBool::new(false);
/// Random-interval mode: each cycle picks within [interval, max].
pub(crate) static RANDOM_ON: AtomicBool = AtomicBool::new(false);
pub(crate) static INTERVAL_MAX_MS: AtomicU32 = AtomicU32::new(0);
/// Speed ramp: the interval eases from the base to `ramp_to_ms`
/// over `ramp_seconds` of each run.
pub(crate) static RAMP_ON: AtomicBool = AtomicBool::new(false);
pub(crate) static RAMP_TO_MS: AtomicU32 = AtomicU32::new(0);
pub(crate) static RAMP_SECONDS: AtomicU32 = AtomicU32::new(60);
/// Whether the mouse button is currently held down (hold mode).
/// Every stop path funnels through `refresh_indicator`, which calls
/// `sync_hold_state` — so every stop path releases the button.
pub(crate) static HELD: AtomicU64 = AtomicU64::new(0);
pub(crate) static RUN_ID: AtomicU64 = AtomicU64::new(0);
pub(crate) static ACTION_RUN: Mutex<Option<ActionRun>> = Mutex::new(None);
pub(crate) fn input_owner() -> &'static Mutex<InputOwner<INPUT>> {
    static OWNER: OnceLock<Mutex<InputOwner<INPUT>>> = OnceLock::new();
    OWNER.get_or_init(|| Mutex::new(InputOwner::default()))
}
/// Which blink phase is on screen: `true` while the normal icon is
/// showing, `false` while the active icon is. Only touched on the
/// UI thread (timer + state-change handlers).
pub(crate) static BLINK_NORMAL_SHOWN: AtomicBool = AtomicBool::new(true);

pub(crate) fn engine() -> &'static Mutex<Engine> {
    ENGINE.get_or_init(|| Mutex::new(Engine::new()))
}

/// Lock the engine, recovering the state if a previous holder
/// panicked while holding it. `Engine` is two bools — always safe to
/// keep using — and panicking inside a window proc (or silently
/// ignoring the user's keypress) would be strictly worse.
pub(crate) fn lock_engine() -> MutexGuard<'static, Engine> {
    engine()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub(crate) fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}
pub(crate) fn button_u32(b: ClickButton) -> u32 {
    match b {
        ClickButton::Left => 0,
        ClickButton::Right => 1,
        ClickButton::Middle => 2,
    }
}

pub(crate) fn current_button() -> ClickButton {
    match BUTTON.load(Ordering::SeqCst) {
        1 => ClickButton::Right,
        2 => ClickButton::Middle,
        _ => ClickButton::Left,
    }
}

pub(crate) fn mode_u32(m: ClickMode) -> u32 {
    match m {
        ClickMode::Click => 0,
        ClickMode::Hold => 1,
        ClickMode::Momentary => 2,
    }
}

pub(crate) fn current_mode() -> ClickMode {
    match MODE.load(Ordering::SeqCst) {
        1 => ClickMode::Hold,
        2 => ClickMode::Momentary,
        _ => ClickMode::Click,
    }
}

pub(crate) fn action_u32(a: ClickAction) -> u32 {
    match a {
        ClickAction::Single => 0,
        ClickAction::Double => 1,
        ClickAction::Burst => 2,
        ClickAction::Scroll => 3,
        ClickAction::Key => 4,
        ClickAction::Drag => 5,
    }
}

pub(crate) fn current_action() -> ClickAction {
    match ACTION.load(Ordering::SeqCst) {
        1 => ClickAction::Double,
        2 => ClickAction::Burst,
        3 => ClickAction::Scroll,
        4 => ClickAction::Key,
        5 => ClickAction::Drag,
        _ => ClickAction::Single,
    }
}

pub(crate) fn target_u32(t: TargetMode) -> u32 {
    match t {
        TargetMode::Follow => 0,
        TargetMode::Locked => 1,
        TargetMode::Sequence => 2,
    }
}

pub(crate) fn target_mode() -> TargetMode {
    match TARGET_MODE.load(Ordering::SeqCst) {
        1 => TargetMode::Locked,
        2 => TargetMode::Sequence,
        _ => TargetMode::Follow,
    }
}

pub(crate) fn slot_names() -> &'static Mutex<[String; 3]> {
    SLOT_NAMES.get_or_init(|| Mutex::new([String::new(), String::new(), String::new()]))
}

pub(crate) fn fg_exe() -> &'static Mutex<String> {
    FG_EXE.get_or_init(|| Mutex::new(String::new()))
}

pub(crate) fn delay_end() -> &'static Mutex<Option<Instant>> {
    DELAY_END.get_or_init(|| Mutex::new(None))
}

pub(crate) fn pending_profile() -> &'static Mutex<String> {
    PENDING_PROFILE.get_or_init(|| Mutex::new(String::new()))
}

pub(crate) fn update_offer() -> &'static Mutex<Option<(String, String)>> {
    UPDATE_OFFER.get_or_init(|| Mutex::new(None))
}

pub(crate) fn app_pick_exes() -> &'static Mutex<Vec<String>> {
    APP_PICK_EXES.get_or_init(|| Mutex::new(Vec::new()))
}

pub(crate) fn region_base() -> &'static Mutex<Option<[u32; 64]>> {
    REGION_BASE.get_or_init(|| Mutex::new(None))
}

pub(crate) fn page_controls() -> &'static Mutex<Vec<(i32, u32)>> {
    PAGE_CONTROLS.get_or_init(|| Mutex::new(Vec::new()))
}
