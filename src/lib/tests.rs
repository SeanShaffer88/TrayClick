use std::path::Path;
use std::time::{Duration, Instant};

#[cfg(test)]
mod core_tests {
    use super::*;
    use crate::*;

    #[test]
    fn keybind_toggles_clicking_on_and_off() {
        let mut e = Engine::new();
        assert!(!e.is_clicking_now());
        e.press_keybind();
        assert!(e.clicking && e.is_clicking_now());
        e.press_keybind();
        assert!(!e.clicking && !e.is_clicking_now());
    }

    #[test]
    fn pause_stops_clicking_and_blocks_keybind() {
        let mut e = Engine::new();
        e.press_keybind();
        assert!(e.is_clicking_now());
        e.toggle_pause();
        assert!(e.paused && !e.clicking && !e.is_clicking_now());
        // Keybind does nothing while paused.
        e.press_keybind();
        assert!(!e.clicking && !e.is_clicking_now());
    }

    #[test]
    fn resume_does_not_restart_clicking_by_itself() {
        let mut e = Engine::new();
        e.press_keybind();
        e.toggle_pause();
        e.toggle_pause();
        assert!(!e.paused);
        assert!(!e.is_clicking_now());
        e.press_keybind();
        assert!(e.is_clicking_now());
    }

    #[test]
    fn keybind_validation() {
        assert!(is_valid_keybind(0x75)); // F6
        assert!(is_valid_keybind(0x41)); // A
        assert!(is_valid_keybind(0x20)); // Space
        assert!(!is_valid_keybind(VK_ESCAPE_CODE));
        assert!(!is_valid_keybind(0x01)); // left mouse button
        assert!(!is_valid_keybind(0x02)); // right mouse button
        assert!(!is_valid_keybind(0x04)); // middle mouse button
        assert!(!is_valid_keybind(0x00));
        assert!(!is_valid_keybind(0xFF));
    }

    #[test]
    fn key_names() {
        assert_eq!(key_name(0x75), "F6");
        assert_eq!(key_name(0x70), "F1");
        assert_eq!(key_name(0x87), "F24");
        assert_eq!(key_name(0x41), "A");
        assert_eq!(key_name(0x35), "5");
        assert_eq!(key_name(0x20), "Space");
        assert_eq!(key_name(0x0D), "Enter");
        assert_eq!(key_name(0x2E), "Delete");
    }

    #[test]
    fn key_names_oem_punctuation() {
        assert_eq!(key_name(0xBA), ";");
        assert_eq!(key_name(0xBB), "=");
        assert_eq!(key_name(0xBC), ",");
        assert_eq!(key_name(0xBD), "-");
        assert_eq!(key_name(0xBE), ".");
        assert_eq!(key_name(0xBF), "/");
        assert_eq!(key_name(0xC0), "`");
        assert_eq!(key_name(0xDB), "[");
        assert_eq!(key_name(0xDC), "\\");
        assert_eq!(key_name(0xDD), "]");
        assert_eq!(key_name(0xDE), "'");
    }

    #[test]
    fn config_round_trip() {
        let cfg = Config {
            check_updates: false,
            keybind_vk: 0x77, // F8
            interval_ms: 250,
            button: ClickButton::Right,
            jitter: true,
            mode: ClickMode::Hold,
            lock_position: true,
            limit_clicks: 5_000,
            limit_seconds: 3_600,
            start_on_launch: true,
            action: ClickAction::Burst,
            burst_clicks: 5,
            burst_gap_ms: 80,
            press_ms: 25,
            alternate: true,
            scroll_amount: -3,
            repeat_vk: 0x52, // R
            drag_ax: -100,
            drag_ay: 200,
            drag_bx: 300,
            drag_by: -400,
            drag_set: true,
            random_interval: true,
            interval_max_ms: 500,
            ramp: true,
            ramp_to_ms: 20,
            ramp_seconds: 120,
            target: TargetMode::Sequence,
            lock_x: -500,
            lock_y: 700,
            lock_set: true,
            lock_rel: true,
            lock_rx: 40,
            lock_ry: -15,
            seq_count: 3,
            seq_x: [10, -20, 30, 0],
            seq_y: [100, 200, -300, 0],
            slot_x: [1, 2, 3],
            slot_y: [4, 5, 6],
            slot_set: [true, false, true],
            slot_names: [
                "Boss button".to_string(),
                String::new(),
                "Craft, mk.2".to_string(),
            ],
            offset_x: -25,
            offset_y: 40,
            pixel_check: true,
            pixel_set: true,
            pixel_rgb: 0x00FF_8040,
            pixel_tol: 24,
            region_guard: true,
            stop_vk: 0x77, // F8
            hotkey_mode: true,
            fg_rule: true,
            fg_exe: "game.exe".to_string(),
            fs_pause: true,
        };
        let json = cfg.to_json();
        assert_eq!(Config::from_json(&json), Some(cfg));
    }

    #[test]
    fn config_without_check_updates_defaults_to_on() {
        // Older config files have no check_updates field; they keep
        // the launch-time check until the user turns it off.
        let cfg = Config::from_json("{\"keybind_vk\": 117}").unwrap();
        assert!(cfg.check_updates);
        let cfg = Config::from_json("{\"keybind_vk\": 117, \"check_updates\": false}").unwrap();
        assert!(!cfg.check_updates);
    }

    #[test]
    fn config_from_070_gets_slice3_defaults() {
        // A v0.7.0 config has lock_position but no target or slice-3
        // fields: the boolean maps (true → Locked), all else defaults.
        let cfg = Config::from_json("{\"keybind_vk\": 117, \"lock_position\": true}").unwrap();
        assert_eq!(cfg.target, TargetMode::Locked);
        assert!(cfg.lock_position);
        assert!(!cfg.lock_set);
        assert_eq!(cfg.seq_count, 0);
        assert_eq!(cfg.offset_x, 0);
        assert!(!cfg.pixel_check);
        assert_eq!(cfg.pixel_tol, DEFAULT_PIXEL_TOL);
        assert!(!cfg.region_guard);
        let cfg = Config::from_json("{\"keybind_vk\": 117}").unwrap();
        assert_eq!(cfg.target, TargetMode::Follow);
        assert!(!cfg.lock_position);
    }

    #[test]
    fn config_rejects_bad_slice3_fields() {
        for bad in [
            "{\"keybind_vk\": 117, \"target\": \"orbit\"}",
            "{\"keybind_vk\": 117, \"seq_count\": 5}",
            "{\"keybind_vk\": 117, \"offset_x\": 201}",
            "{\"keybind_vk\": 117, \"offset_y\": -201}",
            "{\"keybind_vk\": 117, \"pixel_rgb\": 16777216}",
            "{\"keybind_vk\": 117, \"pixel_tol\": 65}",
            "{\"keybind_vk\": 117, \"slot1_name\": \"has \\\"quote\\\"\"}",
            "{\"keybind_vk\": 117, \"slot2_name\": \"this name is far too long\"}",
            "{\"keybind_vk\": 117, \"seq_x2\": \"left\"}",
        ] {
            assert_eq!(Config::from_json(bad), None, "{bad}");
        }
        // Boundary values are legitimate.
        assert!(Config::from_json(
            "{\"keybind_vk\": 117, \"seq_count\": 4, \"offset_x\": -200, \"pixel_tol\": 64}"
        )
        .is_some());
    }

    #[test]
    fn target_mode_names() {
        for t in [TargetMode::Follow, TargetMode::Locked, TargetMode::Sequence] {
            assert_eq!(TargetMode::from_name(t.as_str()), Some(t));
        }
        assert_eq!(TargetMode::from_name("lock"), None);
    }

    #[test]
    fn colour_matching() {
        assert!(colour_matches(0xFF8040, 0xFF8040, 0));
        assert!(colour_matches(0xFF8040, 0xFE7F41, 1));
        assert!(!colour_matches(0xFF8040, 0xFD8040, 1)); // red off by 2
        assert!(colour_matches(0x000000, 0x404040, 64));
        assert!(!colour_matches(0x000000, 0x410000, 64)); // one channel over
    }

    #[test]
    fn region_change_detection() {
        let base = [0x101010; 8];
        assert!(!region_changed(&base, &base));
        // One of eight samples fully different: 1*4 <= 8, not a change.
        let mut slight = base;
        slight[3] = 0xFFFFFF;
        assert!(!region_changed(&base, &slight));
        // Three of eight: 3*4 > 8, a change.
        let mut moved = base;
        moved[0] = 0xFFFFFF;
        moved[1] = 0xFFFFFF;
        moved[2] = 0xFFFFFF;
        assert!(region_changed(&base, &moved));
        // Lighting noise within the fixed tolerance is not a change.
        let noisy = [0x141414; 8];
        assert!(!region_changed(&base, &noisy));
        assert_eq!(region_diff_count(&base, &moved), 3);
    }

