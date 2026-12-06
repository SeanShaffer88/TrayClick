use crate::*;

/// Pick the image bytes of the best-matching entry in an `.ico` file.
///
/// `desired` is the wanted icon width in pixels (e.g. the system's
/// small-icon size). The chosen entry is the smallest one at least
/// `desired` wide, or the largest available when all are smaller — so
/// the shell never has to upscale a tiny image or shrink the 256 px
/// one into a tray slot. The returned slice is the entry's image data
/// (a PNG for our generated icons), in the resource format
/// `CreateIconFromResourceEx` expects. Returns `None` for malformed
/// data: wrong header, truncated directory, or an image range outside
/// the file.
pub fn ico_image_for_size(data: &[u8], desired: u32) -> Option<&[u8]> {
    if data.len() < 6 {
        return None;
    }
    let reserved = u16::from_le_bytes([data[0], data[1]]);
    let kind = u16::from_le_bytes([data[2], data[3]]);
    let count = u16::from_le_bytes([data[4], data[5]]) as usize;
    if reserved != 0 || kind != 1 || count == 0 {
        return None;
    }
    let mut best_fit: Option<(u32, &[u8])> = None; // smallest width >= desired
    let mut largest: Option<(u32, &[u8])> = None; // largest width overall
    for i in 0..count {
        let base = 6 + 16 * i;
        let entry = data.get(base..base + 16)?;
        // A width byte of 0 means 256.
        let width = match entry[0] {
            0 => 256,
            w => w as u32,
        };
        let size = u32::from_le_bytes(entry[8..12].try_into().ok()?) as usize;
        let offset = u32::from_le_bytes(entry[12..16].try_into().ok()?) as usize;
        let image = data.get(offset..offset.checked_add(size)?)?;
        if largest.is_none_or(|(w, _)| width > w) {
            largest = Some((width, image));
        }
        if width >= desired && best_fit.is_none_or(|(w, _)| width < w) {
            best_fit = Some((width, image));
        }
    }
    best_fit.or(largest).map(|(_, image)| image)
}

/// True if `vk` may be assigned as the keybind (or the stop key).
///
/// Rejects the primary mouse buttons (the clicker itself, and the
/// tray menu, would fight over them), `Esc` (it cancels the capture
/// window), and out-of-range codes. The mouse side buttons X1/X2
/// are allowed — `GetAsyncKeyState` polls them like keys.
pub fn is_valid_keybind(vk: u32) -> bool {
    if vk == VK_ESCAPE_CODE {
        return false;
    }
    // Codes below 0x08 are the mouse buttons and the reserved
    // "unassigned" code. The two side buttons (X1 = 0x05, X2 = 0x06)
    // are legitimate keybinds since 0.9.0 — they cannot conflict
    // with clicking or the tray menu — but Left/Right/Middle stay
    // unassignable.
    if vk < 0x08 {
        return vk == 0x05 || vk == 0x06;
    }
    vk <= 0xFE
}

/// True if `vk` may be assigned as the Key action's repeat key.
/// Stricter than the keybind rule: the repeat key is synthesized as
/// a *keyboard* event, so mouse buttons (including X1/X2) are out.
pub fn is_valid_repeat_key(vk: u32) -> bool {
    vk != VK_ESCAPE_CODE && (0x08..=0xFE).contains(&vk)
}

/// A human-readable name for a virtual-key code, e.g. `F6`, `A`, `Space`.
pub fn key_name(vk: u32) -> String {
    match vk {
        0x05 => "Mouse X1".to_string(),
        0x06 => "Mouse X2".to_string(),
        0x08 => "Backspace".to_string(),
        0x09 => "Tab".to_string(),
        0x0D => "Enter".to_string(),
        0x10 => "Shift".to_string(),
        0x11 => "Ctrl".to_string(),
        0x12 => "Alt".to_string(),
        0x14 => "Caps Lock".to_string(),
        0x20 => "Space".to_string(),
        0x21 => "Page Up".to_string(),
        0x22 => "Page Down".to_string(),
        0x23 => "End".to_string(),
        0x24 => "Home".to_string(),
        0x25 => "Left".to_string(),
        0x26 => "Up".to_string(),
        0x27 => "Right".to_string(),
        0x28 => "Down".to_string(),
        0x2D => "Insert".to_string(),
        0x2E => "Delete".to_string(),
        0x5B => "Left Win".to_string(),
        0x5C => "Right Win".to_string(),
        // OEM punctuation keys (US layout): VK_OEM_1/2/3/4/5/6/7,
        // VK_OEM_PLUS, VK_OEM_COMMA, VK_OEM_MINUS, VK_OEM_PERIOD.
        0xBA => ";".to_string(),
        0xBB => "=".to_string(),
        0xBC => ",".to_string(),
        0xBD => "-".to_string(),
        0xBE => ".".to_string(),
        0xBF => "/".to_string(),
        0xC0 => "`".to_string(),
        0xDB => "[".to_string(),
        0xDC => "\\".to_string(),
        0xDD => "]".to_string(),
        0xDE => "'".to_string(),
        0x70..=0x87 => format!("F{}", vk - 0x70 + 1),
        0x60..=0x69 => format!("Num {}", vk - 0x60),
        0x30..=0x39 => ((vk as u8) as char).to_string(),
        0x41..=0x5A => ((vk as u8) as char).to_string(),
        _ => format!("Key 0x{vk:02X}"),
    }
}
