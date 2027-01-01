use std::collections::{HashMap, HashSet};
use std::os::fd::AsFd;

use adler_render::Renderer;
use adler_scene::{Inked, LayerPlacement, Node, Pictures, PointerEvent, Scene};
use adler_text::{Fonts, GlyphAtlas};
use adler_wayland::{
    Composed, GlassMaterial, InputEvent, Key, LockKeys, Modifiers, Motion, Placement,
    PopupPosition, Role, ShortcutEvent, SurfaceId, SwipeEvent, Wake, Window, WindowOptions,
};

use crate::Error;
use crate::accessibility::Bridge;
use crate::input::Held;
use crate::screens::Screens;
use crate::surfaces::BarPointer;

const ATLAS_SIZE: u32 = 2048;

pub enum Event {
    Pointer(PointerEvent),
    Inked(Node, Inked),
    FileSelection(bool),
    Pasted(u32, String, String),
    Composed(Composed),
    Files(Node, Vec<String>, [f32; 2], bool),
    Dismissed(Node),
    ParentPress(Node, Option<Node>),
    SheetColor(Node, [u32; 3]),
    Blur(Node),
    Focus(Node),
    Key(Key),
    KeyReleased(Key),
    Toplevels,
    Screen,
    Outputs,
    Scroll([f32; 2]),
    Ready(usize),
    Due,
    Shortcut(ShortcutEvent),
    LockKeys(LockKeys),
    Idle(u32, bool),
    Overlap(u32, Vec<[i32; 4]>),
    InputSources,
    InputMode,
    Displays(bool),
    WindowFocus(bool),
    WindowShown(bool),
    Modifiers(Modifiers),
    Workspaces(u32, u32),
    BoardNote(u32, i32, i32),
    WorkspacePointed(u32, u32),
    Swipe(SwipeEvent),
    Motion(Motion),
}

pub struct AppOptions {
    pub role: Role,
    pub width: u32,
    pub height: u32,
    pub list_toplevels: bool,
    pub reopen_lost: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Main,
    Popup,
    Decoration,
    Cover,
    Layer,
    Sheet,
}

pub(crate) struct Shown {
    pub(crate) root: Node,
    pub(crate) kind: Kind,
    pub(crate) configured: bool,
    presented: bool,
    pub(crate) mapped: bool,
    pub(crate) frame_pending: bool,
    pub(crate) needs_redraw: bool,
    pub(crate) needs_commit: bool,
    pub(crate) position: Option<PopupPosition>,
    pub(crate) popup_input: Option<[i32; 4]>,
    pub(crate) yields: bool,
    pub(crate) layer: Option<LayerPlacement>,
    pub(crate) screens: Vec<u32>,
}

impl Shown {
    pub(crate) fn main(root: Node) -> Self {
        Self::new(root, Kind::Main, None)
    }

    pub(crate) fn popup(root: Node, position: PopupPosition) -> Self {
        Self::new(root, Kind::Popup, Some(position))
    }

    pub(crate) fn decoration(root: Node) -> Self {
        Self::new(root, Kind::Decoration, None)
    }

    pub(crate) fn sheet(root: Node) -> Self {
        Self::new(root, Kind::Sheet, None)
    }

    pub(crate) fn cover(root: Node) -> Self {
        Self::new(root, Kind::Cover, None)
    }

    pub(crate) fn layer(root: Node, placement: LayerPlacement) -> Self {
        Self {
            layer: Some(placement),
            ..Self::new(root, Kind::Layer, None)
        }
    }

    fn new(root: Node, kind: Kind, position: Option<PopupPosition>) -> Self {
        Self {
            root,
            kind,
            configured: false,
            presented: false,
            mapped: false,
            frame_pending: false,
            needs_redraw: true,
            needs_commit: false,
            position,
            popup_input: None,
            yields: false,
            layer: None,
            screens: Vec::new(),
        }
    }
}

pub struct App {
    pub(crate) access: Option<Bridge>,
    pub(crate) agent_giving: bool,
    pub(crate) window: Window,
    pub(crate) renderer: Renderer,
    pub(crate) scene: Scene,
    pub(crate) fonts: Fonts,
    pub(crate) atlas: GlyphAtlas,
    pub(crate) pictures: Pictures,
    pub(crate) surfaces: HashMap<SurfaceId, Shown>,
    pub(crate) dismissed: HashSet<Node>,
    pub(crate) dismiss_press: bool,
    pub(crate) holding_menu: bool,
    pub(crate) bar: BarPointer,
    pub(crate) layer_hidden: bool,
    focused: bool,
    pub(crate) hover_stale: bool,
    pub(crate) glides: [Option<crate::scroll::Glide>; 2],
    pub(crate) modifiers: Modifiers,
    pub(crate) held: Option<Held>,
    pub(crate) pending_hover: [Option<crate::submenu::PendingHover>; 2],
    hovers: Vec<PointerEvent>,
    pub(crate) placed: HashMap<u32, (SurfaceId, [i32; 4])>,
    pub(crate) screens: Screens,
}

