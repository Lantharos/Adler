use std::collections::HashMap;
use std::io;
use std::path::Path;

use adler_engine::{Interface, IsolateTasks, Tasks, Workers};
use adler_scene::{Fonts, Node, Pictures, PopupPlacement, Scene, Source};
use smallvec::{SmallVec, smallvec};

use std::time::Instant;

use crate::Error;
use crate::desktop::{Request, Requests, Toplevel};
use crate::editor::{Documents, Editors};
use crate::failures::{Failures, Rejections, failed, noticed};
use crate::natives;
use crate::ops::{Detached, Pending};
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

/// What the script does with errors nothing in it caught.
pub(crate) const UNHANDLED: &str = "unhandled";
const MAX_HEAP_BYTES: usize = 512 * 1024 * 1024;

pub struct Script {
    pub(crate) isolate: v8::OwnedIsolate,
    tasks: IsolateTasks,
    context: v8::Global<v8::Context>,
    adler: v8::Global<v8::Object>,
    callbacks: HashMap<&'static str, Option<v8::Global<v8::Function>>>,
    pub(crate) nodes: HashMap<u32, Node>,
    pub(crate) ids: HashMap<Node, u32>,
    windows: Windows,
    pub(crate) frames: crate::frames::Frames,
    pub(crate) represented: HashMap<u32, Node>,
    pub(crate) popups: HashMap<u32, PopupPlacement>,
    pub(crate) detached: HashMap<u32, Detached>,
}

impl Script {
    /// Starts an engine for a script, which [`start`](Self::start) then runs.
    pub fn new(fonts: Fonts) -> Self {
        adler_engine::start(Workers::PerCore);
        let (mut isolate, tasks) =
            IsolateTasks::create(v8::CreateParams::default().heap_limits(0, MAX_HEAP_BYTES));
        isolate.set_microtasks_policy(v8::MicrotasksPolicy::Explicit);
        isolate.set_promise_reject_callback(noticed);
        isolate.set_slot(Pending::default());
        isolate.set_slot(Requests::default());
        isolate.set_slot(Apps::default());
        isolate.set_slot(Watched::default());
        isolate.set_slot(Timers::default());
        isolate.set_slot(Editors::default());
        isolate.set_slot(Documents::new(tasks.waker()));
        isolate.set_slot(Failures::default());
        isolate.set_slot(Rejections::default());
        isolate.set_slot(natives::Quit::default());
        isolate.set_slot(fonts);
        isolate.set_slot(natives::Places::default());
        #[cfg(debug_assertions)]
        isolate.set_slot(crate::draft::Origins::default());
        let (context, adler) = {
            v8::scope!(let scope, &mut isolate);
            let context = v8::Context::new(scope, Default::default());
            let scope = &mut v8::ContextScope::new(scope, context);
            let adler = natives::install(scope, context);
            (
                v8::Global::new(scope, context),
                v8::Global::new(scope, adler),
            )
        };
        Self {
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
        }
    }

    /// Runs the script, which finds the first value of every topic in `topics`.
    pub fn start(&mut self, interface: Interface, topics: &[(&str, &str)]) -> Result<(), Error> {
        if interface.source.is_empty() {
            return Err("this build left the interface out. Build it again without ADLER_DEV or ADLER_BINDINGS".into());
        }
        #[cfg(debug_assertions)]
        if let Some(map) = interface.map {
            self.isolate.set_slot(crate::draft::Origins::File(map));
        }
        self.start_with(topics, |scope| interface.run(scope))
    }

    pub(crate) fn start_with(
        &mut self,
        topics: &[(&str, &str)],
        run: impl for<'s, 'i> FnOnce(&mut v8::PinScope<'s, 'i>) -> Option<v8::Local<'s, v8::Value>>,
    ) -> Result<(), Error> {
        self.within(|scope, adler| {
            natives::set_topics(scope, adler, topics);
            if run(scope).is_none() || scope.has_caught() {
                return Err(stopped(scope));
            }
            scope.perform_microtask_checkpoint();
            if scope.has_caught() {
                return Err(stopped(scope));
            }
            Ok(())
        })?;
        if !self.loaded() {
            return Err("the script never loaded Adler's runtime".into());
        }
        self.report_rejections();
        Ok(())
    }

    /// Whether the script loaded as far as Adler's own part.
    pub fn loaded(&mut self) -> bool {
        self.callback("dispatch").is_some()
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
            .chain(self.caret_blinks_at())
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
        let now = Instant::now();
        self.blink_caret(now);
        let due = self
            .isolate
            .get_slot_mut::<Timers>()
            .expect("set at startup")
            .take_due(now);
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

    /// Works inside the script's context, with Adler's object at hand.
    pub(crate) fn within<T>(
        &mut self,
        work: impl for<'s> FnOnce(
            &mut v8::PinnedRef<'_, v8::TryCatch<'_, 's, v8::HandleScope<'_>>>,
            v8::Local<'s, v8::Object>,
        ) -> T,
    ) -> T {
        v8::scope!(let scope, &mut self.isolate);
        let context = v8::Local::new(scope, &self.context);
        let scope = &mut v8::ContextScope::new(scope, context);
        v8::tc_scope!(let scope, scope);
        let adler = v8::Local::new(scope, &self.adler);
        work(scope, adler)
    }

    /// The function the script handles something with, if it loaded the part that does.
    fn callback(&mut self, name: &'static str) -> Option<v8::Global<v8::Function>> {
        if let Some(known) = self.callbacks.get(name) {
            return known.clone();
        }
        let found = self.within(|scope, adler| {
            let key = v8::String::new(scope, name).expect("short");
            let function = adler
                .get(scope, key.into())
                .and_then(|value| v8::Local::<v8::Function>::try_from(value).ok())?;
            Some(v8::Global::new(scope, function))
        });
        self.callbacks.insert(name, found.clone());
        found
    }

    pub(crate) fn call(
        &mut self,
        name: &'static str,
        arguments: impl for<'s> FnOnce(
            &mut v8::PinScope<'s, '_>,
        ) -> SmallVec<[v8::Local<'s, v8::Value>; 8]>,
    ) -> Result<(), Error> {
        let Some(function) = self.callback(name) else {
            return Ok(());
        };
        let thrown = self.within(|scope, adler| {
            let function = v8::Local::new(scope, function);
            let arguments = arguments(scope);
            let finished = function.call(scope, adler.into(), &arguments).is_some();
            let thrown = scope
                .exception()
                .map(|thrown| v8::Global::new(scope, thrown));
            if !finished && (thrown.is_none() || name == UNHANDLED) {
                let error = exception(scope);
                failed(scope, &error);
            }
            scope.reset();
            scope.perform_microtask_checkpoint();
            thrown
        });
        if let Some(thrown) = thrown.filter(|_| name != UNHANDLED) {
            self.unhandled(thrown)?;
        }
        self.report_rejections();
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
