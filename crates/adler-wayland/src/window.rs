use std::os::fd::{BorrowedFd, OwnedFd};
use std::time::Instant;

use rustix::event::{PollFd, PollFlags, Timespec, poll};

use wayland_client::backend::WaylandError;
use wayland_client::globals::registry_queue_init;
use wayland_client::protocol::{wl_compositor, wl_seat, wl_surface};
use wayland_client::{Connection, EventQueue};
use wayland_protocols::ext::background_effect::v1::client::ext_background_effect_manager_v1;
use wayland_protocols::ext::foreign_toplevel_list::v1::client::ext_foreign_toplevel_list_v1::ExtForeignToplevelListV1;
use wayland_protocols::wp::cursor_shape::v1::client::wp_cursor_shape_manager_v1;
use wayland_protocols::wp::fractional_scale::v1::client::{
    wp_fractional_scale_manager_v1, wp_fractional_scale_v1,
};
use wayland_protocols::wp::linux_dmabuf::zv1::client::zwp_linux_dmabuf_v1;
use wayland_protocols::wp::linux_drm_syncobj::v1::client::wp_linux_drm_syncobj_manager_v1;
use wayland_protocols::wp::viewporter::client::{wp_viewport, wp_viewporter};

use crate::Error;
use crate::glass::{Glass, GlassArea, GlassMaterial};
use crate::input::{CursorShape, InputEvent};
use crate::present::{Buffers, Dmabuf};
use crate::state::{SCALE_DENOMINATOR, State};
use kestrel_protocols::glass::client::kestrel_glass_manager_v1;
use kestrel_protocols::toplevel_control::client::kestrel_toplevel_control_manager_v1::KestrelToplevelControlManagerV1;

use crate::role::{Role, RoleObjects};
use crate::toplevels::{Toplevel, Toplevels};

pub struct WindowOptions {
    pub role: Role,
    pub width: u32,
    pub height: u32,
    pub list_toplevels: bool,
}

#[derive(Debug, Default)]
pub struct Changes {
    pub resized: bool,
    pub frame: bool,
    pub close: bool,
    pub material: bool,
    pub toplevels: bool,
    pub input: Vec<InputEvent>,
    pub ready: Vec<usize>,
    pub due: bool,
}

#[derive(Default)]
pub struct Wake<'a> {
    pub deadline: Option<Instant>,
    pub fds: Vec<BorrowedFd<'a>>,
}

impl Changes {
    fn is_empty(&self) -> bool {
        !self.resized
            && !self.frame
            && !self.close
            && !self.material
            && !self.toplevels
            && self.input.is_empty()
    }
}

pub struct Window {
    connection: Connection,
    queue: EventQueue<State>,
    state: State,
    compositor: wl_compositor::WlCompositor,
    surface: wl_surface::WlSurface,
    glass: Option<Glass>,
    viewport: wp_viewport::WpViewport,
    buffers: Buffers,
    main_device: u64,
    preferred_formats: Vec<(u32, u64)>,
    _fractional_scale: wp_fractional_scale_v1::WpFractionalScaleV1,
    _role: RoleObjects,
}

impl Window {
    pub fn open(options: WindowOptions) -> Result<Self, Error> {
        let connection = Connection::connect_to_env()?;
        let (globals, mut queue) = registry_queue_init::<State>(&connection)?;
        let qh = queue.handle();

        let compositor: wl_compositor::WlCompositor = globals.bind(&qh, 4..=6, ())?;
        let viewporter: wp_viewporter::WpViewporter = globals.bind(&qh, 1..=1, ())?;
        let scales: wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1 =
            globals.bind(&qh, 1..=1, ())?;
        let cursor_shapes: wp_cursor_shape_manager_v1::WpCursorShapeManagerV1 =
            globals.bind(&qh, 1..=1, ())?;
        let _seat: wl_seat::WlSeat = globals.bind(&qh, 1..=9, ())?;
        let dmabuf: zwp_linux_dmabuf_v1::ZwpLinuxDmabufV1 = globals.bind(&qh, 4..=5, ())?;
        let syncobj: wp_linux_drm_syncobj_manager_v1::WpLinuxDrmSyncobjManagerV1 =
            globals.bind(&qh, 1..=1, ())?;
        let effects: Option<ext_background_effect_manager_v1::ExtBackgroundEffectManagerV1> =
            globals.bind(&qh, 1..=1, ()).ok();
        let kestrel_glass: Option<kestrel_glass_manager_v1::KestrelGlassManagerV1> =
            globals.bind(&qh, 1..=1, ()).ok();

        let surface = compositor.create_surface(&qh, ());
        let viewport = viewporter.get_viewport(&surface, &qh, ());
        let fractional_scale = scales.get_fractional_scale(&surface, &qh, ());
        dmabuf.get_surface_feedback(&surface, &qh, ());
        let surface_sync = syncobj.get_surface(&surface, &qh, ());
        let glass = effects.map(|effects| {
            let effect = effects.get_background_effect(&surface, &qh, ());
            let glass = kestrel_glass.map(|manager| manager.get_glass(&surface, &qh, ()));
            Glass::new(effect, glass)
        });
        let size = (options.width, options.height);
        let role = RoleObjects::new(options.role, size, &surface, &globals, &qh)?;
        surface.commit();

        let mut state = State::new(size, cursor_shapes);
        if options.list_toplevels {
            let list: ExtForeignToplevelListV1 = globals.bind(&qh, 1..=1, ())?;
            let controls: Option<KestrelToplevelControlManagerV1> =
                globals.bind(&qh, 1..=1, ()).ok();
            state.toplevels = Some(Toplevels::new(list, controls));
        }
        while !state.configured || state.formats.is_none() {
            queue.blocking_dispatch(&mut state)?;
        }
        let formats = state.formats.take().expect("the loop waited for formats");

        Ok(Self {
            connection,
            queue,
            state,
            compositor,
            surface,
            glass,
            viewport,
            buffers: Buffers::new(dmabuf, syncobj, surface_sync),
            main_device: formats.main_device,
            preferred_formats: formats.preferred,
            _fractional_scale: fractional_scale,
            _role: role,
        })
    }

