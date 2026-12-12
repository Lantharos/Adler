use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

use taffy::NodeId;

use crate::{DisplayList, Region};

struct Painted {
    bounds: Region,
    signature: u64,
    generation: u64,
}

#[derive(Default)]
pub(crate) struct DamageTracker {
    painted: HashMap<NodeId, Painted>,
    generation: u64,
}

pub(crate) struct NodeMark {
    quads: usize,
    glyphs: usize,
}

impl DamageTracker {
    pub(crate) fn begin(&mut self) {
        self.generation += 1;
    }

    pub(crate) fn mark(list: &DisplayList) -> NodeMark {
        NodeMark {
            quads: list.quads.len(),
            glyphs: list.glyphs.len(),
        }
    }

    pub(crate) fn record(&mut self, id: NodeId, mark: NodeMark, list: &mut DisplayList) {
        let quads = &list.quads[mark.quads..];
        let glyphs = &list.glyphs[mark.glyphs..];
        let mut hasher = DefaultHasher::new();
        bytemuck::cast_slice::<_, u8>(quads).hash(&mut hasher);
        bytemuck::cast_slice::<_, u8>(glyphs).hash(&mut hasher);
        let signature = hasher.finish();
        let bounds = quads
            .iter()
            .map(|quad| quad.rect)
            .chain(glyphs.iter().map(|glyph| glyph.rect))
            .map(Region::covering)
            .fold(Region::default(), Region::union);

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
