use super::*;

/// The dialogs' dark background brush, created once and shared.
///
/// A brush returned for `WM_CTLCOLORSTATIC` stays the app's
/// responsibility — creating a new one per repaint (as this code
/// used to) leaks a GDI object every time, toward the per-process
/// limit of 10,000. This one lives for the process lifetime.
pub(crate) fn dialog_bg_brush() -> HBRUSH {
    static BRUSH: OnceLock<isize> = OnceLock::new();
    let raw = *BRUSH.get_or_init(|| unsafe { CreateSolidBrush(COLORREF(0x00181818)).0 } as isize);
    HBRUSH(raw as *mut c_void)
}

/// A process-lifetime solid brush from the settings window's
/// charcoal/red palette, created once per colour. Like
/// `dialog_bg_brush`, a brush handed to a `WM_CTLCOLOR*` handler
/// stays the app's responsibility, so it is never created per
/// repaint.
pub(crate) fn palette_brush(slot: &'static OnceLock<isize>, rgb: u32) -> HBRUSH {
    let raw = *slot.get_or_init(|| unsafe { CreateSolidBrush(COLORREF(rgb)).0 } as isize);
    HBRUSH(raw as *mut c_void)
}

/// The settings window's charcoal background (#1B1B1B).
pub(crate) fn settings_bg_brush() -> HBRUSH {
    static BRUSH: OnceLock<isize> = OnceLock::new();
    palette_brush(&BRUSH, 0x001B_1B1B)
}

/// Edit background in the settings window (#262626).
pub(crate) fn edit_bg_brush() -> HBRUSH {
    static BRUSH: OnceLock<isize> = OnceLock::new();
    palette_brush(&BRUSH, 0x0026_2626)
}

/// The top bar Start button's red fill (#8F1113).
pub(crate) fn start_fill_brush() -> HBRUSH {
    static BRUSH: OnceLock<isize> = OnceLock::new();
    palette_brush(&BRUSH, 0x0013_118F)
}

/// The red accent (#E5484D): the Start/Stop borders and the
/// Stop button's caption.
pub(crate) fn accent_brush() -> HBRUSH {
    static BRUSH: OnceLock<isize> = OnceLock::new();
    palette_brush(&BRUSH, 0x004D_48E5)
}
