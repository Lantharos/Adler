use wayland_client::protocol::{wl_callback, wl_output, wl_surface};
use wayland_client::{Connection, Dispatch, QueueHandle};
use wayland_protocols::ext::session_lock::v1::client::ext_session_lock_surface_v1::ExtSessionLockSurfaceV1;
use wayland_protocols_wlr::layer_shell::v1::client::{zwlr_layer_shell_v1, zwlr_layer_surface_v1};

use crate::state::State;
use crate::surface::pane::SurfaceId;
use crate::surface::role::{Edges, KeyboardMode, Layer, LayerOptions, Placement};

pub(crate) enum RoleSurface {
    Lock(ExtSessionLockSurfaceV1),
    Layer(zwlr_layer_surface_v1::ZwlrLayerSurfaceV1),
}

pub(crate) struct OwnLayer {
    pub(crate) surface: zwlr_layer_surface_v1::ZwlrLayerSurfaceV1,
    pub(crate) anchor: Edges,
    pub(crate) placement: Placement,
    pub(crate) input: Option<[i32; 4]>,
    pub(crate) keyboard: KeyboardMode,
}

impl OwnLayer {
    fn asked_size(&self) -> (u32, u32) {
        asked_size(self.anchor, self.placement)
    }

    pub(crate) fn place(&mut self, placement: Placement) -> Option<(u32, u32)> {
        let before = self.asked_size();
        self.placement = placement;
        place_layer(&self.surface, self.anchor, placement);
        Some(self.asked_size()).filter(|asked| *asked != before)
    }
}

/// Follows a commit that asks for a size, so the surface draws again even when the compositor
/// keeps the size it had.
pub(crate) struct AskedSize(pub(crate) SurfaceId, pub(crate) (u32, u32));

impl RoleSurface {
    pub(crate) fn destroy(self) {
        match self {
            Self::Lock(surface) => surface.destroy(),
            Self::Layer(surface) => surface.destroy(),
        }
    }

    pub(crate) fn layer(&self) -> Option<&zwlr_layer_surface_v1::ZwlrLayerSurfaceV1> {
        match self {
            Self::Layer(surface) => Some(surface),
            Self::Lock(_) => None,
        }
    }
}

pub(crate) fn layer_surface(
    shell: &zwlr_layer_shell_v1::ZwlrLayerShellV1,
    surface: &wl_surface::WlSurface,
    output: Option<&wl_output::WlOutput>,
    options: &LayerOptions,
    placement: Placement,
    id: SurfaceId,
    qh: &QueueHandle<State>,
) -> zwlr_layer_surface_v1::ZwlrLayerSurfaceV1 {
    let layer = match options.layer {
        Layer::Background => zwlr_layer_shell_v1::Layer::Background,
        Layer::Bottom => zwlr_layer_shell_v1::Layer::Bottom,
        Layer::Top => zwlr_layer_shell_v1::Layer::Top,
        Layer::Overlay => zwlr_layer_shell_v1::Layer::Overlay,
    };
    let layer_surface =
        shell.get_layer_surface(surface, output, layer, options.namespace.clone(), qh, id);
    let mut anchor = zwlr_layer_surface_v1::Anchor::empty();
    anchor.set(zwlr_layer_surface_v1::Anchor::Top, options.anchor.top);
    anchor.set(zwlr_layer_surface_v1::Anchor::Bottom, options.anchor.bottom);
    anchor.set(zwlr_layer_surface_v1::Anchor::Left, options.anchor.left);
    anchor.set(zwlr_layer_surface_v1::Anchor::Right, options.anchor.right);
    layer_surface.set_anchor(anchor);
    place_layer(&layer_surface, options.anchor, placement);
    take_keyboard(&layer_surface, options.keyboard);
    layer_surface
}

pub(crate) fn take_keyboard(
    layer_surface: &zwlr_layer_surface_v1::ZwlrLayerSurfaceV1,
    keyboard: KeyboardMode,
) {
    layer_surface.set_keyboard_interactivity(match keyboard {
        KeyboardMode::None => zwlr_layer_surface_v1::KeyboardInteractivity::None,
        KeyboardMode::OnDemand => zwlr_layer_surface_v1::KeyboardInteractivity::OnDemand,
        KeyboardMode::Exclusive => zwlr_layer_surface_v1::KeyboardInteractivity::Exclusive,
    });
}

fn asked_size(anchor: Edges, placement: Placement) -> (u32, u32) {
    let stretch = |length: u32, both: bool| if both { 0 } else { length };
    (
        stretch(placement.size.0, anchor.left && anchor.right),
        stretch(placement.size.1, anchor.top && anchor.bottom),
    )
}

pub(crate) fn place_layer(
    surface: &zwlr_layer_surface_v1::ZwlrLayerSurfaceV1,
    anchor: Edges,
    placement: Placement,
) {
    let (width, height) = asked_size(anchor, placement);
    surface.set_size(width, height);
    surface.set_exclusive_zone(placement.exclusive_zone);
    let [top, right, bottom, left] = placement.margin;
    surface.set_margin(top, right, bottom, left);
}

impl Dispatch<zwlr_layer_surface_v1::ZwlrLayerSurfaceV1, SurfaceId> for State {
    fn event(
        state: &mut Self,
        _: &zwlr_layer_surface_v1::ZwlrLayerSurfaceV1,
        event: zwlr_layer_surface_v1::Event,
        &id: &SurfaceId,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwlr_layer_surface_v1::Event::Configure {
                serial,
                width,
                height,
            } => {
                if let Some(pane) = state.panes.get_mut(&id) {
                    let size = (
                        if width > 0 { width } else { pane.size.0 },
                        if height > 0 { height } else { pane.size.1 },
                    );
                    pane.unacked = Some(serial);
                    if pane.answers(size) {
                        pane.settle(size, &mut state.changes, id);
                    } else {
                        pane.size = size;
                    }
                }
            }
            zwlr_layer_surface_v1::Event::Closed => state.lose(id),
            _ => {}
        }
    }
}

impl Dispatch<wl_callback::WlCallback, AskedSize> for State {
    fn event(
        state: &mut Self,
        _: &wl_callback::WlCallback,
        event: wl_callback::Event,
        &AskedSize(id, asked): &AskedSize,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_callback::Event::Done { .. } = event
            && let Some(pane) = state.panes.get_mut(&id)
            && pane.asked == Some(asked)
        {
            pane.settle(pane.size, &mut state.changes, id);
        }
    }
}

wayland_client::delegate_noop!(State: zwlr_layer_shell_v1::ZwlrLayerShellV1);
