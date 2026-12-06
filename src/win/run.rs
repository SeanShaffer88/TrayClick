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
    KEYBIND_VK.store(cfg.keybind_vk, Ordering::SeqCst);
    INTERVAL_MS.store(cfg.interval_ms, Ordering::SeqCst);
    BUTTON.store(button_u32(cfg.button), Ordering::SeqCst);
    JITTER_ON.store(cfg.jitter, Ordering::SeqCst);
    MODE.store(mode_u32(cfg.mode), Ordering::SeqCst);
    TARGET_MODE.store(target_u32(cfg.target), Ordering::SeqCst);
    LOCK_X.store(cfg.lock_x, Ordering::SeqCst);
    LOCK_Y.store(cfg.lock_y, Ordering::SeqCst);
    LOCK_SET.store(cfg.lock_set, Ordering::SeqCst);
    LOCK_REL.store(cfg.lock_rel, Ordering::SeqCst);
    LOCK_RX.store(cfg.lock_rx, Ordering::SeqCst);
    LOCK_RY.store(cfg.lock_ry, Ordering::SeqCst);
    SEQ_COUNT.store(cfg.seq_count, Ordering::SeqCst);
    for i in 0..4 {
        SEQ_X[i].store(cfg.seq_x[i], Ordering::SeqCst);
        SEQ_Y[i].store(cfg.seq_y[i], Ordering::SeqCst);
    }
    for i in 0..3 {
        SLOT_X[i].store(cfg.slot_x[i], Ordering::SeqCst);
        SLOT_Y[i].store(cfg.slot_y[i], Ordering::SeqCst);
        SLOT_SET[i].store(cfg.slot_set[i], Ordering::SeqCst);
    }
    *slot_names()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = cfg.slot_names.clone();
    OFFSET_X.store(cfg.offset_x, Ordering::SeqCst);
    OFFSET_Y.store(cfg.offset_y, Ordering::SeqCst);
    PIXEL_CHECK.store(cfg.pixel_check, Ordering::SeqCst);
    PIXEL_SET.store(cfg.pixel_set, Ordering::SeqCst);
    PIXEL_RGB.store(cfg.pixel_rgb, Ordering::SeqCst);
    PIXEL_TOL.store(cfg.pixel_tol, Ordering::SeqCst);
    REGION_GUARD.store(cfg.region_guard, Ordering::SeqCst);
    STOP_VK.store(cfg.stop_vk, Ordering::SeqCst);
    HOTKEY_MODE.store(cfg.hotkey_mode, Ordering::SeqCst);
    FG_RULE.store(cfg.fg_rule, Ordering::SeqCst);
    *fg_exe()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = cfg.fg_exe.clone();
    FS_PAUSE.store(cfg.fs_pause, Ordering::SeqCst);
    CHECK_UPDATES.store(cfg.check_updates, Ordering::SeqCst);
    LIMIT_CLICKS.store(cfg.limit_clicks, Ordering::SeqCst);
    LIMIT_SECONDS.store(cfg.limit_seconds, Ordering::SeqCst);
    START_ON_LAUNCH.store(cfg.start_on_launch, Ordering::SeqCst);
    ACTION.store(action_u32(cfg.action), Ordering::SeqCst);
    BURST_CLICKS.store(cfg.burst_clicks, Ordering::SeqCst);
    BURST_GAP_MS.store(cfg.burst_gap_ms, Ordering::SeqCst);
    PRESS_MS.store(cfg.press_ms, Ordering::SeqCst);
    ALTERNATE.store(cfg.alternate, Ordering::SeqCst);
    SCROLL_AMT.store(cfg.scroll_amount, Ordering::SeqCst);
    REPEAT_VK.store(cfg.repeat_vk, Ordering::SeqCst);
    DRAG_AX.store(cfg.drag_ax, Ordering::SeqCst);
    DRAG_AY.store(cfg.drag_ay, Ordering::SeqCst);
    DRAG_BX.store(cfg.drag_bx, Ordering::SeqCst);
    DRAG_BY.store(cfg.drag_by, Ordering::SeqCst);
    DRAG_SET.store(cfg.drag_set, Ordering::SeqCst);
    RANDOM_ON.store(cfg.random_interval, Ordering::SeqCst);
    INTERVAL_MAX_MS.store(cfg.interval_max_ms, Ordering::SeqCst);
    RAMP_ON.store(cfg.ramp, Ordering::SeqCst);
    RAMP_TO_MS.store(cfg.ramp_to_ms, Ordering::SeqCst);
    RAMP_SECONDS.store(cfg.ramp_seconds, Ordering::SeqCst);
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