    #[test]
    fn other_monitor_centre_picks_the_other_one() {
        let dual = [(0, 0, 1920, 1080), (1920, 0, 3840, 1080)];
        assert_eq!(other_monitor_centre(&dual, (100, 100)), Some((2880, 540)));
        assert_eq!(other_monitor_centre(&dual, (2000, 100)), Some((960, 540)));
        // One monitor: nowhere to jump.
        assert_eq!(other_monitor_centre(&dual[..1], (100, 100)), None);
        // Point outside every monitor: the first counts as home.
        assert_eq!(other_monitor_centre(&dual, (9999, 9999)), Some((2880, 540)));
        // A monitor left of the primary (negative coordinates).
        let neg = [(-1920, 0, 0, 1080), (0, 0, 1920, 1080)];
        assert_eq!(other_monitor_centre(&neg, (100, 100)), Some((-960, 540)));
    }

    #[test]
    fn config_from_080_gets_slice4_defaults() {
        let cfg = Config::from_json("{\"keybind_vk\": 117, \"mode\": \"momentary\"}").unwrap();
        assert_eq!(cfg.mode, ClickMode::Momentary);
        assert_eq!(cfg.stop_vk, 0);
        assert!(!cfg.hotkey_mode);
        assert!(!cfg.fg_rule);
        assert_eq!(cfg.fg_exe, "");
        assert!(!cfg.fs_pause);
    }

    #[test]
    fn config_rejects_bad_slice4_fields() {
        for bad in [
            "{\"keybind_vk\": 117, \"stop_vk\": 1}",  // left mouse button
            "{\"keybind_vk\": 117, \"stop_vk\": 27}", // Esc
            "{\"keybind_vk\": 117, \"fg_exe\": \"notanexe.txt\"}",
            "{\"keybind_vk\": 117, \"fg_exe\": \"dir/game.exe\"}",
            "{\"keybind_vk\": 117, \"repeat_vk\": 5}", // X1 is no repeat key
        ] {
            assert_eq!(Config::from_json(bad), None, "{bad}");
        }
        // An X-button stop key and a spaced exe name are legitimate.
        assert!(Config::from_json(
            "{\"keybind_vk\": 5, \"stop_vk\": 6, \"fg_exe\": \"My Game.exe\"}"
        )
        .is_some());
    }

    #[test]
    fn keybind_validity_includes_side_buttons() {
        assert!(is_valid_keybind(0x05)); // X1
        assert!(is_valid_keybind(0x06)); // X2
        assert!(!is_valid_keybind(0x01)); // Left
        assert!(!is_valid_keybind(0x02)); // Right
        assert!(!is_valid_keybind(0x04)); // Middle
        assert!(!is_valid_repeat_key(0x05));
        assert!(is_valid_repeat_key(0x20));
        assert_eq!(key_name(0x05), "Mouse X1");
        assert_eq!(key_name(0x06), "Mouse X2");
        assert_eq!(
            ClickMode::from_name("momentary"),
            Some(ClickMode::Momentary)
        );
    }

    #[test]
    fn release_detector_edges() {
        let mut d = KeyReleaseDetector::new();
        assert!(!d.sample(true)); // resync baseline: held
        assert!(!d.sample(true)); // still held: no release
        assert!(d.sample(false)); // released: one edge
        assert!(!d.sample(false)); // still up: no repeat
        assert!(!d.sample(true)); // pressed again: not a release
        assert!(d.sample(false)); // released again
        d.resync();
        assert!(!d.sample(false)); // resync swallows state
    }

    #[test]
    fn trigger_helpers() {
        assert!(is_valid_exe_name("game.exe"));
        assert!(is_valid_exe_name("My Game.EXE"));
        assert!(!is_valid_exe_name(""));
        assert!(!is_valid_exe_name("game"));
        assert!(!is_valid_exe_name("a/b.exe"));
        assert!(is_valid_delay_minutes(1));
        assert!(is_valid_delay_minutes(1440));
        assert!(!is_valid_delay_minutes(0));
        assert!(!is_valid_delay_minutes(1441));
        let mon = (0, 0, 1920, 1080);
        assert!(rect_is_fullscreen((0, 0, 1920, 1080), mon));
        assert!(rect_is_fullscreen((-8, -8, 1928, 1088), mon));
        assert!(!rect_is_fullscreen((0, 0, 1919, 1080), mon));
        assert!(!rect_is_fullscreen((100, 100, 800, 600), mon));
    }

    #[test]
    fn cli_parsing() {
        let a = |s: &[&str]| -> Vec<String> { s.iter().map(|x| x.to_string()).collect() };
        assert_eq!(parse_cli(&a(&[])), None);
        assert_eq!(parse_cli(&a(&["--start"])), Some(CliCommand::Start));
        assert_eq!(parse_cli(&a(&["--stop"])), Some(CliCommand::Stop));
        assert_eq!(parse_cli(&a(&["--toggle"])), Some(CliCommand::Toggle));
        assert_eq!(
            parse_cli(&a(&["--profile", "Gaming"])),
            Some(CliCommand::Profile("Gaming".to_string()))
        );
        assert_eq!(parse_cli(&a(&["--profile"])), None);
        assert_eq!(parse_cli(&a(&["--profile", "bad\"name"])), None);
        assert_eq!(
            parse_cli(&a(&["--bogus", "--start"])),
            Some(CliCommand::Start)
        );
    }

    #[test]
    fn cli_maintenance_parsing() {
        let a = |s: &[&str]| -> Vec<String> { s.iter().map(|x| x.to_string()).collect() };
        // Maintenance commands parse through the full entry point...
        assert_eq!(parse_cli_full(&a(&["--help"])).0, Some(CliCommand::Help));
        assert_eq!(
            parse_cli_full(&a(&["--version"])).0,
            Some(CliCommand::Version)
        );
        assert_eq!(
            parse_cli_full(&a(&["--clean"])).0,
            Some(CliCommand::Clean { dry_run: false })
        );
        assert_eq!(
            parse_cli_full(&a(&["--uninstall"])).0,
            Some(CliCommand::Uninstall { dry_run: false })
        );
        // ...with --dry-run in any order.
        assert_eq!(
            parse_cli_full(&a(&["--clean", "--dry-run"])).0,
            Some(CliCommand::Clean { dry_run: true })
        );
        assert_eq!(
            parse_cli_full(&a(&["--dry-run", "--clean"])).0,
            Some(CliCommand::Clean { dry_run: true })
        );
        assert_eq!(
            parse_cli_full(&a(&["--dry-run", "--uninstall"])).0,
            Some(CliCommand::Uninstall { dry_run: true })
        );
        // Maintenance wins over control commands.
        assert_eq!(
            parse_cli_full(&a(&["--start", "--clean"])).0,
            Some(CliCommand::Clean { dry_run: false })
        );
        assert_eq!(
            parse_cli_full(&a(&["--toggle", "--version"])).0,
            Some(CliCommand::Version)
        );
        // Control commands still parse, with modifiers attached.
        let (cmd, opts) = parse_cli_full(&a(&["--silent", "--json", "--start"]));
        assert_eq!(cmd, Some(CliCommand::Start));
        assert!(opts.silent && opts.json && !opts.dry_run);
        // The control-only entry point ignores maintenance commands.
        assert_eq!(parse_cli(&a(&["--clean"])), None);
        assert_eq!(parse_cli(&a(&["--help"])), None);
        assert_eq!(parse_cli(&a(&["--version"])), None);
        // Unknown args alone still mean a plain launch.
        assert_eq!(parse_cli_full(&a(&["--bogus"])).0, None);
        assert_eq!(parse_cli_full(&a(&[])).0, None);
    }

    #[test]
    fn usage_lists_every_flag() {
        for flag in [
            "--start",
            "--stop",
            "--toggle",
            "--profile",
            "--help",
            "--version",
            "--clean",
            "--uninstall",
            "--dry-run",
            "--silent",
            "--json",
        ] {
            assert!(USAGE.contains(flag), "USAGE is missing {flag}");
        }
    }

    #[test]
    fn config_file_choice() {
        let portable = Path::new("exe").join("data").join("config.json");
        let legacy = Path::new("appdata").join("TrayClick").join("config.json");
        // An existing portable file always wins, no migration.
        let c = choose_config_file(&portable, &legacy, true, true, false);
        assert_eq!(c.path, portable);
        assert_eq!(c.migrate_from, None);
        let c = choose_config_file(&portable, &legacy, true, false, true);
        assert_eq!(c.path, portable);
        assert_eq!(c.migrate_from, None);
        // Writable portable dir: use it, migrating a legacy file.
        let c = choose_config_file(&portable, &legacy, false, true, true);
        assert_eq!(c.path, portable);
        assert_eq!(c.migrate_from, Some(legacy.clone()));
        // Writable portable dir, nothing to migrate.
        let c = choose_config_file(&portable, &legacy, false, false, true);
        assert_eq!(c.path, portable);
        assert_eq!(c.migrate_from, None);
        // Unwritable portable dir: legacy fallback, with or without
        // an existing legacy file, and never a migration.
        let c = choose_config_file(&portable, &legacy, false, true, false);
        assert_eq!(c.path, legacy);
        assert_eq!(c.migrate_from, None);
        let c = choose_config_file(&portable, &legacy, false, false, false);
        assert_eq!(c.path, legacy);
        assert_eq!(c.migrate_from, None);
    }

