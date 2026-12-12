use std::collections::HashMap;
use std::sync::Once;

use adler_scene::taffy::Style;
use adler_scene::{Element, Node, Scene};

use crate::Error;
use crate::desktop::{Images, Requests, Toplevel, ToplevelRequest, decode_request};
use crate::ops::{Op, Pending, decode};

pub struct ScriptKey<'a> {
    pub name: &'a str,
    pub text: Option<char>,
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub logo: bool,
}

pub struct Script {
    isolate: v8::OwnedIsolate,
    context: v8::Global<v8::Context>,
    nodes: HashMap<u32, Node>,
    ids: HashMap<Node, u32>,
    images: Images,
}

impl Script {
    pub fn new(source: &str) -> Result<Self, Error> {
        static PLATFORM: Once = Once::new();
        PLATFORM.call_once(|| {
            v8::V8::initialize_platform(v8::new_default_platform(0, false).make_shared());
            v8::V8::initialize();
        });
        let mut isolate = v8::Isolate::new(v8::CreateParams::default());
        isolate.set_microtasks_policy(v8::MicrotasksPolicy::Explicit);
        isolate.set_slot(Pending::default());
        isolate.set_slot(Requests::default());
        let context = {
            v8::scope!(let scope, &mut isolate);
            let context = v8::Context::new(scope, Default::default());
            let scope = &mut v8::ContextScope::new(scope, context);
            install_natives(scope, context);
            v8::Global::new(scope, context)
        };
        let mut script = Self {
            isolate,
            context,
            nodes: HashMap::new(),
            ids: HashMap::new(),
            images: Images::default(),
        };
        script.evaluate(source)?;
        Ok(script)
    }

    pub fn click(&mut self, node: Node) -> Result<(), Error> {
        let Some(&id) = self.ids.get(&node) else {
            return Ok(());
        };
        self.call("dispatch", |scope| {
            vec![
                v8::Integer::new_from_unsigned(scope, id).into(),
                v8::String::new(scope, "click").expect("short").into(),
            ]
        })
    }

    pub fn key(&mut self, key: ScriptKey) -> Result<(), Error> {
        self.call("key", |scope| {
            let object = v8::Object::new(scope);
            let text = key.text.map(String::from);
            let set = |scope: &mut v8::PinScope, name: &str, value: v8::Local<v8::Value>| {
                let name = v8::String::new(scope, name).expect("short");
                object.set(scope, name.into(), value);
            };
            let name = v8::String::new(scope, key.name)
                .expect("key names are short")
                .into();
            set(scope, "key", name);
            let text = match text {
                Some(text) => v8::String::new(scope, &text).expect("one character").into(),
                None => v8::null(scope).into(),
            };
            set(scope, "text", text);
            for (field, value) in [
                ("shift", key.shift),
                ("ctrl", key.ctrl),
                ("alt", key.alt),
                ("logo", key.logo),
            ] {
                let value = v8::Boolean::new(scope, value).into();
                set(scope, field, value);
            }
            vec![object.into()]
        })
    }

    pub fn toplevels(&mut self, toplevels: &[Toplevel]) -> Result<(), Error> {
        self.call("toplevels", |scope| {
            let items: Vec<v8::Local<v8::Value>> = toplevels
                .iter()
                .map(|toplevel| {
                    let object = v8::Object::new(scope);
                    let set =
                        |scope: &mut v8::PinScope, name: &str, value: v8::Local<v8::Value>| {
                            let name = v8::String::new(scope, name).expect("short");
                            object.set(scope, name.into(), value);
                        };
                    let id = v8::Integer::new_from_unsigned(scope, toplevel.id).into();
                    set(scope, "id", id);
                    for (field, value) in [
                        ("title", toplevel.title),
                        ("appId", toplevel.app_id),
                        ("name", toplevel.name),
                        (
                            "icon",
                            toplevel
                                .icon
                                .and_then(|icon| icon.to_str())
                                .unwrap_or_default(),
                        ),
                    ] {
                        let value = v8::String::new(scope, value)
                            .expect("names are short")
                            .into();
                        set(scope, field, value);
                    }
                    for (field, value) in [
                        ("activated", toplevel.activated),
                        ("minimized", toplevel.minimized),
                    ] {
                        let value = v8::Boolean::new(scope, value).into();
                        set(scope, field, value);
                    }
                    object.into()
                })
                .collect();
            vec![v8::Array::new_with_elements(scope, &items).into()]
        })
    }

