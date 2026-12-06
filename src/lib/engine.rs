/// Default toggle key: F6 (`VK_F6`).
pub const DEFAULT_KEYBIND_VK: u32 = 0x75;

/// `VK_ESCAPE` — reserved in the capture window to mean "cancel", so it
/// can never be assigned as the keybind.
pub const VK_ESCAPE_CODE: u32 = 0x1B;

/// The click engine's state.
///
/// Two independent switches:
/// - `clicking` — toggled by the keybind; while this is on, the mouse
///   clicks at the configured interval (default [`DEFAULT_INTERVAL_MS`]).
/// - `paused` — toggled from the tray menu. Pausing stops any clicking in
///   progress and makes the keybind do nothing until resumed. Resuming
///   does **not** restart clicking on its own; press the keybind again.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Engine {
    pub clicking: bool,
    pub paused: bool,
}

impl Engine {
    pub fn new() -> Self {
        Self::default()
    }

    /// Handle one press of the keybind. Ignored while paused.
    pub fn press_keybind(&mut self) {
        if self.paused {
            return;
        }
        self.clicking = !self.clicking;
    }

    /// Handle the tray menu's Pause/Resume item. Pausing always stops
    /// clicking; resuming leaves clicking off until the keybind is pressed.
    pub fn toggle_pause(&mut self) {
        self.paused = !self.paused;
        if self.paused {
            self.clicking = false;
        }
    }

    /// True when the click thread should actually be sending clicks.
    pub fn is_clicking_now(&self) -> bool {
        self.clicking && !self.paused
    }
}

/// Turns a polled key state into toggle presses (down-edges).
///
/// The detector can be *resynced*: the next sample only sets the baseline
/// and never counts as a press. This matters when the Set Keybind window
/// closes — the user is still physically holding the key they just
/// assigned, and that keypress must not toggle clicking. Clicking may
/// only start when the key is released and pressed again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyPressDetector {
    was_down: bool,
    resync_pending: bool,
}

impl Default for KeyPressDetector {
    fn default() -> Self {
        Self::new()
    }
}

impl KeyPressDetector {
    /// A new detector resyncs on its first sample, so a key already held
    /// when polling starts does not count as a press either.
    pub fn new() -> Self {
        Self {
            was_down: false,
            resync_pending: true,
        }
    }

    /// The next [`KeyPressDetector::sample`] sets the baseline only.
    pub fn resync(&mut self) {
        self.resync_pending = true;
    }

    /// Feed the key's current physical state; returns `true` exactly once
    /// per genuine press (up → down transition outside a resync).
    pub fn sample(&mut self, down: bool) -> bool {
        if self.resync_pending {
            self.resync_pending = false;
            self.was_down = down;
            return false;
        }
        let pressed = down && !self.was_down;
        self.was_down = down;
        pressed
    }
}

/// Turns a polled key state into release events (down → up edges) —
/// the mirror of [`KeyPressDetector`], for momentary mode, which
/// stops when the keybind is let go. Same resync contract: after a
/// resync the next sample only sets the baseline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyReleaseDetector {
    was_down: bool,
    resync_pending: bool,
}

impl Default for KeyReleaseDetector {
    fn default() -> Self {
        Self::new()
    }
}

impl KeyReleaseDetector {
    pub fn new() -> Self {
        Self {
            was_down: false,
            resync_pending: true,
        }
    }

    /// The next [`KeyReleaseDetector::sample`] sets the baseline only.
    pub fn resync(&mut self) {
        self.resync_pending = true;
    }

    /// Feed the key's current physical state; returns `true` exactly
    /// once per genuine release (down → up transition outside a
    /// resync).
    pub fn sample(&mut self, down: bool) -> bool {
        if self.resync_pending {
            self.resync_pending = false;
            self.was_down = down;
            return false;
        }
        let released = !down && self.was_down;
        self.was_down = down;
        released
    }
}

/// The foreground-app rule stores one process image name (e.g.
/// `game.exe`). Valid names are short, path-free, and JSON-safe, so
/// the hand-rolled config writer never needs escaping.
pub fn is_valid_exe_name(name: &str) -> bool {
    let n = name.chars().count();
    if n == 0 || n > 64 {
        return false;
    }
    if !name.to_ascii_lowercase().ends_with(".exe") {
        return false;
    }
    name.chars()
        .all(|c| c.is_ascii_alphanumeric() || "._- ".contains(c))
}

/// Delayed start accepts 1 minute to a full day.
pub fn is_valid_delay_minutes(n: u32) -> bool {
    (1..=1440).contains(&n)
}

/// True when a window rect covers its whole monitor rect — the
/// fullscreen test for the auto-pause rule. Rects are
/// `(left, top, right, bottom)`.
pub fn rect_is_fullscreen(win: (i32, i32, i32, i32), mon: (i32, i32, i32, i32)) -> bool {
    win.0 <= mon.0 && win.1 <= mon.1 && win.2 >= mon.2 && win.3 >= mon.3
}