    #[test]
    fn slot_name_rules() {
        assert_eq!(sanitize_slot_name("Boss button!"), "Boss button");
        assert_eq!(sanitize_slot_name("  Craft, mk.2  "), "Craft, mk.2");
        assert_eq!(sanitize_slot_name("a\"b\\c"), "abc");
        assert!(is_valid_slot_name(""));
        assert!(is_valid_slot_name("Boss button"));
        assert!(!is_valid_slot_name("Boss button!"));
        assert!(!is_valid_slot_name("trailing "));
        assert!(!is_valid_slot_name("this name is far too long"));
    }

    #[test]
    fn config_from_060_gets_slice2_defaults() {
        // A v0.6.0 config file has none of the slice-2 fields.
        let cfg =
            Config::from_json("{\"keybind_vk\": 117, \"action\": \"burst\", \"burst_clicks\": 4}")
                .unwrap();
        assert_eq!(cfg.scroll_amount, 1);
        assert_eq!(cfg.repeat_vk, DEFAULT_REPEAT_VK);
        assert!(!cfg.drag_set);
        assert!(!cfg.random_interval);
        assert_eq!(cfg.interval_max_ms, 0);
        assert!(!cfg.ramp);
        assert_eq!(cfg.ramp_to_ms, 0);
        assert_eq!(cfg.ramp_seconds, 60);
    }

    #[test]
    fn config_rejects_bad_slice2_fields() {
        for bad in [
            "{\"keybind_vk\": 117, \"scroll_amount\": 0}",
            "{\"keybind_vk\": 117, \"scroll_amount\": 11}",
            "{\"keybind_vk\": 117, \"scroll_amount\": -11}",
            "{\"keybind_vk\": 117, \"repeat_vk\": 27}", // Esc
            "{\"keybind_vk\": 117, \"repeat_vk\": 1}",  // mouse
            "{\"keybind_vk\": 117, \"interval_max_ms\": 60001}",
            "{\"keybind_vk\": 117, \"ramp_to_ms\": 60001}",
            "{\"keybind_vk\": 117, \"ramp_seconds\": 0}",
            "{\"keybind_vk\": 117, \"drag_ax\": \"left\"}",
        ] {
            assert_eq!(Config::from_json(bad), None, "{bad}");
        }
        // Negative coordinates and scroll are legitimate values.
        assert!(Config::from_json(
            "{\"keybind_vk\": 117, \"drag_ax\": -1920, \"scroll_amount\": -10}"
        )
        .is_some());
    }

    #[test]
    fn action_names_include_slice2() {
        for a in [ClickAction::Scroll, ClickAction::Key, ClickAction::Drag] {
            assert_eq!(ClickAction::from_name(a.as_str()), Some(a));
            assert!(!a.is_click_action());
        }
        for a in [ClickAction::Single, ClickAction::Double, ClickAction::Burst] {
            assert!(a.is_click_action());
        }
    }

    #[test]
    fn ramp_interpolates_and_clamps() {
        assert_eq!(ramped_interval_ms(100, 10, 0, 60), 100);
        assert_eq!(ramped_interval_ms(100, 10, 30, 60), 55);
        assert_eq!(ramped_interval_ms(100, 10, 60, 60), 10);
        assert_eq!(ramped_interval_ms(100, 10, 600, 60), 10);
        assert_eq!(ramped_interval_ms(100, 10, 0, 0), 10);
        assert_eq!(ramped_interval_ms(10, 100, 30, 60), 55);
        assert!(is_valid_ramp_seconds(1) && is_valid_ramp_seconds(MAX_RAMP_SECONDS));
        assert!(!is_valid_ramp_seconds(0));
    }

    #[test]
    fn extended_key_set() {
        assert!(is_extended_key(0x25)); // Left arrow
        assert!(is_extended_key(0x2E)); // Delete
        assert!(is_extended_key(0x24)); // Home
        assert!(is_extended_key(0x5B)); // Left Win
        assert!(!is_extended_key(0x41)); // A
        assert!(!is_extended_key(0x20)); // Space
        assert!(!is_extended_key(0x70)); // F1
    }

    #[test]
    fn config_from_051_gets_action_defaults() {
        // A v0.5.1 config file has none of the slice-1 fields.
        let cfg = Config::from_json(
            "{\"keybind_vk\": 117, \"interval_ms\": 50, \"mode\": \"hold\", \"limit_clicks\": 10}",
        )
        .unwrap();
        assert_eq!(cfg.action, ClickAction::Single);
        assert_eq!(cfg.burst_clicks, DEFAULT_BURST_CLICKS);
        assert_eq!(cfg.burst_gap_ms, DEFAULT_BURST_GAP_MS);
        assert_eq!(cfg.press_ms, 0);
        assert!(!cfg.alternate);
    }

    #[test]
    fn config_rejects_bad_action_fields() {
        assert_eq!(
            Config::from_json("{\"keybind_vk\": 117, \"action\": \"triple\"}"),
            None
        );
        assert_eq!(
            Config::from_json("{\"keybind_vk\": 117, \"burst_clicks\": 0}"),
            None
        );
        assert_eq!(
            Config::from_json("{\"keybind_vk\": 117, \"burst_clicks\": 101}"),
            None
        );
        assert_eq!(
            Config::from_json("{\"keybind_vk\": 117, \"burst_gap_ms\": 0}"),
            None
        );
        assert_eq!(
            Config::from_json("{\"keybind_vk\": 117, \"press_ms\": 1001}"),
            None
        );
        assert_eq!(
            Config::from_json("{\"keybind_vk\": 117, \"alternate\": \"yes\"}"),
            None
        );
        assert!(is_valid_burst_clicks(1) && is_valid_burst_clicks(MAX_BURST_CLICKS));
        assert!(is_valid_press_ms(0) && is_valid_press_ms(MAX_PRESS_MS));
    }

    #[test]
    fn action_names_round_trip() {
        for a in [ClickAction::Single, ClickAction::Double, ClickAction::Burst] {
            assert_eq!(ClickAction::from_name(a.as_str()), Some(a));
        }
        assert_eq!(ClickAction::from_name("Single"), None);
        assert_eq!(ClickAction::default(), ClickAction::Single);
    }

    #[test]
    fn alternation_flips_partner_on_odd_clicks() {
        assert_eq!(
            effective_button(ClickButton::Left, false, 1),
            ClickButton::Left
        );
        assert_eq!(
            effective_button(ClickButton::Left, true, 0),
            ClickButton::Left
        );
        assert_eq!(
            effective_button(ClickButton::Left, true, 1),
            ClickButton::Right
        );
        assert_eq!(
            effective_button(ClickButton::Right, true, 3),
            ClickButton::Left
        );
        assert_eq!(
            effective_button(ClickButton::Middle, true, 1),
            ClickButton::Left
        );
        assert_eq!(
            effective_button(ClickButton::Middle, true, 2),
            ClickButton::Middle
        );
    }

    #[test]
    fn config_from_040_gets_mode_defaults() {
        // A v0.4.x config file has none of the 0.5.0 fields.
        let cfg = Config::from_json(
            "{\"keybind_vk\": 117, \"interval_ms\": 50, \"button\": \"middle\", \"jitter\": true}",
        )
        .unwrap();
        assert_eq!(cfg.mode, ClickMode::Click);
        assert!(!cfg.lock_position);
        assert_eq!(cfg.limit_clicks, 0);
        assert_eq!(cfg.limit_seconds, 0);
        assert!(!cfg.start_on_launch);
    }

    #[test]
    fn config_rejects_bad_mode_and_limit() {
        assert_eq!(
            Config::from_json("{\"keybind_vk\": 117, \"mode\": \"smash\"}"),
            None
        );
        assert_eq!(
            Config::from_json("{\"keybind_vk\": 117, \"limit_clicks\": 100000001}"),
            None
        );
        assert_eq!(
            Config::from_json("{\"keybind_vk\": 117, \"limit_seconds\": 604801}"),
            None
        );
        assert!(is_valid_limit(0));
        assert!(is_valid_limit(MAX_LIMIT_CLICKS));
        assert!(!is_valid_limit(MAX_LIMIT_CLICKS + 1));
        assert!(is_valid_limit_seconds(0));
        assert!(is_valid_limit_seconds(MAX_LIMIT_SECONDS));
        assert!(!is_valid_limit_seconds(MAX_LIMIT_SECONDS + 1));
    }

