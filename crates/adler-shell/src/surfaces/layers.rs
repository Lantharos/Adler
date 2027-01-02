use adler_scene::{LayerKeyboard, LayerPlacement, Level};
use adler_wayland::{Edges, KeyboardMode, Layer, Placement, SurfaceId};

use crate::Error;
use crate::app::App;
use crate::surfaces::{Kind, Shown};

const STRETCHED: i32 = 1 << 20;

impl App {
    pub(crate) fn sync_layers(&mut self) -> Result<(), Error> {
        let wanted = self.scene.layers();
        let gone: Vec<SurfaceId> = self
            .surfaces
            .iter()
            .filter(|(_, shown)| shown.kind == Kind::Layer)
            .filter(|(_, shown)| {
                !wanted.iter().any(|&(root, placement)| {
                    root == shown.root
                        && shown
                            .layer
                            .is_some_and(|open| same_surface(open, placement))
                })
            })
            .map(|(&id, _)| id)
            .collect();
        for id in gone {
            self.close_surface(id)?;
        }
        for (root, placement) in wanted {
            match self.surfaces.iter().find(|(_, shown)| shown.root == root) {
                Some((&id, _)) => {
                    self.window.move_layer(
                        id,
                        wayland_placement(placement),
                        input(placement),
                        keyboard(placement.keyboard),
                    );
                    self.surfaces.get_mut(&id).expect("found above").layer = Some(placement);
                }
                None => {
                    let anchor = Edges {
                        top: placement.anchor[0],
                        right: placement.anchor[1],
                        bottom: placement.anchor[2],
                        left: placement.anchor[3],
                    };
                    let level = match placement.level {
                        Level::Background => Layer::Background,
                        Level::Bottom => Layer::Bottom,
                        Level::Top => Layer::Top,
                        Level::Overlay => Layer::Overlay,
                    };
                    if let Some(id) = self.window.open_layer(
                        placement.output,
                        level,
                        anchor,
                        wayland_placement(placement),
                        input(placement),
                        keyboard(placement.keyboard),
                    ) {
                        if placement.board_note != 0 {
                            self.window.place_note(id, placement.board_note);
                        }
                        if placement.over_lock {
                            self.window.show_over_lock(id);
                        }
                        self.renderer().add_surface(id.0, (0, 0));
                        self.surfaces.insert(id, Shown::layer(root, placement));
                    }
                }
            }
        }
        Ok(())
    }
}

fn same_surface(open: LayerPlacement, wanted: LayerPlacement) -> bool {
    open.output == wanted.output
        && open.level == wanted.level
        && open.anchor == wanted.anchor
        && open.over_lock == wanted.over_lock
        && open.board_note == wanted.board_note
}

fn input(placement: LayerPlacement) -> Option<[i32; 4]> {
    let [top, right, bottom, left] = placement.passive;
    if !placement.input {
        return Some([0; 4]);
    }
    if placement.passive == [0; 4] {
        return None;
    }
    let left_over = |length: u32, passive: i32| match length {
        0 => STRETCHED,
        length => length as i32 - passive,
    };
    Some([
        left,
        top,
        left_over(placement.size.0, left + right),
        left_over(placement.size.1, top + bottom),
    ])
}

fn wayland_placement(placement: LayerPlacement) -> Placement {
    Placement {
        size: placement.size,
        exclusive_zone: placement.exclusive_zone,
        margin: placement.margin,
    }
}

fn keyboard(keyboard: LayerKeyboard) -> KeyboardMode {
    match keyboard {
        LayerKeyboard::None => KeyboardMode::None,
        LayerKeyboard::OnDemand => KeyboardMode::OnDemand,
        LayerKeyboard::Exclusive => KeyboardMode::Exclusive,
    }
}
