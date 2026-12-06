use crate::*;

use std::time::{Duration, Instant};

/// Where cycles land: follow the cursor, one locked point, or a
/// rotating sequence of points. (Slice 3 of the 50-enhancement
/// program; replaces the pre-0.8 `lock_position` boolean, which the
/// config parser still honours for older files.)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TargetMode {
    #[default]
    Follow,
    Locked,
    Sequence,
}

impl TargetMode {
    /// The config-file spelling of this target mode.
    pub fn as_str(&self) -> &'static str {
        match self {
            TargetMode::Follow => "follow",
            TargetMode::Locked => "locked",
            TargetMode::Sequence => "sequence",
        }
    }

    /// Parse a config-file spelling; `None` for anything else.
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "follow" => Some(TargetMode::Follow),
            "locked" => Some(TargetMode::Locked),
            "sequence" => Some(TargetMode::Sequence),
            _ => None,
        }
    }

    /// Human-readable name for menus and dialogs.
    pub fn label(&self) -> &'static str {
        match self {
            TargetMode::Follow => "Follow",
            TargetMode::Locked => "Locked",
            TargetMode::Sequence => "Sequence",
        }
    }
}

/// The most points a multi-point sequence may hold.
pub const MAX_SEQ_POINTS: u32 = 4;

/// The number of named target slots.
pub const MAX_SLOTS: usize = 3;

/// Click offsets (px from the cursor/lock point) must stay within
/// ±200 on each axis.
pub const MAX_OFFSET_PX: i32 = 200;

pub fn is_valid_offset(v: i32) -> bool {
    (-MAX_OFFSET_PX..=MAX_OFFSET_PX).contains(&v)
}

/// The pixel-check tolerance: the largest per-channel difference
/// (0–255 scale) that still counts as "the same colour".
pub const MAX_PIXEL_TOL: u32 = 64;
pub const DEFAULT_PIXEL_TOL: u32 = 16;

pub fn is_valid_pixel_tol(n: u32) -> bool {
    n <= MAX_PIXEL_TOL
}

/// True when two packed `0xRRGGBB` colours are within `tol` on every
/// channel — the pixel check's "same colour" test.
pub fn colour_matches(sample: u32, target: u32, tol: u32) -> bool {
    let chan = |c: u32, shift: u32| ((c >> shift) & 0xFF) as i32;
    (chan(sample, 16) - chan(target, 16)).abs() <= tol as i32
        && (chan(sample, 8) - chan(target, 8)).abs() <= tol as i32
        && (chan(sample, 0) - chan(target, 0)).abs() <= tol as i32
}

/// How many samples of a region signature differ between two reads,
/// comparing packed colours with a small fixed tolerance (lighting
/// noise must not count as change). Slices of different lengths
/// compare over their common prefix.
pub fn region_diff_count(baseline: &[u32], current: &[u32]) -> usize {
    baseline
        .iter()
        .zip(current.iter())
        .filter(|(b, c)| !colour_matches(**b, **c, 8))
        .count()
}

/// The region-change stop: the region counts as changed when more
/// than a quarter of its samples differ from the run-start read.
pub fn region_changed(baseline: &[u32], current: &[u32]) -> bool {
    if baseline.is_empty() || baseline.len() != current.len() {
        return false;
    }
    region_diff_count(baseline, current) * 4 > baseline.len()
}

/// The centre of the first monitor that does not contain `current`
/// — the "other monitor" quick-lock preset. `monitors` are
/// `(left, top, right, bottom)` rects in virtual-screen coordinates.
/// `None` when there is no other monitor to jump to.
pub fn other_monitor_centre(
    monitors: &[(i32, i32, i32, i32)],
    current: (i32, i32),
) -> Option<(i32, i32)> {
    if monitors.len() < 2 {
        return None;
    }
    let contains = |m: &(i32, i32, i32, i32)| {
        current.0 >= m.0 && current.0 < m.2 && current.1 >= m.1 && current.1 < m.3
    };
    let home = monitors.iter().position(contains).unwrap_or(0);
    let other = monitors[(home + 1) % monitors.len()];
    Some(((other.0 + other.2) / 2, (other.1 + other.3) / 2))
}

/// The longest slot name the config accepts.
pub const MAX_SLOT_NAME: usize = 20;

/// Reduce arbitrary text to a slot name: letters, digits, spaces and
/// `-_'.,` survive, everything else is dropped, and the result is
/// truncated to [`MAX_SLOT_NAME`] chars and trimmed. The restricted
/// charset keeps names safe for the hand-rolled JSON writer (no
/// quotes or backslashes can occur).
pub fn sanitize_slot_name(raw: &str) -> String {
    let kept: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || " -_'.,".contains(*c))
        .take(MAX_SLOT_NAME)
        .collect();
    kept.trim().to_string()
}

/// True when `name` is a slot name the config accepts as-is.
pub fn is_valid_slot_name(name: &str) -> bool {
    name.chars().count() <= MAX_SLOT_NAME && sanitize_slot_name(name) == name
}

/// Map a point on an axis to the 0..=65535 absolute coordinate that
/// `SendInput` expects for that axis of the virtual screen, given the
/// axis `origin` (which may be negative) and `extent` in pixels.
/// Out-of-range points clamp to the nearest edge.
pub fn absolute_coord(pos: i32, origin: i32, extent: i32) -> u16 {
    if extent <= 1 {
        return 0;
    }
    let scaled = (pos as i64 - origin as i64) * 65535 / (extent as i64 - 1);
    scaled.clamp(0, 65535) as u16
}

/// Apply up to ±10% jitter to an interval, using `rand` as the random
/// source (any u32; only its value mod 201 is used, mapping to a
/// per-mille factor of 900..=1100). A 1 ms interval is returned
/// unchanged — there is no room below it.
pub fn jittered_interval_ms(base_ms: u32, rand: u32) -> u32 {
    if base_ms <= MIN_INTERVAL_MS {
        return base_ms;
    }
    let factor = 900 + (rand % 201) as u64; // per-mille: 0.900 ..= 1.100
    let scaled = (base_ms as u64 * factor) / 1000;
    (scaled as u32).max(MIN_INTERVAL_MS)
}

/// Format a count with thousands separators, e.g. `1,234,567`.
pub fn format_count(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// The corner failsafe: true when the cursor is in the top-left corner
/// zone of the virtual screen (within `CORNER_PX` of the corner whose
/// coordinates are `vx`, `vy`). Slamming the mouse to the top-left is
/// the classic panic gesture; while clicking, it stops the clicker.
pub const CORNER_PX: i32 = 5;

pub fn in_failsafe_corner(x: i32, y: i32, vx: i32, vy: i32) -> bool {
    x <= vx + CORNER_PX && y <= vy + CORNER_PX
}

/// Compute the deadline for the click after `previous`, on a fixed
/// cadence of one click every `interval`.
///
/// Scheduling from the previous deadline (instead of sleeping
/// `interval` after each click) keeps the long-run rate exact: the time
/// a click itself takes no longer accumulates as drift. If the schedule
/// has already fallen a full interval or more behind `now` — the PC
/// slept, or the process was stalled — the next deadline is rebased to
/// `now + interval` rather than firing catch-up clicks in a burst.
pub fn next_click_deadline(previous: Instant, interval: Duration, now: Instant) -> Instant {
    let next = previous + interval;
    if next <= now {
        now + interval
    } else {
        next
    }
}
