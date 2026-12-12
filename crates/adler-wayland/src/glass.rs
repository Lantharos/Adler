use wayland_client::protocol::wl_compositor;
use wayland_client::{Connection, Dispatch, QueueHandle, WEnum, delegate_noop};
use wayland_protocols::ext::background_effect::v1::client::{
    ext_background_effect_manager_v1, ext_background_effect_surface_v1,
};

use crate::state::State;

use kestrel_protocols::glass::client::{kestrel_glass_manager_v1, kestrel_glass_v1};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GlassMaterial {
    #[default]
    Luca,
    Maris,
}

pub(crate) struct Glass {
    effect: ext_background_effect_surface_v1::ExtBackgroundEffectSurfaceV1,
    _glass: Option<kestrel_glass_v1::KestrelGlassV1>,
    region: Vec<[i32; 4]>,
}

impl Glass {
    pub(crate) fn new(
        effect: ext_background_effect_surface_v1::ExtBackgroundEffectSurfaceV1,
        glass: Option<kestrel_glass_v1::KestrelGlassV1>,
    ) -> Self {
        Self {
            effect,
            _glass: glass,
            region: Vec::new(),
        }
    }

    pub(crate) fn set_region(
        &mut self,
        rects: &[[i32; 4]],
        compositor: &wl_compositor::WlCompositor,
        qh: &QueueHandle<State>,
    ) {
        if self.region == rects {
            return;
        }
        self.region = rects.to_vec();
        if rects.is_empty() {
            self.effect.set_blur_region(None);
            return;
        }
        let region = compositor.create_region(qh, ());
        for &[x, y, width, height] in rects {
            region.add(x, y, width, height);
        }
        self.effect.set_blur_region(Some(&region));
        region.destroy();
    }
}

impl Dispatch<kestrel_glass_v1::KestrelGlassV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &kestrel_glass_v1::KestrelGlassV1,
        event: kestrel_glass_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let kestrel_glass_v1::Event::Material {
            material: WEnum::Value(material),
        } = event
        else {
            return;
        };
        let material = match material {
            kestrel_glass_v1::Material::Maris => GlassMaterial::Maris,
            _ => GlassMaterial::Luca,
        };
        if state.glass_material != material {
            state.glass_material = material;
            state.changes.material = true;
        }
    }
}

delegate_noop!(State: ignore ext_background_effect_manager_v1::ExtBackgroundEffectManagerV1);
delegate_noop!(State: ext_background_effect_surface_v1::ExtBackgroundEffectSurfaceV1);
delegate_noop!(State: kestrel_glass_manager_v1::KestrelGlassManagerV1);
delegate_noop!(State: wayland_client::protocol::wl_region::WlRegion);
