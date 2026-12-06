use super::*;

pub(crate) fn action_run() -> Option<ActionRun> {
    *ACTION_RUN.lock().unwrap_or_else(|p| p.into_inner())
}

pub(crate) fn same_run(run: ActionRun) -> bool {
    action_run().is_some_and(|current| current.id == run.id)
}

pub(crate) fn action_allowed_locked(
    run: ActionRun,
    engine: &mut Engine,
    gate: bool,
    failsafe: bool,
) -> bool {
    if !same_run(run) || !engine.is_clicking_now() {
        return false;
    }
    if run.expired(Instant::now()) || limit_reached(0) {
        engine.clicking = false;
        post_main(WM_APP_LIMIT);
        return false;
    }
    if failsafe {
        engine.clicking = false;
        post_main(WM_APP_FAILSAFE);
        return false;
    }
    gate
}

pub(crate) struct ActionWait;
impl ActionClock for ActionWait {
    fn now(&self) -> Instant {
        Instant::now()
    }
    fn allowed(&mut self, run: ActionRun) -> bool {
        let gate = gate_should_be_open();
        let failsafe = cursor_in_failsafe();
        action_allowed_locked(run, &mut lock_engine(), gate, failsafe)
    }
    fn pause(&mut self, duration: Duration) {
        if duration > Duration::from_millis(2) {
            std::thread::sleep(duration - Duration::from_millis(2));
        } else {
            std::hint::spin_loop();
        }
    }
}

pub(crate) struct PressInput {
    vk: u32,
    down: INPUT,
    up: INPUT,
    drag: Option<((i32, i32), (i32, i32))>,
    target: Option<(i32, i32)>,
}

impl ActionClock for PressInput {
    fn now(&self) -> Instant {
        Instant::now()
    }
    fn allowed(&mut self, run: ActionRun) -> bool {
        ActionWait.allowed(run)
    }
    fn pause(&mut self, duration: Duration) {
        ActionWait.pause(duration);
    }
}

impl ActionInput for PressInput {
    fn press(&mut self, run: ActionRun) -> bool {
        press_targeted(
            run,
            self.vk,
            self.down,
            self.up,
            self.target,
            false,
            self.drag.is_none(),
        )
    }
    fn release(&mut self, run: ActionRun) {
        release_owned(run.id);
    }
    fn drag_step(&mut self, run: ActionRun, step: u32) {
        if let Some(((ax, ay), (bx, by))) = self.drag {
            let i = step as i32;
            let mut engine = lock_engine();
            let mut owner = input_owner().lock().unwrap_or_else(|p| p.into_inner());
            if action_allowed_locked(
                run,
                &mut engine,
                gate_should_be_open(),
                cursor_in_failsafe(),
            ) {
                owner.move_sampled(
                    Some((run.id, self.vk)),
                    abs_move_input(ax + (bx - ax) * i / 8, ay + (by - ay) * i / 8),
                    button_held,
                    send_one,
                );
            }
        }
    }
}

pub(crate) fn button_held(vk: u32) -> bool {
    unsafe { GetAsyncKeyState(vk as i32) < 0 }
}

pub(crate) fn send_one(input: INPUT) -> bool {
    unsafe { SendInput(&[input], std::mem::size_of::<INPUT>() as i32) == 1 }
}

pub(crate) fn press_owned(run: ActionRun, vk: u32, down: INPUT, up: INPUT) -> bool {
    press_targeted(run, vk, down, up, None, false, false)
}

pub(crate) fn press_targeted(
    run: ActionRun,
    vk: u32,
    down: INPUT,
    up: INPUT,
    target: Option<(i32, i32)>,
    complete: bool,
    restore_after: bool,
) -> bool {
    let mut engine = lock_engine();
    let mut owner = input_owner().lock().unwrap_or_else(|p| p.into_inner());
    let gate = gate_should_be_open();
    let failsafe = cursor_in_failsafe();
    if !action_allowed_locked(run, &mut engine, gate, failsafe) {
        return false;
    }
    let back = target
        .and_then(|_| cursor_pos())
        .map(|(x, y)| abs_move_input(x, y));
    let target = target.map(|(x, y)| abs_move_input(x, y));
    let down_index = usize::from(target.is_some());
    let event_count = down_index + 1 + usize::from(complete) * (1 + usize::from(back.is_some()));
    let accepted = owner.press_sampled(
        run.id,
        PressBatch {
            target,
            down,
            up,
            back,
            complete,
            restore_after,
        },
        action_allowed_locked(run, &mut engine, gate, failsafe),
        vk,
        button_held,
        |batch| unsafe { SendInput(batch, std::mem::size_of::<INPUT>() as i32) as usize },
    );
    if accepted > 0
        && ((complete && accepted < event_count) || (!complete && accepted <= down_index))
        && !owner.release_sampled(run.id, button_held, send_one)
    {
        eprintln!("TrayClick: owned input release failed; ownership retained");
    }
    accepted > down_index
}

