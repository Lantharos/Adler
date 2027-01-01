use super::Window;
use crate::input::seat::OwnCursor;
use crate::surface::pane::SurfaceId;
use crate::surface::picture::{PictureSurface, PointerPicture};

/// What a window needs to hand its keyboard and pointer to another system inside it.
impl Window {
    /// Gives the window every key as the keyboard sends it, including the desktop's own shortcuts.
    pub fn take_keys(&mut self, on: bool) {
        self.state.keyboard.set_raw(on);
        self.state.agent.keyboard.set_raw(on);
        self.inhibit_shortcuts(on);
    }

    /// Holds the pointer in place, so that only its movement is reported.
    pub fn lock_pointer(&mut self, on: bool) {
        let qh = self.queue.handle();
        let (Some(lock), Some(pointer)) = (&mut self.state.lock, &self.state.pointer) else {
            return;
        };
        if on {
            lock.lock(&self.panes[&SurfaceId::MAIN].surface, pointer, &qh);
        } else {
            lock.unlock();
        }
    }

    /// Shows a picture instead of the pointer, `size` large with its tip at `hotspot`, or nothing
    /// at all without one.
    pub fn set_own_cursor(
        &mut self,
        picture: Option<&PointerPicture<'_>>,
        size: (i32, i32),
        hotspot: (i32, i32),
    ) {
        let qh = self.queue.handle();
        let picture = picture.zip(self.shm.as_ref()).and_then(|(picture, shm)| {
            PictureSurface::new(picture, size, (0, 0), (&self.globals, shm), &qh)
        });
        self.state.own_cursor = Some(OwnCursor { picture, hotspot });
        self.state.apply_cursor();
    }

    pub fn drop_own_cursor(&mut self) {
        if self.state.own_cursor.take().is_some() {
            self.state.apply_cursor();
        }
    }
}