    #[test]
    fn auto_stop_reached_truth_table() {
        // Neither limit set: never fires, however long the run.
        assert!(!auto_stop_reached(0, 0, 0, 0));
        assert!(!auto_stop_reached(1_000_000, 0, 1_000_000, 0));
        // Click limit alone.
        assert!(!auto_stop_reached(9, 10, 0, 0));
        assert!(auto_stop_reached(10, 10, 0, 0));
        assert!(auto_stop_reached(11, 10, 0, 0));
        // Time limit alone.
        assert!(!auto_stop_reached(0, 0, 59, 60));
        assert!(auto_stop_reached(0, 0, 60, 60));
        assert!(auto_stop_reached(0, 0, 61, 60));
        // Both set: whichever is reached first fires.
        assert!(!auto_stop_reached(9, 10, 59, 60));
        assert!(auto_stop_reached(10, 10, 59, 60));
        assert!(auto_stop_reached(9, 10, 60, 60));
    }

    #[test]
    fn config_rejects_garbled_optional_bools() {
        // Present-but-garbled optional booleans reject the whole file
        // (the caller then falls back to defaults); absent ones default.
        for field in ["jitter", "lock_position", "start_on_launch"] {
            let garbled = format!("{{\"keybind_vk\": 117, \"{field}\": \"yes\"}}");
            assert_eq!(Config::from_json(&garbled), None, "{field}");
            let absent = Config::from_json("{\"keybind_vk\": 117}").unwrap();
            assert!(!absent.jitter && !absent.lock_position && !absent.start_on_launch);
        }
    }

    #[test]
    fn config_rejects_garbled_optional_numbers_and_strings() {
        // Every optional field behaves like the booleans: present but
        // garbled rejects the file, absent takes the default.
        for (field, garbled) in [
            ("interval_ms", "\"fast\""),
            ("limit_clicks", "\"ten\""),
            ("limit_seconds", "\"a minute\""),
            ("burst_clicks", "\"three\""),
            ("burst_gap_ms", "\"soon\""),
            ("press_ms", "\"long\""),
            ("scroll_amount", "\"up\""),
            ("repeat_vk", "\"space\""),
            ("interval_max_ms", "\"max\""),
            ("ramp_to_ms", "\"fast\""),
            ("ramp_seconds", "\"while\""),
            ("seq_count", "\"four\""),
            ("pixel_rgb", "\"red\""),
            ("pixel_tol", "\"wide\""),
            ("stop_vk", "\"f8\""),
            ("mode", "\"tap\""),
            ("button", "\"pinky\""),
            ("action", "\"triple\""),
            ("target", "\"orbit\""),
            ("fg_exe", "not-a-quoted-string"),
        ] {
            let text = format!("{{\"keybind_vk\": 117, \"{field}\": {garbled}}}");
            assert_eq!(Config::from_json(&text), None, "{field}");
        }
        // A number that starts with digits but is not a whole number
        // is garbled too: `12abc` and `1.5` are not 12 and 1.
        assert_eq!(
            Config::from_json("{\"keybind_vk\": 117, \"interval_ms\": 12abc}"),
            None
        );
        assert_eq!(
            Config::from_json("{\"keybind_vk\": 117, \"interval_ms\": 1.5}"),
            None
        );
        // Absent optional fields still take their defaults.
        let cfg = Config::from_json("{\"keybind_vk\": 117}").unwrap();
        assert_eq!(cfg.interval_ms, DEFAULT_INTERVAL_MS);
        assert_eq!(cfg.burst_clicks, DEFAULT_BURST_CLICKS);
        assert_eq!(cfg.pixel_tol, DEFAULT_PIXEL_TOL);
        assert_eq!(cfg.action, ClickAction::Single);
        assert_eq!(cfg.button, ClickButton::Left);
        assert!(cfg.fg_exe.is_empty());
    }

    #[test]
    fn config_rejects_text_that_is_not_one_object() {
        // Two concatenated configs, or a config with trailing junk, is
        // not a config — never a partial load.
        assert_eq!(
            Config::from_json("{\"keybind_vk\": 117}{\"interval_ms\": 50}"),
            None
        );
        assert_eq!(Config::from_json("{\"keybind_vk\": 117}junk"), None);
        assert_eq!(Config::from_json("prefix {\"keybind_vk\": 117}"), None);
        // Surrounding whitespace is fine.
        assert!(Config::from_json("  {\"keybind_vk\": 117}\n").is_some());
    }

    #[test]
    fn mode_names_round_trip() {
        for m in [ClickMode::Click, ClickMode::Hold] {
            assert_eq!(ClickMode::from_name(m.as_str()), Some(m));
        }
        assert_eq!(ClickMode::from_name("Click"), None);
        assert_eq!(ClickMode::default(), ClickMode::Click);
    }

    #[test]
    fn absolute_coord_maps_virtual_screen() {
        // Single 1920-wide screen starting at 0.
        assert_eq!(absolute_coord(0, 0, 1920), 0);
        assert_eq!(absolute_coord(1919, 0, 1920), 65535);
        let mid = absolute_coord(960, 0, 1920);
        assert!((32700..=32900).contains(&mid), "mid was {mid}");
        // A second monitor to the left: origin -1920, extent 3840.
        assert_eq!(absolute_coord(-1920, -1920, 3840), 0);
        assert_eq!(absolute_coord(1919, -1920, 3840), 65535);
        // Out-of-range clamps instead of wrapping.
        assert_eq!(absolute_coord(99999, 0, 1920), 65535);
        assert_eq!(absolute_coord(-99999, 0, 1920), 0);
        // Degenerate extents are safe.
        assert_eq!(absolute_coord(5, 0, 1), 0);
        assert_eq!(absolute_coord(5, 0, 0), 0);
    }

    #[test]
    fn config_from_030_gets_button_and_jitter_defaults() {
        // A v0.3.x config file has no button/jitter fields.
        let cfg = Config::from_json("{\"keybind_vk\": 117, \"interval_ms\": 50}").unwrap();
        assert_eq!(cfg.button, ClickButton::Left);
        assert!(!cfg.jitter);
    }

    #[test]
    fn config_rejects_unknown_button() {
        assert_eq!(
            Config::from_json("{\"keybind_vk\": 117, \"button\": \"pinky\"}"),
            None
        );
        assert_eq!(
            Config::from_json("{\"keybind_vk\": 117, \"jitter\": \"yes\"}"),
            None
        );
    }

    #[test]
    fn button_names_round_trip() {
        for b in [ClickButton::Left, ClickButton::Right, ClickButton::Middle] {
            assert_eq!(ClickButton::from_name(b.as_str()), Some(b));
        }
        assert_eq!(ClickButton::from_name("LEFT"), None);
        assert_eq!(ClickButton::default(), ClickButton::Left);
    }

    #[test]
    fn jitter_stays_within_ten_percent() {
        for rand in [0u32, 1, 100, 200, 201, 999, u32::MAX] {
            let j = jittered_interval_ms(100, rand);
            assert!((90..=110).contains(&j), "rand {rand} gave {j}");
            let big = jittered_interval_ms(60_000, rand);
            assert!((54_000..=66_000).contains(&big), "rand {rand} gave {big}");
        }
        // The floor does not move: 1 ms stays 1 ms for every rand.
        for rand in [0u32, 100, u32::MAX] {
            assert_eq!(jittered_interval_ms(1, rand), 1);
        }
        // Both extremes are reachable.
        assert_eq!(jittered_interval_ms(100, 0), 90);
        assert_eq!(jittered_interval_ms(100, 200), 110);
    }

    #[test]
    fn count_formatting() {
        assert_eq!(format_count(0), "0");
        assert_eq!(format_count(42), "42");
        assert_eq!(format_count(999), "999");
        assert_eq!(format_count(1_000), "1,000");
        assert_eq!(format_count(1_234_567), "1,234,567");
        assert_eq!(format_count(u64::MAX), "18,446,744,073,709,551,615");
    }

    #[test]
    fn failsafe_corner_is_top_left_only() {
        assert!(in_failsafe_corner(0, 0, 0, 0));
        assert!(in_failsafe_corner(CORNER_PX, CORNER_PX, 0, 0));
        assert!(!in_failsafe_corner(CORNER_PX + 1, 0, 0, 0));
        assert!(!in_failsafe_corner(0, CORNER_PX + 1, 0, 0));
        // Other corners do not trigger it.
        assert!(!in_failsafe_corner(1920, 1080, 0, 0));
        // A virtual screen starting at (0,0) with a monitor to the left
        // has a negative origin; the zone follows the origin.
        assert!(in_failsafe_corner(-1920, 0, -1920, 0));
        assert!(!in_failsafe_corner(0, 0, -1920, 0));
    }