pub(crate) fn release_owned(id: u64) -> bool {
    let released = input_owner()
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .release_sampled(id, button_held, send_one);
    if !released {
        eprintln!("TrayClick: owned input release failed; ownership retained");
    } else if current_mode() == ClickMode::Hold && HELD.load(Ordering::SeqCst) == 0 {
        // A restarted Hold run may have waited for the old action's cleanup.
        post_main(WM_APP_GATE);
    }
    released
}

pub(crate) fn button_vk(button: ClickButton) -> u32 {
    match button {
        ClickButton::Left => 1,
        ClickButton::Right => 2,
        ClickButton::Middle => 4,
    }
}

pub(crate) fn action_wait(run: ActionRun, duration: Duration) -> bool {
    wait_for_action(&mut ActionWait, run, Instant::now() + duration)
}

pub(crate) fn count_for(run: ActionRun) {
    let _engine = lock_engine();
    CLICK_COUNT.fetch_add(1, Ordering::Relaxed);
    if same_run(run) {
        RUN_COUNT.fetch_add(1, Ordering::Relaxed);
    }
}
pub(crate) static MAIN_HWND: AtomicI32 = AtomicI32::new(0);
/// The update prompt window while it is open (0 = not open), so
/// the check can never stack a second one.
pub(crate) static UPDATE_HWND: AtomicI32 = AtomicI32::new(0);
/// True while a dialog window (Set Keybind or Set Interval) is open;
/// the polling thread must not treat keys pressed there as toggles.
pub(crate) static DIALOG_OPEN: AtomicBool = AtomicBool::new(false);
/// Set when the capture window closes: the polling thread resyncs its
/// press detector, so the key still held from choosing it does not
/// count as a press. Clicking starts only on the next fresh press.
pub(crate) static RESYNC_DETECTOR: AtomicBool = AtomicBool::new(false);
/// What the capture window is assigning: 0 = the toggle keybind,
/// 1 = the Key action's repeat key.
pub(crate) static CAPTURE_FOR: AtomicU32 = AtomicU32::new(0);
/// The registered `TaskbarCreated` message id (0 until `run` sets
/// it). Explorer broadcasts it when the taskbar is (re)created; the
/// tray icon must then be re-added or it stays gone after an
/// Explorer restart.
pub(crate) static TASKBAR_CREATED_MSG: AtomicU32 = AtomicU32::new(0);
// ---------- click + keybind worker threads ----------

/// The SendInput down/up flags for a button.
pub(crate) fn button_flags(b: ClickButton) -> (MOUSE_EVENT_FLAGS, MOUSE_EVENT_FLAGS) {
    match b {
        ClickButton::Left => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP),
        ClickButton::Right => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP),
        ClickButton::Middle => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP),
    }
}

pub(crate) fn mouse_input(dx: i32, dy: i32, dw_flags: MOUSE_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx,
                dy,
                mouseData: 0,
                dwFlags: dw_flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

/// The cursor's current position, if it can be read.
pub(crate) fn cursor_pos() -> Option<(i32, i32)> {
    unsafe {
        let mut pt = POINT::default();
        if GetCursorPos(&mut pt).is_ok() {
            Some((pt.x, pt.y))
        } else {
            None
        }
    }
}

/// The locked point, resolved live: the persistent point when one
/// is set (following its window while window-relative is on and
/// that window is alive), else the point captured when the run
/// started, else wherever the cursor is now.
pub(crate) fn locked_point() -> (i32, i32) {
    if LOCK_SET.load(Ordering::SeqCst) {
        let hwnd_raw = LOCK_HWND.load(Ordering::SeqCst);
        if LOCK_REL.load(Ordering::SeqCst) && hwnd_raw != 0 {
            unsafe {
                let hwnd = HWND(hwnd_raw as isize as *mut c_void);
                if IsWindow(Some(hwnd)).as_bool() {
                    let mut rc = RECT::default();
                    if GetWindowRect(hwnd, &mut rc).is_ok() {
                        return (
                            rc.left + LOCK_RX.load(Ordering::SeqCst),
                            rc.top + LOCK_RY.load(Ordering::SeqCst),
                        );
                    }
                }
            }
        }
        (LOCK_X.load(Ordering::SeqCst), LOCK_Y.load(Ordering::SeqCst))
    } else if RUN_SET.load(Ordering::SeqCst) {
        (RUN_X.load(Ordering::SeqCst), RUN_Y.load(Ordering::SeqCst))
    } else {
        cursor_pos().unwrap_or((0, 0))
    }
}

/// The point this cycle acts on, or `None` to act at the cursor.
/// The configured offset applies to every fixed point; in Follow
/// mode with an offset set, the point is the cursor plus the
/// offset (the click darts there and back, like a locked click).
pub(crate) fn cycle_point() -> Option<(i32, i32)> {
    let ox = OFFSET_X.load(Ordering::SeqCst);
    let oy = OFFSET_Y.load(Ordering::SeqCst);
    match target_mode() {
        TargetMode::Follow => {
            if ox == 0 && oy == 0 {
                None
            } else {
                cursor_pos().map(|(x, y)| (x + ox, y + oy))
            }
        }
        TargetMode::Locked => {
            let (x, y) = locked_point();
            Some((x + ox, y + oy))
        }
        TargetMode::Sequence => {
            let n = SEQ_COUNT.load(Ordering::SeqCst);
            if n == 0 {
                None
            } else {
                let i = (SEQ_IDX.load(Ordering::SeqCst) % n) as usize;
                Some((
                    SEQ_X[i].load(Ordering::SeqCst) + ox,
                    SEQ_Y[i].load(Ordering::SeqCst) + oy,
                ))
            }
        }
    }
}

/// One accepted click owns its captured release, even after cancellation.
pub(crate) fn click_once(run: ActionRun, btn: ClickButton, point: Option<(i32, i32)>) -> bool {
    let (down, up) = button_flags(btn);
    let press = PRESS_MS.load(Ordering::SeqCst);
    if press == 0 {
        let accepted = press_targeted(
            run,
            button_vk(btn),
            mouse_input(0, 0, down),
            mouse_input(0, 0, up),
            point,
            true,
            true,
        );
        if accepted {
            count_for(run);
        }
        return accepted;
    }
    let mut input = PressInput {
        vk: button_vk(btn),
        down: mouse_input(0, 0, down),
        up: mouse_input(0, 0, up),
        drag: None,
        target: point,
    };
    let accepted = perform_press(&mut input, run, Duration::from_millis(press as u64), false);
    if accepted {
        count_for(run);
    }
    accepted
}

/// An absolute mouse-move input to a screen point (virtual-desktop
/// coordinates), used by the Drag action.
pub(crate) fn abs_move_input(x: i32, y: i32) -> INPUT {
    unsafe {
        let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN);
        let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN);
        mouse_input(
            absolute_coord(x, vx, vw) as i32,
            absolute_coord(y, vy, vh) as i32,
            MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
        )
    }
}

