mod apps;
mod clipboard;
mod commands;
mod desktop;
mod text;

use crate::desktop::{Cursor, LayerSize, Request, Requests, decode_request};
use crate::failures::{describe, failed};
use crate::ops::{Pending, decode};
use crate::timers::Timers;

#[derive(Default)]
pub(crate) struct Quit(pub(crate) bool);

#[derive(Default)]
pub(crate) struct Places(pub(crate) Vec<(u32, [f32; 4])>);

pub(crate) fn install<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    context: v8::Local<'s, v8::Context>,
) -> v8::Local<'s, v8::Object> {
    let adler = v8::Object::new(scope);
    let natives = [
        ("flush", v8::Function::new(scope, flush)),
        ("log", v8::Function::new(scope, log)),
        ("failed", v8::Function::new(scope, script_failed)),
        ("command", v8::Function::new(scope, commands::command)),
        ("keep", v8::Function::new(scope, commands::keep)),
        ("toplevel", v8::Function::new(scope, toplevel)),
        ("app", v8::Function::new(scope, apps::app)),
        ("appRunning", v8::Function::new(scope, apps::app_running)),
        ("apps", v8::Function::new(scope, apps::list_apps)),
        ("appLanguage", v8::Function::new(scope, apps::app_language)),
        ("symbol", v8::Function::new(scope, apps::symbol)),
        ("quit", v8::Function::new(scope, quit)),
        ("spawn", v8::Function::new(scope, spawn)),
        ("run", v8::Function::new(scope, run)),
        ("windowAction", v8::Function::new(scope, window_action)),
        ("post", v8::Function::new(scope, post)),
        ("layer", v8::Function::new(scope, layer)),
        ("launch", v8::Function::new(scope, apps::launch)),
        ("open", v8::Function::new(scope, open)),
        ("giveFiles", v8::Function::new(scope, clipboard::give_files)),
        ("copyText", v8::Function::new(scope, clipboard::copy_text)),
        ("copyFiles", v8::Function::new(scope, clipboard::copy_files)),
        ("paste", v8::Function::new(scope, clipboard::paste)),
        ("editText", v8::Function::new(scope, text::edit)),
        ("copyFile", v8::Function::new(scope, clipboard::copy_file)),
        ("forgetImage", v8::Function::new(scope, forget_image)),
        ("revealSession", v8::Function::new(scope, reveal_session)),
        ("focusLayer", v8::Function::new(scope, focus_layer)),
        ("cursor", v8::Function::new(scope, cursor)),
        ("refreshHover", v8::Function::new(scope, refresh_hover)),
        (
            "measureToplevels",
            v8::Function::new(scope, measure_toplevels),
        ),
        (
            "activateInputSource",
            v8::Function::new(scope, activate_input_source),
        ),
        (
            "activateInputProperty",
            v8::Function::new(scope, activate_input_property),
        ),
        ("timer", v8::Function::new(scope, timer)),
        ("cancelTimer", v8::Function::new(scope, cancel_timer)),
        (
            "timeZoneChanged",
            v8::Function::new(scope, time_zone_changed),
        ),
        ("textScale", v8::Function::new(scope, text::scale)),
        ("measureText", v8::Function::new(scope, text::measure)),
        ("places", v8::Function::new(scope, places)),
    ];
    for (name, function) in natives
        .into_iter()
        .chain(desktop::natives(scope))
        .chain(crate::editor::natives(scope))
    {
        let name = v8::String::new(scope, name).expect("short");
        adler.set(
            scope,
            name.into(),
            function.expect("natives compile").into(),
        );
    }
    let key = v8::String::new(scope, "adler").expect("short");
    context.global(scope).set(scope, key.into(), adler.into());
    adler
}

/// Gives the script the first value of every topic.
pub(crate) fn set_topics<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    adler: v8::Local<'s, v8::Object>,
    topics: &[(&str, &str)],
) {
    let first = v8::Object::new(scope);
    for (topic, json) in topics {
        let topic = v8::String::new(scope, topic).expect("topics are short");
        let value = crate::runtime::parse_json_or_null(scope, json);
        first.set(scope, topic.into(), value);
    }
    let key = v8::String::new(scope, "feeds").expect("short");
    adler.set(scope, key.into(), first.into());
}