    #[test]
    fn config_without_interval_uses_default() {
        // A v0.1.x config file has no interval_ms field.
        let cfg = Config::from_json("{\"keybind_vk\": 119}").unwrap();
        assert_eq!(cfg.keybind_vk, 0x77);
        assert_eq!(cfg.interval_ms, DEFAULT_INTERVAL_MS);
    }

    #[test]
    fn interval_validation() {
        assert!(is_valid_interval(1));
        assert!(is_valid_interval(100));
        assert!(is_valid_interval(60_000));
        assert!(!is_valid_interval(0));
        assert!(!is_valid_interval(60_001));
        assert_eq!(
            Config::from_json("{\"keybind_vk\": 117, \"interval_ms\": 0}"),
            None
        );
        assert_eq!(
            Config::from_json("{\"keybind_vk\": 117, \"interval_ms\": 60001}"),
            None
        );
        assert_eq!(
            Config::from_json("{\"keybind_vk\": 117, \"interval_ms\": 1}")
                .unwrap()
                .interval_ms,
            1
        );
    }

    #[test]
    fn config_default_is_f6() {
        assert_eq!(Config::default().keybind_vk, DEFAULT_KEYBIND_VK);
        assert_eq!(key_name(DEFAULT_KEYBIND_VK), "F6");
    }

    #[test]
    fn config_rejects_garbage() {
        assert_eq!(Config::from_json(""), None);
        assert_eq!(Config::from_json("{}"), None);
        assert_eq!(Config::from_json("{\"keybind_vk\": }"), None);
        assert_eq!(Config::from_json("{\"keybind_vk\": 27}"), None); // Esc
        assert_eq!(Config::from_json("{\"keybind_vk\": 1}"), None); // mouse
        assert_eq!(Config::from_json("{\"keybind_vk\": 99999}"), None);
    }

    #[test]
    fn default_interval_is_100ms() {
        assert_eq!(DEFAULT_INTERVAL_MS, 100);
        assert_eq!(Config::default().interval_ms, 100);
    }

    #[test]
    fn detector_fires_once_per_press() {
        let mut d = KeyPressDetector::new();
        assert!(!d.sample(false)); // baseline
        assert!(d.sample(true)); // press
        assert!(!d.sample(true)); // held — no refire
        assert!(!d.sample(false)); // release
        assert!(d.sample(true)); // second press
    }

    #[test]
    fn detector_ignores_key_held_at_startup() {
        let mut d = KeyPressDetector::new();
        assert!(!d.sample(true)); // already held: baseline, not a press
        assert!(!d.sample(true));
        assert!(!d.sample(false));
        assert!(d.sample(true));
    }

    #[test]
    fn detector_capture_keypress_does_not_toggle() {
        // The v0.1.0 bug: the key held to SET the keybind counted as a
        // press of it the moment the capture window closed.
        let mut d = KeyPressDetector::new();
        assert!(!d.sample(false)); // baseline, idle
                                   // User picks the new key in the capture window; on close the
                                   // app resyncs while the key is still physically down.
        d.resync();
        assert!(!d.sample(true)); // still held from capture — no toggle
        assert!(!d.sample(true));
        assert!(!d.sample(false)); // user lets go
        assert!(d.sample(true)); // a fresh press toggles, as expected
    }

    #[test]
    fn schedule_advances_one_interval() {
        let t0 = Instant::now();
        let iv = Duration::from_millis(100);
        // Half an interval after the previous click: next is t0 + 100 ms.
        let next = next_click_deadline(t0, iv, t0 + Duration::from_millis(50));
        assert_eq!(next, t0 + iv);
    }

    #[test]
    fn schedule_does_not_play_catch_up() {
        let t0 = Instant::now();
        let iv = Duration::from_millis(100);
        // The process was stalled for 3.5 intervals (e.g. the PC slept):
        // the deadline rebases to now + interval — no burst of clicks.
        let now = t0 + Duration::from_millis(350);
        assert_eq!(next_click_deadline(t0, iv, now), now + iv);
        // Landing exactly on a deadline also steps to the next one.
        let exact = t0 + iv;
        assert_eq!(next_click_deadline(t0, iv, exact), exact + iv);
    }

    #[test]
    fn schedule_chains_without_drift() {
        let t0 = Instant::now();
        let iv = Duration::from_millis(100);
        // Each click happens 3 ms "late" (its own cost); the deadlines
        // must stay on the 100 ms grid regardless.
        let mut prev = t0;
        for k in 1..=10u32 {
            let now = prev + Duration::from_millis(3);
            prev = next_click_deadline(prev, iv, now);
            assert_eq!(prev, t0 + iv * k);
        }
    }

