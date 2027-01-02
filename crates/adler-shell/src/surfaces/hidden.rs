use adler_render::Renderer;
use adler_wayland::SurfaceId;

use crate::app::{ATLAS_SIZE, App};
use crate::surfaces::Shown;
use crate::{Error, Event};

impl App {
    /// Takes the window off the screen and lets go of everything it was drawn with.
    pub(crate) fn hide(&mut self) -> Result<Option<Event>, Error> {
        if self.renderer.is_none() || !self.window.can_hide() {
            return Ok(None);
        }
        let root = self.surfaces[&SurfaceId::MAIN].root;
        self.close_popups_over(root)?;
        self.let_go();
        self.window.hide_window();
        self.renderer = None;
        self.atlas.clear();
        let screens = self
            .surfaces
            .insert(SurfaceId::MAIN, Shown::main(root))
            .map(|shown| shown.screens);
        self.screens_presented(screens.unwrap_or_default());
        self.screens.away = true;
        Ok(Some(Event::WindowShown(false)))
    }

    /// Opens the window again after [`hide`](Self::hide).
    pub(crate) fn reveal(&mut self) -> Result<Option<Event>, Error> {
        if self.renderer.is_some() {
            return Ok(None);
        }
        let (device, formats) = (self.window.main_device(), self.window.preferred_formats());
        let mut renderer = Renderer::new(device, formats, ATLAS_SIZE)?;
        renderer.add_surface(SurfaceId::MAIN.0, (0, 0));
        self.renderer = Some(renderer);
        self.window.show_window();
        self.screens.away = false;
        Ok(Some(Event::WindowShown(true)))
    }
}