fn flush<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    arguments: v8::FunctionCallbackArguments<'s>,
    _: v8::ReturnValue,
) {
    let Ok(batch) = v8::Local::<v8::Array>::try_from(arguments.get(0)) else {
        return;
    };
    let mut ops = std::mem::take(&mut scope.get_slot_mut::<Pending>().expect("set at startup").0);
    decode(scope, batch, &mut ops);
    let pending = &mut scope.get_slot_mut::<Pending>().expect("set at startup").0;
    if pending.is_empty() {
        *pending = ops;
    } else {
        ops.append(pending);
        *pending = ops;
    }
}

fn log(scope: &mut v8::PinScope, arguments: v8::FunctionCallbackArguments, _: v8::ReturnValue) {
    let text = arguments.get(0).to_rust_string_lossy(scope);
    #[cfg(debug_assertions)]
    let text = crate::draft::located(scope, &text);
    eprintln!("{text}");
}

fn script_failed(
    scope: &mut v8::PinScope,
    arguments: v8::FunctionCallbackArguments,
    _: v8::ReturnValue,
) {
    let error = describe(scope, arguments.get(0));
    failed(scope, &error);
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
    if let Some(decoded) = decode_request(&action, id) {
        request(scope, decoded);
    }
}

fn quit(scope: &mut v8::PinScope, _: v8::FunctionCallbackArguments, _: v8::ReturnValue) {
    scope.get_slot_mut::<Quit>().expect("set at startup").0 = true;
}

fn spawn(scope: &mut v8::PinScope, arguments: v8::FunctionCallbackArguments, _: v8::ReturnValue) {
    adler_apps::spawn(&strings(scope, arguments.get(0)));
}

fn run(scope: &mut v8::PinScope, arguments: v8::FunctionCallbackArguments, _: v8::ReturnValue) {
    let command = strings(scope, arguments.get(0));
    request(scope, Request::Run(command));
}

fn strings(scope: &mut v8::PinScope, value: v8::Local<v8::Value>) -> Vec<String> {
    let Ok(array) = v8::Local::<v8::Array>::try_from(value) else {
        return Vec::new();
    };
    (0..array.length())
        .filter_map(|index| array.get_index(scope, index))
        .map(|item| item.to_rust_string_lossy(scope))
        .collect()
}

fn window_action(
    scope: &mut v8::PinScope,
    arguments: v8::FunctionCallbackArguments,
    _: v8::ReturnValue,
) {
    let action = arguments.get(0).to_rust_string_lossy(scope);
    let command = match action.as_str() {
        "move" => Request::MoveWindow,
        "minimize" => Request::MinimizeWindow,
        "hide" => Request::HideWindow,
        "toggle-maximize" => Request::ToggleMaximizeWindow,
        _ => return,
    };
    request(scope, command);
}

fn post(scope: &mut v8::PinScope, arguments: v8::FunctionCallbackArguments, _: v8::ReturnValue) {
    let topic = arguments.get(0).to_rust_string_lossy(scope);
    let json = arguments.get(1).to_rust_string_lossy(scope);
    request(scope, Request::Post(topic, json));
}

fn layer(scope: &mut v8::PinScope, arguments: v8::FunctionCallbackArguments, _: v8::ReturnValue) {
    let number = |index: i32, scope: &mut v8::PinScope| {
        arguments.get(index).number_value(scope).unwrap_or_default()
    };
    let size = (!arguments.get(0).is_null_or_undefined()).then(|| LayerSize {
        width: number(0, scope).max(0.0) as u32,
        height: number(1, scope).max(0.0) as u32,
        exclusive_zone: number(2, scope) as i32,
        margin: [3, 4, 5, 6].map(|index| number(index, scope) as i32),
    });
    request(scope, Request::Layer(size));
}

fn open(scope: &mut v8::PinScope, arguments: v8::FunctionCallbackArguments, _: v8::ReturnValue) {
    let uri = arguments.get(0).to_rust_string_lossy(scope);
    request(scope, Request::Open(uri));
}

fn forget_image(
    scope: &mut v8::PinScope,
    arguments: v8::FunctionCallbackArguments,
    _: v8::ReturnValue,
) {
    let source = arguments.get(0).to_rust_string_lossy(scope);
    request(scope, Request::ForgetImage(source));
}