/// One Scroll cycle: wheel ticks at the cursor — or, when the
/// cycle resolved a point, a dart to it, the ticks, and a dart
/// back, in one batch (the wheel goes to the window under the
/// pointer).
pub(crate) fn scroll_once(run: ActionRun, point: Option<(i32, i32)>) -> bool {
    let amt = SCROLL_AMT.load(Ordering::SeqCst);
    let mut engine = lock_engine();
    let mut owner = input_owner().lock().unwrap_or_else(|p| p.into_inner());
    if !action_allowed_locked(
        run,
        &mut engine,
        gate_should_be_open(),
        cursor_in_failsafe(),
    ) {
        return false;
    }
    let mut wheel = mouse_input(0, 0, MOUSEEVENTF_WHEEL);
    wheel.Anonymous.mi.mouseData = (amt * 120) as u32;
    let back = point
        .and_then(|_| cursor_pos())
        .map(|(x, y)| abs_move_input(x, y));
    let accepted = owner.scroll_sampled(
        run.id,
        point.map(|(x, y)| abs_move_input(x, y)),
        wheel,
        back,
        button_held,
        |batch| unsafe { SendInput(batch, std::mem::size_of::<INPUT>() as i32) as usize },
    );
    if owner.owner() == Some(run.id) {
        owner.release_sampled(run.id, button_held, send_one);
    }
    drop(owner);
    drop(engine);
    if accepted {
        count_for(run);
    }
    accepted
}

/// Convert a GDI `COLORREF` (`0x00BBGGRR`) to packed `0xRRGGBB`.
pub(crate) fn rgb_of(c: COLORREF) -> u32 {
    let r = c.0 & 0xFF;
    let g = (c.0 >> 8) & 0xFF;
    let b = (c.0 >> 16) & 0xFF;
    (r << 16) | (g << 8) | b
}

/// Read one screen pixel as packed `0xRRGGBB`; `None` when the
/// read fails (`GetPixel` returns `CLR_INVALID`, e.g. the point
/// is off-screen).
pub(crate) fn sample_pixel(x: i32, y: i32) -> Option<u32> {
    unsafe {
        let dc = screen_dc()?;
        let c = GetPixel(dc, x, y);
        if c.0 == u32::MAX {
            None
        } else {
            Some(rgb_of(c))
        }
    }
}

/// The screen device context the pixel and region samples read
/// through, acquired once. The pixel check and the region guard
/// sample on every cycle (the region's 8×8 grid is 64 reads), and
/// a `GetDC`/`ReleaseDC` pair per cycle was the bulk of that
/// cost; the context itself never changes. One DC for the
/// process, released by the system at exit.
pub(crate) fn screen_dc() -> Option<HDC> {
    static DC: OnceLock<isize> = OnceLock::new();
    let raw = *DC.get_or_init(|| unsafe { GetDC(None).0 as isize });
    if raw == 0 {
        None
    } else {
        Some(HDC(raw as *mut c_void))
    }
}

