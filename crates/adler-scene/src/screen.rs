//! Pictures another program keeps drawing into, such as the screen of a virtual machine. Only what
//! it says has changed is drawn again, and buffers on the graphics card are never copied.

use std::os::fd::OwnedFd;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};

use crate::paint::{Drawn, Painter, UNTINTED, fitted, pixels};
use crate::pictures::next_id;
use crate::{Fit, ImageQuad, Listen, Node, Region, Scene};

#[derive(Debug)]
pub struct ScreenPlane {
    pub fd: OwnedFd,
    pub offset: u32,
    pub stride: u32,
}

#[derive(Debug)]
pub enum ScreenMemory {
    Dmabuf {
        modifier: u64,
        planes: Vec<ScreenPlane>,
    },
    Shared(ScreenPlane),
}

#[derive(Debug)]
pub struct ScreenPicture {
    pub width: u32,
    pub height: u32,
    /// How its pixels are laid out, as a DRM format.
    pub fourcc: u32,
    /// Whether the first row is the lowest.
    pub bottom_up: bool,
    pub memory: ScreenMemory,
}

#[derive(Debug)]
struct Shared {
    id: u64,
    picture: ScreenPicture,
    unread: Mutex<Region>,
    refused: AtomicBool,
}

/// A buffer another program draws into.
#[derive(Clone, Debug)]
pub struct ScreenBuffer(Arc<Shared>);

pub struct WeakScreenBuffer(Weak<Shared>);

impl WeakScreenBuffer {
    pub fn gone(&self) -> bool {
        self.0.strong_count() == 0
    }
}

impl ScreenBuffer {
    pub fn new(picture: ScreenPicture) -> Self {
        Self(Arc::new(Shared {
            id: next_id(),
            unread: Mutex::new(picture.whole()),
            picture,
            refused: AtomicBool::new(false),
        }))
    }

    pub fn id(&self) -> u64 {
        self.0.id
    }

    pub fn picture(&self) -> &ScreenPicture {
        &self.0.picture
    }

    pub fn downgrade(&self) -> WeakScreenBuffer {
        WeakScreenBuffer(Arc::downgrade(&self.0))
    }

    /// What changed since the renderer last read it.
    pub fn take_unread(&self) -> Region {
        std::mem::take(
            &mut *self
                .0
                .unread
                .lock()
                .expect("nothing panics while holding it"),
        )
    }

    /// Leaves it out from now on, as the graphics card can't show it.
    pub fn refuse(&self) {
        self.0.refused.store(true, Ordering::Relaxed);
    }

    pub fn refused(&self) -> bool {
        self.0.refused.load(Ordering::Relaxed)
    }

    fn change(&self, region: Region) {
        let mut unread = self
            .0
            .unread
            .lock()
            .expect("nothing panics while holding it");
        *unread = unread.union(region);
    }
}

impl ScreenPicture {
    pub fn whole(&self) -> Region {
        Region::new(0, 0, self.width as i32, self.height as i32)
    }
}

/// Which screen a view shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScreenView {
    pub screen: u32,
    /// Whether the screen should become the size of the view.
    pub fits: bool,
}

/// A view that shows a screen, as it was last drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShownScreen {
    pub node: Node,
    pub view: ScreenView,
    pub visible: bool,
    /// The room it has, in the interface's pixels.
    pub room: [f32; 2],
}

#[derive(Default)]
pub(crate) struct Screen {
    buffer: Option<ScreenBuffer>,
    damage: Vec<Region>,
}

impl Scene {
    pub fn set_screen(&mut self, node: Node, view: ScreenView) {
        if self.data_mut(node).screen.replace(view) == Some(view) {
            return;
        }
        if !self.screen_nodes.contains(&node.0) {
            self.screen_nodes.push(node.0);
        }
        for listen in [Listen::Pointer, Listen::Scroll, Listen::Visibility] {
            self.listen(node, listen);
        }
        self.touch(node.0);
    }

    /// Shows another buffer on a screen, or nothing.
    pub fn show_screen(&mut self, screen: u32, buffer: Option<ScreenBuffer>) {
        let shown = self.screens.entry(screen).or_default();
        shown.damage.clear();
        shown.buffer = buffer;
        self.touch_screen(screen);
    }

    /// Draws a part of a screen again, in the pixels of its buffer.
    pub fn redraw_screen(&mut self, screen: u32, region: Region) {
        let Some(Screen {
            buffer: Some(buffer),
            damage,
        }) = self.screens.get_mut(&screen)
        else {
            return;
        };
        let region = region.intersect(buffer.picture().whole());
        buffer.change(region);
        damage.push(region);
        self.touch_screen(screen);
    }

