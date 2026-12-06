use crate::*;
use std::path::{Path, PathBuf};

/// The outcome of choosing which config file this launch reads and
/// writes (0.10.0). `path` is the file to use; `migrate_from`, when
/// set, is an older config file the caller should copy to `path`
/// first (best-effort) so the user's settings follow the move.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigChoice {
    pub path: PathBuf,
    pub migrate_from: Option<PathBuf>,
}

/// Decide between the portable config (a `data\config.json` next to
/// the executable — used by both the portable and the installed
/// build since 0.10.0) and the legacy one
/// (`%APPDATA%\TrayClick\config.json`, where every version before
/// 0.10.0 kept it).
///
/// An existing portable file always wins. Otherwise the portable
/// location is used when its directory is writable, copying the
/// legacy file over first when one exists. The legacy location is
/// the fallback for an unwritable install directory, so settings
/// are never lost either way.
pub fn choose_config_file(
    portable: &Path,
    legacy: &Path,
    portable_exists: bool,
    legacy_exists: bool,
    portable_dir_writable: bool,
) -> ConfigChoice {
    if portable_exists {
        ConfigChoice {
            path: portable.to_path_buf(),
            migrate_from: None,
        }
    } else if portable_dir_writable {
        ConfigChoice {
            path: portable.to_path_buf(),
            migrate_from: if legacy_exists {
                Some(legacy.to_path_buf())
            } else {
                None
            },
        }
    } else {
        ConfigChoice {
            path: legacy.to_path_buf(),
            migrate_from: None,
        }
    }
}

