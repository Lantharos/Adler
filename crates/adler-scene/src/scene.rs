use std::collections::HashMap;
use std::time::Instant;

use adler_text::{GlyphAtlas, TextLayout, TextSpan, TextSystem};
use taffy::prelude::TaffyMaxContent;
use taffy::{AvailableSpace, NodeId, Size, Style, TaffyTree, TraversePartialTree};

use crate::buttons::Grab;
use crate::damage::DamageTracker;
use crate::element::States;
use crate::graph::GraphView;
use crate::grid::{Grid, GridFit, GridView};
use crate::ink::{Ink, Inked, Pen};
use crate::interaction::Group;
use crate::motion::{Affine, DropFrame, Fluid, Motions, Pose, Resize};
use crate::paint::{Painter, Placement};
use crate::pictures::Shown;
use crate::pointer::{Drag, Tap};
use crate::popup::PopupPlacement;
use crate::screen::{Screen, ScreenView};
use crate::selection::Selecting;
use crate::typography::{ResolvedTypography, share_of_room};
use crate::{Color, DisplayList, GlassMaterial, Motion, Picture, Pictures, Typography, Visual};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Node(pub(crate) NodeId);

pub(crate) struct Text {
    pub(crate) content: String,
    pub(crate) spans: Vec<TextSpan>,
    pub(crate) colors: Vec<Option<Color>>,
    pub(crate) layout: Option<TextLayout>,
    pub(crate) offset: [f32; 2],
}

pub(crate) struct NodeData {
    pub(crate) accessibility: Option<Box<crate::Accessibility>>,
    pub(crate) visual: Visual,
    pub(crate) states: States,
    pub(crate) typography: Typography,
    pub(crate) text: Option<Text>,
    pub(crate) image: Option<Picture>,
    pub(crate) motion: Motion,
    pub(crate) preview: Option<u32>,
    pub(crate) ink: Option<Box<Ink>>,
    pub(crate) grid: Option<GridView>,
    pub(crate) screen: Option<ScreenView>,
    pub(crate) graph: Option<Box<GraphView>>,
    pub(crate) spills: bool,
}

#[derive(Default)]
pub(crate) struct Root {
    pub(crate) owner: Option<NodeId>,
    pub(crate) popup: Option<PopupPlacement>,
    pub(crate) decorates: Option<u32>,
    pub(crate) sheet: Option<(u32, u32)>,
    pub(crate) covers: Option<u32>,
    pub(crate) layer: Option<(u32, crate::LayerPlacement)>,
    pub(crate) tap: Option<Tap>,
    visible: foldhash::HashSet<NodeId>,
    damage: DamageTracker,
    pub(crate) motions: Motions,
    frame: Option<Resize>,
    pub(crate) fluid: Option<Box<Fluid>>,
    size: Option<(f32, f32)>,
    needs_layout: bool,
    changed: bool,
    glass_material: GlassMaterial,
}

impl Root {
    pub(crate) fn new(owner: Option<NodeId>) -> Self {
        Self {
            owner,
            needs_layout: true,
            changed: true,
            ..Self::default()
        }
    }
}

#[derive(Default)]
pub(crate) struct OtherPointer {
    pub(crate) file_target: Option<NodeId>,
    pub(crate) files_at: Option<(Node, [f32; 2])>,
    pub(crate) hovered: Option<NodeId>,
    pub(crate) pressed: Option<NodeId>,
    pub(crate) pointer_at: Option<(Node, [f32; 2])>,
    pub(crate) drag: Option<Drag>,
    pub(crate) grab: Option<Grab>,
    pub(crate) inking: Option<NodeId>,
    pub(crate) pen: Option<Pen>,
}

