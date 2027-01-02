mod damage;
mod display;
mod geometry;
mod join;
mod node;
mod picture;
mod pose;
mod region;
mod scene;
mod shape;
mod surface;
mod text;

use adler_text::GlyphAtlas;
use taffy::NodeId;

use crate::element::ResolvedTypography;
use crate::input::{Group, Pointed};
use crate::motion::{Affine, DropFrame, Motions};
use crate::pictures::Shown;
use crate::{Color, Pictures, Scene};
pub(crate) use damage::DamageTracker;
pub use display::{
    Batch, BatchKind, Curve, DisplayList, GlassArea, GlassDrop, GlassMaterial, GlassScheme,
    GlyphQuad, ImageQuad, LensArea, PopupJoin, PreviewArea, Quad, Rounding,
};
use geometry::{area, reach, spread_of};
pub(crate) use geometry::{grown, pixels};
pub(crate) use picture::fitted;
pub(crate) use pose::pose_of;
pub use region::Region;

pub(crate) struct Painter<'a> {
    pub(crate) scene: &'a Scene,
    pub(crate) scale: f32,
    pub(crate) atlas: &'a mut GlyphAtlas,
    pub(crate) damage: &'a mut DamageTracker,
    pub(crate) motions: &'a mut Motions,
    pub(crate) pictures: &'a mut Pictures,
    pub(crate) shown: &'a mut foldhash::HashMap<NodeId, Shown>,
    pub(crate) visible: &'a mut foldhash::HashSet<NodeId>,
    pub(crate) pointer: Pointed,
    pub(crate) frame: Option<(NodeId, [f32; 2])>,
    pub(crate) height: f32,
    pub(crate) glass_material: GlassMaterial,
    pub(crate) list: DisplayList,
    pub(crate) popup: Option<DropFrame>,
    pub(crate) lifted: Option<(NodeId, Placement)>,
    pub(crate) lifted_lens: Option<usize>,
}

#[derive(Clone, Copy)]
pub(crate) struct Placement {
    pub(crate) origin: (f32, f32),
    pub(crate) affine: Affine,
    pub(crate) nudged: (f32, f32),
    pub(crate) opacity: f32,
    pub(crate) group: Group,
    pub(crate) typography: ResolvedTypography,
}

pub(crate) struct Drawn {
    pub(crate) affine: Affine,
    pub(crate) opacity: f32,
}

impl Drawn {
    pub(crate) fn fade(&self, color: Color) -> [f32; 4] {
        color.premultiplied().map(|channel| channel * self.opacity)
    }
}

pub(crate) const UNTINTED: [f32; 4] = [-1.0; 4];
pub(crate) const UNSHADOWED: [f32; 4] = [0.0; 4];

impl Painter<'_> {
    pub(super) fn logical(&self, clip: Region) -> Region {
        Region::new(
            (clip.x0 as f32 / self.scale).floor() as i32,
            (clip.y0 as f32 / self.scale).floor() as i32,
            (clip.x1 as f32 / self.scale).ceil() as i32,
            (clip.y1 as f32 / self.scale).ceil() as i32,
        )
    }
}

pub(crate) fn clips(scene: &Scene, id: NodeId) -> bool {
    scene
        .tree
        .style(id)
        .is_ok_and(|style| style.overflow.y != taffy::Overflow::Visible)
}
