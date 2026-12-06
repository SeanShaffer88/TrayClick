use std::time::{Duration, Instant};

/// Identity and monotonic lifetime of one activation, retained through cleanup.
#[derive(Clone, Copy, Debug)]
pub struct ActionRun {
    pub id: u64,
    pub started: Instant,
    pub deadline: Option<Instant>,
}

impl ActionRun {
    pub fn expired(self, now: Instant) -> bool {
        self.deadline.is_some_and(|end| now >= end)
    }
}

/// Clock and cancellation seam; tests never need OS input or real sleeps.
pub trait ActionClock {
    fn now(&self) -> Instant;
    fn allowed(&mut self, run: ActionRun) -> bool;
    fn pause(&mut self, duration: Duration);
}

pub fn wait_for_action(clock: &mut impl ActionClock, run: ActionRun, until: Instant) -> bool {
    loop {
        if !clock.allowed(run) {
            return false;
        }
        let now = clock.now();
        if run.expired(now) {
            return false;
        }
        if now >= until {
            return true;
        }
        let end = run.deadline.map_or(until, |end| end.min(until));
        clock.pause((end - now).min(Duration::from_millis(5)));
    }
}

/// Adapter for one click, keystroke, or drag. Releases bypass cancellation checks.
pub trait ActionInput: ActionClock {
    fn press(&mut self, run: ActionRun) -> bool;
    fn release(&mut self, run: ActionRun);
    fn drag_step(&mut self, run: ActionRun, step: u32);
}

pub fn perform_press(
    input: &mut impl ActionInput,
    run: ActionRun,
    duration: Duration,
    drag: bool,
) -> bool {
    if !input.allowed(run) || run.expired(input.now()) || !input.press(run) {
        return false;
    }
    if drag {
        for step in 1..=8 {
            if !input.allowed(run) || run.expired(input.now()) {
                break;
            }
            input.drag_step(run, step);
            let until = input.now() + Duration::from_millis(6);
            if !wait_for_action(input, run, until) {
                break;
            }
        }
    }
    let until = input.now() + duration;
    wait_for_action(input, run, until);
    input.release(run);
    true
}

/// Captured events for one targeted press submission.
#[derive(Clone, Copy)]
pub struct PressBatch<T> {
    pub target: Option<T>,
    pub down: T,
    pub up: T,
    pub back: Option<T>,
    pub complete: bool,
    pub restore_after: bool,
}

/// Only an accepted DOWN creates release responsibility. Failed releases retain it.
#[derive(Debug)]
pub struct InputOwner<T> {
    pending: Option<(u64, T)>,
    restore: Option<(u64, T)>,
    releasing: bool,
}

impl<T: Copy> Default for InputOwner<T> {
    fn default() -> Self {
        Self {
            pending: None,
            restore: None,
            releasing: false,
        }
    }
}

impl<T: Copy> InputOwner<T> {
    pub fn owner(&self) -> Option<u64> {
        self.pending.or(self.restore).map(|(run, _)| run)
    }

    pub fn cleanup_owner(&self) -> Option<u64> {
        self.releasing.then(|| self.owner()).flatten()
    }

    pub fn press(
        &mut self,
        run: u64,
        down: T,
        up: T,
        foreign_down: bool,
        mut send: impl FnMut(T) -> bool,
    ) -> bool {
        if foreign_down || self.owner().is_some() || !send(down) {
            return false;
        }
        self.pending = Some((run, up));
        true
    }

    /// Submit a checked action as one batch and retain any unmatched accepted DOWN.
    pub fn press_batch(
        &mut self,
        run: u64,
        batch: PressBatch<T>,
        eligibility: (bool, bool),
        mut send: impl FnMut(&[T]) -> usize,
    ) -> usize {
        if !eligibility.0 || eligibility.1 || self.owner().is_some() {
            return 0;
        }
        let PressBatch {
            target,
            down,
            up,
            back,
            complete,
            restore_after,
        } = batch;
        let mut events = Vec::with_capacity(4);
        if let Some(target) = target {
            events.push(target);
        }
        let down_index = events.len();
        events.push(down);
        let up_index = complete.then_some(events.len());
        if complete {
            events.push(up);
            if let Some(back) = back {
                events.push(back);
            }
        }
        let accepted = send(&events);
        if accepted > 0
            && (restore_after && !complete
                || accepted <= down_index
                || up_index.is_some() && accepted < events.len())
        {
            self.restore = back.map(|back| (run, back));
        }
        if accepted > down_index && up_index.is_none_or(|i| accepted <= i) {
            self.pending = Some((run, up));
        }
        accepted
    }

    pub fn press_sampled(
        &mut self,
        run: u64,
        batch: PressBatch<T>,
        allowed: bool,
        selected: u32,
        mut held: impl FnMut(u32) -> bool,
        send: impl FnMut(&[T]) -> usize,
    ) -> usize {
        let foreign = !mouse_clear(None, &mut held) || held(selected);
        self.press_batch(run, batch, (allowed, foreign), send)
    }

    pub fn move_sampled(
        &mut self,
        owned: Option<(u64, u32)>,
        event: T,
        mut held: impl FnMut(u32) -> bool,
        mut send: impl FnMut(T) -> bool,
    ) -> bool {
        let own_button = match owned {
            Some((run, vk))
                if self.pending.is_some_and(|(id, _)| id == run) && self.restore.is_none() =>
            {
                Some(vk)
            }
            Some(_) => return false,
            None if self.owner().is_none() => None,
            None => return false,
        };
        mouse_clear(own_button, &mut held) && send(event)
    }

    pub fn scroll_sampled(
        &mut self,
        run: u64,
        target: Option<T>,
        wheel: T,
        back: Option<T>,
        held: impl FnMut(u32) -> bool,
        mut send: impl FnMut(&[T]) -> usize,
    ) -> bool {
        if self.owner().is_some() || !mouse_clear(None, held) {
            return false;
        }
        let mut events = Vec::with_capacity(3);
        events.extend(target);
        let wheel_index = events.len();
        events.push(wheel);
        events.extend(back);
        let accepted = send(&events);
        if target.is_some() && accepted > 0 && accepted < events.len() {
            self.restore = back.map(|event| (run, event));
        }
        accepted > wheel_index
    }

    pub fn release(&mut self, run: u64, send: impl FnMut(T) -> bool) -> bool {
        self.release_sampled(run, |_| false, send)
    }

    pub fn release_sampled(
        &mut self,
        run: u64,
        held: impl FnMut(u32) -> bool,
        mut send: impl FnMut(T) -> bool,
    ) -> bool {
        if self.owner().is_some_and(|id| id != run) {
            return false;
        }
        self.releasing = self.owner().is_some();
        if let Some((owner, up)) = self.pending {
            if owner != run || !send(up) {
                return false;
            }
            self.pending = None;
        }
        if let Some((owner, back)) = self.restore {
            if owner != run || !mouse_clear(None, held) || !send(back) {
                return false;
            }
            self.restore = None;
        }
        self.releasing = false;
        true
    }
}

/// Shared production sampling seam for every cursor movement submission.
pub fn mouse_clear(owned: Option<u32>, mut held: impl FnMut(u32) -> bool) -> bool {
    [1, 2, 4, 5, 6]
        .into_iter()
        .all(|vk| Some(vk) == owned || !held(vk))
}
