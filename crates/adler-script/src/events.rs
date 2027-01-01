use adler_scene::{Button, GridFit, Inked, Node, PointerAction, PointerEvent};

use smallvec::{SmallVec, smallvec};

use crate::{Error, Script};

pub struct ListedSource<'a> {
    pub kind: &'a str,
    pub id: &'a str,
    pub engine: Option<[&'a str; 3]>,
}

pub struct ListedProperty<'a> {
    pub depth: u32,
    pub kind: &'static str,
    pub key: &'a str,
    pub label: &'a str,
    pub symbol: &'a str,
    pub checked: bool,
    pub sensitive: bool,
}

pub struct ScreenOutput {
    pub id: u32,
    pub name: String,
    pub description: String,
    pub size: (u32, u32),
    pub origin: (i32, i32),
    pub main: bool,
}

/// How far one notch of a mouse wheel scrolls.
const WHEEL_NOTCH: f32 = 120.0;

fn number(button: Button) -> f32 {
    match button {
        Button::Left => 0.0,
        Button::Middle => 1.0,
        Button::Right => 2.0,
    }
}

impl Script {
    pub fn pointer(&mut self, event: PointerEvent) -> Result<(), Error> {
        match event {
            PointerEvent::Click(node) => self.dispatch(node, "click", &[]),
            PointerEvent::Hover(node, entered) => {
                self.dispatch(node, "hover", &[f32::from(u8::from(entered))])
            }
            PointerEvent::DragStart(node, [x, y, width, height]) => {
                self.dispatch(node, "dragstart", &[x, y, width, height])
            }
            PointerEvent::DragMove(node, [x, y]) => self.dispatch(node, "dragmove", &[x, y]),
            PointerEvent::DragCancel(node) => self.dispatch(node, "dragcancel", &[]),
            PointerEvent::DragEnd(node, [x, y]) => self.dispatch(node, "dragend", &[x, y]),
            PointerEvent::Scroll(node, [dx, dy], wheel) => {
                let notches = if wheel { dy / WHEEL_NOTCH } else { 0.0 };
                self.dispatch(node, "scroll", &[dy, dx, notches])
            }
            PointerEvent::Menu(node, [x, y]) => self.dispatch(node, "menu", &[x, y]),
            PointerEvent::MiddleClick(node) => self.dispatch(node, "middleclick", &[]),
            PointerEvent::Move(node, [x, y]) => self.dispatch(node, "move", &[x, y]),
            PointerEvent::Pointer(node, action, [x, y]) => {
                let (action, button) = match action {
                    PointerAction::Moved => (0.0, 0.0),
                    PointerAction::Pressed(button) => (1.0, number(button)),
                    PointerAction::Released(button) => (2.0, number(button)),
                    PointerAction::Cancelled => (3.0, 0.0),
                };
                self.dispatch(node, "pointer", &[action, button, x, y])
            }
            PointerEvent::FileHover(node, over) => {
                self.dispatch(node, "filehover", &[f32::from(u8::from(over))])
            }
            PointerEvent::ClickSpan(node, span) => self.dispatch(node, "click", &[span as f32]),
            PointerEvent::HoverSpan(node, span) => {
                self.dispatch(node, "spanhover", &[span.map_or(-1.0, |span| span as f32)])
            }
            PointerEvent::GiveFiles(node) => self.dispatch(node, "givefiles", &[]),
        }
    }

    pub fn inked(&mut self, node: Node, inked: &Inked) -> Result<(), Error> {
        let Some(&node_id) = self.ids.get(&node) else {
            return Ok(());
        };
        match inked {
            Inked::Drawn(id, samples) => {
                let count = samples.len() * 3;
                let mut bytes = Vec::with_capacity(count * 4);
                for sample in samples {
                    bytes.extend_from_slice(&sample.x.to_ne_bytes());
                    bytes.extend_from_slice(&sample.y.to_ne_bytes());
                    bytes.extend_from_slice(&sample.pressure.to_ne_bytes());
                }
                let stroke_id = *id;
                self.call("inkDrawn", |scope| {
                    let store = v8::ArrayBuffer::new_backing_store_from_vec(bytes).make_shared();
                    let buffer = v8::ArrayBuffer::with_backing_store(scope, &store);
                    let array = v8::Float32Array::new(scope, buffer, 0, count)
                        .expect("backing store matches float count");
                    smallvec![
                        v8::Integer::new_from_unsigned(scope, node_id).into(),
                        v8::Integer::new_from_unsigned(scope, stroke_id).into(),
                        array.into(),
                    ]
                })
            }
            Inked::Erased(ids) => {
                let count = ids.len();
                let mut bytes = Vec::with_capacity(count * 4);
                for &id in ids {
                    bytes.extend_from_slice(&id.to_ne_bytes());
                }
                self.call("inkErased", |scope| {
                    let store = v8::ArrayBuffer::new_backing_store_from_vec(bytes).make_shared();
                    let buffer = v8::ArrayBuffer::with_backing_store(scope, &store);
                    let array = v8::Uint32Array::new(scope, buffer, 0, count)
                        .expect("backing store matches u32 count");
                    smallvec![
                        v8::Integer::new_from_unsigned(scope, node_id).into(),
                        array.into(),
                    ]
                })
            }
        }
    }

