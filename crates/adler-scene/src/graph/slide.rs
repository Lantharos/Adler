use std::time::Instant;

use super::GraphView;

const SECONDS: f32 = 0.42;
/// More values than this at once are a new picture rather than the next step of the last one.
const MOST_STEPS: u32 = 3;

/// How far a graph still is from showing its newest values where they belong.
pub(crate) struct Slide {
    count: u32,
    most: f32,
    behind: f32,
    from: f32,
    start: Instant,
    pub(crate) seen: u64,
}

impl Slide {
    pub(crate) fn at(view: &GraphView, now: Instant) -> Self {
        Self {
            count: view.count,
            most: view.most,
            behind: 0.0,
            from: view.most,
            start: now,
            seen: 0,
        }
    }

    pub(crate) fn aim(&mut self, view: &GraphView, now: Instant) {
        if view.count == self.count && view.most == self.most {
            return;
        }
        let steps = view.count.wrapping_sub(self.count);
        if steps > MOST_STEPS {
            *self = Self::at(view, now);
            return;
        }
        let (behind, most) = self.state(now);
        self.behind = behind + steps as f32;
        self.from = most;
        self.count = view.count;
        self.most = view.most;
        self.start = now;
    }

    /// How many steps the lines are behind, and the value at the top.
    pub(crate) fn state(&self, now: Instant) -> (f32, f32) {
        let left = (1.0 - self.progress(now)).powi(3);
        (
            self.behind * left,
            self.most + (self.from - self.most) * left,
        )
    }

    pub(crate) fn moving(&self, now: Instant) -> bool {
        (self.behind != 0.0 || self.from != self.most) && self.progress(now) < 1.0
    }

    fn progress(&self, now: Instant) -> f32 {
        (now.saturating_duration_since(self.start).as_secs_f32() / SECONDS).min(1.0)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn view(count: u32, most: f32) -> GraphView {
        GraphView {
            lines: Vec::new(),
            points: 60,
            most,
            count,
            width: 2.0,
            slides: true,
        }
    }

    #[test]
    fn a_new_value_slides_in_from_where_the_lines_were() {
        let start = Instant::now();
        let mut slide = Slide::at(&view(5, 10.0), start);
        slide.aim(&view(6, 20.0), start);
        assert_eq!(slide.state(start), (1.0, 10.0));
        let midway = start + Duration::from_secs_f32(SECONDS / 2.0);
        let (behind, most) = slide.state(midway);
        slide.aim(&view(7, 20.0), midway);
        assert_eq!(slide.state(midway), (behind + 1.0, most));
        let end = midway + Duration::from_secs_f32(SECONDS);
        assert_eq!(slide.state(end), (0.0, 20.0));
        assert!(!slide.moving(end));
    }
}