    fn touch_screen(&mut self, screen: u32) {
        for index in 0..self.screen_nodes.len() {
            let id = self.screen_nodes[index];
            if self.screen_of(Node(id)) == Some(screen) {
                self.touch(id);
            }
        }
    }

    /// The screen a view shows.
    pub fn screen_of(&self, node: Node) -> Option<u32> {
        let view = self.tree.get_node_context(node.0)?.screen?;
        Some(view.screen)
    }

    pub fn shown_screens(&self) -> impl Iterator<Item = ShownScreen> + '_ {
        self.screen_nodes.iter().filter_map(|&id| {
            let size = self.tree.layout(id).ok()?.size;
            Some(ShownScreen {
                node: Node(id),
                view: self.tree.get_node_context(id)?.screen?,
                visible: self.seen(id),
                room: [size.width, size.height],
            })
        })
    }

    /// The view under the pointer, if it's a screen.
    pub fn screen_under_pointer(&self) -> Option<(Node, u32)> {
        let node = Node(self.listener(Listen::Pointer)?);
        Some((node, self.screen_of(node)?))
    }

    fn placed_on(&self, node: Node) -> Option<([f32; 4], [f32; 2])> {
        let screen = self.screens.get(&self.screen_of(node)?)?;
        let picture = screen.buffer.as_ref()?.picture();
        let size = self.tree.layout(node.0).ok()?.size;
        let natural = [picture.width as f32, picture.height as f32];
        let room = [0.0, 0.0, size.width, size.height];
        Some((fitted(natural, Fit::Contain, room).0, natural))
    }

    /// Where a point in a view is on the screen it shows, in the screen's pixels.
    pub fn on_screen(&self, node: Node, [x, y]: [f32; 2]) -> Option<[f32; 2]> {
        let ([left, top, width, height], natural) = self.placed_on(node)?;
        Some([
            (x - left) / width.max(1.0) * natural[0],
            (y - top) / height.max(1.0) * natural[1],
        ])
    }

    /// How large a pixel of a screen is in the view that shows it, in the interface's pixels.
    pub fn screen_scale(&self, node: Node) -> Option<f32> {
        let ([_, _, width, _], natural) = self.placed_on(node)?;
        Some(width / natural[0])
    }

    /// The screens a surface showed something new of in its last picture.
    pub fn take_drawn_screens(&mut self) -> Vec<u32> {
        std::mem::take(&mut self.drawn_screens)
    }

    pub(crate) fn settle_screens(&mut self, root: Node) {
        for index in 0..self.screen_nodes.len() {
            let id = self.screen_nodes[index];
            if self.top(id) != root.0 {
                continue;
            }
            if let Some(number) = self.screen_of(Node(id))
                && let Some(screen) = self.screens.get_mut(&number)
            {
                screen.damage.clear();
                self.drawn_screens.push(number);
            }
        }
    }
}

impl Painter<'_> {
    pub(crate) fn screen(&mut self, screen: u32, rect: [f32; 4], radius: f32, drawn: &Drawn) {
        let Some(Screen {
            buffer: Some(buffer),
            damage,
        }) = self.scene.screens.get(&screen)
        else {
            return;
        };
        if buffer.refused() {
            return;
        }
        let picture = buffer.picture();
        let natural = [picture.width as f32, picture.height as f32];
        let (rect, uv) = fitted(natural, Fit::Contain, rect);
        let (rect, [cos, sin]) = drawn.affine.fold(pixels(rect, self.scale));
        let uv = if picture.bottom_up {
            [uv[0], uv[1] + uv[3], uv[2], -uv[3]]
        } else {
            uv
        };
        self.list.push_screen(
            buffer,
            ImageQuad {
                rect,
                uv,
                shape: [
                    radius * self.scale * drawn.affine.scale(),
                    drawn.opacity,
                    cos,
                    sin,
                ],
                tint: UNTINTED,
                shadow: [0.0; 4],
            },
        );
        let [left, top, width, height] = rect;
        let (across, down) = (width / natural[0], height / natural[1]);
        for region in damage {
            let (y0, y1) = if picture.bottom_up {
                let height = picture.height as i32;
                (height - region.y1, height - region.y0)
            } else {
                (region.y0, region.y1)
            };
            let changed = Region::new(
                (left + region.x0 as f32 * across).floor() as i32 - 1,
                (top + y0 as f32 * down).floor() as i32 - 1,
                (left + region.x1 as f32 * across).ceil() as i32 + 1,
                (top + y1 as f32 * down).ceil() as i32 + 1,
            )
            .intersect(Region::covering(rect))
            .intersect(self.list.clip);
            if !changed.is_empty() {
                self.list.damage.push(changed);
            }
        }
    }
}
