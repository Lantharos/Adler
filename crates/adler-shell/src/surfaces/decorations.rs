use std::time::{Duration, Instant};

use adler_scene::{Node, PointerEvent};
use adler_wayland::SurfaceId;

use crate::Error;
use crate::app::App;
use crate::surfaces::{Kind, Shown};

const DRAG_THRESHOLD: f32 = 8.0;
const DOUBLE_CLICK: Duration = Duration::from_millis(400);

pub(crate) struct Press {
    surface: SurfaceId,
    at: (f32, f32),
}

#[derive(Default)]
pub(crate) struct BarPointer {
    position: Option<(SurfaceId, f32, f32)>,
    press: Option<Press>,
    last_tap: Option<(Instant, SurfaceId, (f32, f32))>,
}

impl App {
    pub(crate) fn sync_decorations(&mut self) -> Result<(), Error> {
        let wanted: Vec<(Node, u32)> = self.scene.decorations().collect();
        let gone: Vec<SurfaceId> = self
            .surfaces
            .iter()
            .filter(|(_, shown)| shown.kind == Kind::Decoration)
            .filter(|(_, shown)| !wanted.iter().any(|&(root, _)| root == shown.root))
            .map(|(&id, _)| id)
            .collect();
        for id in gone {
            self.close_surface(id)?;
        }
        for (root, toplevel) in wanted {
            if self.surfaces.values().any(|shown| shown.root == root) {
                continue;
            }
            if let Some(id) = self.window.open_decoration(toplevel) {
                self.renderer().add_surface(id.0, (0, 0));
                self.surfaces.insert(id, Shown::decoration(root));
            }
        }
        Ok(())
    }

    fn decorates(&self, surface: SurfaceId) -> bool {
        self.surfaces
            .get(&surface)
            .is_some_and(|shown| shown.kind == Kind::Decoration)
    }

    pub(crate) fn bar_pointer_moved(&mut self, surface: SurfaceId, x: f32, y: f32) -> bool {
        self.bar.position = Some((surface, x, y));
        let moved = self.bar.press.as_ref().is_some_and(|press| {
            press.surface == surface && (x - press.at.0).hypot(y - press.at.1) >= DRAG_THRESHOLD
        });
        if moved {
            self.bar.press = None;
            self.bar.last_tap = None;
            self.window.move_by_decoration(surface);
        }
        moved
    }

    pub(crate) fn bar_hold(&mut self) -> Option<PointerEvent> {
        let (_, x, y) = self.bar.position?;
        self.bar.press.as_mut()?.at = (x, y);
        self.bar_menu()
    }

    pub(crate) fn cancel_bar_press(&mut self) {
        self.bar.press = None;
    }

    pub(crate) fn bar_menu(&self) -> Option<PointerEvent> {
        let (surface, x, y) = self.bar.position?;
        self.window_menu(surface, x, y)
    }

    pub(crate) fn window_menu(&self, surface: SurfaceId, x: f32, y: f32) -> Option<PointerEvent> {
        self.decorates(surface)
            .then(|| PointerEvent::Menu(self.surfaces[&surface].root, [x, y]))
    }

    pub(crate) fn bar_button(&mut self, pressed: bool) {
        let Some((surface, x, y)) = self.bar.position else {
            return;
        };
        if pressed {
            self.bar.press = (self.decorates(surface) && !self.scene.pointer_on_listener())
                .then_some(Press {
                    surface,
                    at: (x, y),
                });
            return;
        }
        let Some(press) = self.bar.press.take() else {
            return;
        };
        let now = Instant::now();
        let double = self.bar.last_tap.is_some_and(|(at, tapped, place)| {
            tapped == press.surface
                && now.duration_since(at) <= DOUBLE_CLICK
                && (x - place.0).hypot(y - place.1) < DRAG_THRESHOLD
        });
        if double {
            self.bar.last_tap = None;
            self.window.toggle_maximized_by_decoration(press.surface);
        } else {
            self.bar.last_tap = Some((now, press.surface, (x, y)));
        }
    }
}
