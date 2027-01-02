use std::os::fd::BorrowedFd;
use std::time::Instant;

use smallvec::SmallVec;

use crate::input::InputEvent;
use crate::input::pointing::swipes::SwipeEvent;
use crate::shortcuts::{LockKeys, ShortcutEvent};
use crate::surface::pane::SurfaceId;

#[derive(Debug, Default)]
pub struct Changes {
    pub resized: Vec<SurfaceId>,
    pub frames: Vec<SurfaceId>,
    pub sheet_colors: Vec<(SurfaceId, [u32; 3])>,
    pub close: bool,
    /// Whether the window went out of sight, or came back.
    pub suspended: Option<bool>,
    /// Whether portals call the window something else from now on.
    pub exported: bool,
    pub lost: Vec<SurfaceId>,
    pub blurred: Option<SurfaceId>,
    pub focus: bool,
    pub blurs: bool,
    pub materials: Vec<SurfaceId>,
    pub toplevels: bool,
    pub input: Vec<InputEvent>,
    pub inspections: Vec<std::os::fd::OwnedFd>,
    pub agent_input: Vec<InputEvent>,
    pub ready: SmallVec<[usize; 4]>,
    pub due: bool,
    pub screen: bool,
    pub outputs: bool,
    pub shortcuts: Vec<ShortcutEvent>,
    pub lock_keys: Option<LockKeys>,
    pub idle: Vec<(u32, bool)>,
    pub overlaps: Vec<(u32, Vec<[i32; 4]>)>,
    pub input_sources: bool,
    pub input_mode: bool,
    pub displays: bool,
    pub workspaces: bool,
    pub board_note: Option<(u32, i32, i32)>,
    pub pointed: Option<(u32, u32)>,
    pub swipes: Vec<SwipeEvent>,
    pub motion: bool,
}

#[derive(Default)]
pub struct Wake<'a> {
    pub deadline: Option<Instant>,
    pub fds: SmallVec<[BorrowedFd<'a>; 32]>,
}

impl Changes {
    pub(crate) fn resize(&mut self, id: SurfaceId) {
        if !self.resized.contains(&id) {
            self.resized.push(id);
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.resized.is_empty()
            && self.frames.is_empty()
            && self.sheet_colors.is_empty()
            && !self.close
            && self.suspended.is_none()
            && !self.exported
            && self.lost.is_empty()
            && self.blurred.is_none()
            && !self.focus
            && !self.blurs
            && self.materials.is_empty()
            && !self.toplevels
            && self.input.is_empty()
            && self.agent_input.is_empty()
            && self.inspections.is_empty()
            && self.shortcuts.is_empty()
            && self.lock_keys.is_none()
            && self.idle.is_empty()
            && self.overlaps.is_empty()
            && !self.input_sources
            && !self.input_mode
            && !self.displays
            && !self.workspaces
            && self.board_note.is_none()
            && self.pointed.is_none()
            && self.swipes.is_empty()
            && !self.motion
            && !self.screen
            && !self.outputs
    }
}