    pub fn main_device(&self) -> u64 {
        self.main_device
    }

    pub fn preferred_formats(&self) -> &[(u32, u64)] {
        &self.preferred_formats
    }

    pub fn logical_size(&self) -> (u32, u32) {
        self.state.size
    }

    pub fn scale(&self) -> f32 {
        self.state.scale as f32 / SCALE_DENOMINATOR as f32
    }

    pub fn physical_size(&self) -> (u32, u32) {
        let (width, height) = self.state.size;
        let scaled = |length: u32| {
            ((length * self.state.scale + SCALE_DENOMINATOR / 2) / SCALE_DENOMINATOR).max(1)
        };
        (scaled(width), scaled(height))
    }

    pub fn wait(&mut self, wake: Wake<'_>) -> Result<Changes, Error> {
        self.queue.dispatch_pending(&mut self.state)?;
        let mut ready = Vec::new();
        let mut due = false;
        while self.state.changes.is_empty()
            && self.state.input.is_empty()
            && ready.is_empty()
            && !due
        {
            self.connection.flush()?;
            if let Some(guard) = self.queue.prepare_read() {
                let wake_at = [self.state.keyboard.next_repeat(), wake.deadline]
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
                let mut fds: Vec<PollFd> = std::iter::once(&connection)
                    .chain(&wake.fds)
                    .map(|fd| PollFd::new(fd, PollFlags::IN))
                    .collect();
                poll(&mut fds, timeout.as_ref())?;
                ready.extend(
                    fds[1..]
                        .iter()
                        .enumerate()
                        .filter(|(_, fd)| !fd.revents().is_empty())
                        .map(|(index, _)| index),
                );
                if !fds[0].revents().is_empty() {
                    match guard.read() {
                        Ok(_) => {}
                        Err(WaylandError::Io(error))
                            if error.kind() == std::io::ErrorKind::WouldBlock => {}
                        Err(error) => return Err(error.into()),
                    }
                }
            }
            self.queue.dispatch_pending(&mut self.state)?;
            let now = Instant::now();
            self.state.keyboard.fire_repeats(now, &mut self.state.input);
            due = wake.deadline.is_some_and(|deadline| deadline <= now);
        }
        let mut changes = std::mem::take(&mut self.state.changes);
        changes.input = std::mem::take(&mut self.state.input);
        changes.ready = ready;
        changes.due = due;
        Ok(changes)
    }

    pub fn set_cursor(&mut self, cursor: CursorShape) {
        if self.state.cursor != cursor {
            self.state.cursor = cursor;
            self.state.apply_cursor();
        }
    }

    pub fn toplevels(&self) -> Vec<Toplevel> {
        self.state
            .toplevels
            .as_ref()
            .map(Toplevels::list)
            .unwrap_or_default()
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

    pub fn close_toplevel(&self, id: u32) {
        if let Some(toplevels) = &self.state.toplevels {
            toplevels.close(id);
        }
    }

    pub fn place_toplevel(&self, id: u32, rect: [i32; 4]) {
        if let Some(toplevels) = &self.state.toplevels {
            toplevels.place(id, &self.surface, rect);
        }
    }

    pub fn glass_material(&self) -> GlassMaterial {
        self.state.glass_material
    }

    pub fn set_glass(&mut self, areas: &[GlassArea]) {
        if let Some(glass) = &mut self.glass {
            glass.set_region(areas, &self.compositor, &self.queue.handle());
        }
    }

    pub fn add_buffer(&mut self, id: u32, image: Dmabuf, timeline: OwnedFd) {
        self.buffers.add(id, image, timeline, &self.queue.handle());
    }

    pub fn remove_buffer(&mut self, id: u32) {
        self.buffers.remove(id);
    }

    pub fn request_frame(&mut self) {
        self.surface.frame(&self.queue.handle(), ());
        self.surface.commit();
    }

    pub fn present(&mut self, buffer: u32, acquire: u64, release: u64, damage: &[[i32; 4]]) {
        let (width, height) = self.state.size;
        self.surface
            .attach(Some(self.buffers.attach(buffer, acquire, release)), 0, 0);
        for &[x, y, width, height] in damage {
            self.surface.damage_buffer(x, y, width, height);
        }
        self.viewport.set_destination(width as i32, height as i32);
        self.surface.frame(&self.queue.handle(), ());
        self.surface.commit();
    }
}
