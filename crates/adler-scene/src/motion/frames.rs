use std::time::Instant;

use taffy::{NodeId, TraversePartialTree};

use super::{Affine, DropFrame, Pose, Resize};
use crate::{Node, Scene};

impl Scene {
    fn popup_holder(&self, root: Node) -> Option<NodeId> {
        (self.tree.child_count(root.0) > 0).then(|| self.tree.get_child_id(root.0, 0))
    }

    pub fn animating(&self, root: Node) -> bool {
        let surface = self.surface(root);
        surface.fluid.as_ref().is_some_and(|fluid| fluid.moving())
            || surface.tap.is_some()
            || surface.motions.moving()
            || surface.frame.as_ref().is_some_and(Resize::moving)
            || self.drawings_move(root.0)
    }

    pub fn resizing(&self, root: Node) -> bool {
        self.surface(root)
            .frame
            .as_ref()
            .is_some_and(Resize::moving)
    }

    pub fn frame_size(&mut self, root: Node) -> (f32, f32) {
        let (width, height) = self.content_size(root);
        let still = self.still || self.reduced;
        let surface = self.surface(root);
        let forming = surface.popup.is_some_and(|popup| popup.fluid.is_some())
            && surface
                .fluid
                .as_ref()
                .and_then(|fluid| fluid.shown)
                .is_none_or(|frame| {
                    frame.opacity < 1.0 && self.popup_holder(root) == Some(frame.holder)
                });
        let surface = self.surface_mut(root);
        if still || (forming && !surface.frame.as_ref().is_some_and(Resize::moving)) {
            surface.frame = None;
        }
        let frame = surface
            .frame
            .get_or_insert_with(|| Resize::at([width, height]));
        let [width, height] = frame.advance([width, height], Instant::now());
        (width, height)
    }

    pub(crate) fn popup_frame(&mut self, root: Node, scale: f32) -> Option<DropFrame> {
        let surface = self.roots.get(&root.0)?;
        let mut placement = surface.popup?;
        let open = placement.fluid?;
        let owner = surface.owner?;
        let anchor = self.rect(Node(owner))?;
        let holder = self.popup_holder(root)?;
        let visual = &self.tree.get_node_context(holder)?.visual;
        let radius = self.rounded(visual, visual.radius);
        if !visual.glass && placement.gap > 0.0 {
            placement.from_center = true;
        }
        let mut rect = self.rect(Node(holder))?;
        let replaced = surface
            .fluid
            .as_ref()
            .and_then(|fluid| fluid.shown)
            .is_some_and(|frame| frame.holder != holder);
        let width = rect[2];
        if let Some(frame) = &surface.frame {
            let size = self.tree.layout(root.0).ok()?.size;
            rect[2] = (rect[2] + frame.shown[0] - size.width).max(0.0);
            rect[3] = (rect[3] + frame.shown[1] - size.height).max(0.0);
        }
        if replaced {
            self.anchor_popup(root, Node(owner), anchor);
        }
        let instant = self.still || self.reduced;
        let fluid = self
            .surface_mut(root)
            .fluid
            .get_or_insert_with(Box::default);
        let progress = fluid.progress(open, instant);
        let mut frame = fluid.frame(holder, placement, anchor, rect, radius, progress);
        if placement.sheet && width != rect[2] {
            let center = Pose::new((rect[2] - width) * 0.5, 0.0, 1.0, 0.0, 1.0);
            frame.content = frame.content.then(Affine::around((0.0, 0.0), center));
        }
        if !fluid.moving() {
            frame.content = frame.content.on_pixels(scale);
        }
        fluid.shown = Some(frame);
        Some(frame)
    }
}
