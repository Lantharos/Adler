use std::collections::VecDeque;
use std::time::{Duration, Instant};

use taffy::NodeId;

use super::buttons::Grab;
use super::drops::{Dragged, Over};
use crate::motion::Affine;
use crate::{Button, Listen, Node, Pen, PointerAction, Scene};

const TAP_DURATION: Duration = Duration::from_millis(65);
const DRAG_THRESHOLD: f32 = 10.0;
const VELOCITY_WINDOW: Duration = Duration::from_millis(150);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PointerEvent {
    Click(Node),
    Hover(Node, bool),
    DragStart(Node, [f32; 4]),
    DragMove(Node, [f32; 2]),
    DragEnd(Node, [f32; 2]),
    DragCancel(Node),
    Scroll(Node, [f32; 2], bool),
    Menu(Node, [f32; 2]),
    MiddleClick(Node),
    Move(Node, [f32; 2]),
    Pointer(Node, PointerAction, [f32; 2]),
    FileHover(Node, bool),
    /// Text is held over a place in a node, or no longer over it.
    TextHover(Node, Option<[f32; 2]>),
    GiveFiles(Node),
    ClickSpan(Node, u32),
    HoverSpan(Node, Option<u32>),
}

pub(crate) struct Tap {
    pub(crate) node: NodeId,
    until: Option<Instant>,
}

impl Tap {
    pub(crate) fn active(&mut self) -> bool {
        let now = Instant::now();
        now < *self.until.get_or_insert(now + TAP_DURATION)
    }
}

pub(crate) struct Drag {
    pub(crate) node: NodeId,
    start: [f32; 2],
    samples: VecDeque<(Instant, [f32; 2])>,
    moved: bool,
    kind: DragKind,
}

#[derive(Clone, Copy, PartialEq)]
enum DragKind {
    Reports,
    GivesFiles,
    Selects,
}

impl Drag {
    fn follow(&mut self, at: [f32; 2]) -> [f32; 2] {
        let now = Instant::now();
        self.samples.push_back((now, at));
        while self
            .samples
            .front()
            .is_some_and(|&(time, _)| now.duration_since(time) > VELOCITY_WINDOW)
        {
            self.samples.pop_front();
        }
        let offset = [at[0] - self.start[0], at[1] - self.start[1]];
        self.moved |= offset[0].hypot(offset[1]) >= DRAG_THRESHOLD;
        offset
    }

    fn velocity(&self) -> [f32; 2] {
        let (Some(&(first, from)), Some(&(last, to))) = (self.samples.front(), self.samples.back())
        else {
            return [0.0; 2];
        };
        let seconds = last.duration_since(first).as_secs_f32();
        if seconds <= 0.0 || Instant::now().duration_since(last) > VELOCITY_WINDOW {
            return [0.0; 2];
        }
        [(to[0] - from[0]) / seconds, (to[1] - from[1]) / seconds]
    }
}

/// What one pointer is over and doing.
#[derive(Default)]
pub(crate) struct PointerState {
    pub(crate) at: Option<(Node, [f32; 2])>,
    pub(crate) hovered: Option<NodeId>,
    pub(crate) pressed: Option<NodeId>,
    pub(crate) drag: Option<Drag>,
    pub(crate) grab: Option<Grab>,
    pub(crate) over: Option<Over>,
    pub(crate) drop_target: Option<(NodeId, Dragged)>,
    pub(crate) inking: Option<NodeId>,
    pub(crate) pen: Option<Pen>,
}

impl PointerState {
    /// Lets go of nodes that go away. `hovered` is what is under it instead.
    pub(crate) fn forget(&mut self, gone: impl Fn(NodeId) -> bool, hovered: Option<NodeId>) {
        self.hovered = hovered;
        for slot in [&mut self.pressed, &mut self.inking] {
            slot.take_if(|id| gone(*id));
        }
        self.at.take_if(|(root, _)| gone(root.0));
        self.over.take_if(|over| gone(over.root().0));
        self.drop_target.take_if(|(id, _)| gone(*id));
        self.drag.take_if(|drag| gone(drag.node));
        self.grab.take_if(|grab| gone(grab.node));
    }
}

impl Scene {
    /// Makes the other pointer the one that everything about pointers is about.
    pub fn swap_pointers(&mut self) {
        std::mem::swap(&mut self.pointer, &mut self.other);
    }