pub struct Scene {
    pub(crate) other: OtherPointer,
    pub(crate) tree: TaffyTree<NodeData>,
    pub(crate) root: NodeId,
    pub(crate) roots: HashMap<NodeId, Root>,
    pub(crate) text_nodes: Vec<NodeId>,
    pub(crate) shown_pictures: foldhash::HashMap<NodeId, Shown>,
    pub(crate) hovered: Option<NodeId>,
    pub(crate) pressed: Option<NodeId>,
    pub(crate) pointer_at: Option<(Node, [f32; 2])>,
    pub(crate) drag: Option<Drag>,
    pub(crate) grab: Option<Grab>,
    pub(crate) file_target: Option<NodeId>,
    pub(crate) files_at: Option<(Node, [f32; 2])>,
    pub(crate) layout_listeners: Vec<NodeId>,
    pub(crate) visibility: HashMap<NodeId, Option<bool>>,
    pub(crate) placed: Vec<NodeId>,
    pub(crate) reported: HashMap<NodeId, [f32; 2]>,
    pub(crate) ink_nodes: Vec<NodeId>,
    pub(crate) grid_nodes: Vec<NodeId>,
    pub(crate) grids: HashMap<u32, Grid>,
    pub(crate) grid_fits: HashMap<NodeId, GridFit>,
    pub(crate) new_grid_fits: Vec<(Node, GridFit)>,
    pub(crate) screen_nodes: Vec<NodeId>,
    pub(crate) screens: HashMap<u32, Screen>,
    pub(crate) drawn_screens: Vec<u32>,
    pub(crate) inking: Option<NodeId>,
    pub(crate) inked: Vec<(Node, Inked)>,
    pub(crate) pen: Option<Pen>,
    pub(crate) focus: Option<NodeId>,
    pub(crate) ring: Option<(NodeId, Color)>,
    pub(crate) selecting: Selecting,
    pub(crate) hovered_span: Option<(NodeId, u32)>,
    pub(crate) touching: bool,
    still: bool,
    pub(crate) reduced: bool,
    square: bool,
    blurs: bool,
}

impl Scene {
    pub fn new(layout: Style, visual: Visual) -> Self {
        let mut tree = TaffyTree::new();
        let root = tree
            .new_leaf_with_context(
                layout,
                NodeData {
                    visual,
                    states: States::default(),
                    typography: Typography::default(),
                    text: None,
                    image: None,
                    motion: Motion::default(),
                    preview: None,
                    accessibility: None,
                    ink: None,
                    grid: None,
                    screen: None,
                    graph: None,
                    spills: false,
                },
            )
            .expect("a fresh tree accepts its root");
        Self {
            tree,
            root,
            roots: HashMap::from([(root, Root::new(None))]),
            text_nodes: Vec::new(),
            shown_pictures: Default::default(),
            other: Default::default(),
            hovered: None,
            pressed: None,
            pointer_at: None,
            drag: None,
            grab: None,
            file_target: None,
            files_at: None,
            layout_listeners: Vec::new(),
            visibility: HashMap::new(),
            placed: Vec::new(),
            reported: HashMap::new(),
            ink_nodes: Vec::new(),
            grid_nodes: Vec::new(),
            grids: HashMap::new(),
            grid_fits: HashMap::new(),
            new_grid_fits: Vec::new(),
            screen_nodes: Vec::new(),
            screens: HashMap::new(),
            drawn_screens: Vec::new(),
            inking: None,
            inked: Vec::new(),
            pen: None,
            focus: None,
            ring: None,
            selecting: Default::default(),
            hovered_span: None,
            touching: false,
            still: false,
            reduced: false,
            square: false,
            blurs: true,
        }
    }

    pub fn swap_pointers(&mut self) {
        use std::mem::swap;
        swap(&mut self.hovered, &mut self.other.hovered);
        swap(&mut self.pressed, &mut self.other.pressed);
        swap(&mut self.pointer_at, &mut self.other.pointer_at);
        swap(&mut self.file_target, &mut self.other.file_target);
        swap(&mut self.files_at, &mut self.other.files_at);
        swap(&mut self.drag, &mut self.other.drag);
        swap(&mut self.grab, &mut self.other.grab);
        swap(&mut self.inking, &mut self.other.inking);
        swap(&mut self.pen, &mut self.other.pen);
    }

