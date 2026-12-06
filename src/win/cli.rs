use super::*;

pub(crate) fn forward_cli(cmd: &CliCommand) -> bool {
    // Only a real TrayClick holds the single-instance mutex, so a
    // window that merely uses the class name is never handed a
    // command. `run` re-checks the mutex straight after this and
    // claims it when forwarding did not happen.
    if !another_instance_running() {
        return false;
    }
    unsafe {
        let hwnd = match FindWindowW(w!("TrayClickMain"), PCWSTR::null()) {
            Ok(h) if !h.is_invalid() => h,
            _ => return false,
        };
        match cmd {
            CliCommand::Start => {
                let _ = PostMessageW(Some(hwnd), WM_APP_COMMAND, WPARAM(1), LPARAM(0));
            }
            CliCommand::Stop => {
                let _ = PostMessageW(Some(hwnd), WM_APP_COMMAND, WPARAM(2), LPARAM(0));
            }
            CliCommand::Toggle => {
                let _ = PostMessageW(Some(hwnd), WM_APP_COMMAND, WPARAM(3), LPARAM(0));
            }
            CliCommand::Profile(name) => {
                let bytes = name.as_bytes();
                let cds = COPYDATASTRUCT {
                    dwData: 1,
                    cbData: bytes.len() as u32,
                    lpData: bytes.as_ptr() as *mut c_void,
                };
                // SendMessage (not Post): the data buffer must
                // stay valid until the receiver has copied it.
                let _ = SendMessageW(
                    hwnd,
                    WM_COPYDATA,
                    Some(WPARAM(0)),
                    Some(LPARAM(&cds as *const COPYDATASTRUCT as isize)),
                );
            }
            // Maintenance commands never reach forwarding: `run`
            // handles them before this is called.
            _ => return false,
        }
        true
    }
}
// ---------- CLI maintenance commands (0.10.0) ----------

/// The single-instance mutex name. Changed in 0.10.0 from the
/// plain "TrayClickSingleInstance" to a GUID-form name so it
/// cannot collide with another program's mutex.
pub(crate) const INSTANCE_MUTEX_NAME: &str = "TrayClick-{62C29D04-266D-4455-AFE3-C19063EF7C82}";

/// True when another copy of TrayClick is already running (it
/// holds the single-instance mutex). This is only a probe — the
/// handle is closed again before returning; the real instance
/// claim happens in `run`.
pub(crate) fn another_instance_running() -> bool {
    let name = wide(INSTANCE_MUTEX_NAME);
    let probe = unsafe { CreateMutexW(None, true, PCWSTR(name.as_ptr())) };
    let already = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    if let Ok(handle) = probe {
        unsafe {
            let _ = CloseHandle(handle);
        }
    }
    already
}

/// Check whether a copy holds the mutex, without creating or claiming it.
pub(crate) fn run_status(opts: &CliOptions) -> i32 {
    let name = wide(INSTANCE_MUTEX_NAME);
    // Query presence only; SYNCHRONIZE is sufficient, no modification rights.
    let running = match unsafe {
        OpenMutexW(
            SYNCHRONIZATION_ACCESS_RIGHTS(0x0010_0000),
            false,
            PCWSTR(name.as_ptr()),
        )
    } {
        Ok(handle) => {
            unsafe {
                let _ = CloseHandle(handle);
            }
            true
        }
        Err(err) if err.code() == windows::core::HRESULT::from_win32(ERROR_FILE_NOT_FOUND.0) => {
            false
        }
        Err(_) => {
            cli_output(
                if opts.json {
                    "{\"command\":\"status\",\"error\":\"status-unavailable\"}"
                } else {
                    "Could not check TrayClick's status."
                },
                opts,
            );
            return 1;
        }
    };
    let text = if opts.json {
        format!("{{\"command\":\"status\",\"running\":{running}}}")
    } else if running {
        "TrayClick is running.".into()
    } else {
        "TrayClick is not running.".into()
    };
    cli_output(&text, opts);
    0
}