    pub fn visibility(&mut self, node: Node, visible: bool) -> Result<(), Error> {
        self.dispatch(node, "visibility", &[f32::from(u8::from(visible))])
    }

    pub fn layout(&mut self, node: Node, [width, height]: [f32; 2]) -> Result<(), Error> {
        self.dispatch(node, "layout", &[width, height])
    }

    pub fn grid_fit(&mut self, node: Node, fit: GridFit) -> Result<(), Error> {
        let [width, height] = fit.cell;
        let room = [
            fit.columns as f32,
            fit.rows as f32,
            width,
            height,
            fit.scale,
        ];
        self.dispatch(node, "fit", &room)
    }

    pub fn screen(&mut self, (width, height): (u32, u32)) -> Result<(), Error> {
        self.call("screen", |scope| {
            smallvec![
                v8::Integer::new_from_unsigned(scope, width).into(),
                v8::Integer::new_from_unsigned(scope, height).into(),
            ]
        })
    }

    pub fn outputs(&mut self, outputs: &[ScreenOutput]) -> Result<(), Error> {
        self.call("outputs", |scope| {
            let items: Vec<v8::Local<v8::Value>> = outputs
                .iter()
                .map(|output| {
                    let object = v8::Object::new(scope);
                    let fields = [
                        (
                            "id",
                            v8::Integer::new_from_unsigned(scope, output.id).into(),
                        ),
                        ("x", v8::Integer::new(scope, output.origin.0).into()),
                        ("y", v8::Integer::new(scope, output.origin.1).into()),
                        (
                            "width",
                            v8::Integer::new_from_unsigned(scope, output.size.0).into(),
                        ),
                        (
                            "height",
                            v8::Integer::new_from_unsigned(scope, output.size.1).into(),
                        ),
                        ("main", v8::Boolean::new(scope, output.main).into()),
                        (
                            "name",
                            v8::String::new(scope, &output.name).expect("short").into(),
                        ),
                        (
                            "description",
                            v8::String::new(scope, &output.description)
                                .expect("short")
                                .into(),
                        ),
                    ];
                    for (name, value) in fields {
                        let name = v8::String::new(scope, name).expect("short");
                        object.set(scope, name.into(), value);
                    }
                    object.into()
                })
                .collect();
            smallvec![v8::Array::new_with_elements(scope, &items).into()]
        })
    }

    pub fn shortcut(
        &mut self,
        id: u32,
        phase: &str,
        output: Option<&str>,
        serial: u32,
    ) -> Result<(), Error> {
        self.call("shortcutEvent", |scope| {
            let output = match output {
                Some(name) => v8::String::new(scope, name).expect("short").into(),
                None => v8::undefined(scope).into(),
            };
            smallvec![
                v8::Integer::new_from_unsigned(scope, id).into(),
                v8::String::new(scope, phase).expect("short").into(),
                output,
                v8::Integer::new_from_unsigned(scope, serial).into(),
            ]
        })
    }

    pub fn close_requested(&mut self) -> Result<(), Error> {
        self.call("requestClose", |_| smallvec![])
    }

    pub fn lock_keys(&mut self, caps_lock: bool, num_lock: bool) -> Result<(), Error> {
        self.call("lockKeys", |scope| {
            smallvec![
                v8::Boolean::new(scope, caps_lock).into(),
                v8::Boolean::new(scope, num_lock).into(),
            ]
        })
    }

    pub fn displays(&mut self, on: bool) -> Result<(), Error> {
        self.call("displaysEvent", |scope| {
            smallvec![v8::Boolean::new(scope, on).into()]
        })
    }

    pub fn window_focus(&mut self, focused: bool) -> Result<(), Error> {
        self.call("windowFocusEvent", |scope| {
            smallvec![v8::Boolean::new(scope, focused).into()]
        })
    }

    pub fn window_shown(&mut self, shown: bool) -> Result<(), Error> {
        self.call("windowShownEvent", |scope| {
            smallvec![v8::Boolean::new(scope, shown).into()]
        })
    }

