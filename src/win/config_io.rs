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
