use adler_scene::Fonts;

use super::request;
use crate::desktop::{EditedText, Request};
use crate::ops::{Op, Pending};
use crate::props::Props;

pub(super) fn scale(
    scope: &mut v8::PinScope,
    arguments: v8::FunctionCallbackArguments,
    _: v8::ReturnValue,
) {
    if let Some(scale) = arguments.get(0).number_value(scope) {
        let fonts = scope.get_slot::<Fonts>().expect("set at startup");
        fonts.borrow_mut().set_scale(scale as f32);
        let pending = scope.get_slot_mut::<Pending>().expect("set at startup");
        pending.0.push(Op::Reshape);
    }
}

pub(super) fn measure(
    scope: &mut v8::PinScope,
    arguments: v8::FunctionCallbackArguments,
    mut result: v8::ReturnValue,
) {
    let text = arguments.get(0).to_rust_string_lossy(scope);
    let style = Props::typography(scope, arguments.get(1)).style();
    let fonts = scope.get_slot::<Fonts>().expect("set at startup").clone();
    let mut layout = fonts.borrow_mut().layout(&text, style, &[]);
    let width = arguments.get(2);
    if width.is_number() {
        layout.fit(width.number_value(scope).map(|value| value as f32));
    }
    let ink = layout.ink();
    let measured = [
        ("width", layout.width()),
        ("height", layout.height()),
        ("inkX", ink.x),
        ("inkY", ink.y),
        ("inkWidth", ink.width),
        ("inkHeight", ink.height),
    ];
    let object = v8::Object::new(scope);
    for (key, value) in measured {
        let key = v8::String::new(scope, key).expect("short");
        let value = v8::Number::new(scope, f64::from(value));
        object.set(scope, key.into(), value.into());
    }
    result.set(object.into());
}

pub(super) fn edit(
    scope: &mut v8::PinScope,
    arguments: v8::FunctionCallbackArguments,
    _: v8::ReturnValue,
) {
    let node = arguments.get(0).uint32_value(scope).filter(|&id| id != 0);
    let edited = node.map(|node| EditedText {
        node,
        text: arguments.get(1).to_rust_string_lossy(scope),
        caret: arguments.get(2).uint32_value(scope).unwrap_or(0) as usize,
        anchor: arguments.get(3).uint32_value(scope).unwrap_or(0) as usize,
        secret: arguments.get(4).boolean_value(scope),
    });
    request(scope, Request::EditText(edited));
}