    pub fn workspaces(&mut self, count: u32, active: u32) -> Result<(), Error> {
        self.call("workspacesEvent", |scope| {
            smallvec![
                v8::Integer::new_from_unsigned(scope, count).into(),
                v8::Integer::new_from_unsigned(scope, active).into(),
            ]
        })
    }

    pub fn workspace_pointed(&mut self, active: u32, count: u32) -> Result<(), Error> {
        self.call("workspacePointedEvent", |scope| {
            smallvec![
                v8::Integer::new_from_unsigned(scope, active).into(),
                v8::Integer::new_from_unsigned(scope, count).into(),
            ]
        })
    }

    pub fn swipe(
        &mut self,
        id: u32,
        phase: &str,
        progress: f32,
        velocity: f32,
    ) -> Result<(), Error> {
        self.call("swipeEvent", |scope| {
            smallvec![
                v8::Integer::new_from_unsigned(scope, id).into(),
                v8::String::new(scope, phase).expect("short").into(),
                v8::Number::new(scope, f64::from(progress)).into(),
                v8::Number::new(scope, f64::from(velocity)).into(),
            ]
        })
    }

    pub fn motion(&mut self, motion: &str) -> Result<(), Error> {
        self.call("motionEvent", |scope| {
            smallvec![v8::String::new(scope, motion).expect("short").into()]
        })
    }

    pub fn idle(&mut self, id: u32, idled: bool) -> Result<(), Error> {
        self.call("idleEvent", |scope| {
            smallvec![
                v8::Integer::new_from_unsigned(scope, id).into(),
                v8::Boolean::new(scope, idled).into(),
            ]
        })
    }

    pub fn input_mode(
        &mut self,
        touch: bool,
        tablet: bool,
        keyboard: bool,
        pen: bool,
    ) -> Result<(), Error> {
        self.call("inputModeEvent", |scope| {
            [touch, tablet, keyboard, pen]
                .iter()
                .map(|&on| v8::Boolean::new(scope, on).into())
                .collect()
        })
    }

    pub fn overlap(&mut self, id: u32, windows: &[[i32; 4]]) -> Result<(), Error> {
        self.call("overlapEvent", |scope| {
            let windows: Vec<v8::Local<v8::Value>> = windows
                .iter()
                .map(|rect| {
                    let numbers: Vec<v8::Local<v8::Value>> = rect
                        .iter()
                        .map(|&number| v8::Integer::new(scope, number).into())
                        .collect();
                    v8::Array::new_with_elements(scope, &numbers).into()
                })
                .collect();
            smallvec![
                v8::Integer::new_from_unsigned(scope, id).into(),
                v8::Array::new_with_elements(scope, &windows).into(),
            ]
        })
    }

    pub fn input_sources(
        &mut self,
        sources: &[ListedSource],
        current: usize,
        properties: &[ListedProperty],
    ) -> Result<(), Error> {
        self.call("inputSourcesEvent", |scope| {
            let sources: Vec<v8::Local<v8::Value>> = sources
                .iter()
                .map(|source| {
                    let object = v8::Object::new(scope);
                    let mut fields = vec![("type", source.kind), ("id", source.id)];
                    if let Some([name, symbol, language]) = source.engine {
                        fields.extend([("name", name), ("symbol", symbol), ("language", language)]);
                    }
                    for (name, value) in fields {
                        let name = v8::String::new(scope, name).expect("short");
                        let value = v8::String::new(scope, value).expect("short");
                        object.set(scope, name.into(), value.into());
                    }
                    object.into()
                })
                .collect();
            let properties: Vec<v8::Local<v8::Value>> = properties
                .iter()
                .map(|property| {
                    let object = v8::Object::new(scope);
                    let texts = [
                        ("kind", property.kind),
                        ("key", property.key),
                        ("label", property.label),
                        ("symbol", property.symbol),
                    ];
                    for (name, value) in texts {
                        let name = v8::String::new(scope, name).expect("short");
                        let value = v8::String::new(scope, value).expect("short");
                        object.set(scope, name.into(), value.into());
                    }
                    let flags = [
                        ("checked", property.checked),
                        ("sensitive", property.sensitive),
                    ];
                    for (name, value) in flags {
                        let name = v8::String::new(scope, name).expect("short");
                        let value = v8::Boolean::new(scope, value);
                        object.set(scope, name.into(), value.into());
                    }
                    let name = v8::String::new(scope, "depth").expect("short");
                    let depth = v8::Integer::new_from_unsigned(scope, property.depth);
                    object.set(scope, name.into(), depth.into());
                    object.into()
                })
                .collect();
            smallvec![
                v8::Array::new_with_elements(scope, &sources).into(),
                v8::Integer::new_from_unsigned(scope, current as u32).into(),
                v8::Array::new_with_elements(scope, &properties).into(),
            ]
        })
    }

