use wayland_client::protocol::{wl_output, wl_surface};
use wayland_client::{Connection, Dispatch, QueueHandle};
use wayland_protocols::ext::session_lock::v1::client::{
    ext_session_lock_manager_v1, ext_session_lock_surface_v1, ext_session_lock_v1,
};
use wayland_protocols::xdg::shell::client::{xdg_popup, xdg_surface, xdg_toplevel, xdg_wm_base};
use wayland_protocols_wlr::layer_shell::v1::client::{zwlr_layer_shell_v1, zwlr_layer_surface_v1};

use crate::Error;
use crate::state::{SessionLock, State};
use crate::surface::glass::GlassRole;
use crate::surface::layer::{Cover, layer_surface, place_layer};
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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Placement {
    pub size: (u32, u32),
    pub exclusive_zone: i32,
    pub margin: [i32; 4],
}

#[derive(Clone, Debug)]
pub struct LayerOptions {
    pub layer: Layer,
    pub namespace: String,
    pub anchor: Edges,
    pub exclusive_zone: i32,
    pub keyboard: KeyboardMode,
    pub glass: GlassRole,
}

#[derive(Clone, Debug)]
pub enum Role {
    Toplevel { title: String, app_id: String },
    Layer(LayerOptions),
    Lock,
}

impl Role {
    pub(crate) fn glass(&self) -> GlassRole {
        match self {
            Self::Toplevel { .. } => GlassRole::Window,
            Self::Layer(options) => options.glass,
            Self::Lock => GlassRole::Transient,
        }
    }
}

pub(crate) enum RoleObjects {
    Toplevel {
        _toplevel: xdg_toplevel::XdgToplevel,
        xdg_surface: xdg_surface::XdgSurface,
    },
    Layer {
        shell: zwlr_layer_shell_v1::ZwlrLayerShellV1,
        surface: zwlr_layer_surface_v1::ZwlrLayerSurfaceV1,
        options: LayerOptions,
        placement: Placement,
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
                let placement = Placement {
                    size,
                    exclusive_zone: options.exclusive_zone,
                    margin: [0; 4],
                };
                let surface = layer_surface(
                    &shell,
                    surface,
                    None,
                    &options,
                    placement,
                    SurfaceId::MAIN,
                    qh,
                );
                Self::Layer {
                    shell,
                    surface,
                    options,
                    placement,
                }
            }
            Role::Lock => {
                let manager: ext_session_lock_manager_v1::ExtSessionLockManagerV1 =
                    globals.bind(qh, 1..=1, ())?;
                let lock = manager.lock(qh, ());
                manager.destroy();
                let surface = lock.get_lock_surface(surface, output, qh, SurfaceId::MAIN);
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

    pub(crate) fn shell(&self) -> bool {
        self.xdg_surface().is_none()
    }

    pub(crate) fn lock(&self) -> Option<&ext_session_lock_v1::ExtSessionLockV1> {
        match self {
            Self::Lock { lock, .. } => Some(lock),
            _ => None,
        }
    }

    pub(crate) fn resize_layer(&mut self, wanted: Placement) {
        if let Self::Layer {
            surface,
            options,
            placement,
            ..
        } = self
        {
            *placement = wanted;
            place_layer(surface, options.anchor, wanted);
        }
    }

    pub(crate) fn place_cover(&self, cover: &zwlr_layer_surface_v1::ZwlrLayerSurfaceV1) {
        if let Self::Layer {
            options, placement, ..
        } = self
        {
            place_layer(cover, options.anchor, *placement);
        }
    }

    pub(crate) fn layer_shell(&self) -> Option<(&zwlr_layer_shell_v1::ZwlrLayerShellV1, &str)> {
        match self {
            Self::Layer { shell, options, .. } => Some((shell, &options.namespace)),
            _ => None,
        }
    }

    pub(crate) fn hold(&self, popup: &xdg_popup::XdgPopup) {
        if let Self::Layer { surface, .. } = self {
            surface.get_popup(popup);
        }
    }

    pub(crate) fn cover(
        &self,
        surface: &wl_surface::WlSurface,
        output: &wl_output::WlOutput,
        id: SurfaceId,
        qh: &QueueHandle<State>,
    ) -> Option<Cover> {
        match self {
            Self::Lock { lock, .. } => {
                Some(Cover::Lock(lock.get_lock_surface(surface, output, qh, id)))
            }
            Self::Layer {
                shell,
                options,
                placement,
                ..
            } => {
                let options = LayerOptions {
                    keyboard: KeyboardMode::None,
                    ..options.clone()
                };
                let cover =
                    layer_surface(shell, surface, Some(output), &options, *placement, id, qh);
                surface.commit();
                Some(Cover::Layer(cover))
            }
            Self::Toplevel { .. } => None,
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
                let margin = pane.popup_margin as i32;
                if margin > 0 {
                    surface.set_window_geometry(
                        margin,
                        margin,
                        size.0 as i32 - 2 * margin,
                        size.1 as i32 - 2 * margin,
                    );
                }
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

impl Dispatch<ext_session_lock_surface_v1::ExtSessionLockSurfaceV1, SurfaceId> for State {
    fn event(
        state: &mut Self,
        surface: &ext_session_lock_surface_v1::ExtSessionLockSurfaceV1,
        event: ext_session_lock_surface_v1::Event,
        &id: &SurfaceId,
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
            if let Some(pane) = state.panes.get_mut(&id) {
                pane.settle((width, height), &mut state.changes, id);
            }
        }
    }
}

wayland_client::delegate_noop!(State: ext_session_lock_manager_v1::ExtSessionLockManagerV1);
wayland_client::delegate_noop!(State: kestrel_protocols::lock::client::kestrel_lock_manager_v1::KestrelLockManagerV1);