fn reveal_session(scope: &mut v8::PinScope, _: v8::FunctionCallbackArguments, _: v8::ReturnValue) {
    request(scope, Request::RevealSession);
}

fn focus_layer(
    scope: &mut v8::PinScope,
    arguments: v8::FunctionCallbackArguments,
    _: v8::ReturnValue,
) {
    if let Some(id) = arguments.get(0).uint32_value(scope) {
        request(scope, Request::FocusLayer(id));
    }
}

fn refresh_hover(scope: &mut v8::PinScope, _: v8::FunctionCallbackArguments, _: v8::ReturnValue) {
    request(scope, Request::RefreshHover);
}

fn cursor(scope: &mut v8::PinScope, arguments: v8::FunctionCallbackArguments, _: v8::ReturnValue) {
    let cursor = match arguments.get(0).to_rust_string_lossy(scope).as_str() {
        "text" => Cursor::Text,
        "pointer" => Cursor::Pointer,
        "crosshair" => Cursor::Crosshair,
        "hidden" => Cursor::Hidden,
        "move" => Cursor::Move,
        "n-resize" => Cursor::NorthResize,
        "s-resize" => Cursor::SouthResize,
        "e-resize" => Cursor::EastResize,
        "w-resize" => Cursor::WestResize,
        "ne-resize" => Cursor::NorthEastResize,
        "nw-resize" => Cursor::NorthWestResize,
        "se-resize" => Cursor::SouthEastResize,
        "sw-resize" => Cursor::SouthWestResize,
        _ => Cursor::Default,
    };
    request(scope, Request::Cursor(cursor));
}

fn measure_toplevels(
    scope: &mut v8::PinScope,
    _: v8::FunctionCallbackArguments,
    _: v8::ReturnValue,
) {
    request(scope, Request::MeasureToplevels);
}

fn activate_input_source(
    scope: &mut v8::PinScope,
    arguments: v8::FunctionCallbackArguments,
    _: v8::ReturnValue,
) {
    if let Some(index) = arguments.get(0).uint32_value(scope) {
        request(scope, Request::ActivateInputSource(index as usize));
    }
}

fn activate_input_property(
    scope: &mut v8::PinScope,
    arguments: v8::FunctionCallbackArguments,
    _: v8::ReturnValue,
) {
    let key = arguments.get(0).to_rust_string_lossy(scope);
    let checked = arguments.get(1).boolean_value(scope);
    request(scope, Request::ActivateInputProperty(key, checked));
}

fn timer(
    scope: &mut v8::PinScope,
    arguments: v8::FunctionCallbackArguments,
    mut result: v8::ReturnValue,
) {
    let milliseconds = arguments.get(0).number_value(scope).unwrap_or(0.0);
    let id = scope
        .get_slot_mut::<Timers>()
        .expect("set at startup")
        .add(milliseconds);
    result.set_uint32(id);
}

fn cancel_timer(
    scope: &mut v8::PinScope,
    arguments: v8::FunctionCallbackArguments,
    _: v8::ReturnValue,
) {
    if let Some(id) = arguments.get(0).uint32_value(scope) {
        scope
            .get_slot_mut::<Timers>()
            .expect("set at startup")
            .cancel(id);
    }
}

fn time_zone_changed(
    scope: &mut v8::PinScope,
    _: v8::FunctionCallbackArguments,
    _: v8::ReturnValue,
) {
    scope.date_time_configuration_change_notification(v8::TimeZoneDetection::Redetect);
}

fn places(scope: &mut v8::PinScope, _: v8::FunctionCallbackArguments, mut result: v8::ReturnValue) {
    let listed = std::mem::take(&mut scope.get_slot_mut::<Places>().expect("set at startup").0);
    let mut values: Vec<v8::Local<v8::Value>> = Vec::with_capacity(listed.len() * 5);
    for (id, rect) in &listed {
        values.push(v8::Integer::new_from_unsigned(scope, *id).into());
        for side in rect {
            values.push(v8::Number::new(scope, f64::from(*side)).into());
        }
    }
    scope.get_slot_mut::<Places>().expect("set at startup").0 = listed;
    result.set(v8::Array::new_with_elements(scope, &values).into());
}

pub(super) fn request(scope: &mut v8::PinScope, request: Request) {
    scope
        .get_slot_mut::<Requests>()
        .expect("set at startup")
        .0
        .push(request);
}
