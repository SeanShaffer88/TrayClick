use super::*;

pub fn run() {
    // Per-monitor DPI awareness (v2), set before any window exists:
    // without it Windows virtualizes coordinates on scaled displays,
    // and locked-position clicks land off target. Failure (very old
    // Windows) is non-fatal — the default awareness simply stays.
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }

    // Command-line control (item 25): a launch carrying a command
    // forwards it to the running instance and exits. With no
    // instance running, --start/--toggle/--profile launch the app
    // (starting clicking for start/toggle); --stop does nothing.
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (cli, cli_opts) = parse_cli_full(&args);
    if let Err(error) = validate_cli(&args) {
        if cli_opts.json {
            cli_output(
                &format!("{{\"error\":\"{}\"}}", json_escape(error)),
                &cli_opts,
            );
        } else {
            cli_output(error, &cli_opts);
        }
        std::process::exit(2);
    }
    // Maintenance commands (0.10.0) act locally and exit, before
    // anything is forwarded and before any window is created.
    match &cli {
        Some(CliCommand::Help) => {
            if cli_opts.json {
                cli_output(
                    &format!("{{\"usage\":\"{}\"}}", json_escape(USAGE)),
                    &cli_opts,
                );
            } else {
                cli_output(USAGE, &cli_opts);
            }
            return;
        }
        Some(CliCommand::Version) => {
            cli_output(&version_text(cli_opts.json), &cli_opts);
            return;
        }
        Some(CliCommand::Status) => std::process::exit(run_status(&cli_opts)),
        Some(CliCommand::Clean { dry_run }) => {
            std::process::exit(run_cleanup(false, *dry_run, &cli_opts));
        }
        Some(CliCommand::Uninstall { dry_run }) => {
            std::process::exit(run_cleanup(true, *dry_run, &cli_opts));
        }
        _ => {}
    }
    let mut cli_start = false;
    if let Some(cmd) = &cli {
        if forward_cli(cmd) {
            return;
        }
        match cmd {
            CliCommand::Stop => return,
            CliCommand::Start | CliCommand::Toggle => cli_start = true,
            CliCommand::Profile(name) => {
                *pending_profile()
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner()) = name.clone();
            }
            // Maintenance commands returned or exited in the match
            // above; they never reach this one.
            CliCommand::Help
            | CliCommand::Version
            | CliCommand::Status
            | CliCommand::Clean { .. }
            | CliCommand::Uninstall { .. } => {}
        }
    }

    // Single instance: a second copy would fight over the keybind.
    // The handle is held in this binding until `run` returns at
    // process exit. (In the `windows` crate `HANDLE` is a plain
    // `Copy` value with no `Drop`, so an earlier draft of this code
    // was reviewed as if the handle closed when its block ended —
    // it never did; keeping the binding simply makes the lifetime
    // explicit and guarantees nothing closes it early.)
    let mutex_name = wide(INSTANCE_MUTEX_NAME);
    let instance_mutex = unsafe { CreateMutexW(None, true, PCWSTR(mutex_name.as_ptr())) };
    // Whether the call itself reports Ok or Err, ERROR_ALREADY_EXISTS
    // is the signal that another copy holds the name.
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        let text = wide("TrayClick is already running — check the tray.");
        let title = wide("TrayClick");
        unsafe {
            MessageBoxW(
                None,
                PCWSTR(text.as_ptr()),
                PCWSTR(title.as_ptr()),
                MB_OK | MB_ICONINFORMATION,
            );
        }
        return;
    }
    let _instance_mutex = instance_mutex;

    let cfg = load_config();
    apply_config(&cfg);
    {
        let name =
            std::mem::take(&mut *pending_profile().lock().unwrap_or_else(|p| p.into_inner()));
        if !name.trim().is_empty() {
            let _ = apply_profile(&name);
        }
    }
    if cfg.start_on_launch && cfg.mode == ClickMode::Click {
        lock_engine().clicking = true;
        on_run_started();
        if cfg.target == TargetMode::Locked && !cfg.lock_set {
            capture_lock_point();
        }
    }

    std::thread::spawn(clicker_thread);
    std::thread::spawn(keybind_thread);

    unsafe {
        let instance = GetModuleHandleW(PCWSTR::null()).unwrap_or_default();
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: instance.into(),
            lpszClassName: w!("TrayClickMain"),
            ..Default::default()
        };
        RegisterClassW(&wc);
        let hwnd = match CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("TrayClickMain"),
            w!("TrayClick"),
            WINDOW_STYLE::default(),
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance.into()),
            None,
        ) {
            Ok(h) => h,
            Err(_) => return,
        };
        MAIN_HWND.store(hwnd.0 as i32, Ordering::SeqCst);
        let taskbar_id = RegisterWindowMessageW(w!("TaskbarCreated"));
        if taskbar_id != 0 {
            TASKBAR_CREATED_MSG.store(taskbar_id, Ordering::SeqCst);
        }
        tray_add(hwnd);
        // The launch-time update check (1.0.0): one background
        // thread on the normal tray startup path only — launches
        // that forwarded a command or ran a maintenance command
        // have already returned above. It posts WM_APP_UPDATE
        // only when a newer release exists.
        std::thread::spawn(update_check_thread);
        refresh_indicator(hwnd);
        register_hotkeys(hwnd);
        if cli_start {
            engine_start(hwnd);
        }

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            // Give the Set Interval window dialog keyboard behaviour
            // (Tab, Enter = Apply, Esc = cancel) while it is open.
            let iv = INTERVAL_HWND.load(Ordering::SeqCst);
            if iv != 0 {
                let iv_hwnd = HWND(iv as isize as *mut c_void);
                if IsDialogMessageW(iv_hwnd, &msg).as_bool() {
                    continue;
                }
            }
            // Same dialog behaviour for the update prompt while
            // it is open (Tab between its buttons, Esc closes).
            let up = UPDATE_HWND.load(Ordering::SeqCst);
            if up != 0 {
                let up_hwnd = HWND(up as isize as *mut c_void);
                if IsDialogMessageW(up_hwnd, &msg).as_bool() {
                    continue;
                }
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        tray_remove(hwnd);
    }
}
