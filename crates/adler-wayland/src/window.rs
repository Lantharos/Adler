use std::ffi::c_void;
use std::time::Instant;

use rustix::event::{PollFd, PollFlags, Timespec, poll};

use wayland_client::backend::WaylandError;
use wayland_client::globals::registry_queue_init;
use wayland_client::protocol::{wl_compositor, wl_seat, wl_surface};
use wayland_client::{Connection, EventQueue, Proxy};
use wayland_protocols::wp::cursor_shape::v1::client::wp_cursor_shape_manager_v1;
use wayland_protocols::wp::fractional_scale::v1::client::{
    wp_fractional_scale_manager_v1, wp_fractional_scale_v1,
};
use wayland_protocols::wp::viewporter::client::{wp_viewport, wp_viewporter};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

use crate::Error;
use crate::input::{CursorShape, InputEvent};
use crate::state::{SCALE_DENOMINATOR, State};

pub struct WindowOptions {
    pub title: String,
    pub app_id: String,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Default)]
pub struct Changes {
    pub resized: bool,
    pub frame: bool,
    pub close: bool,
    pub input: Vec<InputEvent>,
}

impl Changes {
    fn is_empty(&self) -> bool {
        !self.resized && !self.frame && !self.close && self.input.is_empty()
    }
}

pub struct Window {
    connection: Connection,
    queue: EventQueue<State>,
    state: State,
    surface: wl_surface::WlSurface,
    viewport: wp_viewport::WpViewport,
    _fractional_scale: wp_fractional_scale_v1::WpFractionalScaleV1,
    _toplevel: xdg_toplevel::XdgToplevel,
    _xdg_surface: xdg_surface::XdgSurface,
}

impl Window {
    pub fn open(options: WindowOptions) -> Result<Self, Error> {
        let connection = Connection::connect_to_env()?;
        let (globals, mut queue) = registry_queue_init::<State>(&connection)?;
        let qh = queue.handle();

        let compositor: wl_compositor::WlCompositor = globals.bind(&qh, 4..=6, ())?;
        let wm_base: xdg_wm_base::XdgWmBase = globals.bind(&qh, 1..=6, ())?;
        let viewporter: wp_viewporter::WpViewporter = globals.bind(&qh, 1..=1, ())?;
        let scales: wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1 =
            globals.bind(&qh, 1..=1, ())?;
        let cursor_shapes: wp_cursor_shape_manager_v1::WpCursorShapeManagerV1 =
            globals.bind(&qh, 1..=1, ())?;
        let _seat: wl_seat::WlSeat = globals.bind(&qh, 1..=9, ())?;

        let surface = compositor.create_surface(&qh, ());
        let viewport = viewporter.get_viewport(&surface, &qh, ());
        let fractional_scale = scales.get_fractional_scale(&surface, &qh, ());
        let xdg_surface = wm_base.get_xdg_surface(&surface, &qh, ());
        let toplevel = xdg_surface.get_toplevel(&qh, ());
        toplevel.set_title(options.title);
        toplevel.set_app_id(options.app_id);
        surface.commit();

        let mut state = State::new((options.width, options.height), cursor_shapes);
        while !state.configured {
            queue.blocking_dispatch(&mut state)?;
        }

        Ok(Self {
            connection,
            queue,
            state,
            surface,
            viewport,
            _fractional_scale: fractional_scale,
            _toplevel: toplevel,
            _xdg_surface: xdg_surface,
        })
    }

    pub fn display_ptr(&self) -> *mut c_void {
        self.connection.backend().display_ptr().cast()
    }

    pub fn surface_ptr(&self) -> *mut c_void {
        self.surface.id().as_ptr().cast()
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

    pub fn wait(&mut self) -> Result<Changes, Error> {
        self.queue.dispatch_pending(&mut self.state)?;
        while self.state.changes.is_empty() && self.state.input.is_empty() {
            self.connection.flush()?;
            if let Some(guard) = self.queue.prepare_read() {
                let timeout = self.state.keyboard.next_repeat().map(|at| {
                    let left = at.saturating_duration_since(Instant::now());
                    Timespec {
                        tv_sec: left.as_secs() as i64,
                        tv_nsec: i64::from(left.subsec_nanos()),
                    }
                });
                let fd = guard.connection_fd();
                let ready = poll(&mut [PollFd::new(&fd, PollFlags::IN)], timeout.as_ref())?;
                if ready > 0 {
                    match guard.read() {
                        Ok(_) => {}
                        Err(WaylandError::Io(error))
                            if error.kind() == std::io::ErrorKind::WouldBlock => {}
                        Err(error) => return Err(error.into()),
                    }
                }
            }
            self.queue.dispatch_pending(&mut self.state)?;
            self.state
                .keyboard
                .fire_repeats(Instant::now(), &mut self.state.input);
        }
        let mut changes = std::mem::take(&mut self.state.changes);
        changes.input = std::mem::take(&mut self.state.input);
        Ok(changes)
    }

    pub fn set_cursor(&mut self, cursor: CursorShape) {
        if self.state.cursor != cursor {
            self.state.cursor = cursor;
            self.state.apply_cursor();
        }
    }

    pub fn before_present(&mut self) {
        let (width, height) = self.state.size;
        self.viewport.set_destination(width as i32, height as i32);
        self.surface.frame(&self.queue.handle(), ());
    }
}
