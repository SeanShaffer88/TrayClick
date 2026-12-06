use crate::*;

/// Output modifiers that can accompany any command (0.10.0).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CliOptions {
    /// With `--clean`/`--uninstall`: print the plan, change nothing.
    pub dry_run: bool,
    /// No dialog fallback: console output only.
    pub silent: bool,
    /// Print results as a small JSON object instead of text lines.
    pub json: bool,
}

/// A command-line instruction (item 25, extended in 0.10.0). The
/// control commands (`Start`/`Stop`/`Toggle`/`Profile`) are for the
/// running instance: a second launch parses its arguments into one
/// of these and forwards it instead of starting a second copy. The
/// maintenance commands (`Help`/`Version`/`Clean`/`Uninstall`) act
/// locally and exit before any window is created.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliCommand {
    Start,
    Stop,
    Toggle,
    Profile(String),
    Help,
    Version,
    Status,
    Clean { dry_run: bool },
    Uninstall { dry_run: bool },
}

/// Parse command-line arguments into a [`CliCommand`] plus its
/// output modifiers.
///
/// Maintenance commands win over control commands when both appear.
/// Otherwise the first recognised control flag wins; `--profile`
/// takes the following argument as the profile name (validated with
/// the slot-name charset — profile names follow the same rules) and
/// loads that named profile in the running copy.
/// Unrecognised arguments are ignored, and plain launches return
/// `None` as the command.
pub fn parse_cli_full(args: &[String]) -> (Option<CliCommand>, CliOptions) {
    let mut opts = CliOptions::default();
    let mut maintenance: Option<CliCommand> = None;
    let mut help = false;
    let mut version = false;
    for arg in args {
        match arg.as_str() {
            "--dry-run" => opts.dry_run = true,
            "--silent" => opts.silent = true,
            "--json" => opts.json = true,
            "--clean" if maintenance.is_none() => {
                maintenance = Some(CliCommand::Clean { dry_run: false });
            }
            "--uninstall" if maintenance.is_none() => {
                maintenance = Some(CliCommand::Uninstall { dry_run: false });
            }
            "--help" => help = true,
            "--version" => version = true,
            _ => {}
        }
    }
    if let Some(cmd) = maintenance {
        let cmd = match cmd {
            CliCommand::Clean { .. } => CliCommand::Clean {
                dry_run: opts.dry_run,
            },
            CliCommand::Uninstall { .. } => CliCommand::Uninstall {
                dry_run: opts.dry_run,
            },
            other => other,
        };
        return (Some(cmd), opts);
    }
    if help {
        return (Some(CliCommand::Help), opts);
    }
    if version {
        return (Some(CliCommand::Version), opts);
    }
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--status" => return (Some(CliCommand::Status), opts),
            "--start" => return (Some(CliCommand::Start), opts),
            "--stop" => return (Some(CliCommand::Stop), opts),
            "--toggle" => return (Some(CliCommand::Toggle), opts),
            "--profile" => {
                let Some(name) = args.get(i + 1) else {
                    return (None, opts);
                };
                // Same rule as `validate_cli`: a modifier is never a
                // profile name (`--profile --json` must not become a
                // profile called "--json").
                if !name.starts_with("--") && is_valid_slot_name(name) && !name.trim().is_empty() {
                    return (Some(CliCommand::Profile(name.clone())), opts);
                }
                return (None, opts);
            }
            _ => {}
        }
        i += 1;
    }
    (None, opts)
}

/// Reject ambiguous launches before the process can start, forward or clean anything.
pub fn validate_cli(args: &[String]) -> Result<(), &'static str> {
    if args.is_empty() {
        return Ok(());
    }
    let mut command = None;
    let mut dry_run = false;
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--dry-run" => dry_run = true,
            "--silent" | "--json" => {}
            "--start" | "--stop" | "--toggle" | "--status" | "--profile" | "--help"
            | "--version" | "--clean" | "--uninstall" => {
                if command.replace(arg.as_str()).is_some() {
                    return Err("Choose exactly one command.");
                }
                if arg == "--profile"
                    && !iter.next().is_some_and(|name| {
                        !name.starts_with("--")
                            && is_valid_slot_name(name)
                            && !name.trim().is_empty()
                    })
                {
                    return Err("--profile requires a valid profile name.");
                }
            }
            _ => return Err("Unknown command or modifier. Run --help for usage."),
        }
    }
    if command.is_none() {
        return Err("Choose a command. Run --help for usage.");
    }
    if dry_run && !matches!(command, Some("--clean" | "--uninstall")) {
        return Err("--dry-run is only allowed with --clean or --uninstall.");
    }
    Ok(())
}

/// Parse command-line arguments into a control [`CliCommand`] for
/// the running instance (the original item-25 entry point).
/// Maintenance commands and modifiers are not reported here — use
/// [`parse_cli_full`] for the whole picture — so a launch carrying
/// e.g. `--clean` reads as "no control command", exactly as an
/// unrecognised flag did before 0.10.0.
pub fn parse_cli(args: &[String]) -> Option<CliCommand> {
    match parse_cli_full(args).0 {
        Some(
            cmd @ (CliCommand::Start
            | CliCommand::Stop
            | CliCommand::Toggle
            | CliCommand::Profile(_)),
        ) => Some(cmd),
        _ => None,
    }
}

/// Usage text for `--help`: every command TrayClick understands.
pub const USAGE: &str = "\
TrayClick - Windows tray auto clicker

Usage: trayclick.exe [command] [modifiers]

Control commands (forwarded to the running copy; with no copy
running, --start/--toggle launch the app already clicking):
  --start            Start clicking
  --stop             Stop clicking
  --toggle           Toggle clicking
  --profile <name>   Load the named profile in the running copy

Maintenance commands (act locally and exit):
  --help             Show this text
  --version          Show the version
  --status           Check if TrayClick is running without starting it
  --clean            Delete the settings files (both locations),
                     the data folder, and the Start with Windows
                     entry
  --uninstall        Like --clean; program files installed by the
                     installer are removed via Windows Settings

Modifiers:
  --dry-run          With --clean/--uninstall: print the plan,
                     change nothing
  --silent           No dialog fallback; console output only
  --json             Print results as JSON

With no command, TrayClick runs in the tray. It has no headless
mode: clicking is driven from the tray icon and the keybind.";