    pub(crate) fn content_point(&self, root: Node, [x, y]: [f32; 2]) -> [f32; 2] {
        let Some(frame) = self
            .roots
            .get(&root.0)
            .and_then(|surface| surface.fluid.as_ref()?.shown)
        else {
            return [x, y];
        };
        let (x, y) = frame.content.unapply((x, y));
        [x, y]
    }

    pub(crate) fn hit_at(&self, root: Node, point: [f32; 2]) -> Option<NodeId> {
        let surface = self.roots.get(&root.0)?;
        if let Some(frame) = surface.fluid.as_ref().and_then(|fluid| fluid.shown) {
            let [x, y, w, h] = frame.rect;
            let [px, py] = point;
            if frame.opacity == 0.0 || px < x || py < y || px >= x + w || py >= y + h {
                return None;
            }
        }
        let [x, y] = self.content_point(root, point);
        self.hit(
            &surface.motions,
            root.0,
            Affine::IDENTITY,
            (0.0, 0.0),
            (x, y),
        )
    }

    pub fn refresh_pointer_target(&mut self) -> Vec<PointerEvent> {
        match self.pointer.at {
            Some((root, at)) => self.set_hovered(self.hit_at(root, at)),
            None => Vec::new(),
        }
    }

    pub fn hover_position(&self, root: Node) -> Option<[f32; 2]> {
        if self.pointer.pressed.is_some()
            || self.pointer.drag.is_some()
            || self.pointer.inking.is_some()
            || self.pointer.grab.is_some()
        {
            return None;
        }
        let (surface, point) = self.pointer.at?;
        (surface == root).then_some(point)
    }

    pub fn pointer_root(&self) -> Option<Node> {
        self.pointer.at.map(|(root, _)| root)
    }

    pub fn inking(&self) -> bool {
        self.pointer.inking.is_some()
    }

    pub fn pointer_moved(&mut self, root: Node, x: f32, y: f32) -> Vec<PointerEvent> {
        self.pointer.at = Some((root, [x, y]));
        self.hover_popup(root, [x, y]);
        let target = self.hit_at(root, [x, y]);
        let mut events = self.set_hovered(target);
        if let Some(id) = self.pointer.inking {
            self.extend_ink(id);
            return events;
        }
        if let Some(id) = self.listener(Listen::Move)
            && let Some(local) = self.local(id)
        {
            events.push(PointerEvent::Move(Node(id), local));
        }
        events.extend(self.pointer_over());
        events.extend(self.hover_span());
        let position = self.content_point(root, [x, y]);
        let Some(drag) = &mut self.pointer.drag else {
            return events;
        };
        let offset = drag.follow(position);
        let (kind, node) = (drag.kind, drag.node);
        if kind == DragKind::Reports {
            events.push(PointerEvent::DragMove(Node(node), offset));
        } else if kind == DragKind::Selects {
            self.extend_selection(root, [x, y]);
        } else if drag.moved {
            events.push(PointerEvent::GiveFiles(Node(node)));
            self.cancel_pointer_press();
        }
        events
    }

    pub(crate) fn selects(&self) -> bool {
        self.pointer
            .drag
            .as_ref()
            .is_some_and(|drag| drag.kind == DragKind::Selects)
    }

    /// Whether what presses next is a finger, which scrolls rather than selects.
    pub fn set_touching(&mut self, touching: bool) {
        self.touching = touching;
    }

    fn span_under(&self, id: NodeId) -> Option<u32> {
        let text = self.text(id).filter(|text| !text.spans.is_empty())?;
        let at = self.in_text(id, self.local(id)?);
        let layout = text.layout.as_ref()?;
        text.spans
            .iter()
            .position(|span| {
                layout
                    .behind(span.range.clone())
                    .any(|[x, y, w, h]| (x..x + w).contains(&at[0]) && (y..y + h).contains(&at[1]))
            })
            .map(|index| index as u32)
    }

    fn hover_span(&mut self) -> Option<PointerEvent> {
        let under = self
            .listener(Listen::Click)
            .and_then(|id| Some((id, self.span_under(id)?)));
        let left = std::mem::replace(&mut self.hovered_span, under);
        if left == under {
            return None;
        }
        let (id, _) = under.or(left)?;
        Some(PointerEvent::HoverSpan(
            Node(id),
            under.map(|(_, span)| span),
        ))
    }