impl App {
    pub fn new(options: AppOptions, scene: Scene) -> Result<Self, Error> {
        let (app, ()) = Self::start(options, Fonts::find(), || Ok((scene, ())))?;
        Ok(app)
    }

    pub(crate) fn start<T>(
        options: AppOptions,
        fonts: Fonts,
        prepare: impl FnOnce() -> Result<(Scene, T), Error>,
    ) -> Result<(Self, T), Error> {
        let title = match &options.role {
            Role::Toplevel { title, .. } | Role::Dialog { title, .. } => Some(title.clone()),
            _ => None,
        };
        let window = Window::open(WindowOptions {
            role: options.role,
            width: options.width,
            height: options.height,
            list_toplevels: options.list_toplevels,
            reopen_lost: options.reopen_lost,
        })?;
        let (device, formats) = (window.main_device(), window.preferred_formats());
        let (renderer, prepared) = std::thread::scope(|scope| {
            let renderer = scope.spawn(|| Renderer::new(device, formats, ATLAS_SIZE));
            let prepared = prepare();
            (renderer.join(), prepared)
        });
        let (scene, rest) = prepared?;
        let mut renderer = renderer.expect("starting the renderer doesn't panic")?;
        renderer.add_surface(SurfaceId::MAIN.0, window.physical_size(SurfaceId::MAIN));
        let root = scene.root();
        let app = Self {
            access: title.map(Bridge::new).transpose()?,
            window,
            renderer,
            scene,
            fonts,
            atlas: GlyphAtlas::new(ATLAS_SIZE),
            pictures: Pictures::new()?,
            surfaces: HashMap::from([(
                SurfaceId::MAIN,
                Shown {
                    configured: true,
                    ..Shown::main(root)
                },
            )]),
            dismissed: HashSet::new(),
            dismiss_press: false,
            holding_menu: false,
            bar: BarPointer::default(),
            agent_giving: false,
            layer_hidden: false,
            focused: false,
            hover_stale: false,
            glides: [None, None],
            modifiers: Modifiers::default(),
            held: None,
            pending_hover: [None, None],
            hovers: Vec::new(),
            placed: HashMap::new(),
            screens: Screens::default(),
        };
        Ok((app, rest))
    }

    pub fn finish(&mut self) -> Result<(), Error> {
        self.window.finish()
    }

    pub fn window(&self) -> &Window {
        &self.window
    }

    pub(crate) fn keyboard_root(&self, agent: bool) -> Option<Node> {
        let id = if agent {
            self.window.agent_keyboard_surface()
        } else {
            self.window.keyboard_surface()
        }?;
        self.surfaces.get(&id).map(|shown| shown.root)
    }

    pub(crate) fn focus_root(&mut self, root: Node) {
        if let Some((&id, _)) = self.surfaces.iter().find(|(_, shown)| shown.root == root) {
            self.window.focus_surface(id);
        }
    }

    pub fn window_mut(&mut self) -> &mut Window {
        &mut self.window
    }

    pub fn scene(&mut self) -> &mut Scene {
        &mut self.scene
    }

