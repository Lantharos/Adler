use std::collections::HashMap;
use std::io;
use std::path::Path;

use adler_engine::{Interface, IsolateTasks, Tasks, Workers};
use adler_scene::taffy::Style;
use adler_scene::{Element, Fonts, Node, Picture, Pictures, PopupPlacement, Scene, Source};
use smallvec::{SmallVec, smallvec};

use std::time::Instant;

use crate::Error;
use crate::desktop::{Request, Requests, Toplevel};
use crate::failures::{Failures, describe, failed};
use crate::natives;
use crate::ops::{Detached, Op, Pending};
use crate::props::RichText;
use crate::timers::Timers;
use crate::watched::Watched;
use crate::windows::Windows;
use adler_apps::{AppChanges, AppWatch, Apps};

pub struct ScriptKey<'a> {
    pub name: &'a str,
    pub text: Option<&'a str>,
    pub code: u32,
    pub base: Option<char>,
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub logo: bool,
    pub pressed: bool,
    pub repeat: bool,
}

const MAX_HEAP_BYTES: usize = 512 * 1024 * 1024;

pub struct Script {
    isolate: v8::OwnedIsolate,
    tasks: IsolateTasks,
    context: v8::Global<v8::Context>,
    adler: v8::Global<v8::Object>,
    callbacks: HashMap<&'static str, v8::Global<v8::Function>>,
    nodes: HashMap<u32, Node>,
    pub(crate) ids: HashMap<Node, u32>,
    windows: Windows,
    pub(crate) frames: crate::frames::Frames,
    represented: HashMap<u32, Node>,
    popups: HashMap<u32, PopupPlacement>,
    detached: HashMap<u32, Detached>,
}

extern "C" fn on_promise_reject(message: v8::PromiseRejectMessage) {
    if message.get_event() != v8::PromiseRejectEvent::PromiseRejectWithNoHandler {
        return;
    }
    v8::callback_scope!(unsafe let scope, &message);
    let reason = message.get_value().map_or_else(
        || "unknown rejection".to_owned(),
        |value| describe(scope, value),
    );
    failed(scope, &reason);
}

impl Script {
    pub fn new(interface: Interface, feeds: &[(&str, &str)], fonts: Fonts) -> Result<Self, Error> {
        adler_engine::start(Workers::PerCore);
        let (mut isolate, tasks) =
            IsolateTasks::create(v8::CreateParams::default().heap_limits(0, MAX_HEAP_BYTES));
        isolate.set_microtasks_policy(v8::MicrotasksPolicy::Explicit);
        isolate.set_promise_reject_callback(on_promise_reject);
        isolate.set_slot(Pending::default());
        isolate.set_slot(Requests::default());
        isolate.set_slot(Apps::default());
        isolate.set_slot(Watched::default());
        isolate.set_slot(Timers::default());
        isolate.set_slot(Failures::default());
        isolate.set_slot(natives::Quit::default());
        isolate.set_slot(fonts);
        isolate.set_slot(natives::Places::default());
        let (context, adler) = {
            v8::scope!(let scope, &mut isolate);
            let context = v8::Context::new(scope, Default::default());
            let scope = &mut v8::ContextScope::new(scope, context);
            let adler = natives::install(scope, context, feeds);
            (
                v8::Global::new(scope, context),
                v8::Global::new(scope, adler),
            )
        };
        let mut script = Self {
            tasks,
            isolate,
            context,
            adler,
            callbacks: HashMap::new(),
            nodes: HashMap::new(),
            ids: HashMap::new(),
            windows: Windows::default(),
            frames: Default::default(),
            represented: HashMap::new(),
            popups: HashMap::new(),
            detached: HashMap::new(),
        };
        script.evaluate(interface)?;
        Ok(script)
    }

    pub fn node(&self, id: u32) -> Option<Node> {
        self.nodes.get(&id).copied()
    }

