/// Default click interval: the mouse clicks every 100 ms while on.
pub const DEFAULT_INTERVAL_MS: u32 = 100;

/// Smallest interval the user may set (1 ms).
pub const MIN_INTERVAL_MS: u32 = 1;

/// Largest interval the user may set (60 s).
pub const MAX_INTERVAL_MS: u32 = 60_000;

/// True if `ms` may be used as the click interval.
pub fn is_valid_interval(ms: u32) -> bool {
    (MIN_INTERVAL_MS..=MAX_INTERVAL_MS).contains(&ms)
}

/// Which mouse button the clicker sends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ClickButton {
    #[default]
    Left,
    Right,
    Middle,
}

impl ClickButton {
    /// The config-file spelling of this button.
    pub fn as_str(&self) -> &'static str {
        match self {
            ClickButton::Left => "left",
            ClickButton::Right => "right",
            ClickButton::Middle => "middle",
        }
    }

    /// Parse a config-file spelling; `None` for anything else.
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "left" => Some(ClickButton::Left),
            "right" => Some(ClickButton::Right),
            "middle" => Some(ClickButton::Middle),
            _ => None,
        }
    }

    /// Human-readable name for menus and dialogs.
    pub fn label(&self) -> &'static str {
        match self {
            ClickButton::Left => "Left",
            ClickButton::Right => "Right",
            ClickButton::Middle => "Middle",
        }
    }
}

/// What the keybind does while active: repeated clicks, or holding
/// the button down until the keybind is pressed again.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ClickMode {
    #[default]
    Click,
    Hold,
    /// Click only while the keybind is physically held (0.9.0).
    Momentary,
}

impl ClickMode {
    /// The config-file spelling of this mode.
    pub fn as_str(&self) -> &'static str {
        match self {
            ClickMode::Click => "click",
            ClickMode::Hold => "hold",
            ClickMode::Momentary => "momentary",
        }
    }

    /// Parse a config-file spelling; `None` for anything else.
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "click" => Some(ClickMode::Click),
            "hold" => Some(ClickMode::Hold),
            "momentary" => Some(ClickMode::Momentary),
            _ => None,
        }
    }

    /// Human-readable name for menus and dialogs.
    pub fn label(&self) -> &'static str {
        match self {
            ClickMode::Click => "Click",
            ClickMode::Hold => "Hold",
            ClickMode::Momentary => "Momentary",
        }
    }
}

/// What one activation cycle sends (in Click mode): a single click, a
/// double-click, a burst of several clicks spaced by a gap, mouse-wheel
/// scroll ticks, a repeated keystroke, or a drag between two points.
/// The first three are the *click actions* — the only ones Hold mode
/// and button alternation apply to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ClickAction {
    #[default]
    Single,
    Double,
    Burst,
    Scroll,
    Key,
    Drag,
}

impl ClickAction {
    /// The config-file spelling of this action.
    pub fn as_str(&self) -> &'static str {
        match self {
            ClickAction::Single => "single",
            ClickAction::Double => "double",
            ClickAction::Burst => "burst",
            ClickAction::Scroll => "scroll",
            ClickAction::Key => "key",
            ClickAction::Drag => "drag",
        }
    }

    /// Parse a config-file spelling; `None` for anything else.
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "single" => Some(ClickAction::Single),
            "double" => Some(ClickAction::Double),
            "burst" => Some(ClickAction::Burst),
            "scroll" => Some(ClickAction::Scroll),
            "key" => Some(ClickAction::Key),
            "drag" => Some(ClickAction::Drag),
            _ => None,
        }
    }

    /// Human-readable name for menus and dialogs.
    pub fn label(&self) -> &'static str {
        match self {
            ClickAction::Single => "Single",
            ClickAction::Double => "Double",
            ClickAction::Burst => "Burst",
            ClickAction::Scroll => "Scroll",
            ClickAction::Key => "Key",
            ClickAction::Drag => "Drag",
        }
    }

    /// True for the mouse-click actions (Single/Double/Burst) — the
    /// ones Hold mode, alternation, and the button choice apply to.
    pub fn is_click_action(&self) -> bool {
        matches!(self, Self::Single | Self::Double | Self::Burst)
    }
}

/// The default keystroke repeated by the Key action: Space.
pub const DEFAULT_REPEAT_VK: u32 = 0x20;