/// Persisted settings: the keybind, the click interval, which mouse
/// button is clicked, whether interval jitter is on, the mode (click
/// or hold), whether clicks lock to the position where clicking
/// started, the auto-stop limits in clicks and in seconds (0 = no
/// limit; the first one reached stops the run), and whether clicking
/// starts when TrayClick launches (click mode only).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub keybind_vk: u32,
    pub interval_ms: u32,
    pub button: ClickButton,
    pub jitter: bool,
    pub mode: ClickMode,
    pub lock_position: bool,
    pub limit_clicks: u32,
    /// The auto-stop time limit, in seconds (0 = no limit). Added in
    /// 0.11.0; absent in older files, where it defaults to 0.
    pub limit_seconds: u32,
    pub start_on_launch: bool,
    pub action: ClickAction,
    pub burst_clicks: u32,
    pub burst_gap_ms: u32,
    pub press_ms: u32,
    pub alternate: bool,
    pub scroll_amount: i32,
    pub repeat_vk: u32,
    pub drag_ax: i32,
    pub drag_ay: i32,
    pub drag_bx: i32,
    pub drag_by: i32,
    pub drag_set: bool,
    pub random_interval: bool,
    pub interval_max_ms: u32,
    pub ramp: bool,
    pub ramp_to_ms: u32,
    pub ramp_seconds: u32,
    // Fields added in 0.8.0 (50-enhancement program, slice 3 —
    // targeting). `lock_position` above is kept in sync with `target`
    // (true unless Follow) so pre-0.8 builds can still read the file.
    pub target: TargetMode,
    /// The persistent lock point, picked with the crosshair overlay
    /// (slice-2 runs captured one per activation; that fallback stays
    /// for when no persistent point is set).
    pub lock_x: i32,
    pub lock_y: i32,
    pub lock_set: bool,
    /// Window-relative lock: the point follows the window it was
    /// picked on, at this offset from the window's top-left corner.
    /// (The window itself is matched live, never persisted.)
    pub lock_rel: bool,
    pub lock_rx: i32,
    pub lock_ry: i32,
    /// The multi-point sequence (first `seq_count` points are used).
    pub seq_count: u32,
    pub seq_x: [i32; 4],
    pub seq_y: [i32; 4],
    /// Three named target slots.
    pub slot_x: [i32; 3],
    pub slot_y: [i32; 3],
    pub slot_set: [bool; 3],
    pub slot_names: [String; 3],
    /// Click offset from the cursor/lock point, in pixels.
    pub offset_x: i32,
    pub offset_y: i32,
    /// The pixel check: only click while the pixel at the click
    /// point matches `pixel_rgb` (packed 0xRRGGBB) within tolerance.
    pub pixel_check: bool,
    pub pixel_set: bool,
    pub pixel_rgb: u32,
    pub pixel_tol: u32,
    /// Stop the run when the region around the click point changes.
    pub region_guard: bool,
    // Fields added in 0.9.0 (50-enhancement program, slice 4 —
    // triggers & automation).
    /// A separate stop-only key (a virtual-key code; 0 = unset).
    /// May be a mouse side button, like the keybind.
    pub stop_vk: u32,
    /// Use RegisterHotKey instead of polling for the keybind and
    /// stop key (near-zero idle CPU). Polling stays the default and
    /// the fallback whenever a hotkey cannot be registered (and for
    /// mouse-button bindings and momentary mode, which need release
    /// events hotkeys cannot deliver).
    pub hotkey_mode: bool,
    /// The foreground-app rule: cycles run only while `fg_exe` is
    /// the foreground process (empty = no app picked yet).
    pub fg_rule: bool,
    pub fg_exe: String,
    /// Pause cycles while a fullscreen window is in the foreground.
    pub fs_pause: bool,
    /// Check GitHub for a newer release at launch (the program's only
    /// network use). Added later; absent in older files, defaults to
    /// true so existing users keep the check until they opt out.
    pub check_updates: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            keybind_vk: DEFAULT_KEYBIND_VK,
            interval_ms: DEFAULT_INTERVAL_MS,
            button: ClickButton::Left,
            jitter: false,
            mode: ClickMode::Click,
            lock_position: false,
            limit_clicks: 0,
            limit_seconds: 0,
            start_on_launch: false,
            action: ClickAction::Single,
            burst_clicks: DEFAULT_BURST_CLICKS,
            burst_gap_ms: DEFAULT_BURST_GAP_MS,
            press_ms: 0,
            alternate: false,
            scroll_amount: 1,
            repeat_vk: DEFAULT_REPEAT_VK,
            drag_ax: 0,
            drag_ay: 0,
            drag_bx: 0,
            drag_by: 0,
            drag_set: false,
            random_interval: false,
            interval_max_ms: 0,
            ramp: false,
            ramp_to_ms: 0,
            ramp_seconds: 60,
            target: TargetMode::Follow,
            lock_x: 0,
            lock_y: 0,
            lock_set: false,
            lock_rel: false,
            lock_rx: 0,
            lock_ry: 0,
            seq_count: 0,
            seq_x: [0; 4],
            seq_y: [0; 4],
            slot_x: [0; 3],
            slot_y: [0; 3],
            slot_set: [false; 3],
            slot_names: [String::new(), String::new(), String::new()],
            offset_x: 0,
            offset_y: 0,
            pixel_check: false,
            pixel_set: false,
            pixel_rgb: 0,
            pixel_tol: DEFAULT_PIXEL_TOL,
            region_guard: false,
            stop_vk: 0,
            hotkey_mode: false,
            fg_rule: false,
            fg_exe: String::new(),
            fs_pause: false,
            check_updates: true,
        }
    }
}

/// Whether `text` is exactly one JSON object (surrounding whitespace
/// aside): braces balanced, never dipping below zero, and closing for
/// the last time only at the final character. Two configs pasted one
/// after another therefore do not read as one config carrying the
/// first one's values.
pub(crate) fn is_one_json_object(text: &str) -> bool {
    let trimmed = text.trim();
    if !trimmed.starts_with('{') || !trimmed.ends_with('}') {
        return false;
    }
    let mut depth = 0i32;
    let mut in_string = false;
    let mut escaped = false;
    let last = trimmed.chars().count() - 1;
    for (i, c) in trimmed.chars().enumerate() {
        if in_string {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                in_string = false;
            }
            continue;
        }
        match c {
            '"' => in_string = true,
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth < 0 {
                    return false;
                }
                // Returning to zero before the end means a second
                // value follows: not one object.
                if depth == 0 && i != last {
                    return false;
                }
            }
            _ => {}
        }
    }
    depth == 0 && !in_string
}

/// Whether a number token ends where a JSON value must: at a comma or
/// the object's closing brace. Anything else (`1.5`, `12abc`) is not a
/// whole number, however many digits it starts with.
pub(crate) fn number_ends_cleanly(rest: &str) -> bool {
    matches!(rest.trim_start().chars().next(), Some(',') | Some('}'))
}

