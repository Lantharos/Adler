use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Once;

use adler_scene::taffy::Style;
use adler_scene::{Element, Image, Node, PopupPlacement, Scene, TextSystem};
use smallvec::{SmallVec, smallvec};

use std::time::Instant;

use crate::Error;
use crate::desktop::{DIRECTIONS, Images, Request, Requests, Toplevel};
use crate::icu;
use crate::natives;
use crate::ops::{Detached, Op, Pending};
use crate::timers::Timers;
use adler_apps::{AppChanges, Apps};

pub struct ScriptKey<'a> {
    pub name: &'a str,
    pub text: Option<char>,
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub logo: bool,
    pub pressed: bool,
}

const MAX_HEAP_BYTES: usize = 512 * 1024 * 1024;

pub struct Script {
    isolate: v8::OwnedIsolate,
    context: v8::Global<v8::Context>,
    adler: v8::Global<v8::Object>,
    callbacks: HashMap<&'static str, v8::Global<v8::Function>>,
    nodes: HashMap<u32, Node>,
    pub(crate) ids: HashMap<Node, u32>,
    images: Images,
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
        |value| value.to_rust_string_lossy(scope),
    );
    eprintln!("adler: unhandled promise rejection: {reason}");
}

impl Script {
    pub fn new(source: &str, feeds: &[(&str, &str)]) -> Result<Self, Error> {
        static PLATFORM: Once = Once::new();
        PLATFORM.call_once(|| {
            icu::use_system_data();
            v8::V8::initialize_platform(v8::new_default_platform(0, false).make_shared());
            v8::V8::initialize();
        });
        let mut isolate =
            v8::Isolate::new(v8::CreateParams::default().heap_limits(0, MAX_HEAP_BYTES));
        isolate.set_microtasks_policy(v8::MicrotasksPolicy::Explicit);
        isolate.set_promise_reject_callback(on_promise_reject);
        isolate.set_slot(Pending::default());
        isolate.set_slot(Requests::default());
        isolate.set_slot(Apps::default());
        isolate.set_slot(Timers::default());
        isolate.set_slot(natives::Quit::default());
        isolate.set_slot(natives::Fonts::default());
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
            isolate,
            context,
            adler,
            callbacks: HashMap::new(),
            nodes: HashMap::new(),
            ids: HashMap::new(),
            images: Images::default(),
            represented: HashMap::new(),
            popups: HashMap::new(),
            detached: HashMap::new(),
        };
        script.evaluate(source)?;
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
                Some(text) => v8::String::new(scope, text.encode_utf8(&mut [0; 4]))
                    .expect("one character")
                    .into(),
                None => v8::null(scope).into(),
            };
            set(scope, "text", text);
            let root = v8::Integer::new_from_unsigned(scope, root).into();
            set(scope, "root", root);
            for (field, value) in [
                ("shift", key.shift),
                ("ctrl", key.ctrl),
                ("alt", key.alt),
                ("logo", key.logo),
                ("pressed", key.pressed),
            ] {
                let value = v8::Boolean::new(scope, value).into();
                set(scope, field, value);
            }
            smallvec![object.into()]
        })
    }

    pub fn places(&mut self, scene: &Scene, root: Option<Node>) {
        let places = root.map_or_else(Vec::new, |root| scene.places(root));
        let known = places
            .into_iter()
            .filter_map(|(node, rect)| Some((*self.ids.get(&node)?, rect)))
            .collect();
        self.isolate
            .get_slot_mut::<natives::Places>()
            .expect("set at startup")
            .0 = known;
    }

    pub fn apps_changed(&mut self, scene: &mut Scene, changes: AppChanges) -> Result<bool, Error> {
        let apps = self.isolate.get_slot_mut::<Apps>().expect("set at startup");
        let updated = apps.invalidate(&changes);
        let windows = self.images.refresh(scene, &changes);
        if updated {
            self.call("appsChanged", |_| smallvec![])?;
        }
        Ok(updated || windows)
    }

    pub fn toplevels(&mut self, toplevels: &[Toplevel]) -> Result<(), Error> {
        let apps = self.isolate.get_slot_mut::<Apps>().expect("set at startup");
        let infos: Vec<(String, String)> = toplevels
            .iter()
            .map(|toplevel| {
                let info = apps.info(toplevel.app_id);
                let icon = info
                    .icon
                    .as_deref()
                    .and_then(|icon| icon.to_str())
                    .unwrap_or_default()
                    .to_owned();
                (info.name.clone(), icon)
            })
            .collect();
        self.images.forget_window_icons(toplevels);
        let window_icons: Vec<String> = toplevels
            .iter()
            .map(|toplevel| self.images.window_icon(toplevel))
            .collect();
        self.call("toplevels", |scope| {
            let items: Vec<v8::Local<v8::Value>> = toplevels
                .iter()
                .zip(&infos)
                .zip(&window_icons)
                .map(|((toplevel, (app_name, app_icon)), window_icon)| {
                    let object = v8::Object::new(scope);
                    let set =
                        |scope: &mut v8::PinScope, name: &str, value: v8::Local<v8::Value>| {
                            let name = v8::String::new(scope, name).expect("short");
                            object.set(scope, name.into(), value);
                        };
                    let id = v8::Integer::new_from_unsigned(scope, toplevel.id).into();
                    set(scope, "id", id);
                    let output = match toplevel.output {
                        Some(output) => v8::Integer::new_from_unsigned(scope, output).into(),
                        None => v8::Integer::new(scope, -1).into(),
                    };
                    set(scope, "output", output);
                    let pid = match toplevel.pid {
                        Some(pid) => v8::Integer::new_from_unsigned(scope, pid).into(),
                        None => v8::null(scope).into(),
                    };
                    set(scope, "pid", pid);
                    for (field, value) in [
                        ("identifier", toplevel.identifier),
                        ("title", toplevel.title),
                        ("appId", toplevel.app_id),
                        ("name", app_name.as_str()),
                        ("icon", app_icon.as_str()),
                        ("windowIcon", window_icon.as_str()),
                    ] {
                        let value = v8::String::new(scope, value)
                            .expect("names are short")
                            .into();
                        set(scope, field, value);
                    }
                    for (field, value) in [
                        ("activated", toplevel.activated),
                        ("minimized", toplevel.minimized),
                        ("decorated", toplevel.decorated),
                        ("maximized", toplevel.maximized),
                        ("alwaysOnTop", toplevel.always_on_top),
                        ("urgent", toplevel.urgent),
                        ("x11", toplevel.x11),
                        ("enlarged", toplevel.enlarged),
                        ("fullscreen", toplevel.fullscreen),
                        ("game", toplevel.game),
                        ("notResponding", toplevel.not_responding),
                        ("sticky", toplevel.sticky),
                    ] {
                        let value = v8::Boolean::new(scope, value).into();
                        set(scope, field, value);
                    }
                    let place = match toplevel.place {
                        Some((output, rect)) => {
                            let place = v8::Object::new(scope);
                            let output = v8::Integer::new_from_unsigned(scope, output).into();
                            let key = v8::String::new(scope, "output").expect("short");
                            place.set(scope, key.into(), output);
                            for (field, value) in
                                ["x", "y", "width", "height"].into_iter().zip(rect)
                            {
                                let value = v8::Integer::new(scope, value).into();
                                let key = v8::String::new(scope, field).expect("short");
                                place.set(scope, key.into(), value);
                            }
                            place.into()
                        }
                        None => v8::null(scope).into(),
                    };
                    set(scope, "place", place);
                    let workspace = match toplevel.workspace {
                        Some(index) => v8::Integer::new_from_unsigned(scope, index).into(),
                        None => v8::null(scope).into(),
                    };
                    set(scope, "workspace", workspace);
                    let displays: Vec<v8::Local<v8::Value>> = DIRECTIONS
                        .iter()
                        .filter(|&&(_, bit)| toplevel.displays & bit != 0)
                        .map(|&(name, _)| v8::String::new(scope, name).expect("short").into())
                        .collect();
                    let displays = v8::Array::new_with_elements(scope, &displays).into();
                    set(scope, "displays", displays);
                    let tileable = v8::Boolean::new(scope, toplevel.tileable).into();
                    set(scope, "tileable", tileable);
                    for (name, dimensions) in [
                        (
                            "workArea",
                            toplevel.work_area.as_ref().map(|v| v.as_slice()),
                        ),
                        (
                            "interaction",
                            toplevel.interaction.as_ref().map(|v| v.as_slice()),
                        ),
                    ] {
                        let value = if let Some(dimensions) = dimensions {
                            let object = v8::Object::new(scope);
                            for (field, &number) in
                                ["x", "y", "width", "height", "edges", "columns", "rows"]
                                    .into_iter()
                                    .zip(dimensions)
                            {
                                let key = v8::String::new(scope, field).expect("short");
                                let value = v8::Integer::new(scope, number).into();
                                object.set(scope, key.into(), value);
                            }
                            object.into()
                        } else {
                            v8::null(scope).into()
                        };
                        set(scope, name, value);
                    }
                    object.into()
                })
                .collect();
            smallvec![v8::Array::new_with_elements(scope, &items).into()]
        })
    }

    pub fn scroll(&mut self, delta: f32) -> Result<(), Error> {
        self.call("scroll", |scope| {
            smallvec![v8::Number::new(scope, f64::from(delta)).into()]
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

    pub fn fonts(&self) -> Rc<RefCell<TextSystem>> {
        self.isolate
            .get_slot::<natives::Fonts>()
            .expect("set at startup")
            .0
            .clone()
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

    pub fn open(&mut self, uri: &str, token: Option<&str>) {
        adler_apps::spawn(
            &["gio".into(), "open".into(), "--".into(), uri.into()],
            token,
        );
    }

    pub fn image(&mut self, source: &str) -> Option<Image> {
        self.images.load(source)
    }

    pub fn forget_image(&mut self, source: &str) {
        self.images.forget(source);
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
                        self.detached[&child].attach(scene, node);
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
                        scene.place_layer(node, placement);
                    }
                }
                Op::Remove(id) => {
                    let Some(&node) = self.nodes.get(&id) else {
                        continue;
                    };
                    let removed = scene.remove(node);
                    for node in removed {
                        self.images.removed(node);
                        if let Some(id) = self.ids.remove(&node) {
                            self.nodes.remove(&id);
                            self.popups.remove(&id);
                            self.detached.remove(&id);
                        }
                    }
                    self.represented
                        .retain(|_, shown| self.ids.contains_key(shown));
                }
                Op::Mount(id) if self.detached.contains_key(&id) => {
                    if let Some(&node) = self.nodes.get(&id) {
                        self.detached[&id].attach(scene, node);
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
                Op::Listen(id, listen) => {
                    if let Some(&node) = self.nodes.get(&id) {
                        scene.listen(node, listen);
                    }
                }
                Op::Image(id, source, fit, tint) => {
                    if let Some(&node) = self.nodes.get(&id) {
                        self.images.apply(scene, node, source, fit, tint);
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
                Op::Represent(id, toplevel) => {
                    if let Some(&node) = self.nodes.get(&id) {
                        self.represented.insert(toplevel, node);
                    }
                }
            }
        }
    }

    fn evaluate(&mut self, source: &str) -> Result<(), Error> {
        v8::scope!(let scope, &mut self.isolate);
        let context = v8::Local::new(scope, &self.context);
        let scope = &mut v8::ContextScope::new(scope, context);
        v8::tc_scope!(let scope, scope);
        let code = v8::String::new(scope, source).ok_or("the script is too large")?;
        let ran = v8::Script::compile(scope, code, None).and_then(|script| script.run(scope));
        if ran.is_none() || scope.has_caught() {
            return Err(exception(scope).into());
        }
        scope.perform_microtask_checkpoint();
        if scope.has_caught() {
            return Err(exception(scope).into());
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
        let called = function.call(scope, adler.into(), &arguments);
        if called.is_none() || scope.has_caught() {
            return Err(exception(scope).into());
        }
        scope.perform_microtask_checkpoint();
        if scope.has_caught() {
            return Err(exception(scope).into());
        }
        Ok(())
    }
}

pub(crate) fn parse_json_or_null<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    json: &str,
) -> v8::Local<'s, v8::Value> {
    v8::tc_scope!(let tc, scope);
    let parsed = v8::String::new(tc, json).and_then(|text| v8::json::parse(tc, text));
    parsed.unwrap_or_else(|| v8::null(tc).into())
}

fn exception(scope: &mut v8::PinnedRef<'_, v8::TryCatch<'_, '_, v8::HandleScope<'_>>>) -> String {
    let stack = scope.stack_trace().or_else(|| scope.exception());
    stack.map_or_else(
        || "the script failed".to_owned(),
        |value| value.to_rust_string_lossy(scope),
    )
}
