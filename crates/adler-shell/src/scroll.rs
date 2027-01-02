use std::time::Instant;

use adler_scene::{Node, PointerEvent};
use adler_wayland::{Modifiers, Motion, SurfaceId};

use crate::{App, Event};

pub(crate) struct Glide {
    surface: SurfaceId,
    target: Node,
    remaining: [f32; 2],
    last: Instant,
}

impl Glide {
    fn take(&mut self, fraction: f32) -> Event {
        let mut step = [0.; 2];
        for (part, left) in step.iter_mut().zip(&mut self.remaining) {
            *part = if left.abs() < 2.0 {
                *left
            } else {
                *left * fraction
            };
            *left -= *part;
        }
        Event::Pointer(PointerEvent::Scroll(self.target, step, true))
    }
}

impl App {
    pub(crate) fn scroll_input(
        &mut self,
        delta: [f32; 2],
        wheel: bool,
        agent: bool,
        events: &mut Vec<Event>,
    ) {
        self.hover_stale |= !agent;
        let previous = self.glides[agent as usize].take();
        let Modifiers {
            shift, ctrl, logo, ..
        } = self.modifiers;
        let zooming = ctrl || logo;
        let delta = match delta {
            [0., down] if wheel && shift && self.scene.scrolls_sideways() => [down, 0.],
            _ => delta,
        };
        let event = self.scene.pointer_scroll(delta, wheel);
        if wheel
            && !zooming
            && self.window.motion() == Motion::Full
            && let Some(PointerEvent::Scroll(target, ..)) = event
            && self.scene.smooth_scroll(target)
            && let Some(surface) = self.surface_of(self.scene.root_of(target))
        {
            let mut glide = previous.filter(|g| g.target == target).unwrap_or(Glide {
                surface,
                target,
                remaining: [0.; 2],
                last: Instant::now(),
            });
            let mut step = delta;
            for (left, input) in glide.remaining.iter_mut().zip(&mut step) {
                if *left * *input < 0. {
                    *left = 0.;
                }
                let impulse = *input * 0.14;
                *left += *input - impulse;
                *input = impulse;
            }
            events.push(Event::Pointer(PointerEvent::Scroll(target, step, true)));
            self.glides[agent as usize] = Some(glide);
        } else {
            match event {
                Some(event) => events.extend(self.screen_pointer(event).map(Event::Pointer)),
                None => events.push(Event::Scroll(delta)),
            }
        }
    }

    pub(crate) fn advance_scroll(&mut self, surface: SurfaceId, events: &mut Vec<Event>) {
        for (index, active) in self.glides.iter_mut().enumerate() {
            let Some(glide) = active else { continue };
            if glide.surface != surface {
                continue;
            }
            if !self.scene.smooth_scroll(glide.target) || self.window.motion() != Motion::Full {
                *active = None;
                continue;
            }
            let now = Instant::now();
            let elapsed = (now - glide.last).as_secs_f32();
            glide.last = now;
            events.push(glide.take(1. - (-elapsed / 0.035).exp()));
            self.hover_stale |= index == 0;
            if glide.remaining == [0.; 2] {
                *active = None;
            }
        }
    }

    pub(crate) fn stop_idle_scrolls(&mut self) {
        for active in &mut self.glides {
            if let Some(glide) = active
                && !self
                    .surfaces
                    .get(&glide.surface)
                    .is_some_and(|s| s.frame_pending || s.needs_redraw)
            {
                *active = None;
            }
        }
    }
}