/// The pixel check: while it is on (and a colour is sampled), a
/// cycle may act only while the pixel at its point still matches
/// the sampled colour within the tolerance.
pub(crate) fn pixel_allows(point: Option<(i32, i32)>) -> bool {
    if !PIXEL_CHECK.load(Ordering::SeqCst) || !PIXEL_SET.load(Ordering::SeqCst) {
        return true;
    }
    let (x, y) = match point {
        Some(p) => p,
        None => match cursor_pos() {
            Some(p) => p,
            None => return false,
        },
    };
    match sample_pixel(x, y) {
        Some(rgb) => colour_matches(
            rgb,
            PIXEL_RGB.load(Ordering::SeqCst),
            PIXEL_TOL.load(Ordering::SeqCst),
        ),
        None => false,
    }
}

/// Sample an 8×8 grid of pixels (±14 px around the point, every
/// 4 px) as a region signature. Unreadable pixels read as black.
pub(crate) fn sample_region(cx: i32, cy: i32) -> [u32; 64] {
    let mut out = [0u32; 64];
    unsafe {
        let Some(dc) = screen_dc() else {
            return out;
        };
        let mut i = 0;
        for gy in 0..8 {
            for gx in 0..8 {
                let c = GetPixel(dc, cx - 14 + gx * 4, cy - 14 + gy * 4);
                out[i] = if c.0 == u32::MAX { 0 } else { rgb_of(c) };
                i += 1;
            }
        }
    }
    out
}

/// The region guard: the first call of a run samples the
/// baseline; later calls report whether the region around the
/// point has changed since. In Follow mode the patch anchors at
/// the cursor position of that first call — the region is a
/// fixed patch of screen even when clicks follow the cursor.
pub(crate) fn region_tripped(point: Option<(i32, i32)>) -> bool {
    if !REGION_GUARD.load(Ordering::SeqCst) {
        return false;
    }
    let (x, y) = match point {
        Some(p) => p,
        None => {
            if REGION_ANCHOR_SET.load(Ordering::SeqCst) {
                (
                    REGION_AX.load(Ordering::SeqCst),
                    REGION_AY.load(Ordering::SeqCst),
                )
            } else {
                match cursor_pos() {
                    Some(p) => {
                        REGION_AX.store(p.0, Ordering::SeqCst);
                        REGION_AY.store(p.1, Ordering::SeqCst);
                        REGION_ANCHOR_SET.store(true, Ordering::SeqCst);
                        p
                    }
                    None => return false,
                }
            }
        }
    };
    let now = sample_region(x, y);
    let mut base = region_base()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    match *base {
        None => {
            *base = Some(now);
            false
        }
        Some(b) => region_changed(&b, &now),
    }
}

/// Stop clicking because the watched region changed, and tell
/// the UI thread so it can settle the tray indicator.
pub(crate) fn stop_run(run: ActionRun, message: u32) {
    let mut engine = lock_engine();
    if same_run(run) {
        engine.clicking = false;
        post_main(message);
    }
}

