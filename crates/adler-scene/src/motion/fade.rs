use std::time::Instant;

use crate::Color;

const SECONDS: f32 = 0.083;

pub(crate) struct Fade {
    from: Color,
    to: Color,
    start: Instant,
    pub(crate) seen: u64,
}

impl Fade {
    pub(crate) fn at(color: Color, now: Instant) -> Self {
        Self {
            from: color,
            to: color,
            start: now,
            seen: 0,
        }
    }

    pub(crate) fn aim(&mut self, to: Color, now: Instant) {
        if to != self.to {
            self.from = self.value(now);
            self.to = to;
            self.start = now;
        }
    }

    pub(crate) fn value(&self, now: Instant) -> Color {
        let progress = self.progress(now);
        if progress >= 1.0 {
            return self.to;
        }
        let eased = 1.0 - (1.0 - progress) * (1.0 - progress);
        mix(self.from, self.to, eased)
    }

    pub(crate) fn moving(&self, now: Instant) -> bool {
        self.from != self.to && self.progress(now) < 1.0
    }

    fn progress(&self, now: Instant) -> f32 {
        now.saturating_duration_since(self.start).as_secs_f32() / SECONDS
    }
}

fn mix(from: Color, to: Color, amount: f32) -> Color {
    let [fr, fg, fb, fa] = from.premultiplied();
    let [tr, tg, tb, ta] = to.premultiplied();
    let lerp = |a: f32, b: f32| a + (b - a) * amount;
    let alpha = lerp(fa, ta);
    if alpha <= 0.0 {
        return Color::TRANSPARENT;
    }
    Color {
        r: lerp(fr, tr) / alpha,
        g: lerp(fg, tg) / alpha,
        b: lerp(fb, tb) / alpha,
        a: alpha,
    }
}
