use trayclick::sanitize_slot_name;

use super::*;

// ---------- config persistence ----------

/// Where every version before 0.10.0 kept the config:
/// `%APPDATA%\TrayClick\config.json`.
pub(crate) fn legacy_config_path() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("TrayClick").join("config.json")
}

/// The directory the running executable lives in.
pub(crate) fn exe_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
}

/// The portable config location since 0.10.0: `data\config.json`
/// next to the executable, for portable and installed builds
/// alike (the installer is per-user, so the folder is writable).
pub(crate) fn portable_config_path() -> PathBuf {
    exe_dir().join("data").join("config.json")
}

/// The config file this launch uses, resolved once: see
/// [`choose_config_file`] for the decision. A legacy file the
/// choice says to migrate is copied over here, best-effort,
/// before anything reads the chosen path.
pub(crate) fn config_choice() -> &'static ConfigChoice {
    static CHOICE: OnceLock<ConfigChoice> = OnceLock::new();
    CHOICE.get_or_init(|| {
        let portable = portable_config_path();
        let legacy = legacy_config_path();
        let portable_exists = portable.exists();
        // Creating the data dir is the writability probe; it is
        // skipped when a portable config already exists (the
        // choice ignores writability in that case anyway).
        let portable_dir_writable = portable_exists
            || portable
                .parent()
                .map(|d| std::fs::create_dir_all(d).is_ok())
                .unwrap_or(false);
        let choice = choose_config_file(
            &portable,
            &legacy,
            portable_exists,
            legacy.exists(),
            portable_dir_writable,
        );
        if let Some(from) = &choice.migrate_from {
            let _ = std::fs::copy(from, &choice.path);
        }
        choice
    })
}

pub(crate) fn config_path() -> PathBuf {
    config_choice().path.clone()
}

pub(crate) fn load_config() -> Config {
    let path = config_path();
    match std::fs::read_to_string(&path) {
        // A malformed file falls back to defaults and is left untouched.
        Ok(text) => Config::from_json(&text).unwrap_or_default(),
        Err(_) => Config::default(),
    }
}

pub(crate) fn save_config(cfg: Config) {
    let path = config_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    // Write to a temp file and rename it over the real one, so a
    // crash mid-write can never leave a torn config behind (a torn
    // file would make the next launch silently reset both settings
    // to defaults). `fs::rename` replaces an existing destination
    // on Windows. If the rename fails, fall back to a direct write.
    let tmp = path.with_extension("json.tmp");
    if std::fs::write(&tmp, cfg.to_json()).is_ok() && std::fs::rename(&tmp, &path).is_ok() {
        return;
    }
    let _ = std::fs::write(&path, cfg.to_json());
}
/// The live settings as a `Config`, for persisting after a change.
pub(crate) fn current_config() -> Config {
    let names = slot_names()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    Config {
        keybind_vk: KEYBIND_VK.load(Ordering::SeqCst),
        interval_ms: INTERVAL_MS.load(Ordering::SeqCst),
        button: current_button(),
        jitter: JITTER_ON.load(Ordering::SeqCst),
        mode: current_mode(),
        lock_position: target_mode() != TargetMode::Follow,
        limit_clicks: LIMIT_CLICKS.load(Ordering::SeqCst),
        limit_seconds: LIMIT_SECONDS.load(Ordering::SeqCst),
        start_on_launch: START_ON_LAUNCH.load(Ordering::SeqCst),
        action: current_action(),
        burst_clicks: BURST_CLICKS.load(Ordering::SeqCst),
        burst_gap_ms: BURST_GAP_MS.load(Ordering::SeqCst),
        press_ms: PRESS_MS.load(Ordering::SeqCst),
        alternate: ALTERNATE.load(Ordering::SeqCst),
        scroll_amount: SCROLL_AMT.load(Ordering::SeqCst),
        repeat_vk: REPEAT_VK.load(Ordering::SeqCst),
        drag_ax: DRAG_AX.load(Ordering::SeqCst),
        drag_ay: DRAG_AY.load(Ordering::SeqCst),
        drag_bx: DRAG_BX.load(Ordering::SeqCst),
        drag_by: DRAG_BY.load(Ordering::SeqCst),
        drag_set: DRAG_SET.load(Ordering::SeqCst),
        random_interval: RANDOM_ON.load(Ordering::SeqCst),
        interval_max_ms: INTERVAL_MAX_MS.load(Ordering::SeqCst),
        ramp: RAMP_ON.load(Ordering::SeqCst),
        ramp_to_ms: RAMP_TO_MS.load(Ordering::SeqCst),
        ramp_seconds: RAMP_SECONDS.load(Ordering::SeqCst),
        target: target_mode(),
        lock_x: LOCK_X.load(Ordering::SeqCst),
        lock_y: LOCK_Y.load(Ordering::SeqCst),
        lock_set: LOCK_SET.load(Ordering::SeqCst),
        lock_rel: LOCK_REL.load(Ordering::SeqCst),
        lock_rx: LOCK_RX.load(Ordering::SeqCst),
        lock_ry: LOCK_RY.load(Ordering::SeqCst),
        seq_count: SEQ_COUNT.load(Ordering::SeqCst),
        seq_x: std::array::from_fn(|i| SEQ_X[i].load(Ordering::SeqCst)),
        seq_y: std::array::from_fn(|i| SEQ_Y[i].load(Ordering::SeqCst)),
        slot_x: std::array::from_fn(|i| SLOT_X[i].load(Ordering::SeqCst)),
        slot_y: std::array::from_fn(|i| SLOT_Y[i].load(Ordering::SeqCst)),
        slot_set: std::array::from_fn(|i| SLOT_SET[i].load(Ordering::SeqCst)),
        slot_names: names.clone(),
        offset_x: OFFSET_X.load(Ordering::SeqCst),
        offset_y: OFFSET_Y.load(Ordering::SeqCst),
        pixel_check: PIXEL_CHECK.load(Ordering::SeqCst),
        pixel_set: PIXEL_SET.load(Ordering::SeqCst),
        pixel_rgb: PIXEL_RGB.load(Ordering::SeqCst),
        pixel_tol: PIXEL_TOL.load(Ordering::SeqCst),
        region_guard: REGION_GUARD.load(Ordering::SeqCst),
        stop_vk: STOP_VK.load(Ordering::SeqCst),
        hotkey_mode: HOTKEY_MODE.load(Ordering::SeqCst),
        fg_rule: FG_RULE.load(Ordering::SeqCst),
        fg_exe: fg_exe()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone(),
        fs_pause: FS_PAUSE.load(Ordering::SeqCst),
        check_updates: CHECK_UPDATES.load(Ordering::SeqCst),
    }
}

