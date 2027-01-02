use adler_scene::Node;
use adler_wayland::SurfaceId;

use crate::Error;
use crate::app::App;
use crate::surfaces::Shown;

impl App {
    pub(crate) fn replace_lost(&mut self, lost: &[SurfaceId]) -> Result<(), Error> {
        for &id in lost.iter().filter(|&&id| id != SurfaceId::MAIN) {
            if let Some(shown) = self.surfaces.get(&id) {
                self.close_popups_over(shown.root)?;
                self.close_surface(id)?;
            }
        }
        if self.window.main_lost() {
            self.reopen_main()?;
        }
        Ok(())
    }

    fn reopen_main(&mut self) -> Result<(), Error> {
        let root = self.surfaces[&SurfaceId::MAIN].root;
        self.close_popups_over(root)?;
        self.close_misplaced_covers()?;
        self.renderer().remove_surface(SurfaceId::MAIN.0, false)?;
        self.release_buffers();
        self.window.reopen_main(!self.layer_hidden);
        self.renderer().add_surface(SurfaceId::MAIN.0, (0, 0));
        self.surfaces.insert(SurfaceId::MAIN, Shown::main(root));
        self.placed
            .retain(|_, (surface, _)| *surface != SurfaceId::MAIN);
        Ok(())
    }

    fn close_misplaced_covers(&mut self) -> Result<(), Error> {
        let main = self.window.main_output();
        let outputs = self.window.outputs();
        let misplaced: Vec<SurfaceId> = self
            .scene
            .covers()
            .filter(|&(_, output)| {
                Some(output) == main || !outputs.iter().any(|known| known.id == output)
            })
            .filter_map(|(root, _)| self.surface_of(root))
            .collect();
        for id in misplaced {
            self.close_surface(id)?;
        }
        Ok(())
    }

    pub(crate) fn close_popups_over(&mut self, parent: Node) -> Result<(), Error> {
        let popups: Vec<Node> = self
            .scene
            .popups()
            .filter(|popup| self.scene.root_of(popup.anchor) == parent)
            .map(|popup| popup.root)
            .collect();
        for root in popups {
            self.close_popups_over(root)?;
            if let Some(id) = self.surface_of(root) {
                self.close_surface(id)?;
            }
        }
        Ok(())
    }
}
