use std::hash::{BuildHasher, Hash, Hasher};

use foldhash::HashMap;
use foldhash::fast::FixedState;
use taffy::NodeId;

use crate::motion::bounds;
use crate::{BatchKind, DisplayList, Region};

struct Painted {
    bounds: Region,
    signature: u64,
    generation: u64,
}

#[derive(Default)]
pub(crate) struct DamageTracker {
    painted: HashMap<NodeId, Painted>,
    generation: u64,
    atlas_epoch: u64,
}

pub(crate) struct NodeMark {
    quads: usize,
    glyphs: usize,
    images: usize,
    curves: usize,
    batches: usize,
}

impl DamageTracker {
    pub(crate) fn begin(&mut self, atlas_epoch: u64) {
        self.atlas_epoch = atlas_epoch;
        self.generation += 1;
    }

    pub(crate) fn knows(&self, id: NodeId) -> bool {
        self.painted.contains_key(&id)
    }

    pub(crate) fn mark(list: &DisplayList) -> NodeMark {
        NodeMark {
            quads: list.quads.len(),
            glyphs: list.glyphs.len(),
            images: list.images.len(),
            curves: list.curves.len(),
            batches: list.batches.len(),
        }
    }

    /// What a node covers beyond its own marks reports its changes by itself, unless it moves or fades.
    pub(crate) fn record(
        &mut self,
        id: NodeId,
        mark: NodeMark,
        covered: Option<([f32; 4], f32)>,
        list: &mut DisplayList,
    ) {
        let quads = &list.quads[mark.quads..];
        let glyphs = &list.glyphs[mark.glyphs..];
        let images = &list.images[mark.images..];
        let curves = &list.curves[mark.curves..];
        let mut hasher = FixedState::default().build_hasher();
        bytemuck::cast_slice::<_, u8>(quads).hash(&mut hasher);
        if let Some(join) = &list.join
            && quads.iter().any(|quad| quad.shape[0] < 0.0)
        {
            bytemuck::bytes_of(join).hash(&mut hasher);
        }
        bytemuck::cast_slice::<_, u8>(glyphs).hash(&mut hasher);
        if !glyphs.is_empty() {
            self.atlas_epoch.hash(&mut hasher);
        }
        bytemuck::cast_slice::<_, u8>(images).hash(&mut hasher);
        if !images.is_empty() {
            let start_image = mark.images as u32;
            for batch in list
                .batches
                .get(mark.batches.saturating_sub(1)..)
                .unwrap_or_default()
            {
                if let BatchKind::Image(id) = batch.kind
                    && batch.start + batch.count > start_image
                {
                    id.hash(&mut hasher);
                }
            }
        }
        bytemuck::cast_slice::<_, u8>(curves).hash(&mut hasher);
        if let Some((rect, opacity)) = covered {
            bytemuck::bytes_of(&rect).hash(&mut hasher);
            opacity.to_bits().hash(&mut hasher);
        }
        list.clip.hash(&mut hasher);
        bytemuck::bytes_of(&list.rounding).hash(&mut hasher);
        let signature = hasher.finish();
        let bounds = quads
            .iter()
            .map(|quad| bounds(quad.rect, [quad.shape[2], quad.shape[3]]))
            .chain(
                glyphs
                    .iter()
                    .map(|glyph| bounds(glyph.rect, [glyph.turn[0], glyph.turn[1]])),
            )
            .chain(
                images
                    .iter()
                    .map(|image| bounds(image.rect, [image.shape[2], image.shape[3]])),
            )
            .chain(
                curves
                    .iter()
                    .map(|curve| bounds(curve.rect, [curve.shape[2], curve.shape[3]])),
            )
            .chain(covered.map(|(rect, _)| rect))
            .map(Region::covering)
            .fold(Region::default(), Region::union)
            .within(list.clip);

        let generation = self.generation;
        match self.painted.get_mut(&id) {
            Some(previous) if previous.signature == signature => previous.generation = generation,
            Some(previous) => {
                list.damage.push(previous.bounds);
                if previous.bounds != bounds {
                    list.damage.push(bounds);
                }
                *previous = Painted {
                    bounds,
                    signature,
                    generation,
                };
            }
            None => {
                list.damage.push(bounds);
                self.painted.insert(
                    id,
                    Painted {
                        bounds,
                        signature,
                        generation,
                    },
                );
            }
        }
    }

    pub(crate) fn finish(&mut self, list: &mut DisplayList) {
        let generation = self.generation;
        self.painted.retain(|_, painted| {
            let alive = painted.generation == generation;
            if !alive {
                list.damage.push(painted.bounds);
            }
            alive
        });
        list.damage.retain(|region| !region.is_empty());
    }
}