pub(crate) fn apply_interval(ms: u32) {
    INTERVAL_MS.store(ms, Ordering::SeqCst);
    save_config(current_config());
}

/// Push a parsed config into the live statics. Used at launch for the
/// main config and again when a named profile is loaded.
pub(crate) fn apply_config(cfg: &Config) {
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
}

/// The file a named profile lives in: `data\profiles\<name>.json`
/// next to the exe. `None` when the name is empty after sanitizing.
pub(crate) fn profile_path(name: &str) -> Option<PathBuf> {
    let name = sanitize_slot_name(name);
    if name.is_empty() {
        return None;
    }
    Some(
        exe_dir()
            .join("data")
            .join("profiles")
            .join(format!("{name}.json")),
    )
}

/// Save the current settings as a named profile.
pub(crate) fn save_profile(name: &str) -> Option<PathBuf> {
    let path = profile_path(name)?;
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let tmp = path.with_extension("json.tmp");
    if std::fs::write(&tmp, current_config().to_json()).is_ok()
        && std::fs::rename(&tmp, &path).is_ok()
    {
        return Some(path);
    }
    std::fs::write(&path, current_config().to_json()).ok()?;
    Some(path)
}

/// Load a named profile: parse it, push it into the live statics,
/// persist it as the active config, and re-evaluate hotkeys (the
/// profile may switch hotkey mode). Err explains what went wrong.
pub(crate) fn apply_profile(name: &str) -> Result<(), String> {
    let name = sanitize_slot_name(name);
    if name.is_empty() {
        return Err("Enter a profile name first.".to_string());
    }
    let Some(path) = profile_path(&name) else {
        return Err("Enter a profile name first.".to_string());
    };
    let text = std::fs::read_to_string(&path)
        .map_err(|_| format!("No profile called \"{name}\" exists yet (save one first)."))?;
    let cfg = Config::from_json(&text)
        .ok_or_else(|| format!("Profile \"{name}\" is not a valid settings file."))?;
    apply_config(&cfg);
    save_config(current_config());
    if let Some(main) = main_hwnd() {
        register_hotkeys(main);
        refresh_indicator(main);
        post_main(WM_APP_REHOTKEY);
    }
    Ok(())
}
