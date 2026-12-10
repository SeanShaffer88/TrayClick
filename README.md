# TrayClick

Repeat clicks, scrolling, or key presses with a Windows tray tool and a stop shortcut.

**On this page:** [Start here](#start-here) · [Screenshots](#app-preview) · [Guide](#help-and-reference) · [Changelog](CHANGELOG.md)

## Start here

Choose the installer or portable ZIP. Check the stop shortcut and try it with a short limit first.

[Downloads](https://github.com/SeanShaffer88/TrayClick/releases)

## Download

The latest release is [v1.1.0](https://github.com/SeanShaffer88/TrayClick/releases/tag/v1.1.0) — see [CHANGELOG.md](CHANGELOG.md) for what's new in each version. Every [release](https://github.com/SeanShaffer88/TrayClick/releases) provides two downloads, plus a `SHA256SUMS.txt` checksum file:

- **Installer** — `TrayClick-v<version>-x64-Setup.exe`: per-user install (no admin), Start menu shortcut, uninstaller in Windows Settings. Your settings survive uninstall; they're in a `data` folder next to the exe, which the installer and uninstaller never touch.
- **Portable zip** — `TrayClick-v<version>-x64-Portable.zip`: `trayclick.exe`, the README, the license, and a short portable note. No install — unzip, run the exe from anywhere.

The builds are unsigned, so Windows SmartScreen may warn on first run: "More info" → "Run anyway".

## App preview

![TrayClick clicking settings](docs/screenshots/settings-clicking.jpg)

<details>
<summary>More screenshots</summary>

![TrayClick: tray menu](docs/screenshots/tray-menu.jpg)

</details>

## Help and reference

<details>
<summary>Usage and troubleshooting</summary>

## TL;DR

A small Windows tray auto clicker. TrayClick sits in the notification area with no main window. Press the keybind (default **F6**) and it clicks at your cursor at the set interval (default **100 ms**), indefinitely, until you press the keybind again. Right-click the tray icon for a menu with exactly six options: **Pause/Resume**, **Set Keybind**, **Set Interval**, **Start with Windows**, **Credits**, and **Exit**; left-click it to open the settings window. The everyday controls (keybind, interval, mouse button, mode, target, Start/Stop) are on the first settings page; the power features sit on the pages behind it.

- Windows 10 or later, x64
- One small executable (installer or portable); the keybind and interval are all you have to set
- The keybind and interval you pick are remembered between runs (`data\config.json` next to the exe)

## How to use

1. Run TrayClick (installed shortcut, or the portable exe). It appears in the system tray (notification area) — you may need the `^` overflow arrow the first time.
2. Press **F6** to start auto-clicking at the cursor. Press **F6** again to stop.
3. Right-click the tray icon for the menu (left-click opens the settings window directly):
   - **Pause** — stops clicking immediately and ignores the keybind. The item becomes **Resume**; resuming does not restart clicking until you press the keybind again.
   - **Set Keybind [F6]** — opens a small window; press any key to make it the new toggle key (`Esc` cancels). The primary mouse buttons can't be assigned, but the side buttons (X1/X2) can. Assigning a key never starts clicking by itself — clicking starts when you press the new keybind again.
   - **Set Interval [100 ms]** — opens the settings window (charcoal with red accents). See below.
   - **Start with Windows** — checked when TrayClick is set to launch at sign-in (per-user, no admin). Uncheck to stop launching. If you use the portable exe, the entry points at wherever the exe is, so moving it means toggling this once more.
   - **Credits** — version, current settings, and how many clicks this session has fired.
   - **Exit** — removes the tray icon and quits.

### Settings: the everyday page (Clicking)

The settings window's top bar is always visible: the current **hotkey** with a **Change** button, the **interval** box (apply with Enter or a preset), and **Start/Stop** run buttons. The first page, **Clicking**, holds the everyday controls:

- **Interval presets** — **1 ms** and **100 ms**, or a custom value (1–60000 ms) with **Apply**
- **Mouse button** — left, right, or middle
- **Jitter** — varies each interval by up to ±10%
- **Mode** — Click (toggle with the keybind); Hold (the keybind holds the button down until pressed again); or Momentary (clicking runs only while the keybind is held)
- **Target** — Follow the cursor, Locked to a fixed point, or a Sequence of points
- **Auto-stop** — stop after N clicks or N seconds per run, whichever comes first (0 = no limit)

### Settings: the advanced pages (Action, Targeting, Advanced)

One click in the footer switches pages; the window remembers the page you left it on.

- **Action** — the click action: Single, Double, a Burst of up to 100 clicks with a configurable gap, Scroll (wheel notches per cycle), Key (repeats a captured keystroke), or Drag (presses at one point you pick on screen and glides to another); button-down time (how long each click holds the button, 0–1000 ms); alternating buttons (consecutive clicks alternate Left/Right); a random interval range (each cycle picks between the interval and a max); and a speed ramp (the interval eases to a target over the first seconds of each run).
- **Targeting** — pick the lock point by clicking anywhere on screen, save it into named slots, jump it to the other monitor's centre, make it follow its window (window-relative), add a pixel offset, a pixel check (click only while a watched pixel keeps its colour), a region guard (stop the run when the screen around the point changes), and a multi-point sequence (clicks rotate through up to four picked points).
- **Advanced** — a stop-only key (a second binding that only stops), optional registered hotkeys instead of polling, a delayed start (begin clicking in N minutes), start on launch (clicking begins when TrayClick starts, click mode only), a foreground-app rule (cycles run only while a chosen app is in front; pick it from your running windows), fullscreen auto-pause, **profiles** (save the current settings under a name and load them again, also via `--profile <name>`), and the **update-check opt-out** (see Notes).

### Targets and modes, in one paragraph

While clicking is on in the default Follow target, clicking follows your cursor — it clicks wherever the pointer currently is, at the set interval, including if you move it. With the **Locked** target, each click jumps to the lock point (one you picked on screen, or the spot where clicking started if you never picked one), clicks, and puts your cursor back where you left it, so you can keep working elsewhere. With the **Sequence** target, clicks rotate through up to four points you picked, one per cycle. In **Hold** mode the keybind holds the button down instead — and every way of stopping (keybind, Pause, a dialog, the failsafe, Exit) releases it. You can always tell it's on: **the tray icon blinks** (alternating with an inverted red icon) and its tooltip shows the click count or the held button.

**Safety:** while clicking is on, slam the mouse into the **top-left corner of the screen** to stop clicking instantly — handy at fast intervals, before you reach for the keybind.

## Notes

- Only one copy runs at a time; starting a second copy just tells you it's already running. Unless you give it a command: `TrayClick.exe --start`, `--stop`, or `--toggle` forwards the command to the running copy and exits (with no copy running, `--start`/`--toggle` launch it already clicking). `--profile <name>` loads the named profile (saved from Settings → Advanced) in the running copy the same way.
- TrayClick clicks with the standard Windows `SendInput` API at the current cursor position. It does not move the cursor or record anything; the update check below is its only network use, and everything else works completely offline.
- **Updates:** at each launch, TrayClick checks GitHub for the latest release. If a newer version exists, a small window in the settings window's charcoal-and-red style offers it — **Download** opens the release page in your browser, and nothing is ever downloaded or installed automatically. To disable the check (for fully offline use), turn off **Check for updates at launch** on the Advanced settings page; the choice is saved in `data\config.json` (`"check_updates": false`). Offline or unreachable, the check quietly does nothing.
- The click interval defaults to 100 ms and can be set to 1 ms, 100 ms, or any custom value from 1 to 60000 ms in the settings window. Very small intervals click as fast as Windows can deliver them; the effective rate is bounded by the OS timer and message delivery.
- Settings — keybind, stop key, hotkey mode, interval, mouse button, jitter, mode, target, lock point, sequence points, named slots, click offset, pixel check, region guard, foreground app, fullscreen pause, auto-stop limits (clicks and seconds), start-on-launch, action, burst count/gap, button-down time, alternation, scroll amount, repeat key, drag points, random range, ramp, and the update-check toggle — are saved in `data\config.json` next to the exe and survive restarts. Named profiles are saved as separate files in `data\profiles\`. Config files from every earlier version load unchanged, and a config left by an earlier version at the old location (`%APPDATA%\TrayClick\config.json`) is copied to the new one automatically on first run. To delete your settings completely, run `trayclick.exe --clean`. (The delayed start is the one exception: it's a one-shot countdown and is never saved.)
- TrayClick is per-monitor DPI aware, so locked-position clicks land exactly on scaled (e.g. 150%) displays.

## Screenshots

The tray menu (captured on v1.1.0), with the current keybind and interval shown in brackets:

![TrayClick tray menu](docs/screenshots/tray-menu.jpg)

The settings window on its default **Clicking** page (captured on v1.1.0): the top bar (keybind, interval, Start/Stop), the everyday controls, and the footer page buttons — **Action**, **Targeting**, and **Advanced** hold the rest:

![TrayClick settings window, Clicking page](docs/screenshots/settings-clicking.jpg)

More captures (the Advanced page, the keybind capture window, Credits, the tray icon) are still to be taken; see [docs/screenshots/CAPTURE.md](docs/screenshots/CAPTURE.md) for the exact shots required.

## Reusing the core

The `trayclick` library (`src/lib.rs`, split into the modules under `src/lib/`) contains state, configuration formatting, timing and input-ownership policies. The Windows application (`src/main.rs` and the modules under `src/win/`) provides input, UI, persistence and registry adapters. Keeping this cohesive core in one library avoids additional packages and dependency cycles.

Depending on the library starts no threads and performs no input, UI, registry, file or network operations. The host supplies `ActionClock` and `ActionInput`; `perform_press` releases after an accepted press even when cancelled. Adapters must retain failed releases for retry (`InputOwner` provides this bookkeeping) and must not release input owned by someone else. The core is platform-independent; the application supports Windows 10+ x64. No minimum Rust version is declared.

For example, after unpacking a `cargo package --offline` archive, an independent project can depend on that package without copying its implementation:

```toml
[dependencies]
trayclick = { path = "../unpacked/trayclick-1.1.0" }
```

```rust
use std::time::{Duration, Instant};
use trayclick::ActionRun;

let started = Instant::now();
let run = ActionRun {
    id: 1,
    started,
    deadline: Some(started + Duration::from_secs(1)),
};
assert!(run.expired(started + Duration::from_secs(1)));
```

The package includes the original TrayClick source by Sean Shaffer and its MIT license. Preserve the copyright and license when reusing it. Run `cargo test --lib --offline` for core tests; host adapters need their own integration tests.

## License

MIT — see [LICENSE](LICENSE).

</details>

<details>
<summary>Build, tests and automation</summary>

## Build from source

```powershell
cargo build --release
cargo test
```

Requires a current stable Rust toolchain on Windows. The icon in `assets/icon.ico` is embedded as a Windows resource at build time; regenerate it with `python3 assets/make_icon.py` (needs Pillow).

## Command line for scripts and local AI

Use `trayclick.exe --status --json --silent` to check whether a copy is running in the current Windows session. It does not open the app or start clicking; `running` does not indicate whether clicking is active. Use `--version --json --silent` for the version. `--profile <name>` loads a saved profile in the running copy. Run `--help` for the full command list. For a cleanup preview only, use `trayclick.exe --clean --dry-run --json --silent` while TrayClick is closed.

Output can be captured from a pipe or redirected to a file. Exit code 2 means the command was invalid; code 1 on a status check means Windows could not report whether the app is open. Use one command at a time. `--dry-run` is only accepted with `--clean` or `--uninstall`; it never starts input.

</details>