pub(crate) fn key_input(vk: u32, up: bool) -> INPUT {
    let mut flags = KEYBD_EVENT_FLAGS::default();
    if is_extended_key(vk) {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    if up {
        flags |= KEYEVENTF_KEYUP;
    }
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(vk as u16),
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

/// One Key cycle: press and release the repeat key, honouring the
/// button-down duration as the key-down duration.
pub(crate) fn key_once(run: ActionRun) {
    let vk = REPEAT_VK.load(Ordering::SeqCst);
    let press = PRESS_MS.load(Ordering::SeqCst);
    let mut input = PressInput {
        vk,
        down: key_input(vk, false),
        up: key_input(vk, true),
        drag: None,
        target: None,
    };
    if perform_press(&mut input, run, Duration::from_millis(press as u64), false) {
        count_for(run);
    }
}

/// A cancelled drag stops moving promptly, then releases only its accepted DOWN.
pub(crate) fn drag_once(run: ActionRun) {
    let button = current_button();
    let (down, up) = button_flags(button);
    let ax = DRAG_AX.load(Ordering::SeqCst);
    let ay = DRAG_AY.load(Ordering::SeqCst);
    let bx = DRAG_BX.load(Ordering::SeqCst);
    let by = DRAG_BY.load(Ordering::SeqCst);
    let mut input = PressInput {
        vk: button_vk(button),
        down: mouse_input(0, 0, down),
        up: mouse_input(0, 0, up),
        drag: Some(((ax, ay), (bx, by))),
        target: Some((ax, ay)),
    };
    let press = Duration::from_millis(PRESS_MS.load(Ordering::SeqCst) as u64);
    if perform_press(&mut input, run, press, true) {
        count_for(run);
    }
}

/// One scheduled cycle, with the slice-3 guards applied first:
/// the region guard may stop the run, and the pixel check may
/// skip the cycle (silently — the run continues). Both apply
/// only to the point-acting actions (clicks and scroll); Key and
/// Drag cycles have no target pixel to watch.
pub(crate) fn run_cycle(run: ActionRun) {
    if !ActionWait.allowed(run) {
        return;
    }
    let action = current_action();
    let pointed = action.is_click_action() || action == ClickAction::Scroll;
    let point = if pointed { cycle_point() } else { None };
    if pointed {
        if region_tripped(point) {
            stop_run(run, WM_APP_REGION);
            return;
        }
        if !pixel_allows(point) {
            return;
        }
    }
    let accepted = perform_cycle(run, point);
    let _engine = lock_engine();
    if accepted && pointed && same_run(run) && target_mode() == TargetMode::Sequence {
        SEQ_IDX.fetch_add(1, Ordering::SeqCst);
    }
}

/// One activation cycle, dispatched on the configured action.
/// The click actions (single, double, burst of clicks spaced by
/// the burst gap) stop early if clicking was switched off, the
/// failsafe trips, or the run hits its auto-stop limit — a long
/// burst never outlives any of them. The clicker's own limit
/// check settles the stop afterwards.
pub(crate) fn perform_cycle(run: ActionRun, point: Option<(i32, i32)>) -> bool {
    match current_action() {
        ClickAction::Scroll => {
            if ActionWait.allowed(run) {
                return scroll_once(run, point);
            }
            return false;
        }
        ClickAction::Key => {
            key_once(run);
            return false;
        }
        ClickAction::Drag => {
            if DRAG_SET.load(Ordering::SeqCst) {
                drag_once(run);
            }
            return false;
        }
        _ => {}
    }
    let n = match current_action() {
        ClickAction::Single => 1,
        ClickAction::Double => 2,
        _ => BURST_CLICKS.load(Ordering::SeqCst),
    };
    let gap = Duration::from_millis(BURST_GAP_MS.load(Ordering::SeqCst) as u64);
    let mut accepted = false;
    for i in 0..n {
        if i > 0 && !action_wait(run, gap) {
            return accepted;
        }
        let btn = effective_button(
            current_button(),
            ALTERNATE.load(Ordering::SeqCst),
            RUN_COUNT.load(Ordering::Relaxed),
        );
        if !click_once(run, btn, point) {
            return accepted;
        }
        accepted = true;
        if limit_reached(0) {
            return accepted;
        }
    }
    accepted
}

/// Whether the current run has reached an auto-stop limit:
/// the click limit or the elapsed-seconds limit, whichever is
/// reached first (a limit of 0 is off).
pub(crate) fn limit_reached(elapsed_s: u64) -> bool {
    auto_stop_reached(
        RUN_COUNT.load(Ordering::Relaxed),
        LIMIT_CLICKS.load(Ordering::SeqCst),
        elapsed_s,
        LIMIT_SECONDS.load(Ordering::SeqCst),
    )
}

/// Post a message to the main window (used by the worker threads).
pub(crate) fn post_main(msg: u32) {
    let raw = MAIN_HWND.load(Ordering::SeqCst);
    if raw != 0 {
        let hwnd = HWND(raw as isize as *mut c_void);
        unsafe {
            let _ = PostMessageW(Some(hwnd), msg, WPARAM(0), LPARAM(0));
        }
    }
}

pub(crate) fn main_hwnd() -> Option<HWND> {
    let raw = MAIN_HWND.load(Ordering::SeqCst);
    if raw != 0 {
        Some(HWND(raw as isize as *mut c_void))
    } else {
        None
    }
}

/// Cancel a pending delayed start, if one is armed.
pub(crate) fn cancel_delay() {
    let was = delay_end()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .take();
    if was.is_some() {
        if let Some(hwnd) = main_hwnd() {
            unsafe {
                let _ = KillTimer(Some(hwnd), ID_DELAY_TIMER);
            }
        }
    }
}

/// Side effects shared by every path that starts a run: reset
/// the per-run counters, cancel any pending delayed start, and
/// arm the locked-target fallback point when one is needed.
pub(crate) fn on_run_started() {
    let started = Instant::now();
    let seconds = LIMIT_SECONDS.load(Ordering::SeqCst);
    *ACTION_RUN.lock().unwrap_or_else(|p| p.into_inner()) = Some(ActionRun {
        id: RUN_ID.fetch_add(1, Ordering::SeqCst) + 1,
        started,
        deadline: (seconds != 0).then(|| started + Duration::from_secs(seconds as u64)),
    });
    RUN_COUNT.store(0, Ordering::Relaxed);
    SEQ_IDX.store(0, Ordering::SeqCst);
    RUN_SET.store(false, Ordering::SeqCst);
    cancel_delay();
    // A Locked run with no persistent point falls back to the
    // position where it was started (not in Hold mode, which
    // never uses a point).
    if current_mode() != ClickMode::Hold
        && target_mode() == TargetMode::Locked
        && !LOCK_SET.load(Ordering::SeqCst)
    {
        capture_lock_point();
    }
}

/// One press of the toggle keybind (from the poll thread's
/// message, a registered hotkey, or the CLI toggle command).
pub(crate) fn handle_keybind_press(hwnd: HWND) {
    {
        let mut engine = lock_engine();
        if current_mode() == ClickMode::Momentary {
            if !engine.is_clicking_now() {
                engine.clicking = true;
                on_run_started();
            }
        } else {
            engine.press_keybind();
            if engine.is_clicking_now() {
                on_run_started();
            } else {
                RUN_SET.store(false, Ordering::SeqCst);
            }
        }
    }
    refresh_indicator(hwnd);
}

/// Stop clicking, whatever started it (stop key, CLI --stop).
pub(crate) fn engine_stop(hwnd: HWND) {
    lock_engine().clicking = false;
    RUN_SET.store(false, Ordering::SeqCst);
    refresh_indicator(hwnd);
}

/// Start clicking unconditionally (CLI --start, delayed start):
/// clears a pause as well as starting.
pub(crate) fn engine_start(hwnd: HWND) {
    {
        let mut e = lock_engine();
        e.paused = false;
        if !e.clicking {
            e.clicking = true;
            on_run_started();
        }
    }
    refresh_indicator(hwnd);
}

/// (Re)register the system hotkeys from the current bindings.
/// Mouse-button bindings cannot be hotkeys (they keep polling),
/// and a failed registration falls back to polling too — the OK
/// flags record what is actually live, and the poll thread reads
/// them every iteration.
pub(crate) fn register_hotkeys(hwnd: HWND) {
    unsafe {
        let _ = UnregisterHotKey(Some(hwnd), ID_HOTKEY_KEYBIND);
        let _ = UnregisterHotKey(Some(hwnd), ID_HOTKEY_STOP);
    }
    KB_HOTKEY_OK.store(false, Ordering::SeqCst);
    STOP_HOTKEY_OK.store(false, Ordering::SeqCst);
    if !HOTKEY_MODE.load(Ordering::SeqCst) {
        return;
    }
    let kb = KEYBIND_VK.load(Ordering::SeqCst);
    if kb >= 0x08 {
        let ok = unsafe { RegisterHotKey(Some(hwnd), ID_HOTKEY_KEYBIND, MOD_NOREPEAT, kb).is_ok() };
        KB_HOTKEY_OK.store(ok, Ordering::SeqCst);
    }
    let sv = STOP_VK.load(Ordering::SeqCst);
    if sv != 0 && sv >= 0x08 {
        let ok = unsafe { RegisterHotKey(Some(hwnd), ID_HOTKEY_STOP, MOD_NOREPEAT, sv).is_ok() };
        STOP_HOTKEY_OK.store(ok, Ordering::SeqCst);
    }
}

/// Capture the cursor as this run's fallback lock point (used
/// for a Locked run when no persistent lock point is set).
pub(crate) fn capture_lock_point() {
    if let Some((x, y)) = cursor_pos() {
        RUN_X.store(x, Ordering::SeqCst);
        RUN_Y.store(y, Ordering::SeqCst);
        RUN_SET.store(true, Ordering::SeqCst);
    }
}

/// Release the button if it is held, unconditionally.
pub(crate) fn sync_hold_state_released() {
    let held = HELD.load(Ordering::SeqCst);
    if held != 0 && release_owned(held) {
        HELD.store(0, Ordering::SeqCst);
    }
}

pub(crate) fn release_inputs_on_exit() {
    lock_engine().clicking = false;
    sync_hold_state_released();
    let owner = input_owner()
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .owner();
    if let Some(id) = owner {
        release_owned(id);
    }
}

/// Hold cleanup remains on every refresh path and retains the accepted button.
pub(crate) fn sync_hold_state() {
    let run = action_run();
    let want = run.is_some_and(|run| ActionWait.allowed(run))
        && current_mode() == ClickMode::Hold
        && current_action().is_click_action();
    let held = HELD.load(Ordering::SeqCst);
    if held != 0 && (!want || run.is_none_or(|run| run.id != held)) {
        sync_hold_state_released();
    }
    if want && HELD.load(Ordering::SeqCst) == 0 {
        if let Some(run) = run {
            let button = current_button();
            let (down, up) = button_flags(button);
            if press_owned(
                run,
                button_vk(button),
                mouse_input(0, 0, down),
                mouse_input(0, 0, up),
            ) {
                HELD.store(run.id, Ordering::SeqCst);
            }
        }
    }
}

/// A tiny xorshift PRNG for interval jitter — good enough to vary
/// a cadence; not cryptographic, and nothing here needs it to be.
pub(crate) struct XorShift(u32);

impl XorShift {
    fn next(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }
}

/// The interval for the next cycle. The base value is reshaped by
/// at most one of the ramp (interval eases toward a target over
/// the run) or the random range (each cycle picks within
/// [base, max]); jitter, when on, then varies the result by up to
/// ±10% as always.
pub(crate) fn effective_interval(rng: &mut XorShift, run_start: Option<Instant>) -> Duration {
    let base = INTERVAL_MS.load(Ordering::SeqCst);
    let ms = if RAMP_ON.load(Ordering::SeqCst) && RAMP_TO_MS.load(Ordering::SeqCst) != 0 {
        let elapsed = run_start.map(|t| t.elapsed().as_secs()).unwrap_or(0);
        ramped_interval_ms(
            base,
            RAMP_TO_MS.load(Ordering::SeqCst),
            elapsed,
            RAMP_SECONDS.load(Ordering::SeqCst) as u64,
        )
    } else if RANDOM_ON.load(Ordering::SeqCst) {
        let max = INTERVAL_MAX_MS.load(Ordering::SeqCst).max(base);
        if max > base {
            base + rng.next() % (max - base + 1)
        } else {
            base
        }
    } else {
        base
    };
    let ms = if JITTER_ON.load(Ordering::SeqCst) {
        jittered_interval_ms(ms, rng.next())
    } else {
        ms
    };
    Duration::from_millis(ms as u64)
}

/// The virtual screen's top-left corner, read once. The failsafe
/// check runs in the clicker's hot loops, and the origin only moves
/// when a monitor is added or removed — in that rare mid-run case
/// the corner follows the layout as it was when first read, until
/// TrayClick restarts. (The check failing safe — stopping — is the
/// worst outcome of a stale origin.)
pub(crate) fn failsafe_origin() -> (i32, i32) {
    static ORIGIN: OnceLock<(i32, i32)> = OnceLock::new();
    *ORIGIN.get_or_init(|| unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
        )
    })
}

