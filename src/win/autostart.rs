use super::*;

// ---------- Start with Windows (HKCU Run key) ----------

/// The Run value this build would write: the quoted current exe path.
pub(crate) fn expected_autostart_value() -> String {
    let exe = std::env::current_exe()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| "trayclick.exe".to_string());
    format!("\"{exe}\"")
}

/// The current Run value for TrayClick, if one is present.
pub(crate) fn autostart_value() -> Option<String> {
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run"),
            None,
            KEY_READ,
            &mut hkey,
        ) != ERROR_SUCCESS
        {
            return None;
        }
        let mut ty = REG_VALUE_TYPE::default();
        let mut size: u32 = 0;
        let st = RegQueryValueExW(
            hkey,
            w!("TrayClick"),
            None,
            Some(&mut ty),
            None,
            Some(&mut size),
        );
        let mut value = None;
        if st == ERROR_SUCCESS && ty == REG_SZ && size >= 2 {
            let mut buf = vec![0u8; size as usize];
            let st2 = RegQueryValueExW(
                hkey,
                w!("TrayClick"),
                None,
                None,
                Some(buf.as_mut_ptr()),
                Some(&mut size),
            );
            if st2 == ERROR_SUCCESS {
                let units: Vec<u16> = buf
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|c| u16::from_le_bytes(*c))
                    .collect();
                value = Some(
                    String::from_utf16_lossy(&units)
                        .trim_end_matches('\0')
                        .to_string(),
                );
            }
        }
        let _ = RegCloseKey(hkey);
        value
    }
}

/// True when the Run key already points at this exe.
pub(crate) fn autostart_enabled() -> bool {
    autostart_value().as_deref() == Some(expected_autostart_value().as_str())
}

/// Write or remove the Run value. All failures are silent: the menu
/// re-reads the state on every open, so a failed change simply shows
/// up unchanged there.
pub(crate) fn set_autostart(enable: bool) {
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run"),
            None,
            KEY_SET_VALUE,
            &mut hkey,
        ) != ERROR_SUCCESS
        {
            return;
        }
        if enable {
            let val = wide(&expected_autostart_value());
            let bytes: &[u8] = std::slice::from_raw_parts(val.as_ptr() as *const u8, val.len() * 2);
            let _ = RegSetValueExW(hkey, w!("TrayClick"), None, REG_SZ, Some(bytes));
        } else {
            let _ = RegDeleteValueW(hkey, w!("TrayClick"));
        }
        let _ = RegCloseKey(hkey);
    }
}
