use wayland_client::protocol::wl_surface;
use wayland_client::{Connection, Dispatch, QueueHandle};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};
use wayland_protocols_wlr::layer_shell::v1::client::{zwlr_layer_shell_v1, zwlr_layer_surface_v1};

use crate::Error;
use crate::state::State;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    Background,
    Bottom,
    Top,
    Overlay,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyboardMode {
    None,
    OnDemand,
    Exclusive,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Edges {
    pub top: bool,
    pub bottom: bool,
    pub left: bool,
    pub right: bool,
}

impl Edges {
    pub const ALL: Self = Self {
        top: true,
        bottom: true,
        left: true,
        right: true,
    };
}

#[derive(Clone, Debug)]
pub struct LayerOptions {
    pub layer: Layer,
    pub namespace: String,
    pub anchor: Edges,
    pub exclusive_zone: i32,
    pub keyboard: KeyboardMode,
}

#[derive(Clone, Debug)]
pub enum Role {
    Toplevel { title: String, app_id: String },
    Layer(LayerOptions),
}

pub(crate) enum RoleObjects {
    Toplevel {
        _toplevel: xdg_toplevel::XdgToplevel,
        _xdg_surface: xdg_surface::XdgSurface,
    },
    Layer {
        _surface: zwlr_layer_surface_v1::ZwlrLayerSurfaceV1,
    },
}

impl RoleObjects {
    pub(crate) fn new(
        role: Role,
        size: (u32, u32),
        surface: &wl_surface::WlSurface,
        globals: &wayland_client::globals::GlobalList,
        qh: &QueueHandle<State>,
    ) -> Result<Self, Error> {
        Ok(match role {
            Role::Toplevel { title, app_id } => {
                let wm_base: xdg_wm_base::XdgWmBase = globals.bind(qh, 1..=6, ())?;
                let xdg_surface = wm_base.get_xdg_surface(surface, qh, ());
                let toplevel = xdg_surface.get_toplevel(qh, ());
                toplevel.set_title(title);
                toplevel.set_app_id(app_id);
                Self::Toplevel {
                    _toplevel: toplevel,
                    _xdg_surface: xdg_surface,
                }
            }
            Role::Layer(options) => {
                let shell: zwlr_layer_shell_v1::ZwlrLayerShellV1 = globals.bind(qh, 4..=5, ())?;
                let layer = match options.layer {
                    Layer::Background => zwlr_layer_shell_v1::Layer::Background,
                    Layer::Bottom => zwlr_layer_shell_v1::Layer::Bottom,
                    Layer::Top => zwlr_layer_shell_v1::Layer::Top,
                    Layer::Overlay => zwlr_layer_shell_v1::Layer::Overlay,
                };
                let layer_surface =
                    shell.get_layer_surface(surface, None, layer, options.namespace, qh, ());
                let mut anchor = zwlr_layer_surface_v1::Anchor::empty();
                anchor.set(zwlr_layer_surface_v1::Anchor::Top, options.anchor.top);
                anchor.set(zwlr_layer_surface_v1::Anchor::Bottom, options.anchor.bottom);
                anchor.set(zwlr_layer_surface_v1::Anchor::Left, options.anchor.left);
                anchor.set(zwlr_layer_surface_v1::Anchor::Right, options.anchor.right);
                layer_surface.set_anchor(anchor);
                let stretch = |length: u32, both: bool| if both { 0 } else { length };
                layer_surface.set_size(
                    stretch(size.0, options.anchor.left && options.anchor.right),
                    stretch(size.1, options.anchor.top && options.anchor.bottom),
                );
                layer_surface.set_exclusive_zone(options.exclusive_zone);
                layer_surface.set_keyboard_interactivity(match options.keyboard {
                    KeyboardMode::None => zwlr_layer_surface_v1::KeyboardInteractivity::None,
                    KeyboardMode::OnDemand => {
                        zwlr_layer_surface_v1::KeyboardInteractivity::OnDemand
                    }
                    KeyboardMode::Exclusive => {
                        zwlr_layer_surface_v1::KeyboardInteractivity::Exclusive
                    }
                });
                Self::Layer {
                    _surface: layer_surface,
                }
            }
        })
    }
}

impl Dispatch<zwlr_layer_surface_v1::ZwlrLayerSurfaceV1, ()> for State {
    fn event(
        state: &mut Self,
        surface: &zwlr_layer_surface_v1::ZwlrLayerSurfaceV1,
        event: zwlr_layer_surface_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwlr_layer_surface_v1::Event::Configure {
                serial,
                width,
                height,
            } => {
                surface.ack_configure(serial);
                let size = (
                    if width > 0 { width } else { state.size.0 },
                    if height > 0 { height } else { state.size.1 },
                );
                if !state.configured || state.size != size {
                    state.size = size;
                    state.changes.resized = true;
                }
                state.configured = true;
            }
            zwlr_layer_surface_v1::Event::Closed => state.changes.close = true,
            _ => {}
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

wayland_client::delegate_noop!(State: zwlr_layer_shell_v1::ZwlrLayerShellV1);
