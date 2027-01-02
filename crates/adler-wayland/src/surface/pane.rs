use kestrel_protocols::alert_shell::client::kestrel_alert_sheet_v1::KestrelAlertSheetV1;
use kestrel_protocols::decoration::client::kestrel_decoration_v1::KestrelDecorationV1;
use kestrel_protocols::glass::client::{kestrel_glass_manager_v1, kestrel_glass_v1};
use kestrel_protocols::window::client::kestrel_window_manager_v1::KestrelWindowManagerV1;
use kestrel_protocols::window_preview::client::kestrel_window_preview_manager_v1::KestrelWindowPreviewManagerV1;
use wayland_client::protocol::{wl_compositor, wl_seat, wl_surface};
use wayland_client::{Proxy, QueueHandle};
use wayland_protocols::ext::background_effect::v1::client::ext_background_effect_manager_v1;
use wayland_protocols::wp::fractional_scale::v1::client::{
    wp_fractional_scale_manager_v1, wp_fractional_scale_v1,
};
use wayland_protocols::wp::linux_dmabuf::zv1::client::zwp_linux_dmabuf_v1;
use wayland_protocols::wp::linux_drm_syncobj::v1::client::wp_linux_drm_syncobj_manager_v1;
use wayland_protocols::wp::viewporter::client::{wp_viewport, wp_viewporter};
use wayland_protocols::xdg::shell::client::xdg_wm_base;

use crate::state::State;
use crate::surface::glass::{Glass, GlassArea, GlassDrop, GlassLens, GlassRole};
use crate::surface::present::Buffers;
use crate::surface::previews::Previews;
use crate::surface::role::layer::{OwnLayer, RoleSurface};
use crate::surface::role::popup::PopupObjects;
use wayland_protocols::wp::linux_drm_syncobj::v1::client::wp_linux_drm_syncobj_surface_v1::WpLinuxDrmSyncobjSurfaceV1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SurfaceId(pub u32);

pub struct Frame {
    pub buffer: u32,
    pub acquire: u64,
    pub release: u64,
    pub extent: (u32, u32),
}

impl SurfaceId {
    pub const MAIN: Self = Self(0);
}

pub(crate) struct Globals {
    pub(crate) compositor: wl_compositor::WlCompositor,
    pub(crate) viewporter: wp_viewporter::WpViewporter,
    pub(crate) scales: wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1,
    pub(crate) dmabuf: zwp_linux_dmabuf_v1::ZwpLinuxDmabufV1,
    pub(crate) syncobj: wp_linux_drm_syncobj_manager_v1::WpLinuxDrmSyncobjManagerV1,
    pub(crate) effects: Option<ext_background_effect_manager_v1::ExtBackgroundEffectManagerV1>,
    pub(crate) kestrel_glass: Option<kestrel_glass_manager_v1::KestrelGlassManagerV1>,
    pub(crate) window_manager: Option<KestrelWindowManagerV1>,
    pub(crate) window_previews: Option<KestrelWindowPreviewManagerV1>,
    pub(crate) wm_base: Option<xdg_wm_base::XdgWmBase>,
    pub(crate) seat: wl_seat::WlSeat,
}

pub(crate) struct Pane {
    pub(crate) surface: wl_surface::WlSurface,
    viewport: wp_viewport::WpViewport,
    fractional_scale: wp_fractional_scale_v1::WpFractionalScaleV1,
    glass: Option<Glass>,
    surface_sync: WpLinuxDrmSyncobjSurfaceV1,
    pub(crate) popup: Option<PopupObjects>,
    pub(crate) decoration: Option<(KestrelDecorationV1, u32)>,
    pub(crate) role: Option<RoleSurface>,
    pub(crate) sheet: Option<(KestrelAlertSheetV1, u32)>,
    pub(crate) layer: Option<OwnLayer>,
    pub(crate) previews: Previews,
}

