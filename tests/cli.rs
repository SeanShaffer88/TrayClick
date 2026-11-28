#![cfg(windows)]

use std::process::Command;

fn invoke(args: &[&str]) -> (i32, String) {
    let result = Command::new(env!("CARGO_BIN_EXE_trayclick"))
        .args(args)
        .arg("--json")
        .arg("--silent")
        .output()
        .unwrap();
    (
        result.status.code().unwrap(),
        String::from_utf8(result.stdout).unwrap(),
    )
}

#[test]
fn captures_windows_gui_stdout_without_a_console() {
    let (code, version) = invoke(&["--version"]);
    assert_eq!(code, 0);
    assert_eq!(
        version.trim(),
        format!(
            "{{\"name\":\"TrayClick\",\"version\":\"{}\"}}",
            env!("CARGO_PKG_VERSION")
        )
    );
    let (code, status) = invoke(&["--status"]);
    // A copy in this Windows session might already be running.
    assert_eq!(code, 0, "{status}");
    assert!(matches!(
        status.trim(),
        "{\"command\":\"status\",\"running\":false}" | "{\"command\":\"status\",\"running\":true}"
    ));
}

#[test]
fn rejects_mixed_read_only_commands() {
    let (code, stdout) = invoke(&["--status", "--version"]);
    assert_eq!(code, 2);
    assert!(stdout.starts_with("{\"error\":"), "{stdout}");
}

#[test]
fn validates_action_previews_before_any_app_can_start() {
    let validate = |args: &[&str]| {
        trayclick::validate_cli(
            &args
                .iter()
                .map(|arg| (*arg).into())
                .collect::<Vec<String>>(),
        )
    };
    assert!(validate(&["--clean", "--dry-run"]).is_ok());
    for args in [
        &["--dry-run", "--start"][..],
        &["--dry-run"][..],
        &["--profile"][..],
        &["--profile", "--json", "--silent"][..],
        &["--status", "--clean"][..],
        &["--status", "--stpo"][..],
    ] {
        assert!(validate(args).is_err(), "{args:?}");
    }
}
