#![cfg_attr(windows, windows_subsystem = "windows")]

//! TrayClick — a Windows tray auto clicker.
//!
//! Lives entirely in the notification area. Right-clicking the
//! tray icon opens a menu with exactly six items; left-clicking it
//! opens the settings window (the Set Interval window below):
//!
//! - **Pause / Resume** — pause stops clicking and ignores the keybind
//!   until resumed.
//! - **Set Keybind** — shows the current keybind; opens a small window
//!   that captures the next key press as the keybind. The press
//!   that assigns the key never starts clicking; clicking starts on the
//!   next fresh press.
//! - **Set Interval** — shows the current interval; opens a small window
//!   with 1 ms and 100 ms presets plus a custom value in milliseconds,
//!   the mouse-button choice (left/right/middle), and the jitter toggle.
//! - **Start with Windows** — checkable; toggles the per-user Run key.
//! - **Credits** — about/credits dialog.
//! - **Exit** — removes the tray icon and quits.
//!
//! Safety: while clicking, slamming the mouse into the top-left corner
//! of the screen stops clicking immediately (the corner failsafe).
//!
//! The Set Interval window also carries the 0.5.0 settings: the mode
//! (Click, or Hold — the keybind holds the button down until pressed
//! again; every stop path releases it), the target (follow the cursor,
//! or lock to the position where clicking started — each click moves
//! to the locked point, clicks, and puts the cursor back), an
//! auto-stop limit in clicks per run (0 = none), and start-on-launch
//! (click mode only). The 0.6.0 slice (50-enhancement program) added
//! the click action — single, double, or a burst of clicks — plus a
//! per-click button-down duration and alternating buttons, and made
//! the process per-monitor DPI aware so locked clicks land exactly
//! on scaled displays. The 0.7.0 slice added the Scroll, Key, and
//! Drag actions (wheel ticks, a repeated keystroke, a two-point drag
//! captured on a full-screen overlay), a random interval range, and
//! a per-run speed ramp. Hold mode applies to the mouse-click
//! actions only; Scroll/Key/Drag repeat on the interval either way.
//!
//! The 0.8.0 slice is all about targeting. The target is now three-way
//! (follow the cursor, one locked point, or a rotating sequence of up
//! to four points); the lock point is persistent and can be picked
//! with a crosshair overlay, saved into three named slots, jumped to
//! the other monitor's centre, and followed window-relatively (it
//! tracks the window it was picked on). Clicks can be offset by a few
//! pixels, gated by a pixel check (click only while a watched pixel
//! keeps its colour), and guarded by a region check (the run stops
//! when the patch of screen around the point changes). The Set
//! Interval window is paged (Clicking / Action / Targeting tabs) and
//! remembers its page.
//!
//! The 0.9.0 slice is triggers and automation. The mode gains
//! Momentary (click only while the keybind is held); the mouse side
//! buttons X1/X2 can be the keybind or the new stop-only key; an
//! optional RegisterHotKey mode replaces polling where it can
//! (keyboard bindings only, never for momentary); a delayed start
//! begins a run in N minutes; a run gate pauses cycles while the
//! chosen foreground app is not in front, or while a fullscreen
//! window is; and a second launch can forward --start, --stop,
//! --toggle, or --profile <name> to load a named profile in the running instance instead of
//! starting a copy.
//!
//! The 0.10.0 work is conformance, not features: settings moved
//! from `%APPDATA%` to a `data` folder next to the executable (a
//! config from an older version is copied over automatically on
//! first run), the build links the C runtime statically, releases
//! add an MSI installer next to the Inno one, and the CLI gains
//! local maintenance commands — `--help`, `--version`, `--clean`,
//! and `--uninstall` — that run before any window exists.
//!
//! The 0.11.0 work adds a second auto-stop limit — elapsed seconds
//! per run — beside the click limit (whichever is reached first
//! stops the run, in Hold mode too), rearranges the settings
//! window into a charcoal window with a fixed top control bar
//! (keybind, interval, Start/Stop), grouped pages whose buttons
//! sit in a footer row, and makes a left-click on the tray icon
//! open the settings window (right-click keeps the menu).
//!
//! Pressing the keybind (default **F6**) toggles auto left-clicking at the
//! cursor position at the configured interval (default 100 ms),
//! indefinitely, until the keybind is pressed again. While clicking is
//! on, the tray icon blinks (alternating with an inverted red icon every
//! 500 ms) and its tooltip shows the running click count (or, in hold
//! mode, which button is held), so the state is visible at a glance.
//!
//! All state-machine logic lives in the platform-independent library
//! (`lib.rs`) and is unit-tested there; this file is the Win32 shell.

#[cfg(windows)]
fn main() {
    win::run();
}

#[cfg(not(windows))]
fn main() {
    eprintln!("TrayClick is a Windows program.");
}

#[cfg(windows)]
mod win;