/// Read one unsigned-integer field out of the hand-rolled JSON object.
pub(crate) fn json_u32(text: &str, key: &str) -> Option<u32> {
    let start = text.find(key)? + key.len();
    let rest = text[start..].trim_start();
    let rest = rest.strip_prefix(':')?.trim_start();
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() || !number_ends_cleanly(&rest[digits.len()..]) {
        return None;
    }
    digits.parse().ok()
}

/// Read one signed-integer field out of the hand-rolled JSON object.
pub(crate) fn json_i32(text: &str, key: &str) -> Option<i32> {
    let start = text.find(key)? + key.len();
    let rest = text[start..].trim_start();
    let rest = rest.strip_prefix(':')?.trim_start();
    let (neg, rest) = match rest.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, rest),
    };
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() || !number_ends_cleanly(&rest[digits.len()..]) {
        return None;
    }
    let mag: i32 = digits.parse().ok()?;
    Some(if neg { -mag } else { mag })
}

/// Read one string field out of the hand-rolled JSON object.
pub(crate) fn json_str(text: &str, key: &str) -> Option<String> {
    let start = text.find(key)? + key.len();
    let rest = text[start..].trim_start();
    let rest = rest.strip_prefix(':')?.trim_start();
    let rest = rest.strip_prefix('"')?;
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

/// Read one boolean field out of the hand-rolled JSON object.
pub(crate) fn json_bool(text: &str, key: &str) -> Option<bool> {
    let start = text.find(key)? + key.len();
    let rest = text[start..].trim_start();
    let rest = rest.strip_prefix(':')?.trim_start();
    if rest.starts_with("true") {
        Some(true)
    } else if rest.starts_with("false") {
        Some(false)
    } else {
        None
    }
}

impl Config {
    /// Serialize as a small hand-rolled JSON object (no dependencies).
    pub fn to_json(&self) -> String {
        format!(
            "{{\n  \"keybind_vk\": {},\n  \"interval_ms\": {},\n  \"button\": \"{}\",\n  \"jitter\": {},\n  \"mode\": \"{}\",\n  \"lock_position\": {},\n  \"limit_clicks\": {},\n  \"limit_seconds\": {},\n  \"start_on_launch\": {},\n  \"action\": \"{}\",\n  \"burst_clicks\": {},\n  \"burst_gap_ms\": {},\n  \"press_ms\": {},\n  \"alternate\": {},\n  \"scroll_amount\": {},\n  \"repeat_vk\": {},\n  \"drag_ax\": {},\n  \"drag_ay\": {},\n  \"drag_bx\": {},\n  \"drag_by\": {},\n  \"drag_set\": {},\n  \"random_interval\": {},\n  \"interval_max_ms\": {},\n  \"ramp\": {},\n  \"ramp_to_ms\": {},\n  \"ramp_seconds\": {},\n  \"target\": \"{}\",\n  \"lock_x\": {},\n  \"lock_y\": {},\n  \"lock_set\": {},\n  \"lock_rel\": {},\n  \"lock_rx\": {},\n  \"lock_ry\": {},\n  \"seq_count\": {},\n  \"seq_x1\": {},\n  \"seq_y1\": {},\n  \"seq_x2\": {},\n  \"seq_y2\": {},\n  \"seq_x3\": {},\n  \"seq_y3\": {},\n  \"seq_x4\": {},\n  \"seq_y4\": {},\n  \"slot1_x\": {},\n  \"slot1_y\": {},\n  \"slot1_set\": {},\n  \"slot1_name\": \"{}\",\n  \"slot2_x\": {},\n  \"slot2_y\": {},\n  \"slot2_set\": {},\n  \"slot2_name\": \"{}\",\n  \"slot3_x\": {},\n  \"slot3_y\": {},\n  \"slot3_set\": {},\n  \"slot3_name\": \"{}\",\n  \"offset_x\": {},\n  \"offset_y\": {},\n  \"pixel_check\": {},\n  \"pixel_set\": {},\n  \"pixel_rgb\": {},\n  \"pixel_tol\": {},\n  \"region_guard\": {},\n  \"stop_vk\": {},\n  \"hotkey_mode\": {},\n  \"fg_rule\": {},\n  \"fg_exe\": \"{}\",\n  \"fs_pause\": {},\n  \"check_updates\": {}\n}}\n",
            self.keybind_vk,
            self.interval_ms,
            self.button.as_str(),
            self.jitter,
            self.mode.as_str(),
            self.lock_position,
            self.limit_clicks,
            self.limit_seconds,
            self.start_on_launch,
            self.action.as_str(),
            self.burst_clicks,
            self.burst_gap_ms,
            self.press_ms,
            self.alternate,
            self.scroll_amount,
            self.repeat_vk,
            self.drag_ax,
            self.drag_ay,
            self.drag_bx,
            self.drag_by,
            self.drag_set,
            self.random_interval,
            self.interval_max_ms,
            self.ramp,
            self.ramp_to_ms,
            self.ramp_seconds,
            self.target.as_str(),
            self.lock_x,
            self.lock_y,
            self.lock_set,
            self.lock_rel,
            self.lock_rx,
            self.lock_ry,
            self.seq_count,
            self.seq_x[0],
            self.seq_y[0],
            self.seq_x[1],
            self.seq_y[1],
            self.seq_x[2],
            self.seq_y[2],
            self.seq_x[3],
            self.seq_y[3],
            self.slot_x[0],
            self.slot_y[0],
            self.slot_set[0],
            self.slot_names[0],
            self.slot_x[1],
            self.slot_y[1],
            self.slot_set[1],
            self.slot_names[1],
            self.slot_x[2],
            self.slot_y[2],
            self.slot_set[2],
            self.slot_names[2],
            self.offset_x,
            self.offset_y,
            self.pixel_check,
            self.pixel_set,
            self.pixel_rgb,
            self.pixel_tol,
            self.region_guard,
            self.stop_vk,
            self.hotkey_mode,
            self.fg_rule,
            self.fg_exe,
            self.fs_pause,
            self.check_updates
        )
    }

    /// Parse a config written by [`Config::to_json`]. Returns `None` for
    /// anything malformed or with invalid values, so the caller can fall
    /// back to defaults without touching the user's file. Missing fields
    /// from older config versions default: `interval_ms` (pre-0.2) to
    /// [`DEFAULT_INTERVAL_MS`], `button` (pre-0.4) to Left, `jitter`
    /// (pre-0.4) to off.
    pub fn from_json(text: &str) -> Option<Self> {
        // A config is one JSON object: anything that is not exactly
        // one is not a config, whatever it contains.
        if !is_one_json_object(text) {
            return None;
        }
        let vk = json_u32(text, "\"keybind_vk\"")?;
        if !is_valid_keybind(vk) {
            return None;
        }
        let interval_ms = opt_u32(text, "\"interval_ms\"", DEFAULT_INTERVAL_MS)?;
        if !is_valid_interval(interval_ms) {
            return None;
        }
        let button = match opt_str(text, "\"button\"")? {
            Some(name) => ClickButton::from_name(&name)?,
            None => ClickButton::Left,
        };
        let jitter = opt_bool(text, "\"jitter\"")?;
        // Fields added in 0.5.0; absent in older files, defaults apply.
        let mode = match opt_str(text, "\"mode\"")? {
            Some(name) => ClickMode::from_name(&name)?,
            None => ClickMode::Click,
        };
        let lock_position = opt_bool(text, "\"lock_position\"")?;
        let limit_clicks = opt_u32(text, "\"limit_clicks\"", 0)?;
        if !is_valid_limit(limit_clicks) {
            return None;
        }
        // Field added in 0.11.0; absent in older files, defaults apply.
        let limit_seconds = opt_u32(text, "\"limit_seconds\"", 0)?;
        if !is_valid_limit_seconds(limit_seconds) {
            return None;
        }
        let start_on_launch = opt_bool(text, "\"start_on_launch\"")?;
        // Fields added in 0.6.0 (50-enhancement program, slice 1);
        // absent in older files, defaults apply.
        let action = match opt_str(text, "\"action\"")? {
            Some(name) => ClickAction::from_name(&name)?,
            None => ClickAction::Single,
        };
        let burst_clicks = opt_u32(text, "\"burst_clicks\"", DEFAULT_BURST_CLICKS)?;
        if !is_valid_burst_clicks(burst_clicks) {
            return None;
        }
        let burst_gap_ms = opt_u32(text, "\"burst_gap_ms\"", DEFAULT_BURST_GAP_MS)?;
        if !is_valid_burst_gap(burst_gap_ms) {
            return None;
        }
        let press_ms = opt_u32(text, "\"press_ms\"", 0)?;
        if !is_valid_press_ms(press_ms) {
            return None;
        }
        let alternate = opt_bool(text, "\"alternate\"")?;
        // Fields added in 0.7.0 (50-enhancement program, slice 2);
        // absent in older files, defaults apply.
        let scroll_amount = opt_i32(text, "\"scroll_amount\"", 1)?;
        if !is_valid_scroll_amount(scroll_amount) {
            return None;
        }
        let repeat_vk = opt_u32(text, "\"repeat_vk\"", DEFAULT_REPEAT_VK)?;
        if !is_valid_repeat_key(repeat_vk) {
            return None;
        }
        let drag_ax = opt_i32(text, "\"drag_ax\"", 0)?;
        let drag_ay = opt_i32(text, "\"drag_ay\"", 0)?;
        let drag_bx = opt_i32(text, "\"drag_bx\"", 0)?;
        let drag_by = opt_i32(text, "\"drag_by\"", 0)?;
        let drag_set = opt_bool(text, "\"drag_set\"")?;
        let random_interval = opt_bool(text, "\"random_interval\"")?;
        let interval_max_ms = opt_u32(text, "\"interval_max_ms\"", 0)?;
        if interval_max_ms != 0 && !is_valid_interval(interval_max_ms) {
            return None;
        }
        let ramp = opt_bool(text, "\"ramp\"")?;
        let ramp_to_ms = opt_u32(text, "\"ramp_to_ms\"", 0)?;
        if ramp_to_ms != 0 && !is_valid_interval(ramp_to_ms) {
            return None;
        }
        let ramp_seconds = opt_u32(text, "\"ramp_seconds\"", 60)?;
        if !is_valid_ramp_seconds(ramp_seconds) {
            return None;
        }
        // Fields added in 0.8.0 (50-enhancement program, slice 3 —
        // targeting); absent in older files, defaults apply. The
        // `target` string wins; older files carry only the
        // `lock_position` boolean (true → Locked, false → Follow).
        let target = match opt_str(text, "\"target\"")? {
            Some(name) => TargetMode::from_name(&name)?,
            None => {
                if lock_position {
                    TargetMode::Locked
                } else {
                    TargetMode::Follow
                }
            }
        };
        let lock_x = opt_i32(text, "\"lock_x\"", 0)?;
        let lock_y = opt_i32(text, "\"lock_y\"", 0)?;
        let lock_set = opt_bool(text, "\"lock_set\"")?;
        let lock_rel = opt_bool(text, "\"lock_rel\"")?;
        let lock_rx = opt_i32(text, "\"lock_rx\"", 0)?;
        let lock_ry = opt_i32(text, "\"lock_ry\"", 0)?;
        let seq_count = opt_u32(text, "\"seq_count\"", 0)?;
        if seq_count > MAX_SEQ_POINTS {
            return None;
        }
        let mut seq_x = [0; 4];
        let mut seq_y = [0; 4];
        for i in 0..4 {
            seq_x[i] = opt_i32(text, &format!("\"seq_x{}\"", i + 1), 0)?;
            seq_y[i] = opt_i32(text, &format!("\"seq_y{}\"", i + 1), 0)?;
        }
        let mut slot_x = [0; 3];
        let mut slot_y = [0; 3];
        let mut slot_set = [false; 3];
        let mut slot_names: [String; 3] = [String::new(), String::new(), String::new()];
        for i in 0..3 {
            slot_x[i] = opt_i32(text, &format!("\"slot{}_x\"", i + 1), 0)?;
            slot_y[i] = opt_i32(text, &format!("\"slot{}_y\"", i + 1), 0)?;
            slot_set[i] = opt_bool(text, &format!("\"slot{}_set\"", i + 1))?;
            slot_names[i] = match opt_str(text, &format!("\"slot{}_name\"", i + 1))? {
                Some(name) => {
                    if !is_valid_slot_name(&name) {
                        return None;
                    }
                    name
                }
                None => String::new(),
            };
        }
        let offset_x = opt_i32(text, "\"offset_x\"", 0)?;
        let offset_y = opt_i32(text, "\"offset_y\"", 0)?;
        if !is_valid_offset(offset_x) || !is_valid_offset(offset_y) {
            return None;
        }
        let pixel_check = opt_bool(text, "\"pixel_check\"")?;
        let pixel_set = opt_bool(text, "\"pixel_set\"")?;
        let pixel_rgb = opt_u32(text, "\"pixel_rgb\"", 0)?;
        if pixel_rgb > 0x00FF_FFFF {
            return None;
        }
        let pixel_tol = opt_u32(text, "\"pixel_tol\"", DEFAULT_PIXEL_TOL)?;
        if !is_valid_pixel_tol(pixel_tol) {
            return None;
        }
        let region_guard = opt_bool(text, "\"region_guard\"")?;
        // Fields added in 0.9.0 (slice 4 — triggers & automation);
        // absent in older files, defaults apply.
        let stop_vk = opt_u32(text, "\"stop_vk\"", 0)?;
        if stop_vk != 0 && !is_valid_keybind(stop_vk) {
            return None;
        }
        let hotkey_mode = opt_bool(text, "\"hotkey_mode\"")?;
        let fg_rule = opt_bool(text, "\"fg_rule\"")?;
        let fg_exe = match opt_str(text, "\"fg_exe\"")? {
            Some(name) => {
                if !name.is_empty() && !is_valid_exe_name(&name) {
                    return None;
                }
                name
            }
            None => String::new(),
        };
        let fs_pause = opt_bool(text, "\"fs_pause\"")?;
        let check_updates = opt_bool_or(text, "\"check_updates\"", true)?;
        Some(Self {
            keybind_vk: vk,
            interval_ms,
            button,
            jitter,
            mode,
            limit_clicks,
            limit_seconds,
            start_on_launch,
            action,
            burst_clicks,
            burst_gap_ms,
            press_ms,
            alternate,
            scroll_amount,
            repeat_vk,
            drag_ax,
            drag_ay,
            drag_bx,
            drag_by,
            drag_set,
            random_interval,
            interval_max_ms,
            ramp,
            ramp_to_ms,
            ramp_seconds,
            lock_position: target != TargetMode::Follow,
            target,
            lock_x,
            lock_y,
            lock_set,
            lock_rel,
            lock_rx,
            lock_ry,
            seq_count,
            seq_x,
            seq_y,
            slot_x,
            slot_y,
            slot_set,
            slot_names,
            offset_x,
            offset_y,
            pixel_check,
            pixel_set,
            pixel_rgb,
            pixel_tol,
            region_guard,
            stop_vk,
            hotkey_mode,
            fg_rule,
            fg_exe,
            fs_pause,
            check_updates,
        })
    }
}

/// Read an optional unsigned-integer field: absent → `Some(default)`,
/// present and valid → its value, present but garbled → `None`.
pub(crate) fn opt_u32(text: &str, key: &str, default: u32) -> Option<u32> {
    match json_u32(text, key) {
        Some(v) => Some(v),
        None => {
            if text.contains(key) {
                None
            } else {
                Some(default)
            }
        }
    }
}

/// Read an optional string field: `Some(Some(name))` when present and
/// quoted, `Some(None)` when absent, `None` when present but garbled
/// (unquoted, or a different JSON type). The double `Option` keeps a
/// present empty string distinct from an absent field.
pub(crate) fn opt_str(text: &str, key: &str) -> Option<Option<String>> {
    match json_str(text, key) {
        Some(v) => Some(Some(v)),
        None if text.contains(key) => None,
        None => Some(None),
    }
}

/// Read an optional signed-integer field: absent → `Some(default)`,
/// present and valid → its value, present but garbled → `None`.
pub(crate) fn opt_i32(text: &str, key: &str, default: i32) -> Option<i32> {
    match json_i32(text, key) {
        Some(v) => Some(v),
        None => {
            if text.contains(key) {
                None
            } else {
                Some(default)
            }
        }
    }
}

/// Read an optional boolean field: absent → `Some(false)`, present
/// and valid → its value, present but garbled → `None`.
pub(crate) fn opt_bool(text: &str, key: &str) -> Option<bool> {
    opt_bool_or(text, key, false)
}

/// Read an optional boolean field with an explicit default for the
/// absent case (most booleans default to false; `check_updates`
/// defaults to true).
pub(crate) fn opt_bool_or(text: &str, key: &str, default: bool) -> Option<bool> {
    match json_bool(text, key) {
        Some(b) => Some(b),
        None => {
            if text.contains(key) {
                None
            } else {
                Some(default)
            }
        }
    }
}
