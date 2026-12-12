use wayland_client::globals::GlobalListContents;
use wayland_client::protocol::{wl_callback, wl_compositor, wl_registry, wl_surface};
use wayland_client::{Connection, Dispatch, QueueHandle, delegate_noop};
use wayland_protocols::wp::fractional_scale::v1::client::{
    wp_fractional_scale_manager_v1, wp_fractional_scale_v1,
};
use wayland_protocols::wp::viewporter::client::{wp_viewport, wp_viewporter};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

use wayland_client::protocol::{wl_keyboard, wl_pointer};
use wayland_protocols::wp::cursor_shape::v1::client::{
    wp_cursor_shape_device_v1, wp_cursor_shape_manager_v1,
};

use crate::Changes;
use crate::dmabuf::{DmabufFormats, FeedbackBuilder};
use crate::glass::GlassMaterial;
use crate::input::{CursorShape, InputEvent};
use crate::keyboard::Keyboard;

pub(crate) const SCALE_DENOMINATOR: u32 = 120;

pub(crate) struct State {
    pub(crate) configured: bool,
    pub(crate) size: (u32, u32),
    pub(crate) pending_size: (u32, u32),
    pub(crate) scale: u32,
    pub(crate) changes: Changes,
    pub(crate) input: Vec<InputEvent>,
    pub(crate) keyboard: Keyboard,
    pub(crate) keyboard_proxy: Option<wl_keyboard::WlKeyboard>,
    pub(crate) pointer: Option<wl_pointer::WlPointer>,
    pub(crate) cursor_shapes: wp_cursor_shape_manager_v1::WpCursorShapeManagerV1,
    pub(crate) cursor_device: Option<wp_cursor_shape_device_v1::WpCursorShapeDeviceV1>,
    pub(crate) cursor: CursorShape,
    pub(crate) enter_serial: Option<u32>,
    pub(crate) feedback: FeedbackBuilder,
    pub(crate) formats: Option<DmabufFormats>,
    pub(crate) glass_material: GlassMaterial,
}

impl State {
    pub(crate) fn new(
        size: (u32, u32),
        cursor_shapes: wp_cursor_shape_manager_v1::WpCursorShapeManagerV1,
    ) -> Self {
        Self {
            configured: false,
            size,
            pending_size: size,
            scale: SCALE_DENOMINATOR,
            changes: Changes::default(),
            input: Vec::new(),
            keyboard: Keyboard::default(),
            keyboard_proxy: None,
            pointer: None,
            cursor_shapes,
            cursor_device: None,
            cursor: CursorShape::Default,
            enter_serial: None,
            feedback: FeedbackBuilder::default(),
            formats: None,
            glass_material: GlassMaterial::default(),
        }
    }
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<xdg_wm_base::XdgWmBase, ()> for State {
    fn event(
        _: &mut Self,
        wm_base: &xdg_wm_base::XdgWmBase,
        event: xdg_wm_base::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_wm_base::Event::Ping { serial } = event {
            wm_base.pong(serial);
        }
    }
}

impl Dispatch<xdg_surface::XdgSurface, ()> for State {
    fn event(
        state: &mut Self,
        surface: &xdg_surface::XdgSurface,
        event: xdg_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = event {
            surface.ack_configure(serial);
            if !state.configured || state.size != state.pending_size {
                state.size = state.pending_size;
                state.changes.resized = true;
            }
            state.configured = true;
        }
    }
}

impl Dispatch<xdg_toplevel::XdgToplevel, ()> for State {
    fn event(
        state: &mut Self,
        _: &xdg_toplevel::XdgToplevel,
        event: xdg_toplevel::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            xdg_toplevel::Event::Configure { width, height, .. } if width > 0 && height > 0 => {
                state.pending_size = (width as u32, height as u32);
            }
            xdg_toplevel::Event::Close => state.changes.close = true,
            _ => {}
        }
    }
}

impl Dispatch<wp_fractional_scale_v1::WpFractionalScaleV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &wp_fractional_scale_v1::WpFractionalScaleV1,
        event: wp_fractional_scale_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wp_fractional_scale_v1::Event::PreferredScale { scale } = event
            && state.scale != scale
        {
            state.scale = scale;
            state.changes.resized = true;
        }
    }
}

impl Dispatch<wl_callback::WlCallback, ()> for State {
    fn event(
        state: &mut Self,
        _: &wl_callback::WlCallback,
        event: wl_callback::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_callback::Event::Done { .. } = event {
            state.changes.frame = true;
        }
    }
}

delegate_noop!(State: wl_compositor::WlCompositor);
delegate_noop!(State: ignore wl_surface::WlSurface);
delegate_noop!(State: wp_viewporter::WpViewporter);
delegate_noop!(State: wp_viewport::WpViewport);
delegate_noop!(State: wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1);
