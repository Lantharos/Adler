use adler_scene::{Node, PointerEvent};

use crate::{Error, Script};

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
            PointerEvent::DragEnd(node, [x, y]) => self.dispatch(node, "dragend", &[x, y]),
            PointerEvent::Scroll(node, delta) => self.dispatch(node, "scroll", &[delta]),
            PointerEvent::Menu(node, [x, y]) => self.dispatch(node, "menu", &[x, y]),
        }
    }

    pub fn layout(&mut self, node: Node, [width, height]: [f32; 2]) -> Result<(), Error> {
        self.dispatch(node, "layout", &[width, height])
    }

    pub fn screen(&mut self, (width, height): (u32, u32)) -> Result<(), Error> {
        self.call("screen", |scope| {
            vec![
                v8::Integer::new_from_unsigned(scope, width).into(),
                v8::Integer::new_from_unsigned(scope, height).into(),
            ]
        })
    }

    pub fn shortcut(&mut self, id: u32, phase: &str) -> Result<(), Error> {
        self.call("shortcutEvent", |scope| {
            vec![
                v8::Integer::new_from_unsigned(scope, id).into(),
                v8::String::new(scope, phase).expect("short").into(),
            ]
        })
    }

    pub fn dispatch(&mut self, node: Node, event: &str, numbers: &[f32]) -> Result<(), Error> {
        let Some(&id) = self.ids.get(&node) else {
            return Ok(());
        };
        self.call("dispatch", |scope| {
            let mut arguments: Vec<v8::Local<v8::Value>> = vec![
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