    pub fn wait(&mut self, wake: Wake<'_>) -> Result<Option<Vec<Event>>, Error> {
        let feeds = wake.fds.len();
        let access = self.access.as_ref().map(Bridge::requests);
        let mut changes = self.window.wait(Wake {
            deadline: self.hover_deadline(wake.deadline),
            fds: wake
                .fds
                .iter()
                .copied()
                .chain([self.renderer.releases(), self.pictures.as_fd()])
                .chain(access)
                .collect(),
        })?;
        if changes.ready.contains(&feeds) {
            self.renderer.clear_releases()?;
        }
        if changes.ready.contains(&(feeds + 1)) {
            self.scene.pictures_ready(&mut self.pictures);
        }
        let access_ready = changes.ready.contains(&(feeds + 2));
        changes.ready.retain(|index| *index < feeds);
        for reply in changes.inspections {
            crate::tandem::reply(
                reply.into(),
                &self.scene,
                self.access.as_ref().map_or("", |a| a.title.as_str()),
                self.window.logical_size(SurfaceId::MAIN),
                self.window.scale(SurfaceId::MAIN),
            );
        }
        if changes.close {
            return Ok(None);
        }
        self.replace_lost(&changes.lost)?;
        for &id in &changes.frames {
            if let Some(shown) = self.surfaces.get_mut(&id) {
                shown.frame_pending = false;
                shown.mapped = shown.presented;
                let screens = std::mem::take(&mut shown.screens);
                self.screens_presented(screens);
            }
        }
        for id in changes.materials {
            if let Some(shown) = self.surfaces.get(&id) {
                let material = match self.window.glass_material(id) {
                    GlassMaterial::Luca => adler_scene::GlassMaterial::Luca,
                    GlassMaterial::Rina => adler_scene::GlassMaterial::Rina,
                    GlassMaterial::Maris => adler_scene::GlassMaterial::Maris,
                };
                self.scene.set_glass_material(shown.root, material);
            }
        }
        for id in changes.resized {
            let hidden = self.hidden(id);
            if let Some(shown) = self.surfaces.get_mut(&id)
                && !(self.layer_hidden && matches!(shown.kind, Kind::Main | Kind::Cover))
            {
                if !hidden {
                    self.renderer.resize(id.0, self.window.physical_size(id))?;
                }
                if shown.kind == Kind::Popup {
                    self.scene
                        .position_popup(shown.root, self.window.popup_origin(id));
                }
                shown.configured = true;
                shown.needs_redraw = true;
                shown.needs_commit = true;
            }
        }
        let mut events: Vec<Event> = self.hovers.drain(..).map(Event::Pointer).collect();
        if let Some(access) = &mut self.access {
            access.focus(&self.window);
            if access_ready {
                access.dispatch(&self.scene, &self.window, &mut events)?;
            }
        }
        if let Some(id) = changes.blurred
            && self.window.keyboard_surface() != Some(id)
            && let Some(shown) = self.surfaces.get(&id)
        {
            events.push(Event::Blur(shown.root));
        }
        let focused = self.window.keyboard_surface().is_some();
        if changes.focus && focused != self.focused {
            self.focused = focused;
            if !focused {
                self.let_go();
            }
            events.push(Event::WindowFocus(focused));
        }
        if let Some(away) = changes.suspended {
            self.screens.away = away;
            events.push(Event::WindowShown(!away));
        }
        for (id, color) in changes.sheet_colors {
            if let Some(shown) = self.surfaces.get(&id) {
                events.push(Event::SheetColor(shown.root, color));
            }
        }
        if changes.toplevels {
            events.push(Event::Toplevels);
        }
        if changes.screen {
            events.push(Event::Screen);
        }
        if changes.outputs {
            events.push(Event::Outputs);
        }
        if changes.input_sources {
            events.push(Event::InputSources);
        }
        if changes.input_mode {
            events.push(Event::InputMode);
        }
        events.extend(changes.shortcuts.into_iter().map(Event::Shortcut));
        if changes.displays {
            let on = self.window.displays_on();
            if !on {
                for shown in self.surfaces.values_mut() {
                    shown.frame_pending = false;
                }
            }
            events.push(Event::Displays(on));
        }
        if changes.workspaces
            && let Some((count, active)) = self.window.workspaces()
        {
            events.push(Event::Workspaces(count, active));
        }
        events.extend(
            changes
                .pointed
                .map(|(active, count)| Event::WorkspacePointed(active, count)),
        );
        if let Some((id, x, y)) = changes.board_note {
            events.push(Event::BoardNote(id, x, y));
        }
        events.extend(changes.swipes.into_iter().map(Event::Swipe));
        if changes.motion {
            let motion = self.window.motion();
            self.scene.set_still(motion == Motion::Off);
            self.scene.set_reduced(motion == Motion::Reduced);
            for shown in self.surfaces.values_mut() {
                shown.needs_redraw = true;
            }
            events.push(Event::Motion(motion));
        }
        events.extend(changes.lock_keys.map(Event::LockKeys));
        events.extend(
            changes
                .idle
                .into_iter()
                .map(|(id, idled)| Event::Idle(id, idled)),
        );
        events.extend(
            changes
                .overlaps
                .into_iter()
                .map(|(id, windows)| Event::Overlap(id, windows)),
        );
        events.extend(changes.ready.into_iter().map(Event::Ready));
        if changes.due
            && wake
                .deadline
                .is_some_and(|time| time <= std::time::Instant::now())
        {
            events.push(Event::Due);
        }
        for id in changes.frames {
            self.advance_scroll(id, &mut events);
        }
        for input in changes.input {
            self.hold_or_input(input, &mut events);
        }
        self.release_shown(&mut events);
        if !changes.agent_input.is_empty() {
            self.scene.swap_pointers();
            for mut input in changes.agent_input {
                if let InputEvent::KeyPressed(key) | InputEvent::KeyReleased(key) = &mut input {
                    key.agent = true;
                }
                self.input(input, &mut events, true);
            }
            self.scene.swap_pointers();
        }
        self.settle_idle_hovers(&mut events);
        Ok(Some(events))
    }