    /// Build a synthetic multi-entry .ico for the picker tests. Each
    /// entry is (width byte, image bytes); images are appended in order.
    fn fake_ico(entries: &[(u8, &[u8])]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&0u16.to_le_bytes()); // reserved
        out.extend_from_slice(&1u16.to_le_bytes()); // type: icon
        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        let mut offset = 6 + 16 * entries.len();
        let mut blobs = Vec::new();
        for (w, img) in entries {
            let mut e = [0u8; 16];
            e[0] = *w;
            e[1] = *w;
            e[8..12].copy_from_slice(&(img.len() as u32).to_le_bytes());
            e[12..16].copy_from_slice(&(offset as u32).to_le_bytes());
            offset += img.len();
            out.extend_from_slice(&e);
            blobs.extend_from_slice(img);
        }
        out.extend_from_slice(&blobs);
        out
    }

    #[test]
    fn ico_picker_chooses_smallest_adequate_entry() {
        let data = fake_ico(&[(16, b"aa"), (32, b"bbb"), (48, b"cccc"), (0, b"ddddd")]);
        assert_eq!(ico_image_for_size(&data, 16), Some(&b"aa"[..]));
        assert_eq!(ico_image_for_size(&data, 20), Some(&b"bbb"[..]));
        assert_eq!(ico_image_for_size(&data, 48), Some(&b"cccc"[..]));
        // The width byte 0 entry is 256 px wide.
        assert_eq!(ico_image_for_size(&data, 100), Some(&b"ddddd"[..]));
        // Nothing is big enough: fall back to the largest entry.
        assert_eq!(ico_image_for_size(&data, 512), Some(&b"ddddd"[..]));
    }

    #[test]
    fn ico_picker_rejects_malformed_data() {
        assert_eq!(ico_image_for_size(b"", 16), None);
        assert_eq!(ico_image_for_size(b"\x00\x00\x02\x00\x01\x00", 16), None); // not type 1
        let truncated = fake_ico(&[(16, b"aa")]);
        assert_eq!(ico_image_for_size(&truncated[..10], 16), None); // short directory
        let mut bad_offset = fake_ico(&[(16, b"aa")]);
        bad_offset[6 + 12] = 0xFF; // image offset far past the end
        bad_offset[6 + 13] = 0xFF;
        assert_eq!(ico_image_for_size(&bad_offset, 16), None);
    }

    #[test]
    fn shipped_icons_parse_and_have_png_entries() {
        for bytes in [
            include_bytes!("../../assets/icon.ico").as_slice(),
            include_bytes!("../../assets/icon_active.ico").as_slice(),
        ] {
            let img = ico_image_for_size(bytes, 16).expect("icon entry");
            assert!(img.starts_with(b"\x89PNG"));
        }
    }

    #[test]
    fn detector_resync_while_key_up_is_harmless() {
        let mut d = KeyPressDetector::new();
        assert!(!d.sample(false));
        d.resync();
        assert!(!d.sample(false));
        assert!(d.sample(true));
    }

    #[test]
    fn latest_release_parses_a_realistic_github_body() {
        // Trimmed copy of the real api.github.com releases/latest
        // shape (field order included: html_url precedes tag_name).
        let body = r#"{
  "url": "https://api.github.com/repos/SeanShaffer88/TrayClick/releases/190000001",
  "assets_url": "https://api.github.com/repos/SeanShaffer88/TrayClick/releases/190000001/assets",
  "upload_url": "https://uploads.github.com/repos/SeanShaffer88/TrayClick/releases/190000001/assets{?name,label}",
  "html_url": "https://github.com/SeanShaffer88/TrayClick/releases/tag/v1.0.1",
  "id": 190000001,
  "author": { "login": "SeanShaffer88", "html_url": "https://github.com/SeanShaffer88" },
  "node_id": "RE_kwDOVWHDBto4AAAA",
  "tag_name": "v1.0.1",
  "target_commitish": "main",
  "name": "TrayClick v1.0.1",
  "draft": false,
  "prerelease": false,
  "assets": []
}"#;
        assert_eq!(
            parse_latest_release(body),
            Some((
                "v1.0.1".to_string(),
                "https://github.com/SeanShaffer88/TrayClick/releases/tag/v1.0.1".to_string()
            ))
        );
    }

    #[test]
    fn latest_release_rejects_garbage_and_error_bodies() {
        assert_eq!(parse_latest_release(""), None);
        assert_eq!(parse_latest_release("not json at all"), None);
        assert_eq!(parse_latest_release("{}"), None);
        // A GitHub error body (unknown repo, rate limit, ...): it has
        // neither field, so there is nothing to offer.
        assert_eq!(
            parse_latest_release(
                r#"{"message":"Not Found","documentation_url":"https://docs.github.com/rest"}"#
            ),
            None
        );
        // One field without the other is not an offer either.
        assert_eq!(parse_latest_release(r#"{"tag_name": "v9.9.9"}"#), None);
        assert_eq!(
            parse_latest_release(r#"{"html_url": "https://example.com/x"}"#),
            None
        );
        assert_eq!(
            parse_latest_release(r#"{"tag_name": "", "html_url": "https://example.com/x"}"#),
            None
        );
    }

    #[test]
    fn latest_release_rejects_urls_outside_this_projects_releases() {
        // The prompt hands this URL to ShellExecuteW, so only a plain
        // HTTPS page on this project's releases is ever accepted.
        let page = "https://github.com/SeanShaffer88/TrayClick/releases/tag/v1.0.1";
        for url in [
            "http://github.com/SeanShaffer88/TrayClick/releases/tag/v1.0.1",
            "https://example.com/tag/v1.0.1",
            "https://github.com/someone/TrayClick/releases/tag/v1.0.1",
            "https://github.com/SeanShaffer88/TrayClick/",
            "https://github.com/SeanShaffer88/TrayClick/releases/",
            "file:///C:/Windows/System32/calc.exe",
            "ms-msdt:/id",
            "javascript:alert(1)",
        ] {
            let body = format!("{{\"tag_name\": \"v1.0.1\", \"html_url\": \"{url}\"}}");
            assert_eq!(parse_latest_release(&body), None, "{url}");
        }
        // The real page, and a release-asset path under it, are fine.
        assert!(is_release_url(page));
        assert!(is_release_url(
            "https://github.com/SeanShaffer88/TrayClick/releases/download/v1.0.1/TrayClick.exe"
        ));
        // A tag that is not a plain version is not a release to offer.
        let body = format!("{{\"tag_name\": \"latest\", \"html_url\": \"{page}\"}}");
        assert_eq!(parse_latest_release(&body), None);
    }

    #[test]
    fn newer_version_compares_dotted_numbers() {
        // Equal is not newer, in either spelling.
        assert!(!is_newer_version("1.0.0", "1.0.0"));
        assert!(!is_newer_version("1.0.0", "v1.0.0"));
        assert!(!is_newer_version("v1.0.0", "1.0.0"));
        assert!(!is_newer_version("1.0", "1.0.0"));
        // Strictly newer / older.
        assert!(is_newer_version("0.11.0", "v1.0.0"));
        assert!(is_newer_version("v0.11.0", "1.0.0"));
        assert!(is_newer_version("0.11.0", "0.11.1"));
        assert!(!is_newer_version("0.11.1", "0.11.0"));
        assert!(!is_newer_version("1.0.0", "0.99.99"));
        assert!(is_newer_version("1.0.0", "1.0.1"));
        assert!(is_newer_version("1.0", "1.0.1"));
        assert!(!is_newer_version("2.0.0", "1.99.99"));
        // Malformed input is never "newer".
        assert!(!is_newer_version("1.0.0", "banana"));
        assert!(!is_newer_version("1.0.0", ""));
        assert!(!is_newer_version("1.0.0", "v"));
        assert!(!is_newer_version("1.0.0", "1.0.x"));
        assert!(!is_newer_version("1.0.0", "1.0.0-beta"));
        assert!(!is_newer_version("banana", "9.9.9"));
    }
}

#[cfg(test)]
mod action_deadline_tests {
    use super::*;
    use crate::*;

    struct FakeClock {
        now: Instant,
        active: u64,
        cancel_at: Option<Instant>,
        gate: bool,
        failsafe: bool,
        pauses: usize,
    }
    impl ActionClock for FakeClock {
        fn now(&self) -> Instant {
            self.now
        }
        fn allowed(&mut self, run: ActionRun) -> bool {
            self.active == run.id
                && self.gate
                && !self.failsafe
                && self.cancel_at.is_none_or(|end| self.now < end)
        }
        fn pause(&mut self, duration: Duration) {
            assert!(duration <= Duration::from_millis(5));
            self.now += duration;
            self.pauses += 1;
        }
    }
    fn fixture(limit_ms: u64) -> (ActionRun, FakeClock) {
        let started = Instant::now();
        (
            ActionRun {
                id: 1,
                started,
                deadline: Some(started + Duration::from_millis(limit_ms)),
            },
            FakeClock {
                now: started,
                active: 1,
                cancel_at: None,
                gate: true,
                failsafe: false,
                pauses: 0,
            },
        )
    }
    struct FakeInput<'a> {
        clock: &'a mut FakeClock,
        owner: &'a mut InputOwner<bool>,
        events: &'a mut Vec<(bool, Instant)>,
        accept: bool,
        steps: usize,
    }
    impl ActionClock for FakeInput<'_> {
        fn now(&self) -> Instant {
            self.clock.now()
        }
        fn allowed(&mut self, run: ActionRun) -> bool {
            self.clock.allowed(run)
        }
        fn pause(&mut self, duration: Duration) {
            self.clock.pause(duration);
        }
    }
    impl ActionInput for FakeInput<'_> {
        fn press(&mut self, run: ActionRun) -> bool {
            let now = self.clock.now();
            self.owner.press(run.id, true, false, false, |event| {
                if self.accept {
                    self.events.push((event, now));
                }
                self.accept
            })
        }
        fn release(&mut self, run: ActionRun) {
            let now = self.clock.now();
            assert!(self.owner.release(run.id, |event| {
                self.events.push((event, now));
                true
            }));
        }
        fn drag_step(&mut self, _run: ActionRun, _step: u32) {
            self.steps += 1;
        }
    }
    fn press(
        clock: &mut FakeClock,
        run: ActionRun,
        owner: &mut InputOwner<bool>,
        events: &mut Vec<(bool, Instant)>,
        duration: Duration,
        accept: bool,
    ) -> bool {
        let mut input = FakeInput {
            clock,
            owner,
            events,
            accept,
            steps: 0,
        };
        perform_press(&mut input, run, duration, false)
    }

    #[test]
    fn exact_deadline_blocks_first_and_subsequent_down() {
        let (run, mut clock) = fixture(10);
        let mut owner = InputOwner::default();
        let mut events = Vec::new();
        clock.now = run.deadline.unwrap();
        assert!(!press(
            &mut clock,
            run,
            &mut owner,
            &mut events,
            Duration::ZERO,
            true
        ));
        assert!(events.is_empty());
        clock.now = run.started;
        assert!(press(
            &mut clock,
            run,
            &mut owner,
            &mut events,
            Duration::from_secs(1),
            true
        ));
        assert!(!press(
            &mut clock,
            run,
            &mut owner,
            &mut events,
            Duration::ZERO,
            true
        ));
        assert_eq!(
            events,
            vec![(true, run.started), (false, run.deadline.unwrap())]
        );
    }

    #[test]
    fn long_press_key_and_gap_end_at_deadline() {
        for duration in [Duration::from_millis(1000), Duration::from_secs(60)] {
            let (run, mut clock) = fixture(17);
            let mut owner = InputOwner::default();
            let mut events = Vec::new();
            assert!(press(
                &mut clock,
                run,
                &mut owner,
                &mut events,
                duration,
                true
            ));
            assert_eq!(clock.now, run.deadline.unwrap());
            assert_eq!(
                events.iter().map(|e| e.0).collect::<Vec<_>>(),
                [true, false]
            );
            assert!(!wait_for_action(&mut clock, run, run.started + duration));
            assert_eq!(clock.pauses, 4);
        }
        let (run, mut clock) = fixture(13);
        assert!(!wait_for_action(
            &mut clock,
            run,
            run.started + Duration::from_secs(1)
        ));
        assert_eq!(clock.now, run.deadline.unwrap());
    }

    #[test]
    fn cancellation_gate_and_failsafe_release_without_more_downs() {
        for reason in 0..3 {
            let (run, mut clock) = fixture(1000);
            let mut owner = InputOwner::default();
            let mut events = Vec::new();
            assert!(owner.press(run.id, true, false, false, |event| {
                events.push(event);
                true
            }));
            match reason {
                0 => clock.cancel_at = Some(clock.now + Duration::from_millis(7)),
                1 => clock.gate = false,
                _ => clock.failsafe = true,
            }
            assert!(!wait_for_action(
                &mut clock,
                run,
                run.started + Duration::from_secs(1)
            ));
            assert!(clock.now <= run.started + Duration::from_millis(10));
            assert!(owner.release(run.id, |event| {
                events.push(event);
                true
            }));
            assert_eq!(events, [true, false]);
            assert!(!press(
                &mut clock,
                run,
                &mut owner,
                &mut Vec::new(),
                Duration::ZERO,
                true
            ));
        }
    }

    #[test]
    fn drag_cancellation_stops_steps_and_releases() {
        let (run, mut clock) = fixture(1000);
        clock.cancel_at = Some(run.started + Duration::from_millis(7));
        let mut owner = InputOwner::default();
        let mut events = Vec::new();
        let mut input = FakeInput {
            clock: &mut clock,
            owner: &mut owner,
            events: &mut events,
            accept: true,
            steps: 0,
        };
        assert!(perform_press(&mut input, run, Duration::from_secs(1), true));
        assert_eq!(input.steps, 2);
        assert_eq!(
            events.iter().map(|e| e.0).collect::<Vec<_>>(),
            [true, false]
        );
        assert!(clock.now <= run.started + Duration::from_millis(12));
    }

    #[test]
    fn drag_deadline_completes_owned_release_without_remaining_steps() {
        let (run, mut clock) = fixture(13);
        let mut owner = InputOwner::default();
        let mut events = Vec::new();
        let mut input = FakeInput {
            clock: &mut clock,
            owner: &mut owner,
            events: &mut events,
            accept: true,
            steps: 0,
        };
        assert!(perform_press(&mut input, run, Duration::from_secs(1), true));
        assert_eq!(input.steps, 3);
        assert_eq!(
            events,
            [(true, run.started), (false, run.deadline.unwrap())]
        );
    }

    #[test]
    fn rejected_down_never_releases_foreign_input() {
        let (run, mut clock) = fixture(1000);
        let mut owner = InputOwner::default();
        let mut events = Vec::new();
        assert!(!press(
            &mut clock,
            run,
            &mut owner,
            &mut events,
            Duration::ZERO,
            false
        ));
        assert!(owner.release(run.id, |_| panic!("no accepted DOWN owns an UP")));
        assert!(events.is_empty());
    }

    #[test]
    fn foreign_held_input_is_neither_pressed_nor_released() {
        let mut owner = InputOwner::default();
        assert!(!owner.press(1, true, false, true, |_| panic!(
            "foreign input must not be injected"
        )));
        assert!(owner.release(1, |_| panic!("foreign input must not be released")));
    }

    #[test]
    fn burst_gap_cannot_start_another_click_at_the_deadline() {
        let (run, mut clock) = fixture(13);
        let mut owner = InputOwner::default();
        let mut events = Vec::new();
        assert!(press(
            &mut clock,
            run,
            &mut owner,
            &mut events,
            Duration::ZERO,
            true
        ));
        assert!(!wait_for_action(
            &mut clock,
            run,
            run.started + Duration::from_secs(1)
        ));
        assert!(!press(
            &mut clock,
            run,
            &mut owner,
            &mut events,
            Duration::ZERO,
            true
        ));
        assert_eq!(events, [(true, run.started), (false, run.started)]);
    }

    #[test]
    fn failed_release_and_restart_cannot_transfer_ownership() {
        let (run, mut clock) = fixture(1000);
        let mut owner = InputOwner::default();
        assert!(owner.press(run.id, 10, 11, false, |_| true));
        let mut release_attempts = Vec::new();
        assert!(!owner.release(run.id, |event| {
            release_attempts.push(event);
            false
        }));
        clock.active = 2;
        assert!(!wait_for_action(&mut clock, run, run.deadline.unwrap()));
        assert!(!owner.press(2, 20, 21, false, |_| panic!("old ownership blocks restart")));
        assert!(!owner.release(2, |_| panic!("new run must not release old input")));
        assert!(owner.release(run.id, |event| {
            release_attempts.push(event);
            true
        }));
        assert_eq!(release_attempts, [11, 11]);
        assert!(owner.press(2, 20, 21, false, |_| true));
        assert!(!owner.release(run.id, |_| panic!("old run must not release new input")));
        assert!(owner.release(2, |event| {
            assert_eq!(event, 21);
            true
        }));
    }
}

