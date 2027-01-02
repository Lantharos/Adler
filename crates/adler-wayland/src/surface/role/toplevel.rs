use wayland_client::globals::GlobalList;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, Dispatch, QueueHandle, delegate_noop};
use wayland_protocols::xdg::foreign::zv2::client::zxdg_exported_v2::ZxdgExportedV2;
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};
use wayland_protocols::xdg::toplevel_tag::v1::client::xdg_toplevel_tag_manager_v1::XdgToplevelTagManagerV1;

use super::{Role, dialog};
use crate::state::State;
use crate::surface::pane::SurfaceId;

/// What makes the main surface a window.
pub(crate) struct Toplevel {
    pub(crate) toplevel: xdg_toplevel::XdgToplevel,
    pub(crate) xdg_surface: xdg_surface::XdgSurface,
    /// What lets dialogs of other programs open over the window.
    pub(crate) exported: Option<ZxdgExportedV2>,
}

impl Toplevel {
    pub(crate) fn new(
        role: &Role,
        surface: &WlSurface,
        wm_base: &xdg_wm_base::XdgWmBase,
        globals: &GlobalList,
        qh: &QueueHandle<State>,
    ) -> Self {
        let xdg_surface = wm_base.get_xdg_surface(surface, qh, SurfaceId::MAIN);
        let toplevel = xdg_surface.get_toplevel(qh, ());
        match role {
            Role::Toplevel {
                title,
                app_id,
                tag,
                min_size,
            } => {
                toplevel.set_title(title.clone());
                toplevel.set_app_id(app_id.clone());
                toplevel.set_min_size(min_size.0 as i32, min_size.1 as i32);
                if let Some(tag) = tag
                    && let Ok(manager) =
                        globals.bind::<XdgToplevelTagManagerV1, _, _>(qh, 1..=1, ())
                {
                    manager.set_toplevel_tag(&toplevel, tag.clone());
                    manager.destroy();
                }
            }
            Role::Dialog {
                title,
                app_id,
                parent,
            } => {
                toplevel.set_title(title.clone());
                toplevel.set_app_id(app_id.clone());
                dialog::attach(parent, surface, &toplevel, globals, qh);
            }
            Role::Layer(_) | Role::Lock => unreachable!("only windows are toplevels"),
        }
        Self {
            toplevel,
            xdg_surface,
            exported: dialog::export(surface, globals, qh),
        }
    }

    pub(crate) fn destroy(self) {
        if let Some(exported) = self.exported {
            exported.destroy();
        }
        self.toplevel.destroy();
        self.xdg_surface.destroy();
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
            xdg_toplevel::Event::ConfigureBounds { width, height, .. } => {
                if let Some(pane) = state.panes.get_mut(&SurfaceId::MAIN)
                    && !pane.configured
                {
                    if width > 0 {
                        pane.pending_size.0 = pane.pending_size.0.min(width as u32);
                    }
                    if height > 0 {
                        pane.pending_size.1 = pane.pending_size.1.min(height as u32);
                    }
                }
            }
            xdg_toplevel::Event::Configure {
                width,
                height,
                states,
                ..
            } => {
                let is = |wanted: xdg_toplevel::State| {
                    let states = states.as_chunks::<4>().0;
                    states.contains(&(wanted as u32).to_ne_bytes())
                };
                state.maximized = is(xdg_toplevel::State::Maximized);
                let suspended = is(xdg_toplevel::State::Suspended);
                if suspended != state.suspended {
                    state.suspended = suspended;
                    state.changes.suspended = Some(suspended);
                }
                if width > 0
                    && height > 0
                    && let Some(pane) = state.panes.get_mut(&SurfaceId::MAIN)
                {
                    pane.pending_size = (width as u32, height as u32);
                }
            }
            xdg_toplevel::Event::Close => state.changes.close = true,
            _ => {}
        }
    }
}

delegate_noop!(State: XdgToplevelTagManagerV1);