    pub fn root(&self) -> Node {
        Node(self.root)
    }

    pub fn set_still(&mut self, still: bool) {
        self.still = still;
    }

    pub fn set_reduced(&mut self, reduced: bool) {
        self.reduced = reduced;
    }

    pub fn set_square(&mut self, square: bool) {
        if self.square != square {
            self.square = square;
            for surface in self.roots.values_mut() {
                surface.changed = true;
            }
        }
    }

    /// Whether the compositor blurs what is behind glass. Where it doesn't, glass is solid.
    pub fn set_blurs(&mut self, blurs: bool) {
        if self.blurs != blurs {
            self.blurs = blurs;
            for surface in self.roots.values_mut() {
                surface.changed = true;
            }
        }
    }

    pub(crate) fn backed(&self, visual: &Visual) -> Color {
        let see_through = self.blurs || !visual.glass || visual.glass_shade.is_some();
        if see_through || visual.background.a == 0.0 {
            visual.background
        } else {
            visual.background.with_alpha(1.0)
        }
    }

    pub(crate) fn rounded(&self, visual: &Visual, radius: f32) -> f32 {
        if self.square && !visual.round {
            0.0
        } else {
            radius
        }
    }

    pub fn set_glass_material(&mut self, root: Node, material: GlassMaterial) {
        let surface = self.surface_mut(root);
        if surface.glass_material != material {
            surface.glass_material = material;
            surface.changed = true;
        }
    }

    pub fn root_of(&self, node: Node) -> Node {
        Node(self.top(node.0))
    }

    pub(crate) fn top(&self, id: NodeId) -> NodeId {
        std::iter::successors(Some(id), |&id| self.tree.parent(id))
            .last()
            .expect("the chain starts with the node itself")
    }

    pub(crate) fn touch(&mut self, id: NodeId) {
        let top = self.top(id);
        if let Some(root) = self.roots.get_mut(&top) {
            root.changed = true;
        }
    }

    pub(crate) fn touch_layout(&mut self, id: NodeId) {
        let top = self.top(id);
        if let Some(root) = self.roots.get_mut(&top) {
            root.needs_layout = true;
        }
    }

    fn surface(&self, root: Node) -> &Root {
        self.roots
            .get(&root.0)
            .expect("the node is a root of this scene")
    }

    pub fn is_root(&self, node: Node) -> bool {
        self.roots.contains_key(&node.0)
    }

    fn surface_mut(&mut self, root: Node) -> &mut Root {
        self.roots
            .get_mut(&root.0)
            .expect("the node is a root of this scene")
    }

    pub fn animating(&self, root: Node) -> bool {
        let surface = self.surface(root);
        surface.fluid.as_ref().is_some_and(|fluid| fluid.moving())
            || surface.tap.is_some()
            || surface.motions.moving()
            || surface.frame.as_ref().is_some_and(Resize::moving)
    }

    pub fn resizing(&self, root: Node) -> bool {
        self.surface(root)
            .frame
            .as_ref()
            .is_some_and(Resize::moving)
    }

