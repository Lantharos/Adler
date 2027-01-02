use adler_scene::Node;
use adler_wayland::SurfaceId;

use crate::Error;
use crate::app::App;
use crate::surfaces::{Kind, Shown};

impl App {
    pub(crate) fn sync_sheets(&mut self) -> Result<(), Error> {
        let wanted: Vec<(Node, (u32, u32))> = self.scene.sheets().collect();
        let gone: Vec<SurfaceId> = self
            .surfaces
            .iter()
            .filter(|(_, shown)| shown.kind == Kind::Sheet)
            .filter(|(_, shown)| !wanted.iter().any(|&(root, _)| root == shown.root))
            .map(|(&id, _)| id)
            .collect();
        for id in gone {
            self.close_surface(id)?;
        }
        for (root, (toplevel, top)) in wanted {
            if let Some((&id, _)) = self.surfaces.iter().find(|(_, shown)| shown.root == root) {
                self.window.move_sheet(id, top);
                continue;
            }
            if let Some(id) = self.window.open_sheet(toplevel, top) {
                self.renderer().add_surface(id.0, (0, 0));
                self.surfaces.insert(id, Shown::sheet(root));
            }
        }
        Ok(())
    }
}