/// True when the cursor is in the top-left corner failsafe zone.
pub(crate) fn cursor_in_failsafe() -> bool {
    unsafe {
        let mut pt = POINT::default();
        if GetCursorPos(&mut pt).is_ok() {
            let (vx, vy) = failsafe_origin();
            return in_failsafe_corner(pt.x, pt.y, vx, vy);
        }
        false
    }
}

/// Scheduling uses the same bounded cancellation checks as action waits.
pub(crate) fn wait_until(run: ActionRun, deadline: Instant) {
    wait_for_action(&mut ActionWait, run, deadline);
}

/// The foreground window's process image name (basename) and
/// whether the window covers its whole monitor. `(None, false)`
/// when there is no ordinary foreground window — the desktop
/// shell or one of TrayClick's own windows; a process whose name
/// cannot be read also reports `None`.
/// A process's image name (basename, e.g. `game.exe`), or
/// `None` when it cannot be read (protected processes).
pub(crate) fn process_exe_name(pid: u32) -> Option<String> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 260];
        let mut len = buf.len() as u32;
        let r = QueryFullProcessImageNameW(
            h,
            PROCESS_NAME_FORMAT(0),
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(h);
        r.ok()?;
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        path.rsplit(['\\', '/']).next().map(|s| s.to_string())
    }
}