/// Print a maintenance command's output: to the parent console
/// when there is one (the normal case for a command-line
/// launch), else in a message box — unless `--silent` was
/// given, which keeps everything on the console channel (and so
/// shows nothing when there is no console).
pub(crate) fn cli_output(text: &str, opts: &CliOptions) {
    use std::io::Write;
    // The GUI executable can inherit a pipe or file; attaching to the
    // console first would bypass redirection (and local AI clients).
    if unsafe { GetStdHandle(STD_OUTPUT_HANDLE) }.is_ok_and(|handle| !handle.is_invalid()) {
        let mut out = std::io::stdout().lock();
        let _ = writeln!(out, "{text}");
        let _ = out.flush();
        return;
    }
    unsafe {
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);
    }
    if let Ok(mut con) = std::fs::File::options().write(true).open("CONOUT$") {
        let _ = writeln!(con, "{text}");
        let _ = con.flush();
        return;
    }
    if !opts.silent {
        let text_w = wide(text);
        let title_w = wide("TrayClick");
        unsafe {
            MessageBoxW(
                None,
                PCWSTR(text_w.as_ptr()),
                PCWSTR(title_w.as_ptr()),
                MB_OK | MB_ICONINFORMATION,
            );
        }
    }
}

/// Minimal JSON string escaping for the small objects the
/// maintenance commands print with `--json`.
pub(crate) fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

/// The `--version` output, as a text line or a JSON object.
pub(crate) fn version_text(json: bool) -> String {
    let version = env!("CARGO_PKG_VERSION");
    if json {
        format!("{{\"name\":\"TrayClick\",\"version\":\"{version}\"}}")
    } else {
        format!("TrayClick {version}")
    }
}

/// Delete one file or folder if it exists, recording its path
/// in `removed`. With `dry_run`, record without deleting.
pub(crate) fn remove_target(
    path: &std::path::Path,
    is_dir: bool,
    dry_run: bool,
    removed: &mut Vec<String>,
) {
    if !path.exists() {
        return;
    }
    if !dry_run {
        let deleted = if is_dir {
            std::fs::remove_dir_all(path).is_ok()
        } else {
            std::fs::remove_file(path).is_ok()
        };
        if !deleted {
            return;
        }
    }
    removed.push(path.display().to_string());
}

/// Shared body of `--clean` and `--uninstall`: delete the
/// settings files at both locations, the `data` folder, the
/// legacy settings folder, and the Start with Windows entry.
/// Returns the process exit code: 1 when refused because another
/// copy is running (a live copy's config is never touched), else
/// 0. `--uninstall` differs only in its closing note — program
/// files placed by the installer are removed through Windows
/// Settings, not from here.
pub(crate) fn run_cleanup(uninstall: bool, dry_run: bool, opts: &CliOptions) -> i32 {
    let command = if uninstall { "uninstall" } else { "clean" };
    if another_instance_running() {
        if opts.json {
            cli_output(
                &format!("{{\"command\":\"{command}\",\"error\":\"already-running\"}}"),
                opts,
            );
        } else {
            cli_output(
                "TrayClick is already running. Quit it from the tray, then try again.",
                opts,
            );
        }
        return 1;
    }

    let mut removed: Vec<String> = Vec::new();
    let portable = portable_config_path();
    if let Some(data_dir) = portable.parent() {
        remove_target(&portable, false, dry_run, &mut removed);
        remove_target(data_dir, true, dry_run, &mut removed);
    }
    let legacy = legacy_config_path();
    if let Some(legacy_dir) = legacy.parent() {
        remove_target(&legacy, false, dry_run, &mut removed);
        remove_target(legacy_dir, true, dry_run, &mut removed);
    }
    if autostart_value().is_some() {
        if !dry_run {
            set_autostart(false);
        }
        removed.push("Start with Windows entry (HKCU Run value)".to_string());
    }

    if opts.json {
        let items: Vec<String> = removed
            .iter()
            .map(|r| format!("\"{}\"", json_escape(r)))
            .collect();
        cli_output(
            &format!(
                "{{\"command\":\"{command}\",\"dry_run\":{dry_run},\"removed\":[{}]}}",
                items.join(",")
            ),
            opts,
        );
        return 0;
    }

    let mut text = String::new();
    if dry_run {
        text.push_str("Dry run - nothing was changed.\n");
    }
    if removed.is_empty() {
        text.push_str("Nothing to remove: no TrayClick settings or sign-in entry found.");
    } else {
        text.push_str(if dry_run {
            "Would remove:\n"
        } else {
            "Removed:\n"
        });
        for item in &removed {
            text.push_str("  ");
            text.push_str(item);
            text.push('\n');
        }
        text = text.trim_end().to_string();
    }
    if uninstall {
        text.push_str(
            "\nProgram files installed by the installer are not removed here; \
             uninstall TrayClick from Windows Settings > Apps to remove them.",
        );
    }
    cli_output(&text, opts);
    0
}