/// Wheel notches per Scroll cycle must be within ±10 and non-zero
/// (positive scrolls up, negative down).
pub fn is_valid_scroll_amount(n: i32) -> bool {
    n != 0 && (-10..=10).contains(&n)
}

/// Whether `vk` is an extended key (navigation cluster, arrows, …)
/// that needs `KEYEVENTF_EXTENDEDKEY` when synthesized.
pub fn is_extended_key(vk: u32) -> bool {
    matches!(
        vk,
        0x21..=0x2E // PgUp..Delete (incl. arrows, Home, End, Insert)
            | 0x5B..=0x5D // Win keys, Apps
            | 0x6F // Numpad divide
            | 0xA3..=0xA5 // Right Ctrl/Alt
            | 0x90 // Num Lock
    )
}

/// The interval partway through a speed ramp: linear from `from_ms`
/// to `to_ms` over `total_s` seconds, clamped at both ends. A total
/// of 0 means the ramp is instant (always `to_ms`).
pub fn ramped_interval_ms(from_ms: u32, to_ms: u32, elapsed_s: u64, total_s: u64) -> u32 {
    if total_s == 0 || elapsed_s >= total_s {
        return to_ms;
    }
    let from = from_ms as i64;
    let to = to_ms as i64;
    let v = from + (to - from) * (elapsed_s as i64) / (total_s as i64);
    v.clamp(MIN_INTERVAL_MS as i64, MAX_INTERVAL_MS as i64) as u32
}

/// The longest ramp duration the config accepts (24 h).
pub const MAX_RAMP_SECONDS: u32 = 86_400;

pub fn is_valid_ramp_seconds(n: u32) -> bool {
    (1..=MAX_RAMP_SECONDS).contains(&n)
}

/// Clicks per burst when the config does not say (and the burst default).
pub const DEFAULT_BURST_CLICKS: u32 = 3;
/// The most clicks one burst may contain.
pub const MAX_BURST_CLICKS: u32 = 100;

pub fn is_valid_burst_clicks(n: u32) -> bool {
    (1..=MAX_BURST_CLICKS).contains(&n)
}

/// Gap between the clicks of a burst (and of a double-click), default.
pub const DEFAULT_BURST_GAP_MS: u32 = 50;
/// The largest burst gap the config accepts.
pub const MAX_BURST_GAP_MS: u32 = 1_000;

pub fn is_valid_burst_gap(ms: u32) -> bool {
    (1..=MAX_BURST_GAP_MS).contains(&ms)
}

/// The longest a single click may hold its button down (0 = instant).
pub const MAX_PRESS_MS: u32 = 1_000;

pub fn is_valid_press_ms(ms: u32) -> bool {
    ms <= MAX_PRESS_MS
}

/// The button a click in a run uses. With alternation on, odd-numbered
/// clicks in the run use the base button's partner: Left ↔ Right, and
/// Middle pairs with Left.
pub fn effective_button(base: ClickButton, alternate: bool, run_clicks: u64) -> ClickButton {
    if !alternate || run_clicks.is_multiple_of(2) {
        return base;
    }
    match base {
        ClickButton::Left => ClickButton::Right,
        ClickButton::Right => ClickButton::Left,
        ClickButton::Middle => ClickButton::Left,
    }
}

/// The largest auto-stop limit (in clicks) the config accepts.
pub const MAX_LIMIT_CLICKS: u32 = 100_000_000;

/// Whether an auto-stop limit is acceptable: 0 means "no limit".
pub fn is_valid_limit(n: u32) -> bool {
    n <= MAX_LIMIT_CLICKS
}

/// The largest auto-stop time limit (in seconds) the config accepts:
/// seven days.
pub const MAX_LIMIT_SECONDS: u32 = 604_800;

/// Whether an auto-stop time limit is acceptable: 0 means "no limit".
pub fn is_valid_limit_seconds(n: u32) -> bool {
    n <= MAX_LIMIT_SECONDS
}

/// Whether a run has reached an auto-stop limit. A limit of 0 is off
/// and never fires; with both limits set, whichever is reached first
/// stops the run.
pub fn auto_stop_reached(
    clicks_done: u64,
    limit_clicks: u32,
    elapsed_s: u64,
    limit_seconds: u32,
) -> bool {
    (limit_clicks > 0 && clicks_done >= u64::from(limit_clicks))
        || (limit_seconds > 0 && elapsed_s >= u64::from(limit_seconds))
}