pub(crate) fn foreground_info() -> (Option<String>, bool) {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.is_invalid() || fg == GetShellWindow() {
            return (None, false);
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(fg, Some(&mut pid));
        if pid == 0 || pid == std::process::id() {
            return (None, false);
        }
        let name = process_exe_name(pid);
        let mut fullscreen = false;
        let mut rc = RECT::default();
        if GetWindowRect(fg, &mut rc).is_ok() {
            let mon = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
            let mut mi = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(mon, &mut mi).as_bool() {
                let m = mi.rcMonitor;
                fullscreen = rect_is_fullscreen(
                    (rc.left, rc.top, rc.right, rc.bottom),
                    (m.left, m.top, m.right, m.bottom),
                );
            }
        }
        (name, fullscreen)
    }
}

/// Whether the run gate should be open right now: the
/// foreground-app rule (when on and an app is picked) requires
/// that app in the foreground, and the fullscreen pause (when
/// on) closes the gate while a fullscreen window is foreground.
/// A foreground process whose name can't be read counts as "not
/// the app" — such apps can't be matched by the rule.
pub(crate) fn gate_should_be_open() -> bool {
    let fg_rule = FG_RULE.load(Ordering::SeqCst);
    let fs_pause = FS_PAUSE.load(Ordering::SeqCst);
    if !fg_rule && !fs_pause {
        return true;
    }
    let want = if fg_rule {
        fg_exe()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    } else {
        String::new()
    };
    let matching = fg_rule && !want.is_empty();
    if !matching && !fs_pause {
        return true;
    }
    let (exe, fullscreen) = foreground_info();
    if matching {
        match exe {
            Some(e) if e.eq_ignore_ascii_case(&want) => {}
            _ => return false,
        }
    }
    !(fs_pause && fullscreen)
}