impl Pane {
    pub(crate) fn new(
        globals: &Globals,
        id: SurfaceId,
        role: GlassRole,
        qh: &QueueHandle<State>,
    ) -> Self {
        let surface = globals.compositor.create_surface(qh, ());
        let viewport = globals.viewporter.get_viewport(&surface, qh, ());
        let fractional_scale = globals.scales.get_fractional_scale(&surface, qh, id);
        let surface_sync = globals.syncobj.get_surface(&surface, qh, ());
        let glass = globals.effects.as_ref().map(|effects| {
            let effect = effects.get_background_effect(&surface, qh, ());
            let glass = globals.kestrel_glass.as_ref().map(|manager| {
                let glass = manager.get_glass(&surface, qh, id);
                match role {
                    GlassRole::Window => {}
                    GlassRole::Transient => glass.set_role(kestrel_glass_v1::Role::Transient),
                    GlassRole::Taskbar => glass.set_role(kestrel_glass_v1::Role::Taskbar),
                }
                glass
            });
            Glass::new(effect, glass)
        });
        Self {
            surface,
            viewport,
            fractional_scale,
            glass,
            surface_sync,
            popup: None,
            decoration: None,
            role: None,
            sheet: None,
            layer: None,
            previews: Previews::default(),
        }
    }

    pub(crate) fn set_glass(
        &mut self,
        areas: &[GlassArea],
        lenses: &[GlassLens],
        drop: Option<GlassDrop>,
        opacity: f32,
        globals: &Globals,
        qh: &QueueHandle<State>,
    ) -> bool {
        self.glass.as_mut().is_some_and(|glass| {
            glass.set_region(areas, lenses, drop, opacity, &globals.compositor, qh)
        })
    }

    pub(crate) fn request_frame(&self, id: SurfaceId, qh: &QueueHandle<State>) {
        self.surface.frame(qh, id);
        self.surface.commit();
    }

    pub(crate) fn acknowledge(&self, serial: u32) {
        let own = self.layer.as_ref().map(|layer| &layer.surface);
        if let Some(surface) = own.or_else(|| self.role.as_ref()?.layer()) {
            surface.ack_configure(serial);
        }
    }

    pub(crate) fn is_role_layer(&self) -> bool {
        matches!(self.role, Some(RoleSurface::Layer(_)))
    }

    pub(crate) fn commit(&self) {
        self.surface.commit();
    }

    pub(crate) fn present(
        &self,
        id: SurfaceId,
        size: (u32, u32),
        frame: Frame,
        buffers: &Buffers,
        damage: &[[i32; 4]],
        qh: &QueueHandle<State>,
    ) {
        self.surface.attach(
            Some(buffers.attach(
                &self.surface_sync,
                frame.buffer,
                frame.acquire,
                frame.release,
            )),
            0,
            0,
        );
        for &[x, y, width, height] in damage {
            self.surface.damage_buffer(x, y, width, height);
        }
        let (width, height) = frame.extent;
        self.viewport
            .set_source(0.0, 0.0, f64::from(width), f64::from(height));
        self.viewport.set_destination(size.0 as i32, size.1 as i32);
        self.surface.frame(qh, id);
        self.surface.commit();
    }

    pub(crate) fn destroy(mut self) {
        if let Some(popup) = self.popup.take() {
            popup.destroy();
        }
        if let Some((decoration, _)) = self.decoration.take() {
            decoration.destroy();
        }
        if let Some(role) = self.role.take() {
            role.destroy();
        }
        if let Some((sheet, _)) = self.sheet.take() {
            sheet.destroy();
        }
        if let Some(layer) = self.layer.take() {
            layer.surface.destroy();
        }
        if let Some(glass) = self.glass.take() {
            glass.destroy();
        }
        std::mem::take(&mut self.previews).destroy();
        self.surface_sync.destroy();
        self.viewport.destroy();
        self.fractional_scale.destroy();
        self.surface.destroy();
    }

    pub(crate) fn object(&self) -> wayland_client::backend::ObjectId {
        self.surface.id()
    }
}
