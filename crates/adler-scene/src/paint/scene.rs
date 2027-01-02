use adler_text::GlyphAtlas;

use super::{Painter, Placement};
use crate::element::ResolvedTypography;
use crate::input::Group;
use crate::motion::{Affine, DropFrame};
use crate::{DisplayList, Node, Pictures, Scene};

impl Scene {
    pub fn paint(
        &mut self,
        root: Node,
        scale: f32,
        atlas: &mut GlyphAtlas,
        pictures: &mut Pictures,
    ) -> DisplayList {
        let popup = self.popup_frame(root, scale);
        self.prepare_inks(root.0, scale);
        self.surface_mut(root).changed = false;
        atlas.maintain();
        self.prepare_grids(root.0, atlas);
        self.prepare_drawings(root.0, atlas);
        let mut list = self.paint_once(root, scale, atlas, pictures, popup);
        let finished = pictures.wait();
        let arrived = self.pictures_finished(&finished);
        if arrived.iter().any(|&id| self.root_of(Node(id)) != root) {
            pictures.wake();
        }
        let changed = std::mem::take(&mut self.surface_mut(root).changed);
        if changed || atlas.overflowed() {
            let missed = std::mem::take(&mut list.damage);
            atlas.maintain();
            self.prepare_grids(root.0, atlas);
            self.prepare_drawings(root.0, atlas);
            list = self.paint_once(root, scale, atlas, pictures, popup);
            list.damage.extend(missed);
        }
        self.settle_inks(root.0);
        self.settle_grids(root.0);
        self.settle_drawings(root.0);
        self.settle_screens(root);
        list
    }

    fn paint_once(
        &mut self,
        root: Node,
        scale: f32,
        atlas: &mut GlyphAtlas,
        pictures: &mut Pictures,
        popup: Option<DropFrame>,
    ) -> DisplayList {
        let laid_out = self
            .tree
            .layout(root.0)
            .expect("scene was laid out before painting")
            .size
            .height;
        let hovered = [self.pointer.hovered, self.other.hovered];
        let animate = !self.still && !self.reduced;
        let still = self.still;
        let surface = self.surface_mut(root);
        surface
            .tap
            .take_if(|tap| !animate || !hovered.contains(&Some(tap.node)) || !tap.active());
        let tap = surface.tap.as_ref().map(|tap| tap.node);
        let frame = surface.frame.as_ref().map(|frame| (root.0, frame.shown));
        let height = frame.map_or(laid_out, |(_, size)| size[1]);
        let glass_material = surface.glass_material;
        let mut visible = std::mem::take(&mut surface.visible);
        visible.clear();
        let mut damage = std::mem::take(&mut surface.damage);
        let mut motions = std::mem::take(&mut surface.motions);
        damage.begin(atlas.epoch());
        motions.begin(still);
        let mut shown = std::mem::take(&mut self.shown_pictures);
        let mut painter = Painter {
            scene: self,
            scale,
            atlas,
            damage: &mut damage,
            motions: &mut motions,
            pictures,
            shown: &mut shown,
            visible: &mut visible,
            pointer: self.pointed(tap),
            frame,
            height,
            glass_material,
            popup,
            lifted: None,
            lifted_lens: None,
            list: DisplayList::default(),
        };
        painter.node(
            root.0,
            Placement {
                origin: (0.0, 0.0),
                affine: Affine::IDENTITY,
                nudged: (0.0, 0.0),
                opacity: 1.0,
                group: Group::default(),
                typography: ResolvedTypography::default(),
            },
        );
        let mut list = painter.list;
        damage.finish(&mut list);
        motions.finish();
        self.shown_pictures = shown;
        let surface = self.surface_mut(root);
        surface.visible = visible;
        surface.damage = damage;
        surface.motions = motions;
        list
    }
}