    pub fn take_requests(&mut self) -> Vec<ToplevelRequest> {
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
                    let node = self.nodes[&id];
                    scene.set_layout(node, props.layout);
                    scene.set_visual(node, props.visual);
                    scene.set_states(node, props.hover, props.pressed);
                    scene.set_typography(node, props.typography);
                }
                Op::Text(id, content) => scene.set_text(self.nodes[&id], &content),
                Op::Append(parent, child) => scene.append(self.nodes[&parent], self.nodes[&child]),
                Op::Insert(parent, child, before) => {
                    scene.insert_before(
                        self.nodes[&parent],
                        self.nodes[&child],
                        self.nodes[&before],
                    );
                }
                Op::Remove(id) => {
                    let node = self.nodes[&id];
                    let removed = scene.remove(node);
                    for node in removed {
                        if let Some(id) = self.ids.remove(&node) {
                            self.nodes.remove(&id);
                        }
                    }
                }
                Op::Mount(id) => scene.append(scene.root(), self.nodes[&id]),
                Op::Listen(id) => scene.set_listening(self.nodes[&id], true),
                Op::Image(id, source, fit) => {
                    self.images.apply(scene, self.nodes[&id], &source, fit)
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
        if ran.is_none() {
            return Err(exception(scope).into());
        }
        scope.perform_microtask_checkpoint();
        Ok(())
    }

    fn call(
        &mut self,
        name: &str,
        arguments: impl for<'s> FnOnce(&mut v8::PinScope<'s, '_>) -> Vec<v8::Local<'s, v8::Value>>,
    ) -> Result<(), Error> {
        v8::scope!(let scope, &mut self.isolate);
        let context = v8::Local::new(scope, &self.context);
        let scope = &mut v8::ContextScope::new(scope, context);
        v8::tc_scope!(let scope, scope);
        let adler = global_adler(scope, context);
        let key = v8::String::new(scope, name).expect("short");
        let function = adler
            .get(scope, key.into())
            .and_then(|value| v8::Local::<v8::Function>::try_from(value).ok())
            .ok_or("the script never loaded Adler's runtime")?;
        let arguments = arguments(scope);
        let called = function.call(scope, adler.into(), &arguments);
        scope.perform_microtask_checkpoint();
        match called {
            Some(_) if !scope.has_caught() => Ok(()),
            _ => Err(exception(scope).into()),
        }
    }
}

fn install_natives(scope: &mut v8::PinScope, context: v8::Local<v8::Context>) {
    let adler = v8::Object::new(scope);
    let natives = [
        ("flush", v8::Function::new(scope, flush)),
        ("log", v8::Function::new(scope, log)),
        ("toplevel", v8::Function::new(scope, toplevel)),
    ];
    for (name, function) in natives {
        let name = v8::String::new(scope, name).expect("short");
        adler.set(
            scope,
            name.into(),
            function.expect("natives compile").into(),
        );
    }
    let key = v8::String::new(scope, "adler").expect("short");
    context.global(scope).set(scope, key.into(), adler.into());
}

fn global_adler<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    context: v8::Local<v8::Context>,
) -> v8::Local<'s, v8::Object> {
    let key = v8::String::new(scope, "adler").expect("short");
    context
        .global(scope)
        .get(scope, key.into())
        .and_then(|value| value.to_object(scope))
        .expect("installed at startup")
}

fn exception(scope: &mut v8::PinnedRef<'_, v8::TryCatch<'_, '_, v8::HandleScope<'_>>>) -> String {
    let stack = scope.stack_trace().or_else(|| scope.exception());
    stack.map_or_else(
        || "the script failed".to_owned(),
        |value| value.to_rust_string_lossy(scope),
    )
}

fn flush<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    arguments: v8::FunctionCallbackArguments<'s>,
    _: v8::ReturnValue,
) {
    let Ok(batch) = v8::Local::<v8::Array>::try_from(arguments.get(0)) else {
        return;
    };
    let mut ops = Vec::new();
    decode(scope, batch, &mut ops);
    scope
        .get_slot_mut::<Pending>()
        .expect("set at startup")
        .0
        .extend(ops);
}

fn log(scope: &mut v8::PinScope, arguments: v8::FunctionCallbackArguments, _: v8::ReturnValue) {
    eprintln!("{}", arguments.get(0).to_rust_string_lossy(scope));
}

fn toplevel(
    scope: &mut v8::PinScope,
    arguments: v8::FunctionCallbackArguments,
    _: v8::ReturnValue,
) {
    let Some(id) = arguments.get(0).uint32_value(scope) else {
        return;
    };
    let action = arguments.get(1).to_rust_string_lossy(scope);
    if let Some(request) = decode_request(&action, id) {
        scope
            .get_slot_mut::<Requests>()
            .expect("set at startup")
            .0
            .push(request);
    }
}
