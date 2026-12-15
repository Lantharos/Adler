use wayland_client::protocol::{wl_output, wl_surface};
use wayland_client::{Connection, Dispatch, QueueHandle};
use wayland_protocols::ext::session_lock::v1::client::{
    ext_session_lock_manager_v1, ext_session_lock_surface_v1, ext_session_lock_v1,
};
use wayland_protocols::xdg::shell::client::{xdg_popup, xdg_surface, xdg_toplevel, xdg_wm_base};
use wayland_protocols_wlr::layer_shell::v1::client::{zwlr_layer_shell_v1, zwlr_layer_surface_v1};

use crate::Error;
use crate::state::{SessionLock, State};
use crate::surface::pane::SurfaceId;
use crate::surface::ready::announce_locked;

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
    Lock,
}

pub(crate) enum RoleObjects {
    Toplevel {
        _toplevel: xdg_toplevel::XdgToplevel,
        xdg_surface: xdg_surface::XdgSurface,
    },
    Layer {
        surface: zwlr_layer_surface_v1::ZwlrLayerSurfaceV1,
    },
    Lock {
        lock: ext_session_lock_v1::ExtSessionLockV1,
        _surface: ext_session_lock_surface_v1::ExtSessionLockSurfaceV1,
    },
}

impl RoleObjects {
    pub(crate) fn new(
        role: Role,
        size: (u32, u32),
        surface: &wl_surface::WlSurface,
        output: &wl_output::WlOutput,
        wm_base: Option<&xdg_wm_base::XdgWmBase>,
        globals: &wayland_client::globals::GlobalList,
        qh: &QueueHandle<State>,
    ) -> Result<Self, Error> {
        Ok(match role {
            Role::Toplevel { title, app_id } => {
                let wm_base = wm_base.ok_or("the compositor has no xdg-shell")?;
                let xdg_surface = wm_base.get_xdg_surface(surface, qh, SurfaceId::MAIN);
                let toplevel = xdg_surface.get_toplevel(qh, ());
                toplevel.set_title(title);
                toplevel.set_app_id(app_id);
                Self::Toplevel {
                    _toplevel: toplevel,
                    xdg_surface,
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
                    surface: layer_surface,
                }
            }
            Role::Lock => {
                let manager: ext_session_lock_manager_v1::ExtSessionLockManagerV1 =
                    globals.bind(qh, 1..=1, ())?;
                let lock = manager.lock(qh, ());
                manager.destroy();
                let surface = lock.get_lock_surface(surface, output, qh, ());
                Self::Lock {
                    lock,
                    _surface: surface,
                }
            }
        })
    }

    pub(crate) fn xdg_surface(&self) -> Option<&xdg_surface::XdgSurface> {
        match self {
            Self::Toplevel { xdg_surface, .. } => Some(xdg_surface),
            Self::Layer { .. } | Self::Lock { .. } => None,
        }
    }

    pub(crate) fn lock(&self) -> Option<&ext_session_lock_v1::ExtSessionLockV1> {
        match self {
            Self::Lock { lock, .. } => Some(lock),
            _ => None,
        }
    }

    pub(crate) fn hold(&self, popup: &xdg_popup::XdgPopup) {
        if let Self::Layer { surface } = self {
            surface.get_popup(popup);
        }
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
                let pane = state
                    .panes
                    .get_mut(&SurfaceId::MAIN)
                    .expect("the main surface is always there");
                let size = (
                    if width > 0 { width } else { pane.size.0 },
                    if height > 0 { height } else { pane.size.1 },
                );
                pane.settle(size, &mut state.changes, SurfaceId::MAIN);
            }
            zwlr_layer_surface_v1::Event::Closed => state.changes.close = true,
            _ => {}
        }
    }
}

impl Dispatch<xdg_surface::XdgSurface, SurfaceId> for State {
    fn event(
        state: &mut Self,
        surface: &xdg_surface::XdgSurface,
        event: xdg_surface::Event,
        id: &SurfaceId,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = event {
            surface.ack_configure(serial);
            if let Some(pane) = state.panes.get_mut(id) {
                let size = pane.pending_size;
                pane.settle(size, &mut state.changes, *id);
            }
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
                if let Some(pane) = state.panes.get_mut(&SurfaceId::MAIN) {
                    pane.pending_size = (width as u32, height as u32);
                }
            }
            xdg_toplevel::Event::Close => state.changes.close = true,
            _ => {}
        }
    }
}

impl Dispatch<ext_session_lock_v1::ExtSessionLockV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &ext_session_lock_v1::ExtSessionLockV1,
        event: ext_session_lock_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            ext_session_lock_v1::Event::Locked => {
                state.session_lock = SessionLock::Locked;
                announce_locked();
            }
            ext_session_lock_v1::Event::Finished => {
                state.session_lock = SessionLock::Refused;
                state.changes.close = true;
            }
            _ => {}
        }
    }
}

impl Dispatch<ext_session_lock_surface_v1::ExtSessionLockSurfaceV1, ()> for State {
    fn event(
        state: &mut Self,
        surface: &ext_session_lock_surface_v1::ExtSessionLockSurfaceV1,
        event: ext_session_lock_surface_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let ext_session_lock_surface_v1::Event::Configure {
            serial,
            width,
            height,
        } = event
        {
            surface.ack_configure(serial);
            let pane = state
                .panes
                .get_mut(&SurfaceId::MAIN)
                .expect("the main surface is always there");
            pane.settle((width, height), &mut state.changes, SurfaceId::MAIN);
        }
    }
}

wayland_client::delegate_noop!(State: zwlr_layer_shell_v1::ZwlrLayerShellV1);
wayland_client::delegate_noop!(State: ext_session_lock_manager_v1::ExtSessionLockManagerV1);