    pub fn cancel_pointer_press(&mut self) {
        self.pointer.drag = None;
        self.release_press();
    }

    pub fn pointer_left(&mut self) -> Vec<PointerEvent> {
        self.pointer.at = None;
        self.hovered_span = None;
        let mut events = self.set_hovered(None);
        if let Some(drag) = self
            .pointer
            .drag
            .take()
            .filter(|drag| drag.kind == DragKind::Reports)
        {
            events.push(PointerEvent::DragCancel(Node(drag.node)));
        }
        if let Some(id) = self.pointer.inking.take() {
            self.end_ink(id);
        }
        events.extend(self.cancel_grab());
        self.cancel_pointer_press();
        events
    }

    pub fn pointer_layer(&self) -> Option<Node> {
        let root = self.pointer_root()?;
        self.roots.get(&root.0)?.layer.as_ref()?;
        Some(root)
    }

    pub fn press_hovered(&mut self) -> Option<Node> {
        self.pointer.pressed = self.pointer.hovered;
        if let Some(id) = self.pointer.pressed
            && self.tree.get_node_context(id).is_some_and(|node| {
                node.states.variants.group || node.states.variants.pressed.is_some()
            })
            && let Some((root, _)) = self.pointer.at
            && let Some(surface) = self.roots.get_mut(&root.0)
        {
            surface.tap = Some(Tap {
                node: id,
                until: None,
            });
        }
        self.restyle(self.pointer.pressed);
        self.click_target(self.pointer.pressed).map(Node)
    }

    pub fn pointer_button(&mut self, pressed: bool) -> Vec<PointerEvent> {
        if pressed && let Some(id) = self.inking_under() {
            self.pointer.inking = Some(id);
            self.begin_ink(id);
            return Vec::new();
        }
        if let Some(id) = self.pointer.inking.take() {
            self.end_ink(id);
            return Vec::new();
        }
        if pressed {
            self.clear_selection(self.pointer_root());
            if (!self.touching || self.screen_under_pointer().is_some())
                && let Some(event) = self.grab_button(Button::Left)
            {
                return vec![event];
            }
            self.press_hovered();
            return self.start_drag().into_iter().collect();
        }
        if let Some(event) = self.release_button(Button::Left) {
            return vec![event];
        }
        let released = self.pointer.pressed.take();
        self.restyle(released);
        let drag = self.pointer.drag.take();
        let clicked = self
            .click_target(released)
            .filter(|_| !drag.as_ref().is_some_and(|drag| drag.moved))
            .filter(|&id| self.click_target(self.pointer.hovered) == Some(id))
            .map(|id| match self.span_under(id) {
                Some(span) => PointerEvent::ClickSpan(Node(id), span),
                None => PointerEvent::Click(Node(id)),
            });
        drag.filter(|drag| drag.kind == DragKind::Reports)
            .map(|drag| PointerEvent::DragEnd(Node(drag.node), drag.velocity()))
            .into_iter()
            .chain(clicked)
            .collect()
    }

    pub fn smooth_scroll(&self, target: Node) -> bool {
        self.listens(target.0, Listen::SmoothScroll)
    }

    /// Whether something under the pointer moves sideways.
    pub fn scrolls_sideways(&self) -> bool {
        self.lineage(self.pointer.hovered)
            .into_iter()
            .any(|id| self.listens(id, Listen::Sideways))
    }

    pub fn pointer_scroll(&self, delta: [f32; 2], wheel: bool) -> Option<PointerEvent> {
        let sideways = delta[0].abs() > delta[1].abs();
        let takers: Vec<_> = self
            .lineage(self.pointer.hovered)
            .into_iter()
            .filter(|&id| self.listens(id, Listen::Scroll))
            .collect();
        let id = takers
            .iter()
            .find(|&&id| self.listens(id, Listen::Sideways) == sideways)
            .or(takers.first().filter(|_| sideways))
            .copied()?;
        Some(PointerEvent::Scroll(Node(id), delta, wheel))
    }

    pub fn pointer_middle(&self) -> Option<PointerEvent> {
        let id = self.listener(Listen::MiddleClick)?;
        Some(PointerEvent::MiddleClick(Node(id)))
    }

