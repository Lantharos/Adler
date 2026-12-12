use std::time::{Duration, Instant};

#[derive(Default)]
pub(crate) struct Timers {
    next: u32,
    pending: Vec<(Instant, u32)>,
}

impl Timers {
    pub(crate) fn add(&mut self, milliseconds: f64) -> u32 {
        self.next += 1;
        let delay = Duration::from_secs_f64(milliseconds.max(0.0) / 1000.0);
        self.pending.push((Instant::now() + delay, self.next));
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