#[cfg(test)]
mod batch_submission_tests {
    use crate::*;

    fn batch(complete: bool) -> PressBatch<i32> {
        PressBatch {
            target: Some(10),
            down: 20,
            up: 30,
            back: Some(40),
            complete,
            restore_after: false,
        }
    }

    #[test]
    fn target_batch_all_accepted_prefixes_preserve_release_and_restore() {
        for prefix in 0..=4 {
            let mut owner = InputOwner::default();
            let mut batches = Vec::new();
            let accepted = owner.press_batch(7, batch(true), (true, false), |events| {
                batches.push(events.to_vec());
                prefix
            });
            assert_eq!(batches, [vec![10, 20, 30, 40]]);
            assert_eq!(accepted > 1, prefix >= 2);
            assert_eq!(
                owner.owner(),
                if (1..=3).contains(&prefix) {
                    Some(7)
                } else {
                    None
                }
            );
            let mut cleanup = Vec::new();
            assert!(owner.release(7, |event| {
                cleanup.push(event);
                true
            }));
            assert_eq!(
                cleanup,
                match prefix {
                    1 | 3 => vec![40],
                    2 => vec![30, 40],
                    _ => vec![],
                }
            );
            assert_eq!(owner.owner(), None);
        }
    }

    #[test]
    fn foreign_hold_rejects_target_and_drag_batches_without_any_submission() {
        for complete in [true, false] {
            let mut owner = InputOwner::default();
            let mut sequence = 4;
            let accepted = owner.press_batch(7, batch(complete), (true, true), |_| {
                panic!("foreign input must not move or press")
            });
            if accepted > 1 {
                sequence += 1;
            }
            assert_eq!(sequence, 4);
            assert!(owner.release(7, |_| panic!("no foreign UP")));
        }
    }

    #[test]
    fn failed_up_blocks_movements_and_retains_restore_until_cleanup_succeeds() {
        let mut owner = InputOwner::default();
        assert_eq!(owner.press_batch(7, batch(true), (true, false), |_| 2), 2);
        assert!(!owner.release(7, |event| {
            assert_eq!(event, 30);
            false
        }));
        for complete in [true, false] {
            assert_eq!(
                owner.press_batch(8, batch(complete), (true, false), |_| panic!(
                    "pending UP must block movement"
                )),
                0
            );
        }
        assert!(!owner.release(8, |_| panic!("wrong run cleanup")));
        let mut cleanup = Vec::new();
        assert!(owner.release(7, |event| {
            cleanup.push(event);
            true
        }));
        assert_eq!(cleanup, [30, 40]);
    }

    #[test]
    fn fixed_target_failsafe_is_sampled_before_the_atomic_batch() {
        let mut owner = InputOwner::default();
        let mut failsafe = false;
        let allowed = !failsafe;
        let mut batches = 0;
        let accepted = owner.press_batch(7, batch(true), (allowed, false), |events| {
            batches += 1;
            failsafe = true; // Generated target is inside the corner zone.
            assert_eq!(events, [10, 20, 30, 40]);
            events.len()
        });
        assert!(failsafe);
        assert_eq!(batches, 1);
        assert_eq!(accepted, 4);
        assert_eq!(owner.owner(), None);
        assert_eq!(
            owner.press_batch(7, batch(true), (false, false), |_| panic!(
                "closed gate, cancelled, or expired run"
            )),
            0
        );
    }

    #[test]
    fn rejected_drag_down_restores_cursor_without_foreign_up() {
        let mut owner = InputOwner::default();
        for prefix in 0..=2 {
            assert_eq!(
                owner.press_batch(7, batch(false), (true, false), |events| {
                    assert_eq!(events, [10, 20]);
                    prefix
                }),
                prefix
            );
            let mut cleanup = Vec::new();
            assert!(owner.release(7, |event| {
                cleanup.push(event);
                true
            }));
            assert_eq!(
                cleanup,
                match prefix {
                    1 => vec![40],
                    2 => vec![30],
                    _ => vec![],
                }
            );
        }
    }
}

#[cfg(test)]
mod sampled_movement_tests {
    use super::*;
    use crate::*;
    use std::cell::Cell;

    fn batch(timed: bool) -> PressBatch<i32> {
        PressBatch {
            target: Some(10),
            down: 20,
            up: 30,
            back: Some(40),
            complete: !timed,
            restore_after: true,
        }
    }