    pub fn pointer_menu(&self) -> Option<PointerEvent> {
        let id = self.listener(Listen::Menu)?;
        Some(PointerEvent::Menu(Node(id), self.local(id)?))
    }

    pub fn hold_menu(&self) -> Option<PointerEvent> {
        if self.inking() {
            return None;
        }
        let id = self
            .lineage(self.pointer.hovered)
            .into_iter()
            .find(|&id| self.listens(id, Listen::Menu) || self.listens(id, Listen::Drag))
            .filter(|&id| self.listens(id, Listen::Menu))?;
        Some(PointerEvent::Menu(Node(id), self.local(id)?))
    }

    pub fn dragged(&self) -> bool {
        self.pointer.drag.as_ref().is_some_and(|drag| drag.moved)
    }

    pub fn release_press(&mut self) {
        let released = self.pointer.pressed.take();
        self.restyle(released);
    }

    pub fn pointer_on_listener(&self) -> bool {
        self.lineage(self.pointer.hovered).into_iter().any(|id| {
            self.tree
                .get_node_context(id)
                .is_some_and(|data| data.states.hit_testable())
        })
    }

    fn click_target(&self, id: Option<NodeId>) -> Option<NodeId> {
        self.lineage(id)
            .into_iter()
            .find(|&id| self.listens(id, Listen::Click) || self.listens(id, Listen::Drag))
            .filter(|&id| self.listens(id, Listen::Click))
    }

    pub(crate) fn listens(&self, id: NodeId, listen: Listen) -> bool {
        self.tree
            .get_node_context(id)
            .is_some_and(|data| data.states.listens.has(listen))
    }

    pub(crate) fn listener(&self, listen: Listen) -> Option<NodeId> {
        self.listener_above(self.pointer.hovered, listen)
    }

    pub(super) fn listener_above(&self, id: Option<NodeId>, listen: Listen) -> Option<NodeId> {
        self.lineage(id)
            .into_iter()
            .find(|&id| self.listens(id, listen))
    }

    pub(crate) fn local(&self, id: NodeId) -> Option<[f32; 2]> {
        let (root, point) = self.pointer.at?;
        self.point_in(id, root, point)
    }

    fn start_drag(&mut self) -> Option<PointerEvent> {
        let id = self.lineage(self.pointer.hovered).into_iter().find(|&id| {
            self.listens(id, Listen::Drag)
                || self.listens(id, Listen::GiveFiles)
                || (self.listens(id, Listen::Select) && !self.touching)
        })?;
        let kind = if self.listens(id, Listen::Drag) {
            DragKind::Reports
        } else if self.listens(id, Listen::GiveFiles) {
            DragKind::GivesFiles
        } else {
            DragKind::Selects
        };
        let (root, point) = self.pointer.at?;
        let start = self.content_point(root, point);
        let [x, y] = self.local(id)?;
        let [_, _, width, height] = self.rect(Node(id))?;
        self.pointer.drag = Some(Drag {
            node: id,
            start,
            samples: VecDeque::from([(Instant::now(), start)]),
            moved: false,
            kind,
        });
        if kind == DragKind::Selects {
            self.begin_selection(id, root, point);
        }
        if kind != DragKind::Reports {
            return None;
        }
        Some(PointerEvent::DragStart(Node(id), [x, y, width, height]))
    }

    fn set_hovered(&mut self, target: Option<NodeId>) -> Vec<PointerEvent> {
        if self.pointer.hovered == target {
            return Vec::new();
        }
        let before = self.lineage(self.pointer.hovered);
        let after = self.lineage(target);
        let previous = std::mem::replace(&mut self.pointer.hovered, target);
        self.restyle(previous);
        self.restyle(target);
        let other = self.lineage(self.other.hovered);
        let hovering = |id: &NodeId| {
            if other.contains(id) {
                return false;
            }
            self.listens(*id, Listen::Hover)
        };
        let left = before
            .iter()
            .filter(|id| !after.contains(id) && hovering(id))
            .map(|&id| PointerEvent::Hover(Node(id), false));
        let entered = after
            .iter()
            .filter(|id| !before.contains(id) && hovering(id))
            .map(|&id| PointerEvent::Hover(Node(id), true));
        left.chain(entered).collect()
    }
}
