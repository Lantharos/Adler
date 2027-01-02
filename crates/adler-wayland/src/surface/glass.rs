use wayland_client::protocol::wl_compositor;
use wayland_client::{Connection, Dispatch, QueueHandle, WEnum, delegate_noop};
use wayland_protocols::ext::background_effect::v1::client::{
    ext_background_effect_manager_v1, ext_background_effect_surface_v1,
};

use crate::state::State;
use crate::surface::pane::SurfaceId;

use kestrel_protocols::glass::client::{kestrel_glass_manager_v1, kestrel_glass_v1};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GlassMaterial {
    #[default]
    Luca,
    Maris,
    Rina,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GlassRole {
    #[default]
    Window,
    Transient,
    Taskbar,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlassScheme {
    Light,
    Dark,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlassArea {
    pub rect: [i32; 4],
    pub radius: i32,
    pub shade: Option<f32>,
    pub scheme: Option<GlassScheme>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlassLens {
    pub rect: [i32; 4],
    pub radius: i32,
    pub clip: [i32; 4],
    pub strength: f32,
}

pub use kestrel_glass_v1::DropSide;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GlassDrop {
    pub side: DropSide,
    pub center: i32,
    pub tip: Option<i32>,
    pub width: i32,
    pub depth: i32,
    pub progress: i32,
}

const OPAQUE: u32 = 1000;

pub(crate) struct Glass {
    effect: ext_background_effect_surface_v1::ExtBackgroundEffectSurfaceV1,
    glass: Option<kestrel_glass_v1::KestrelGlassV1>,
    areas: Vec<GlassArea>,
    lenses: Vec<GlassLens>,
    drop: Option<GlassDrop>,
    opacity: u32,
}

impl Glass {
    pub(crate) fn new(
        effect: ext_background_effect_surface_v1::ExtBackgroundEffectSurfaceV1,
        glass: Option<kestrel_glass_v1::KestrelGlassV1>,
    ) -> Self {
        Self {
            effect,
            glass,
            areas: Vec::new(),
            lenses: Vec::new(),
            drop: None,
            opacity: OPAQUE,
        }
    }

    pub(crate) fn destroy(self) {
        if let Some(glass) = self.glass {
            glass.destroy();
        }
        self.effect.destroy();
    }

    pub(crate) fn set_region(
        &mut self,
        areas: &[GlassArea],
        lenses: &[GlassLens],
        drop: Option<GlassDrop>,
        opacity: f32,
        compositor: &wl_compositor::WlCompositor,
        qh: &QueueHandle<State>,
    ) -> bool {
        let mut changed = false;
        let opacity = if areas.is_empty() {
            self.opacity
        } else {
            (opacity.min(1.0) * OPAQUE as f32).round() as u32
        };
        if self.opacity != opacity
            && let Some(glass) = &self.glass
        {
            glass.set_opacity(opacity);
            self.opacity = opacity;
            changed = true;
        }
        if self.drop != drop
            && let Some(glass) = &self.glass
        {
            if let Some(drop) = drop {
                if let Some(tip) = drop.tip {
                    glass.set_point_drop(
                        drop.side,
                        drop.center,
                        drop.width,
                        drop.depth,
                        drop.progress,
                        tip,
                    );
                } else {
                    glass.set_drop(
                        drop.side,
                        drop.center,
                        drop.width,
                        drop.depth,
                        drop.progress,
                    );
                }
            } else {
                glass.set_drop(DropSide::Top, 0, 0, 0, 0);
            }
            self.drop = drop;
            changed = true;
        }
        if self.lenses != lenses {
            self.lenses = lenses.to_vec();
            if let Some(glass) = &self.glass {
                glass.set_lenses(lensed(lenses));
                changed = true;
            }
        }
        if self.areas == areas {
            return changed;
        }
        self.areas = areas.to_vec();
        if let Some(glass) = &self.glass {
            glass.set_corners(corners(areas));
            glass.set_outlines(shaded(areas));
            glass.set_scheme(match areas.iter().find_map(|area| area.scheme) {
                Some(GlassScheme::Light) => kestrel_glass_v1::Scheme::Light,
                Some(GlassScheme::Dark) => kestrel_glass_v1::Scheme::Dark,
                None => kestrel_glass_v1::Scheme::User,
            });
        }
        if !areas.iter().any(|area| area.shade.is_none()) {
            self.effect.set_blur_region(None);
            return true;
        }
        let region = compositor.create_region(qh, ());
        for area in areas.iter().filter(|area| area.shade.is_none()) {
            let [x, y, width, height] = area.rect;
            region.add(x, y, width, height);
        }
        self.effect.set_blur_region(Some(&region));
        region.destroy();
        true
    }
}

fn corners(areas: &[GlassArea]) -> Vec<u8> {
    areas
        .iter()
        .filter(|area| area.shade.is_none() && area.radius > 0)
        .flat_map(|area| {
            let [x, y, width, height] = area.rect;
            let shape = kestrel_glass_v1::CornerShape::Squircle as i32;
            [x, y, width, height, area.radius, shape]
        })
        .flat_map(i32::to_ne_bytes)
        .collect()
}

fn lensed(lenses: &[GlassLens]) -> Vec<u8> {
    lenses
        .iter()
        .flat_map(|lens| {
            let [x, y, width, height] = lens.rect;
            let [clip_x, clip_y, clip_width, clip_height] = lens.clip;
            let shape = kestrel_glass_v1::CornerShape::Squircle as i32;
            let strength = (lens.strength * 1000.0).round() as i32;
            [
                x,
                y,
                width,
                height,
                lens.radius,
                shape,
                clip_x,
                clip_y,
                clip_width,
                clip_height,
                strength,
            ]
        })
        .flat_map(i32::to_ne_bytes)
        .collect()
}

fn shaded(outlines: &[GlassArea]) -> Vec<u8> {
    outlines
        .iter()
        .filter_map(|area| {
            let [x, y, width, height] = area.rect;
            let shade = area.shade?;
            Some([x, y, width, height, (shade * 1000.0).round() as i32])
        })
        .flatten()
        .flat_map(i32::to_ne_bytes)
        .collect()
}

impl Dispatch<ext_background_effect_manager_v1::ExtBackgroundEffectManagerV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &ext_background_effect_manager_v1::ExtBackgroundEffectManagerV1,
        event: ext_background_effect_manager_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let ext_background_effect_manager_v1::Event::Capabilities {
            flags: WEnum::Value(flags),
        } = event
        else {
            return;
        };
        state.blurs = flags.contains(ext_background_effect_manager_v1::Capability::Blur);
        state.changes.blurs = true;
    }
}

impl Dispatch<kestrel_glass_v1::KestrelGlassV1, SurfaceId> for State {
    fn event(
        state: &mut Self,
        _: &kestrel_glass_v1::KestrelGlassV1,
        event: kestrel_glass_v1::Event,
        id: &SurfaceId,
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
            kestrel_glass_v1::Material::Rina => GlassMaterial::Rina,
            _ => GlassMaterial::Luca,
        };
        if state.glass_materials.insert(*id, material) != Some(material) {
            state.changes.materials.push(*id);
        }
    }
}

delegate_noop!(State: ext_background_effect_surface_v1::ExtBackgroundEffectSurfaceV1);
delegate_noop!(State: kestrel_glass_manager_v1::KestrelGlassManagerV1);
delegate_noop!(State: wayland_client::protocol::wl_region::WlRegion);
