use adler_scene::{Button, GridFit, Inked, Node, PointerAction, PointerEvent};
use smallvec::smallvec;

use crate::{Error, Script};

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
        let Some(event) = self.point_editor(event)? else {
            return Ok(());
        };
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
            PointerEvent::TextHover(..) => Ok(()),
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
