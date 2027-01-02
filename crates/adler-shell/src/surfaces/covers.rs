use adler_scene::Node;
use adler_wayland::SurfaceId;

use crate::Error;
use crate::app::App;
use crate::surfaces::{Kind, Shown};

impl App {
    pub(crate) fn sync_covers(&mut self) -> Result<(), Error> {
        let wanted: Vec<(Node, u32)> = self.scene.covers().collect();
        let gone: Vec<SurfaceId> = self
            .surfaces
            .iter()
            .filter(|(_, shown)| shown.kind == Kind::Cover)
            .filter(|(_, shown)| !wanted.iter().any(|&(root, _)| root == shown.root))
            .map(|(&id, _)| id)
            .collect();
        for id in gone {
            self.close_surface(id)?;
        }
        if self.layer_hidden {
            return Ok(());
        }
        for (root, output) in wanted {
            if self.surfaces.values().any(|shown| shown.root == root) {
                continue;
            }
            if let Some(id) = self.window.open_cover(output) {
                self.renderer().add_surface(id.0, (0, 0));
                self.surfaces.insert(id, Shown::cover(root));
            }
        }
        Ok(())
    }
}