pub(crate) fn clicker_thread() {
    // Clicks are scheduled on absolute deadlines (see
    // `next_click_deadline`), so the time a click itself takes does
    // not accumulate as drift the way sleep-after-click did.
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0x9E37_79B9)
        | 1;
    let mut rng = XorShift(seed);
    let mut deadline: Option<Instant> = None;
    let mut run_start: Option<Instant> = None;
    let mut observed_run = 0;
    let mut last_gate = Instant::now() - Duration::from_millis(200);
    loop {
        if HELD.load(Ordering::SeqCst) == 0 {
            let pending = input_owner()
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .cleanup_owner();
            if let Some(id) = pending {
                release_owned(id);
            }
        }
        // Sample the run gate (foreground-app rule + fullscreen
        // pause) at most every 100 ms, whatever the engine state,
        // so flips are noticed mid-run and mid-idle alike.
        if last_gate.elapsed() >= Duration::from_millis(100) {
            last_gate = Instant::now();
            let open = gate_should_be_open();
            if open != GATE_OPEN.load(Ordering::SeqCst) {
                GATE_OPEN.store(open, Ordering::SeqCst);
                post_main(WM_APP_GATE);
            }
        }
        if !lock_engine().is_clicking_now() {
            deadline = None;
            run_start = None;
            // A stopped run forgets its region baseline; the
            // next run samples a fresh one.
            *region_base()
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
            REGION_ANCHOR_SET.store(false, Ordering::SeqCst);
            std::thread::sleep(Duration::from_millis(10));
            continue;
        }
        let Some(run) = action_run() else {
            continue;
        };
        if observed_run != run.id {
            observed_run = run.id;
            deadline = None;
            run_start = Some(run.started);
        }
        if current_mode() == ClickMode::Hold && current_action().is_click_action() {
            // Nothing to schedule — the button is simply down. Just
            // keep watch for the failsafe, and for the auto-stop
            // time limit: the hold's start is tracked so an elapsed
            // limit can end the hold like any other run (the stop
            // funnels through refresh_indicator, which releases the
            // held button). The click limit cannot advance here —
            // a hold performs no clicks.
            if cursor_in_failsafe() {
                stop_run(run, WM_APP_FAILSAFE);
            }
            deadline = None;
            if run_start.is_none() {
                run_start = Some(Instant::now());
            }
            let elapsed = run_start.map(|t| t.elapsed().as_secs()).unwrap_or(0);
            if limit_reached(elapsed) {
                stop_run(run, WM_APP_LIMIT);
                run_start = None;
            }
            std::thread::sleep(Duration::from_millis(10));
            continue;
        }
        if !ActionWait.allowed(run) {
            deadline = None;
            std::thread::sleep(Duration::from_millis(5));
            continue;
        }
        match deadline {
            None => {
                if run_start.is_none() {
                    run_start = Some(Instant::now());
                }
                if GATE_OPEN.load(Ordering::SeqCst) {
                    run_cycle(run);
                }
                deadline = Some(Instant::now() + effective_interval(&mut rng, run_start));
            }
            Some(d) => {
                if Instant::now() >= d {
                    if GATE_OPEN.load(Ordering::SeqCst) {
                        run_cycle(run);
                    }
                    deadline = Some(next_click_deadline(
                        d,
                        effective_interval(&mut rng, run_start),
                        Instant::now(),
                    ));
                } else {
                    wait_until(run, d);
                }
            }
        }
        let elapsed = run_start.map(|t| t.elapsed().as_secs()).unwrap_or(0);
        if same_run(run) && limit_reached(elapsed) {
            stop_run(run, WM_APP_LIMIT);
            deadline = None;
        }
    }
}

pub(crate) fn keybind_thread() {
    let mut kb_press = KeyPressDetector::new();
    let mut kb_release = KeyReleaseDetector::new();
    let mut stop_press = KeyPressDetector::new();
    loop {
        std::thread::sleep(Duration::from_millis(8));
        if DIALOG_OPEN.load(Ordering::SeqCst) {
            continue;
        }
        if RESYNC_DETECTOR.swap(false, Ordering::SeqCst) {
            kb_press.resync();
            kb_release.resync();
            stop_press.resync();
        }
        let down_of = |vk: u32| {
            let st = unsafe { GetAsyncKeyState(vk as i32) };
            st & (0x8000u16 as i16) != 0
        };
        // The keybind. While a registered hotkey delivers it,
        // polling stands down — except in momentary mode, which
        // needs the release edge only polling can see (hotkey
        // mode therefore never engages for momentary).
        let kb_vk = KEYBIND_VK.load(Ordering::SeqCst);
        let kb_via_hotkey = HOTKEY_MODE.load(Ordering::SeqCst)
            && KB_HOTKEY_OK.load(Ordering::SeqCst)
            && current_mode() != ClickMode::Momentary;
        if !kb_via_hotkey {
            let down = down_of(kb_vk);
            if kb_press.sample(down) {
                post_main(WM_APP_TOGGLE);
            }
            if current_mode() == ClickMode::Momentary && kb_release.sample(down) {
                post_main(WM_APP_STOP);
            }
        }
        // The stop-only key (unset = 0 = skipped). A registered
        // hotkey delivers it when there is one.
        let stop_vk = STOP_VK.load(Ordering::SeqCst);
        if stop_vk != 0 {
            let stop_via_hotkey =
                HOTKEY_MODE.load(Ordering::SeqCst) && STOP_HOTKEY_OK.load(Ordering::SeqCst);
            if !stop_via_hotkey && stop_press.sample(down_of(stop_vk)) {
                post_main(WM_APP_STOP);
            }
        }
    }
}