    fn popup_holder(&self, root: Node) -> Option<NodeId> {
        (self.tree.child_count(root.0) > 0).then(|| self.tree.get_child_id(root.0, 0))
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

    pub fn take_changed(&mut self, root: Node) -> bool {
        let root = self.surface_mut(root);
        std::mem::take(&mut root.changed) | root.needs_layout
    }

    pub fn content_size(&self, root: Node) -> (f32, f32) {
        let size = self.tree.layout(root.0).expect("roots are laid out").size;
        (size.width, size.height)
    }

    pub fn compute(
        &mut self,
        root: Node,
        size: Option<(f32, f32)>,
        text_system: &mut TextSystem,
    ) -> bool {
        let surface = self.surface_mut(root);
        if !surface.needs_layout && surface.size == size {
            return false;
        }
        surface.size = size;
        for index in 0..self.text_nodes.len() {
            let id = self.text_nodes[index];
            if self.top(id) != root.0 {
                continue;
            }
            let unshaped = self
                .tree
                .get_node_context(id)
                .and_then(|data| data.text.as_ref())
                .is_some_and(|text| text.layout.is_none());
            if unshaped {
                let style = self.resolved_typography(id).style;
                let text = self
                    .data_mut(Node(id))
                    .text
                    .as_mut()
                    .expect("checked above");
                text.layout = Some(text_system.layout(&text.content, style, &text.spans));
            }
        }
        let available = match size {
            Some((width, height)) => Size {
                width: AvailableSpace::Definite(width),
                height: AvailableSpace::Definite(height),
            },
            None => Size::MAX_CONTENT,
        };
        self.tree
            .compute_layout_with_measure(root.0, available, |inputs, _, data, style| {
                taffy::compute_leaf_layout(
                    inputs,
                    style,
                    |_, _| 0.0,
                    |_, available| {
                        let Some(layout) =
                            data.and_then(|data| data.text.as_mut()?.layout.as_mut())
                        else {
                            return Size::ZERO;
                        };
                        layout.fit(match available.width {
                            AvailableSpace::Definite(width) => Some(width.max(0.0)),
                            AvailableSpace::MinContent => Some(0.0),
                            AvailableSpace::MaxContent => None,
                        });
                        Size {
                            width: layout.width().ceil(),
                            height: layout.height().ceil(),
                        }
                    },
                )
            })
            .expect("layout of a valid tree succeeds");
        for index in 0..self.text_nodes.len() {
            let id = self.text_nodes[index];
            if self.top(id) != root.0 {
                continue;
            }
            let shares = share_of_room(self.tree.style(id).expect("text node has a style"));
            let room = self
                .tree
                .layout(id)
                .expect("text node is laid out")
                .content_box_size();
            if let Some(text) = self
                .tree
                .get_node_context_mut(id)
                .and_then(|data| data.text.as_mut())
                && let Some(layout) = text.layout.as_mut()
            {
                let width = match shares.x {
                    Some(_) => room.width.min(layout.natural_width().ceil()),
                    None => room.width,
                };
                layout.fit(Some(width));
                text.offset = [
                    (room.width - width) * shares.x.unwrap_or_default(),
                    (room.height - layout.height()) * shares.y.unwrap_or_default(),
                ];
            }
        }
        self.mark_spills(root.0);
        let surface = self.surface_mut(root);
        surface.needs_layout = false;
        surface.changed = true;
        true
    }

    pub(crate) fn seen(&self, id: NodeId) -> bool {
        self.roots.values().any(|root| root.visible.contains(&id))
    }

    pub fn take_visibility(&mut self) -> Vec<(Node, bool)> {
        let mut changes = Vec::new();
        for (&id, reported) in &mut self.visibility {
            let visible = self.roots.values().any(|root| root.visible.contains(&id));
            if reported.replace(visible) != Some(visible) {
                changes.push((Node(id), visible));
            }
        }
        changes
    }

    pub fn take_layouts(&mut self) -> Vec<(Node, [f32; 2])> {
        let mut changed = Vec::new();
        for &id in &self.layout_listeners {
            if self
                .roots
                .get(&self.top(id))
                .is_none_or(|root| root.needs_layout)
            {
                continue;
            }
            let Ok(layout) = self.tree.layout(id) else {
                continue;
            };
            let size = [layout.size.width, layout.size.height];
            if self.reported.insert(id, size) != Some(size) {
                changed.push((Node(id), size));
            }
        }
        changed
    }

    fn popup_frame(&mut self, root: Node, scale: f32) -> Option<DropFrame> {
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
            list = self.paint_once(root, scale, atlas, pictures, popup);
            list.damage.extend(missed);
        }
        self.settle_inks(root.0);
        self.settle_grids(root.0);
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
        let hovered = [self.hovered, self.other.hovered];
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
            pointer: self.pointer(tap),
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

    pub(crate) fn data_mut(&mut self, node: Node) -> &mut NodeData {
        self.tree
            .get_node_context_mut(node.0)
            .expect("every node carries its data")
    }
}
