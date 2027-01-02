use crate::Error;
use crate::input::text::TextField;
use crate::input::transfer::drop::Drops;
use crate::input::{CursorShape, DropKind};
use crate::shortcuts::ShortcutOptions;
use crate::state::{SCALE_DENOMINATOR, State};
use crate::surface::glass::{GlassArea, GlassDrop, GlassLens, GlassMaterial};
use crate::surface::pane::{Frame, Globals, Pane, SurfaceId};
use crate::surface::present::{Buffers, Dmabuf};
use crate::surface::previews::{PreviewArea, PreviewSources};
use crate::surface::ready::announce_locked;
use crate::surface::role::{Role, RoleObjects};
use crate::toplevels::{Toplevel, Toplevels};
use kestrel_protocols::lock::client::kestrel_lock_manager_v1::KestrelLockManagerV1;
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use smallvec::SmallVec;
use std::collections::HashMap;
use std::os::fd::OwnedFd;
use std::time::Instant;
use wayland_client::backend::WaylandError;
use wayland_client::globals::GlobalList;
use wayland_client::protocol::wl_shm;
use wayland_client::{Connection, EventQueue};
use wayland_protocols::xdg::activation::v1::client::xdg_activation_v1::XdgActivationV1;

mod activation;
mod attached;
mod changes;
mod desktop;
mod give;
mod layers;
mod lock;
mod main_surface;
mod open;
mod screen;
mod workspaces;

pub use changes::{Changes, Wake};

pub struct WindowOptions {
    pub role: Role,
    pub width: u32,
    pub height: u32,
    pub list_toplevels: bool,
    pub reopen_lost: bool,
}

pub struct Window {
    connection: Connection,
    queue: EventQueue<State>,
    state: State,
    globals: Globals,
    /// Everything the compositor offers.
    available: GlobalList,
    opening_size: (u32, u32),
    buffers: Buffers,
    panes: HashMap<SurfaceId, Pane>,
    next_id: u32,
    main_device: u64,
    preferred_formats: Vec<(u32, u64)>,
    role: RoleObjects,
    activation: Option<XdgActivationV1>,
    reveal: Option<KestrelLockManagerV1>,
    shm: Option<wl_shm::WlShm>,
}

impl Window {
    pub fn main_device(&self) -> u64 {
        self.main_device
    }

    pub fn preferred_formats(&self) -> &[(u32, u64)] {
        &self.preferred_formats
    }

    pub fn popup_origin(&self, id: SurfaceId) -> [i32; 2] {
        self.state.panes[&id].popup_origin
    }

    pub fn logical_size(&self, id: SurfaceId) -> (u32, u32) {
        self.state.panes[&id].size
    }

    pub fn scale(&self, id: SurfaceId) -> f32 {
        self.state.panes[&id].scale as f32 / SCALE_DENOMINATOR as f32
    }

    pub fn physical_size(&self, id: SurfaceId) -> (u32, u32) {
        self.physical_of(id, self.state.panes[&id].size)
    }

    pub fn physical_of(&self, id: SurfaceId, (width, height): (u32, u32)) -> (u32, u32) {
        let scale = self.state.panes[&id].scale;
        let scaled =
            |length: u32| ((length * scale + SCALE_DENOMINATOR / 2) / SCALE_DENOMINATOR).max(1);
        (scaled(width), scaled(height))
    }

    pub fn close_surface(&mut self, id: SurfaceId) {
        if let Some(pane) = self.panes.remove(&id) {
            self.state.surface_ids.remove(&pane.object());
            self.state.panes.remove(&id);
            self.state.glass_materials.remove(&id);
            if self.state.pointer_surface == id {
                self.state.pointer_surface = SurfaceId::MAIN;
            }
            if self.state.mouse_surface == id {
                self.state.mouse_surface = SurfaceId::MAIN;
            }
            if self.state.keyboard_surface == Some(id) {
                self.state.keyboard_surface = None;
            }
            pane.destroy();
        }
    }

