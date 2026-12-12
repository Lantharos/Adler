use std::ffi::c_void;

use wayland_client::globals::registry_queue_init;
use wayland_client::protocol::{wl_compositor, wl_surface};
use wayland_client::{Connection, EventQueue, Proxy};
use wayland_protocols::wp::fractional_scale::v1::client::{
    wp_fractional_scale_manager_v1, wp_fractional_scale_v1,
};
use wayland_protocols::wp::viewporter::client::{wp_viewport, wp_viewporter};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

use crate::Error;
use crate::state::{SCALE_DENOMINATOR, State};

pub struct WindowOptions {
    pub title: String,
    pub app_id: String,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Changes {
    pub resized: bool,
    pub frame: bool,
    pub close: bool,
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

        let surface = compositor.create_surface(&qh, ());
        let viewport = viewporter.get_viewport(&surface, &qh, ());
        let fractional_scale = scales.get_fractional_scale(&surface, &qh, ());
        let xdg_surface = wm_base.get_xdg_surface(&surface, &qh, ());
        let toplevel = xdg_surface.get_toplevel(&qh, ());
        toplevel.set_title(options.title);
        toplevel.set_app_id(options.app_id);
        surface.commit();

        let mut state = State::new((options.width, options.height));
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
        if !has_changes(self.state.changes) {
            self.queue.blocking_dispatch(&mut self.state)?;
        }
        Ok(std::mem::take(&mut self.state.changes))
    }

    pub fn before_present(&mut self) {
        let (width, height) = self.state.size;
        self.viewport.set_destination(width as i32, height as i32);
        self.surface.frame(&self.queue.handle(), ());
    }
}

fn has_changes(changes: Changes) -> bool {
    changes.resized || changes.frame || changes.close
}