    pub fn key(&mut self, key: ScriptKey, root: Option<Node>) -> Result<(), Error> {
        let root = root
            .and_then(|node| self.ids.get(&node))
            .copied()
            .unwrap_or(0);
        self.call("key", |scope| {
            let object = v8::Object::new(scope);
            let set = |scope: &mut v8::PinScope, name: &str, value: v8::Local<v8::Value>| {
                let name = v8::String::new(scope, name).expect("short");
                object.set(scope, name.into(), value);
            };
            let name = v8::String::new(scope, key.name)
                .expect("key names are short")
                .into();
            set(scope, "key", name);
            let text = match key.text {
                Some(text) => v8::String::new(scope, text)
                    .expect("typed text is short")
                    .into(),
                None => v8::null(scope).into(),
            };
            set(scope, "text", text);
            let code = v8::Integer::new_from_unsigned(scope, key.code).into();
            set(scope, "code", code);
            let base = match key.base {
                Some(base) => v8::String::new(scope, base.encode_utf8(&mut [0; 4]))
                    .expect("one character is short")
                    .into(),
                None => v8::null(scope).into(),
            };
            set(scope, "base", base);
            let root = v8::Integer::new_from_unsigned(scope, root).into();
            set(scope, "root", root);
            for (field, value) in [
                ("shift", key.shift),
                ("ctrl", key.ctrl),
                ("alt", key.alt),
                ("logo", key.logo),
                ("pressed", key.pressed),
                ("repeat", key.repeat),
            ] {
                let value = v8::Boolean::new(scope, value).into();
                set(scope, field, value);
            }
            smallvec![object.into()]
        })
    }

    pub fn places(&mut self, scene: &Scene, root: Option<Node>, in_order: bool) {
        let places = root.map_or_else(Vec::new, |root| {
            if in_order {
                scene.places_in_order(root)
            } else {
                scene.places(root)
            }
        });
        let known = places
            .into_iter()
            .filter_map(|(node, rect)| Some((*self.ids.get(&node)?, rect)))
            .collect();
        self.isolate
            .get_slot_mut::<natives::Places>()
            .expect("set at startup")
            .0 = known;
    }

    /// What notices apps coming and going, once the script has asked about one.
    pub fn app_watch(&self) -> Option<&AppWatch> {
        self.isolate
            .get_slot::<Watched>()
            .expect("set at startup")
            .get()
    }

    pub fn read_app_changes(&mut self, changes: &mut AppChanges) -> io::Result<()> {
        self.isolate
            .get_slot_mut::<Watched>()
            .expect("set at startup")
            .drain(changes)
    }

    pub fn apps_changed(
        &mut self,
        scene: &mut Scene,
        pictures: &mut Pictures,
        changes: AppChanges,
    ) -> Result<bool, Error> {
        let apps = self.isolate.get_slot_mut::<Apps>().expect("set at startup");
        let updated = apps.invalidate(&changes);
        let windows = self.windows.invalidate(&changes);
        scene.reload_pictures(pictures, |source, failed| {
            app_image(source)
                && (failed && changes.retry_missing() || changes.changed_path(Path::new(source)))
        });
        if updated {
            self.call("appsChanged", |_| smallvec![])?;
        }
        Ok(updated || windows)
    }

    pub fn toplevels(&mut self, toplevels: &[Toplevel]) -> Result<(), Error> {
        self.isolate
            .get_slot::<Watched>()
            .expect("set at startup")
            .start();
        let apps = self.isolate.get_slot_mut::<Apps>().expect("set at startup");
        match self.windows.update(toplevels, apps) {
            Some(update) => self.call("toplevels", |scope| {
                update.script_values(scope).into_iter().collect()
            }),
            None => Ok(()),
        }
    }

    pub fn scroll(&mut self, [dx, dy]: [f32; 2]) -> Result<(), Error> {
        self.call("scroll", |scope| {
            smallvec![
                v8::Number::new(scope, f64::from(dy)).into(),
                v8::Number::new(scope, f64::from(dx)).into()
            ]
        })
    }

    pub fn emit(&mut self, topic: &str, json: &str) -> Result<(), Error> {
        self.call("emit", |scope| {
            let topic = v8::String::new(scope, topic).expect("topics are short");
            let value = parse_json_or_null(scope, json);
            smallvec![topic.into(), value]
        })
    }

