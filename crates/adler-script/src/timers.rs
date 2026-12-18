use std::time::{Duration, Instant};

const MAX_DELAY_MS: f64 = 365.0 * 24.0 * 60.0 * 60.0 * 1000.0;

#[derive(Default)]
pub(crate) struct Timers {
    next: u32,
    pending: Vec<(Instant, u32)>,
}

impl Timers {
    pub(crate) fn add(&mut self, milliseconds: f64) -> u32 {
        self.next = self.next.wrapping_add(1).max(1);
        let clamped = if milliseconds.is_finite() {
            milliseconds.clamp(0.0, MAX_DELAY_MS)
        } else {
            0.0
        };
        let delay = Duration::try_from_secs_f64(clamped / 1000.0).unwrap_or(Duration::ZERO);
        if let Some(at) = Instant::now().checked_add(delay) {
            self.pending.push((at, self.next));
        }
        self.next
    }

    pub(crate) fn cancel(&mut self, id: u32) {
        self.pending.retain(|&(_, pending)| pending != id);
    }

    pub(crate) fn next_deadline(&self) -> Option<Instant> {
        self.pending.iter().map(|&(at, _)| at).min()
    }

    pub(crate) fn take_due(&mut self, now: Instant) -> Vec<u32> {
        let mut due: Vec<(Instant, u32)> = Vec::new();
        self.pending.retain(|&(at, id)| {
            let ready = at <= now;
            if ready {
                due.push((at, id));
            }
            !ready
        });
        due.sort_unstable();
        due.into_iter().map(|(_, id)| id).collect()
    }
}