    pub fn present(&mut self) -> Result<(), Error> {
        self.sync_popups()?;
        self.sync_decorations()?;
        self.sync_covers()?;
        self.sync_sheets()?;
        self.sync_layers()?;
        let ids: Vec<SurfaceId> = self.surfaces.keys().copied().collect();
        for id in ids {
            let shown = self.surfaces.get_mut(&id).expect("listed above");
            shown.needs_redraw |= self.scene.take_changed(shown.root);
            if !shown.needs_redraw
                || shown.frame_pending
                || !shown.configured
                || self.window.resizing(id)
            {
                continue;
            }
            let Some(slot) = self.renderer.next_slot(id.0)? else {
                continue;
            };
            let presented = self.draw(id, slot)?;
            let root = self.surfaces[&id].root;
            let animating = self.scene.animating(root);
            if self.hover_stale && self.scene.pointer_root() == Some(root) {
                self.hover_stale = animating;
                self.hovers.extend(self.scene.refresh_pointer_target());
            }
            if self.scene.files_root() == Some(root) {
                self.hovers.extend(self.scene.refresh_file_target());
                self.window.accept_drop(self.scene.takes_files(), false);
            }
            let shown = self.surfaces.get_mut(&id).expect("listed above");
            shown.presented |= presented;
            let continuing = animating && shown.presented;
            if !presented {
                if continuing {
                    self.window.request_frame(id);
                } else if shown.needs_commit {
                    self.window.commit(id);
                }
            }
            shown.needs_commit = false;
            shown.frame_pending = presented || continuing;
            if !shown.frame_pending {
                let screens = std::mem::take(&mut shown.screens);
                self.screens_presented(screens);
            }
            let shown = self.surfaces.get_mut(&id).expect("listed above");
            shown.needs_redraw = animating;
        }
        self.stop_idle_scrolls();
        self.follow_screens();
        Ok(())
    }

    pub fn run(mut self, mut handle: impl FnMut(&mut Scene, &Window, Event)) -> Result<(), Error> {
        while let Some(events) = self.wait(Wake::default())? {
            for event in events {
                handle(&mut self.scene, &self.window, event);
            }
            self.present()?;
        }
        Ok(())
    }

    pub(crate) fn set_layer(&mut self, layer: Option<Placement>) {
        self.layer_hidden = layer.is_none();
        match layer {
            Some(placement) => self.window.show_layer(placement),
            None => {
                self.window.hide_layer();
                for (id, shown) in &mut self.surfaces {
                    if matches!(shown.kind, Kind::Main | Kind::Cover) {
                        self.renderer.renew(id.0);
                        shown.configured = false;
                        shown.presented = false;
                        shown.mapped = false;
                        shown.frame_pending = false;
                    }
                }
            }
        }
    }

    pub(crate) fn close_surface(&mut self, id: SurfaceId) -> Result<(), Error> {
        if let Some(shown) = self.surfaces.remove(&id) {
            self.window.close_surface(id);
            let reusable = shown.kind == Kind::Popup
                || shown.layer.is_some_and(|layer| {
                    layer.level == adler_scene::Level::Overlay && !layer.over_lock
                });
            self.renderer.remove_surface(id.0, reusable)?;
            self.release_buffers();
        }
        Ok(())
    }

    pub(crate) fn release_buffers(&mut self) {
        for target in self.renderer.take_retired() {
            self.window.remove_buffer(target);
        }
    }

    pub(crate) fn hidden(&self, id: SurfaceId) -> bool {
        let (width, height) = self.window.logical_size(id);
        width == 0 || height == 0
    }

    pub(crate) fn lay_out(&mut self) -> bool {
        let ready: Vec<SurfaceId> = self
            .surfaces
            .iter()
            .filter(|&(&id, shown)| {
                shown.configured
                    && !shown.frame_pending
                    && !self.window.resizing(id)
                    && self.scene.is_root(shown.root)
            })
            .map(|(&id, _)| id)
            .collect();
        ready
            .into_iter()
            .fold(false, |moved, id| self.layout_surface(id) | moved)
    }

    pub(crate) fn layout_surface(&mut self, id: SurfaceId) -> bool {
        let root = self.surfaces[&id].root;
        let size = (self.surfaces[&id].kind != Kind::Popup).then(|| {
            let (width, height) = self.window.logical_size(id);
            (width as f32, height as f32)
        });
        let mut fonts = self.fonts.borrow_mut();
        let computed = self.scene.compute(root, size, &mut fonts);
        self.scene
            .shape_grids(root, self.window.scale(id), &mut fonts);
        computed
    }
}