    #[test]
    fn sampled_foreign_buttons_reject_click_drag_scroll_without_advancement() {
        for selected in [1, 2, 4] {
            for foreign in [1, 2, 4, 5, 6] {
                for timed in [false, true] {
                    let mut owner = InputOwner::default();
                    let mut count = 0;
                    let mut sequence = 4;
                    let accepted = owner.press_sampled(
                        7,
                        batch(timed),
                        true,
                        selected,
                        |vk| vk == foreign,
                        |_| panic!("foreign hold submitted input"),
                    );
                    if accepted > 1 {
                        count += 1;
                        sequence += 1;
                    }
                    assert_eq!((count, sequence), (0, 4));
                    assert!(!owner.scroll_sampled(
                        7,
                        Some(10),
                        50,
                        Some(40),
                        |vk| vk == foreign,
                        |_| panic!("foreign scroll")
                    ));
                    assert!(owner.release_sampled(7, |vk| vk == foreign, |_| panic!("foreign UP")));
                }
            }
        }
    }

    #[test]
    fn timed_up_retry_precedes_deferred_restore_and_blocks_scroll_and_restart() {
        let mut owner = InputOwner::default();
        assert_eq!(
            owner.press_sampled(
                7,
                batch(true),
                true,
                1,
                |_| false,
                |events| {
                    assert_eq!(events, [10, 20]);
                    2
                }
            ),
            2
        );
        let mut trace = Vec::new();
        assert!(!owner.release_sampled(
            7,
            |_| false,
            |e| {
                trace.push(e);
                false
            }
        ));
        assert!(!owner.scroll_sampled(
            8,
            Some(10),
            50,
            Some(40),
            |_| false,
            |_| panic!("pending UP scroll")
        ));
        assert!(!owner.release_sampled(
            7,
            |vk| vk == 6,
            |e| {
                trace.push(e);
                true
            }
        ));
        assert_eq!(trace, [30, 30]);
        assert_eq!(owner.owner(), Some(7));
        assert_eq!(
            owner.press_sampled(
                8,
                batch(false),
                true,
                1,
                |_| false,
                |_| panic!("pending restore press")
            ),
            0
        );
        assert!(!owner.release_sampled(
            7,
            |_| false,
            |e| {
                trace.push(e);
                false
            }
        ));
        assert_eq!(owner.owner(), Some(7));
        assert!(owner.release_sampled(
            7,
            |_| false,
            |e| {
                trace.push(e);
                true
            }
        ));
        assert_eq!(trace, [30, 30, 40, 40]);
        assert_eq!(owner.owner(), None);
    }

    #[test]
    fn every_partial_prefix_defers_restore_under_foreign_hold() {
        for prefix in 1..=3 {
            for foreign in [1, 2, 4, 5, 6] {
                let mut owner = InputOwner::default();
                assert_eq!(
                    owner.press_sampled(7, batch(false), true, 1, |_| false, |_| prefix),
                    prefix
                );
                let mut trace = Vec::new();
                assert!(!owner.release_sampled(
                    7,
                    |vk| vk == foreign,
                    |e| {
                        trace.push(e);
                        true
                    }
                ));
                assert_eq!(trace, if prefix == 2 { vec![30] } else { vec![] });
                assert_eq!(owner.owner(), Some(7));
                assert!(!owner.move_sampled(
                    None,
                    10,
                    |_| false,
                    |_| panic!("pending restoration movement")
                ));
                assert!(owner.release_sampled(
                    7,
                    |_| false,
                    |e| {
                        trace.push(e);
                        true
                    }
                ));
                assert_eq!(trace.last(), Some(&40));
            }
        }
    }

    #[test]
    fn owned_drag_allows_only_its_button_and_preserves_endpoint() {
        for selected in [1, 2, 4] {
            let mut owner = InputOwner::default();
            let mut drag = batch(true);
            drag.restore_after = false;
            assert_eq!(
                owner.press_sampled(7, drag, true, selected, |_| false, |_| 2),
                2
            );
            let foreign = Cell::new(0);
            let mut trace = Vec::new();
            for step in 1..=8 {
                if step == 3 {
                    foreign.set(5);
                } // Another button arrives during the wait.
                let moved = owner.move_sampled(
                    Some((7, selected)),
                    step,
                    |vk| vk == selected || vk == foreign.get(),
                    |e| {
                        trace.push(e);
                        true
                    },
                );
                assert_eq!(moved, step < 3);
            }
            assert!(owner.release_sampled(
                7,
                |vk| vk == 5,
                |e| {
                    trace.push(e);
                    true
                }
            ));
            assert_eq!(trace, [1, 2, 30]);
            assert_eq!(owner.owner(), None);
        }
    }

    #[test]
    fn scroll_partial_restore_failure_retains_ownership() {
        for prefix in 1..=2 {
            let mut owner = InputOwner::default();
            assert_eq!(
                owner.scroll_sampled(
                    7,
                    Some(10),
                    50,
                    Some(40),
                    |_| false,
                    |events| {
                        assert_eq!(events, [10, 50, 40]);
                        prefix
                    }
                ),
                prefix == 2
            );
            assert!(!owner.release_sampled(7, |_| false, |_| false));
            assert_eq!(owner.owner(), Some(7));
            assert!(!owner.scroll_sampled(
                8,
                Some(10),
                50,
                Some(40),
                |_| false,
                |_| panic!("pending restore scroll")
            ));
            assert!(owner.release_sampled(
                7,
                |_| false,
                |e| {
                    assert_eq!(e, 40);
                    true
                }
            ));
        }
    }
    #[test]
    fn wait_samples_foreign_drag_hold_and_defers_timed_restoration() {
        struct Input {
            now: Instant,
            start: Instant,
            owner: InputOwner<i32>,
            trace: Vec<i32>,
            drag: bool,
            foreign: bool,
        }
        impl ActionClock for Input {
            fn now(&self) -> Instant {
                self.now
            }
            fn allowed(&mut self, _: ActionRun) -> bool {
                true
            }
            fn pause(&mut self, d: Duration) {
                self.now += d;
                if self.now > self.start {
                    self.foreign = true;
                }
            }
        }
        impl ActionInput for Input {
            fn press(&mut self, run: ActionRun) -> bool {
                let mut batch = batch(true);
                batch.restore_after = !self.drag;
                self.owner.press_sampled(
                    run.id,
                    batch,
                    true,
                    1,
                    |_| false,
                    |events| {
                        self.trace.extend(events);
                        events.len()
                    },
                ) > 1
            }
            fn release(&mut self, run: ActionRun) {
                let foreign = self.foreign;
                self.owner.release_sampled(
                    run.id,
                    |vk| foreign && vk == 6,
                    |event| {
                        self.trace.push(event);
                        true
                    },
                );
            }
            fn drag_step(&mut self, run: ActionRun, step: u32) {
                let foreign = self.foreign;
                self.owner.move_sampled(
                    Some((run.id, 1)),
                    100 + step as i32,
                    |vk| vk == 1 || foreign && vk == 6,
                    |event| {
                        self.trace.push(event);
                        true
                    },
                );
            }
        }
        for drag in [false, true] {
            let start = Instant::now();
            let run = ActionRun {
                id: 7,
                started: start,
                deadline: None,
            };
            let mut input = Input {
                now: start,
                start,
                owner: InputOwner::default(),
                trace: Vec::new(),
                drag,
                foreign: false,
            };
            assert!(perform_press(
                &mut input,
                run,
                Duration::from_millis(10),
                drag
            ));
            if drag {
                assert_eq!(input.trace, [10, 20, 101, 30]);
                assert_eq!(input.owner.owner(), None);
            } else {
                assert_eq!(input.trace, [10, 20, 30]);
                assert_eq!(input.owner.cleanup_owner(), Some(7));
                input.foreign = false;
                input.release(run);
                assert_eq!(input.trace, [10, 20, 30, 40]);
                assert_eq!(input.owner.cleanup_owner(), None);
            }
        }
    }

    #[test]
    fn active_owned_hold_is_not_retry_cleanup_and_successful_drag_keeps_endpoint() {
        let mut owner = InputOwner::default();
        let mut drag = batch(true);
        drag.restore_after = false;
        assert_eq!(owner.press_sampled(7, drag, true, 1, |_| false, |_| 2), 2);
        assert_eq!(owner.cleanup_owner(), None);
        let mut trace = Vec::new();
        for step in 1..=8 {
            assert!(owner.move_sampled(
                Some((7, 1)),
                step,
                |vk| vk == 1,
                |e| {
                    trace.push(e);
                    true
                }
            ));
        }
        assert!(owner.release_sampled(
            7,
            |_| false,
            |e| {
                trace.push(e);
                true
            }
        ));
        assert_eq!(trace, [1, 2, 3, 4, 5, 6, 7, 8, 30]);
    }
}
