use std::time::{Duration, Instant};

use adler_scene::{FluidTarget, Side};
use adler_wayland::SurfaceId;

use crate::Event;
use crate::app::App;
use crate::surfaces::Kind;

const IDLE: Duration = Duration::from_millis(280);

struct MenuEdge {
    x: f32,
    top: f32,
    bottom: f32,
}

impl MenuEdge {
    fn approaching(&self, from: [f32; 2], previous_x: f32, [x, y]: [f32; 2]) -> bool {
        let distance = self.x - from[0];
        if (x - previous_x) * distance < 0.0 {
            return false;
        }
        let progress = (x - from[0]) / distance;
        if !(progress > 0.0 && progress <= 1.0) {
            return false;
        }
        let ray = |end: f32| from[1] + progress * (end - from[1]);
        (ray(self.top - 6.0) - 2.0..=ray(self.bottom + 6.0) + 2.0).contains(&y)
    }
}

pub(crate) struct PendingHover {
    parent: SurfaceId,
    point: [f32; 2],
    until: Instant,
}

impl App {
    pub(crate) fn hover_deadline(&self, wake: Option<Instant>) -> Option<Instant> {
        self.pending_hover
            .iter()
            .flatten()
            .map(|hover| hover.until)
            .chain(wake)
            .min()
    }

    pub(crate) fn aiming_at_submenu(
        &mut self,
        parent: SurfaceId,
        point: [f32; 2],
        agent: bool,
    ) -> bool {
        let pending = self.pending_hover[agent as usize].take();
        let root = self.surfaces[&parent].root;
        let Some(from) = self.scene.hover_position(root) else {
            return false;
        };
        let previous = pending.as_ref().map_or(from, |hover| hover.point);
        if point == previous && pending.is_some() {
            self.pending_hover[agent as usize] = pending;
            return true;
        }
        let toward = self.scene.popups().any(|popup| {
            if !matches!(popup.placement.side, Side::Left | Side::Right)
                || popup.placement.fluid == Some(FluidTarget::Closed)
                || self.scene.root_of(popup.anchor) != root
            {
                return false;
            }
            let Some(child) = self.surface_of(popup.root) else {
                return false;
            };
            let shown = &self.surfaces[&child];
            let Some([x, y, w, h]) = self.scene.rect(popup.anchor) else {
                return false;
            };
            let inside = |[px, py]: [f32; 2]| (x..x + w).contains(&px) && (y..y + h).contains(&py);
            if !shown.configured || !inside(from) || inside(point) {
                return false;
            }
            let [left, top] = self.window.popup_origin(child).map(|n| n as f32);
            let (width, height) = self.window.logical_size(child);
            let margin = popup.placement.margin as f32;
            let right = left + width as f32;
            let edge = if left + right > 2.0 * from[0] {
                left + margin
            } else {
                right - margin
            };
            MenuEdge {
                x: edge,
                top: top + margin,
                bottom: top + height as f32 - margin,
            }
            .approaching(from, previous[0], point)
        });
        if toward {
            self.pending_hover[agent as usize] = Some(PendingHover {
                parent,
                point,
                until: Instant::now() + IDLE,
            });
        }
        toward
    }

    pub(crate) fn settle_hover(&mut self, agent: bool, events: &mut Vec<Event>) {
        if let Some(PendingHover {
            parent,
            point: [x, y],
            ..
        }) = self.pending_hover[agent as usize].take()
            && let Some(shown) = self.surfaces.get(&parent)
            && shown.kind == Kind::Popup
        {
            events.extend(
                self.scene
                    .pointer_moved(shown.root, x, y)
                    .into_iter()
                    .map(Event::Pointer),
            );
        }
    }

    pub(crate) fn settle_idle_hovers(&mut self, events: &mut Vec<Event>) {
        for agent in [false, true] {
            if self.pending_hover[agent as usize]
                .as_ref()
                .is_some_and(|hover| hover.until <= Instant::now())
            {
                if agent {
                    self.scene.swap_pointers();
                }
                self.settle_hover(agent, events);
                if agent {
                    self.scene.swap_pointers();
                }
            }
        }
    }
}