    pub fn modifiers(&mut self, held: [bool; 4]) -> Result<(), Error> {
        self.call("modifiersEvent", |scope| {
            held.iter()
                .map(|&held| v8::Boolean::new(scope, held).into())
                .collect()
        })
    }

    pub fn launching(&mut self, app_ids: &[String]) -> Result<(), Error> {
        self.call("launching", |scope| {
            let app_ids: Vec<v8::Local<v8::Value>> = app_ids
                .iter()
                .map(|app_id| v8::String::new(scope, app_id).expect("app ids fit").into())
                .collect();
            smallvec![v8::Array::new_with_elements(scope, &app_ids).into()]
        })
    }

    pub fn pasted(&mut self, id: u32, mime: &str, text: &str) -> Result<(), Error> {
        self.call("pasted", |scope| {
            smallvec![
                v8::Integer::new_from_unsigned(scope, id).into(),
                v8::String::new(scope, mime)
                    .expect("clipboard type fits")
                    .into(),
                v8::String::new(scope, text)
                    .expect("clipboard data is bounded")
                    .into(),
            ]
        })
    }

    pub fn selected(&mut self, text: &str) -> Result<(), Error> {
        self.call("selected", |scope| {
            smallvec![
                v8::String::new(scope, text)
                    .expect("a selection fits in a string")
                    .into()
            ]
        })
    }

    pub fn composed(
        &mut self,
        [before, after]: [usize; 2],
        commit: &str,
        preedit: &str,
        marked: Option<std::ops::Range<usize>>,
    ) -> Result<(), Error> {
        self.call("composed", |scope| {
            let mut arguments: SmallVec<[v8::Local<v8::Value>; 8]> = smallvec![
                v8::Integer::new_from_unsigned(scope, before as u32).into(),
                v8::Integer::new_from_unsigned(scope, after as u32).into(),
                v8::String::new(scope, commit)
                    .expect("typed text fits")
                    .into(),
                v8::String::new(scope, preedit)
                    .expect("typed text fits")
                    .into(),
            ];
            if let Some(marked) = marked {
                arguments.push(v8::Integer::new_from_unsigned(scope, marked.start as u32).into());
                arguments.push(v8::Integer::new_from_unsigned(scope, marked.end as u32).into());
            }
            arguments
        })
    }

    pub fn files(
        &mut self,
        node: Node,
        uris: &[String],
        [x, y]: [f32; 2],
        internal: bool,
    ) -> Result<(), Error> {
        let Some(&id) = self.ids.get(&node) else {
            return Ok(());
        };
        self.call("files", |scope| {
            let uris: Vec<v8::Local<v8::Value>> = uris
                .iter()
                .map(|uri| v8::String::new(scope, uri).expect("uris fit").into())
                .collect();
            smallvec![
                v8::Integer::new_from_unsigned(scope, id).into(),
                v8::Array::new_with_elements(scope, &uris).into(),
                v8::Number::new(scope, f64::from(x)).into(),
                v8::Number::new(scope, f64::from(y)).into(),
                v8::Boolean::new(scope, internal).into(),
            ]
        })
    }

    pub fn parent_press(&mut self, node: Node, target: Option<Node>) -> Result<(), Error> {
        let Some(&id) = self.ids.get(&node) else {
            return Ok(());
        };
        let target = target.and_then(|target| self.ids.get(&target).copied());
        self.call("dispatch", |scope| {
            let mut args = smallvec![
                v8::Integer::new_from_unsigned(scope, id).into(),
                v8::String::new(scope, "parentpress").expect("short").into(),
            ];
            if let Some(target) = target {
                args.push(v8::Integer::new_from_unsigned(scope, target).into());
            }
            args
        })
    }

    pub fn dispatch(&mut self, node: Node, event: &str, numbers: &[f32]) -> Result<(), Error> {
        let Some(&id) = self.ids.get(&node) else {
            return Ok(());
        };
        self.call("dispatch", |scope| {
            let mut arguments = smallvec![
                v8::Integer::new_from_unsigned(scope, id).into(),
                v8::String::new(scope, event).expect("short").into(),
            ];
            arguments.extend(numbers.iter().map(|&number| {
                v8::Local::<v8::Value>::from(v8::Number::new(scope, f64::from(number)))
            }));
            arguments
        })
    }
}