    pub fn wait(&mut self, wake: Wake<'_>) -> Result<Changes, Error> {
        self.queue.dispatch_pending(&mut self.state)?;
        let mut ready = SmallVec::new();
        let mut due = false;
        while self.state.changes.is_empty()
            && self.state.input.is_empty()
            && ready.is_empty()
            && !due
        {
            let mut want_write = false;
            match self.connection.flush() {
                Ok(()) => {}
                Err(WaylandError::Io(error)) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    want_write = true;
                }
                Err(error) => return Err(error.into()),
            }
            if let Some(guard) = self.queue.prepare_read() {
                let wake_at = [
                    self.state.keyboard.next_repeat(),
                    self.state.agent.keyboard.next_repeat(),
                    self.state.touch.next_hold(),
                    wake.deadline,
                ]
                .into_iter()
                .flatten()
                .min();
                let timeout = wake_at.map(|at| {
                    let left = at.saturating_duration_since(Instant::now());
                    Timespec {
                        tv_sec: left.as_secs() as i64,
                        tv_nsec: i64::from(left.subsec_nanos()),
                    }
                });
                let connection = guard.connection_fd();
                let dropped = self.state.drops.as_ref().and_then(Drops::pipe);
                let other = self.state.agent.drops.as_ref().and_then(Drops::pipe);
                let conn_flags = if want_write {
                    PollFlags::IN | PollFlags::OUT
                } else {
                    PollFlags::IN
                };
                let mut fds = SmallVec::<[PollFd; 36]>::new();
                fds.push(PollFd::new(&connection, conn_flags));
                if let Some(dropped) = &dropped {
                    fds.push(PollFd::new(dropped, PollFlags::IN));
                }
                if let Some(fd) = &other {
                    fds.push(PollFd::new(fd, PollFlags::IN));
                }
                for fd in &wake.fds {
                    fds.push(PollFd::new(fd, PollFlags::IN));
                }
                match poll(&mut fds, timeout.as_ref()) {
                    Ok(_) => {}
                    Err(rustix::io::Errno::INTR) => continue,
                    Err(error) => return Err(error.into()),
                }
                let first_wake = 1 + usize::from(dropped.is_some()) + usize::from(other.is_some());
                let other_receiving = other.is_some() && !fds[first_wake - 1].revents().is_empty();
                let receiving = dropped.is_some() && !fds[1].revents().is_empty();
                ready.extend(
                    fds[first_wake..]
                        .iter()
                        .enumerate()
                        .filter(|(_, fd)| !fd.revents().is_empty())
                        .map(|(index, _)| index),
                );
                let events = fds[0].revents();
                drop(fds);
                if events.intersects(PollFlags::IN | PollFlags::HUP | PollFlags::ERR) {
                    match guard.read() {
                        Ok(_) => {}
                        Err(WaylandError::Io(error))
                            if error.kind() == std::io::ErrorKind::WouldBlock => {}
                        Err(error) => return Err(error.into()),
                    }
                }
                if other_receiving && let Some(drops) = self.state.agent.drops.as_mut() {
                    let given = self.state.agent.given.is_some();
                    drops.read(given, &mut self.state.changes.agent_input);
                }
                if receiving && let Some(drops) = self.state.drops.as_mut() {
                    drops.read(self.state.given.is_some(), &mut self.state.input);
                }
            }
            self.queue.dispatch_pending(&mut self.state)?;
            let now = Instant::now();
            self.state.keyboard.fire_repeats(now, &mut self.state.input);
            self.state
                .agent
                .keyboard
                .fire_repeats(now, &mut self.state.changes.agent_input);
            self.state.touch.fire_hold(now, &mut self.state.input);
            due = wake.deadline.is_some_and(|deadline| deadline <= now);
        }
        let mut changes = std::mem::take(&mut self.state.changes);
        changes.input = std::mem::take(&mut self.state.input);
        changes.ready = ready;
        changes.due = due;
        Ok(changes)
    }

    /// Says what of what is dragged would be taken where it is now.
    pub fn accept_drop(&mut self, accepted: Option<DropKind>, agent: bool) {
        let drops = if agent {
            &mut self.state.agent.drops
        } else {
            &mut self.state.drops
        };
        if let Some(drops) = drops.as_mut() {
            drops.accept(accepted);
        }
    }

    pub fn set_cursor(&mut self, cursor: CursorShape) {
        if self.state.cursor != cursor {
            self.state.cursor = cursor;
            self.state.apply_cursor();
        }
    }

    /// Tells input methods about the field that has the keyboard, if any.
    pub fn set_text_field(&mut self, field: Option<TextField>) {
        if let Some(text) = &mut self.state.text {
            text.set(field);
        }
    }

    pub fn toplevels(&self) -> impl Iterator<Item = &Toplevel> {
        self.state.toplevels.iter().flat_map(Toplevels::list)
    }

    pub fn measure_toplevels(&self) {
        if let Some(toplevels) = &self.state.toplevels {
            toplevels.measure();
        }
    }

    pub fn activate_toplevel(&self, id: u32) {
        if let Some(toplevels) = &self.state.toplevels {
            toplevels.activate(id);
        }
    }

    pub fn minimize_toplevel(&self, id: u32) {
        if let Some(toplevels) = &self.state.toplevels {
            toplevels.minimize(id);
        }
    }

    pub fn set_maximized(&self, id: u32, on: bool) {
        if let Some(toplevels) = &self.state.toplevels {
            toplevels.set_maximized(id, on);
        }
    }

    pub fn set_always_on_top(&self, id: u32, on: bool) {
        if let Some(toplevels) = &self.state.toplevels {
            toplevels.set_always_on_top(id, on);
        }
    }

    pub fn wait_for_toplevel(&self, id: u32) {
        if let Some(toplevels) = &self.state.toplevels {
            toplevels.wait(id);
        }
    }

    pub fn force_quit_toplevel(&self, id: u32) {
        if let Some(toplevels) = &self.state.toplevels {
            toplevels.force_quit(id);
        }
    }

    pub fn close_toplevel(&self, id: u32) {
        if let Some(toplevels) = &self.state.toplevels {
            toplevels.close(id);
        }
    }

    pub fn place_toplevel(&self, id: u32, surface: SurfaceId, rect: [i32; 4]) {
        if let (Some(toplevels), Some(pane)) = (&self.state.toplevels, self.panes.get(&surface)) {
            toplevels.place(id, &pane.surface, rect);
        }
    }

    pub fn bind_shortcut(&mut self, id: u32, accelerator: &str, options: ShortcutOptions) {
        let qh = self.queue.handle();
        if let Some(shortcuts) = &mut self.state.shortcuts {
            shortcuts.bind(id, accelerator, options, &qh);
        }
    }

    pub fn watch_idle(&mut self, id: u32, milliseconds: u32) {
        let qh = self.queue.handle();
        if let Some(idle) = &mut self.state.idle {
            idle.watch(id, milliseconds, &self.globals.seat, &qh);
        }
    }

    pub fn unwatch_idle(&mut self, id: u32) {
        if let Some(idle) = &mut self.state.idle {
            idle.unwatch(id);
        }
    }

    pub fn inhibit_shortcuts(&mut self, on: bool) {
        let qh = self.queue.handle();
        if let Some(inhibit) = &mut self.state.inhibit {
            let main = &self.panes[&SurfaceId::MAIN].surface;
            inhibit.set(on, main, &self.globals.seat, &qh);
        }
    }

    pub fn consume_held(&self, id: u32, serial: u32) {
        if let Some(shortcuts) = &self.state.shortcuts {
            shortcuts.consume_held(id, serial);
        }
    }

    pub fn unbind_shortcut(&mut self, id: u32) {
        if let Some(shortcuts) = &mut self.state.shortcuts {
            shortcuts.unbind(id);
        }
    }

    /// Whether a finger is on the screen.
    pub fn touching(&self) -> bool {
        self.state.touch.down()
    }

    pub fn displays_on(&self) -> bool {
        self.state.displays_on
    }

    pub fn agent_keyboard_surface(&self) -> Option<SurfaceId> {
        self.state.agent.focus
    }
    pub fn keyboard_surface(&self) -> Option<SurfaceId> {
        self.state.keyboard_surface
    }

    pub fn screen_size(&self) -> Option<(u32, u32)> {
        self.state.outputs.size()
    }

    /// Whether the compositor blurs what is behind glass.
    pub fn blurs(&self) -> bool {
        self.state.blurs
    }

    pub fn glass_material(&self, id: SurfaceId) -> GlassMaterial {
        self.state
            .glass_materials
            .get(&id)
            .copied()
            .unwrap_or_default()
    }

    pub fn set_glass(
        &mut self,
        id: SurfaceId,
        areas: &[GlassArea],
        lenses: &[GlassLens],
        drop: Option<GlassDrop>,
        opacity: f32,
    ) -> bool {
        let qh = self.queue.handle();
        self.panes
            .get_mut(&id)
            .expect("the surface is open")
            .set_glass(areas, lenses, drop, opacity, &self.globals, &qh)
    }

    pub fn set_previews(&mut self, id: SurfaceId, areas: &[PreviewArea]) -> bool {
        let (Some(manager), Some(toplevels)) =
            (&self.globals.window_previews, &self.state.toplevels)
        else {
            return false;
        };
        let qh = self.queue.handle();
        let pane = self.panes.get_mut(&id).expect("the surface is open");
        let surface = pane.surface.clone();
        let sources = PreviewSources {
            manager,
            toplevels,
            surface: &surface,
        };
        pane.previews.set(areas, sources, &qh)
    }

    pub fn add_buffer(&mut self, buffer: u32, image: Dmabuf, timeline: OwnedFd) {
        self.buffers
            .add(buffer, image, &self.globals, timeline, &self.queue.handle());
    }

    pub fn remove_buffer(&mut self, buffer: u32) {
        self.buffers.remove(buffer);
    }

    /// Whether the compositor still has to answer the size asked for the surface.
    pub fn resizing(&self, id: SurfaceId) -> bool {
        self.state.panes[&id].asked.is_some()
    }

    fn acknowledge(&mut self, id: SurfaceId) {
        let pane = self.state.panes.get_mut(&id).expect("an open surface");
        if let Some(serial) = pane.unacked.take() {
            self.panes[&id].acknowledge(serial);
        }
    }

    pub fn request_frame(&mut self, id: SurfaceId) {
        self.acknowledge(id);
        self.panes[&id].request_frame(id, &self.queue.handle());
    }

    pub fn present(&mut self, id: SurfaceId, frame: Frame, damage: &[[i32; 4]]) {
        self.acknowledge(id);
        let size = self.state.panes[&id].size;
        self.panes[&id].present(id, size, frame, &self.buffers, damage, &self.queue.handle());
        let pane = self.state.panes.get_mut(&id).expect("an open surface");
        if !std::mem::replace(&mut pane.presented, true) && self.state.lock_drawn() {
            self.connection.flush().ok();
            announce_locked();
        }
    }

    pub fn commit(&mut self, id: SurfaceId) {
        self.acknowledge(id);
        self.panes[&id].commit();
    }
}