    pub fn next_deadline(&mut self) -> Option<Instant> {
        self.isolate
            .get_slot::<Timers>()
            .expect("set at startup")
            .next_deadline()
            .into_iter()
            .chain(self.tasks.queue().next_deadline())
            .min()
    }

    pub fn tasks(&self) -> &Tasks {
        self.tasks.queue()
    }

    pub fn run_tasks(&mut self) {
        self.tasks.queue().run_due(&mut self.isolate);
    }

    pub fn free_memory(&mut self) {
        self.isolate.low_memory_notification();
    }

    pub fn fire_due(&mut self) -> Result<(), Error> {
        let due = self
            .isolate
            .get_slot_mut::<Timers>()
            .expect("set at startup")
            .take_due(Instant::now());
        if due.is_empty() {
            return Ok(());
        }
        self.call("fire", |scope| {
            let ids: Vec<v8::Local<v8::Value>> = due
                .iter()
                .map(|&id| v8::Integer::new_from_unsigned(scope, id).into())
                .collect();
            smallvec![v8::Array::new_with_elements(scope, &ids).into()]
        })
    }

    pub fn quitting(&self) -> bool {
        self.isolate
            .get_slot::<natives::Quit>()
            .expect("set at startup")
            .0
    }

    pub fn represented(&self) -> impl Iterator<Item = (Node, u32)> + '_ {
        self.represented.iter().map(|(&id, &node)| (node, id))
    }

    pub fn launch(
        &mut self,
        app_id: &str,
        action: Option<&str>,
        uris: &[String],
        token: Option<&str>,
    ) {
        self.isolate
            .get_slot_mut::<Apps>()
            .expect("set at startup")
            .launch(app_id, action, uris, token);
    }

    pub fn reopen(&mut self, app_id: &str, windows: Option<&str>, token: Option<&str>) {
        self.isolate
            .get_slot_mut::<Apps>()
            .expect("set at startup")
            .reopen(app_id, windows, token);
    }

    pub fn picture(&self, source: &str) -> Option<Source> {
        self.windows.source(source)
    }

    pub fn take_requests(&mut self) -> Vec<Request> {
        std::mem::take(
            &mut self
                .isolate
                .get_slot_mut::<Requests>()
                .expect("set at startup")
                .0,
        )
    }

    pub fn apply(&mut self, scene: &mut Scene) {
        let ops = std::mem::take(
            &mut self
                .isolate
                .get_slot_mut::<Pending>()
                .expect("set at startup")
                .0,
        );
        for op in ops {
            match op {
                Op::Create(id) => {
                    let node = scene.create(Element::new(Style::default()));
                    self.nodes.insert(id, node);
                    self.ids.insert(node, id);
                }
                Op::Style(id, props) => {
                    let Some(&node) = self.nodes.get(&id) else {
                        continue;
                    };
                    scene.set_layout(node, props.layout);
                    scene.set_visual(node, props.visual);
                    scene.set_states(node, props.variants);
                    scene.set_motion(node, props.motion);
                    scene.set_typography(node, props.typography);
                }
                Op::RichText(id, text) => {
                    if let Some(&node) = self.nodes.get(&id) {
                        let RichText {
                            content,
                            spans,
                            colors,
                        } = *text;
                        scene.set_rich_text(node, &content, spans, colors);
                    }
                }
                Op::Selectable(id, color) => {
                    if let Some(&node) = self.nodes.get(&id) {
                        scene.set_selectable(node, color);
                    }
                }
                Op::SelectAll(id) => {
                    if let Some(&node) = self.nodes.get(&id) {
                        scene.select_all(node);
                    }
                }
                Op::Text(id, content) => {
                    if let Some(&node) = self.nodes.get(&id) {
                        scene.set_text(node, &content);
                    }
                }
                Op::Append(parent, child) | Op::Insert(parent, child, _)
                    if self.detached.contains_key(&child) =>
                {
                    if let (Some(&node), Some(&owner)) =
                        (self.nodes.get(&child), self.nodes.get(&parent))
                    {
                        self.detached[&child].attach(scene, node, child);
                        scene.set_surface_owner(node, owner);
                    }
                }
                Op::Append(parent, child) => {
                    let (Some(&parent_node), Some(&child_node)) =
                        (self.nodes.get(&parent), self.nodes.get(&child))
                    else {
                        continue;
                    };
                    match self.popups.get(&child) {
                        Some(&placement) => scene.add_popup(child_node, parent_node, placement),
                        None => scene.append(parent_node, child_node),
                    }
                }
                Op::Insert(parent, child, before) => {
                    let (Some(&parent_node), Some(&child_node)) =
                        (self.nodes.get(&parent), self.nodes.get(&child))
                    else {
                        continue;
                    };
                    match self.popups.get(&child) {
                        Some(&placement) => scene.add_popup(child_node, parent_node, placement),
                        None => {
                            if let Some(&before_node) = self.nodes.get(&before) {
                                scene.insert_before(parent_node, child_node, before_node);
                            }
                        }
                    }
                }
                Op::Popup(id, placement) => {
                    if self.popups.insert(id, placement).is_some()
                        && let Some(&node) = self.nodes.get(&id)
                    {
                        scene.update_popup(node, placement);
                    }
                }
                Op::Decoration(id, toplevel) => {
                    self.detached.insert(id, Detached::Decoration(toplevel));
                }
                Op::Sheet(id, toplevel, top) => {
                    self.detached.insert(id, Detached::Sheet(toplevel, top));
                    if let Some(&node) = self.nodes.get(&id)
                        && scene.holds_sheet(node)
                    {
                        scene.add_sheet(node, toplevel, top);
                    }
                }
                Op::Cover(id, output) => {
                    self.detached.insert(id, Detached::Cover(output));
                }
                Op::Layer(id, placement) => {
                    self.detached.insert(id, Detached::Layer(placement));
                    if let Some(&node) = self.nodes.get(&id)
                        && scene.holds_layer(node)
                    {
                        scene.place_layer(node, id, placement);
                    }
                }
                Op::Remove(id) => {
                    let Some(&node) = self.nodes.get(&id) else {
                        continue;
                    };
                    let removed = scene.remove(node);
                    for node in removed {
                        if let Some(id) = self.ids.remove(&node) {
                            self.nodes.remove(&id);
                            self.frames.remove(node);
                            self.popups.remove(&id);
                            self.detached.remove(&id);
                        }
                    }
                    self.represented
                        .retain(|_, shown| self.ids.contains_key(shown));
                }
                Op::Mount(id) if self.detached.contains_key(&id) => {
                    if let Some(&node) = self.nodes.get(&id) {
                        self.detached[&id].attach(scene, node, id);
                    }
                }
                Op::Mount(id) => {
                    if let Some(&node) = self.nodes.get(&id) {
                        scene.append(scene.root(), node);
                    }
                }
                Op::Accessibility(id, info) => {
                    if let Some(&node) = self.nodes.get(&id) {
                        scene.set_accessibility(node, info);
                    }
                }
                Op::Focus(id, ring, color) => {
                    let ring = self.nodes.get(&ring).copied().zip(color);
                    scene.set_focus(self.nodes.get(&id).copied(), ring);
                }
                Op::Square(square) => scene.set_square(square),
                Op::Listen(id, listen) => {
                    if let Some(&node) = self.nodes.get(&id) {
                        scene.listen(node, listen);
                    }
                }
                Op::Image(id, source, fit, tint, pixelated) => {
                    if let Some(&node) = self.nodes.get(&id) {
                        let source = if let Some(name) = source.strip_prefix("frame:") {
                            self.frames.bind(node, name, fit, tint, pixelated)
                        } else {
                            self.frames.remove(node);
                            self.picture(&source)
                        };
                        let picture = source.map(|source| Picture {
                            source,
                            fit,
                            tint,
                            pixelated,
                        });
                        scene.set_image(node, picture);
                    }
                }
                Op::Preview(id, toplevel) => {
                    if let Some(&node) = self.nodes.get(&id) {
                        scene.set_preview(node, toplevel);
                    }
                }
                Op::Ink(id, tool) => {
                    if let Some(&node) = self.nodes.get(&id) {
                        scene.set_ink(node, tool);
                    }
                }
                Op::ShowInk(id, strokes, shown) => {
                    if let Some(&node) = self.nodes.get(&id) {
                        scene.show_ink(node, &strokes, shown);
                    }
                }
                Op::Grid(id, view) => {
                    if let Some(&node) = self.nodes.get(&id) {
                        scene.set_grid(node, view);
                    }
                }
                Op::Graph(id, view) => {
                    if let Some(&node) = self.nodes.get(&id) {
                        scene.set_graph(node, view);
                    }
                }
                Op::Screen(id, view) => {
                    if let Some(&node) = self.nodes.get(&id) {
                        scene.set_screen(node, view);
                    }
                }
                Op::Reshape => scene.reshape(),
                Op::Represent(id, toplevel) => {
                    if let Some(&node) = self.nodes.get(&id) {
                        self.represented.insert(toplevel, node);
                    }
                }
            }
        }
    }

    fn evaluate(&mut self, interface: Interface) -> Result<(), Error> {
        v8::scope!(let scope, &mut self.isolate);
        let context = v8::Local::new(scope, &self.context);
        let scope = &mut v8::ContextScope::new(scope, context);
        v8::tc_scope!(let scope, scope);
        if interface.run(scope).is_none() || scope.has_caught() {
            return Err(stopped(scope));
        }
        scope.perform_microtask_checkpoint();
        if scope.has_caught() {
            return Err(stopped(scope));
        }
        Ok(())
    }

    pub(crate) fn call(
        &mut self,
        name: &'static str,
        arguments: impl for<'s> FnOnce(
            &mut v8::PinScope<'s, '_>,
        ) -> SmallVec<[v8::Local<'s, v8::Value>; 8]>,
    ) -> Result<(), Error> {
        v8::scope!(let scope, &mut self.isolate);
        let context = v8::Local::new(scope, &self.context);
        let scope = &mut v8::ContextScope::new(scope, context);
        v8::tc_scope!(let scope, scope);
        let adler = v8::Local::new(scope, &self.adler);
        let function = if let Some(cached) = self.callbacks.get(name) {
            v8::Local::new(scope, cached)
        } else {
            let key = v8::String::new(scope, name).expect("short");
            let function = adler
                .get(scope, key.into())
                .and_then(|value| v8::Local::<v8::Function>::try_from(value).ok())
                .ok_or("the script never loaded Adler's runtime")?;
            self.callbacks
                .insert(name, v8::Global::new(scope, function));
            function
        };
        let arguments = arguments(scope);
        if function.call(scope, adler.into(), &arguments).is_none() {
            let error = exception(scope);
            scope.reset();
            failed(scope, &error);
        }
        scope.perform_microtask_checkpoint();
        Ok(())
    }
}

fn app_image(source: &str) -> bool {
    source.starts_with('/') && (source.contains("/icons/hicolor/") || source.contains("/pixmaps/"))
}

pub(crate) fn parse_json_or_null<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    json: &str,
) -> v8::Local<'s, v8::Value> {
    v8::tc_scope!(let tc, scope);
    let parsed = v8::String::new(tc, json).and_then(|text| v8::json::parse(tc, text));
    parsed.unwrap_or_else(|| v8::null(tc).into())
}

fn stopped(scope: &mut v8::PinnedRef<'_, v8::TryCatch<'_, '_, v8::HandleScope<'_>>>) -> Error {
    let error = exception(scope);
    failed(scope, &error);
    "the script stopped with an error".into()
}

fn exception(scope: &mut v8::PinnedRef<'_, v8::TryCatch<'_, '_, v8::HandleScope<'_>>>) -> String {
    let stack = scope.stack_trace().or_else(|| scope.exception());
    stack.map_or_else(
        || "the script failed".to_owned(),
        |value| value.to_rust_string_lossy(scope),
    )
}
