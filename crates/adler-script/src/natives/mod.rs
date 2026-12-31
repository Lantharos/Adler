use std::fmt::Write;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

mod desktop;
mod text;

use crate::desktop::{Cursor, LayerSize, Request, Requests, decode_request};
use crate::failures::{describe, failed};
use crate::ops::{Pending, decode};
use crate::timers::Timers;
use crate::watched::Watched;
use adler_apps::{AppInfo, Apps};

#[derive(Default)]
pub(crate) struct Quit(pub(crate) bool);

#[derive(Default)]
pub(crate) struct Places(pub(crate) Vec<(u32, [f32; 4])>);

pub(crate) fn install<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    context: v8::Local<'s, v8::Context>,
    feeds: &[(&str, &str)],
) -> v8::Local<'s, v8::Object> {
    let adler = v8::Object::new(scope);
    let first = v8::Object::new(scope);
    for (topic, json) in feeds {
        let topic = v8::String::new(scope, topic).expect("topics are short");
        let value = crate::runtime::parse_json_or_null(scope, json);
        first.set(scope, topic.into(), value);
    }
    let key = v8::String::new(scope, "feeds").expect("short");
    adler.set(scope, key.into(), first.into());
    let natives = [
        ("flush", v8::Function::new(scope, flush)),
        ("log", v8::Function::new(scope, log)),
        ("failed", v8::Function::new(scope, script_failed)),
        ("toplevel", v8::Function::new(scope, toplevel)),
        ("app", v8::Function::new(scope, app)),
        ("appRunning", v8::Function::new(scope, app_running)),
        ("apps", v8::Function::new(scope, list_apps)),
        ("appLanguage", v8::Function::new(scope, app_language)),
        ("symbol", v8::Function::new(scope, symbol)),
        ("quit", v8::Function::new(scope, quit)),
        ("spawn", v8::Function::new(scope, spawn)),
        ("run", v8::Function::new(scope, run)),
        ("windowAction", v8::Function::new(scope, window_action)),
        ("post", v8::Function::new(scope, post)),
        ("layer", v8::Function::new(scope, layer)),
        ("launch", v8::Function::new(scope, launch)),
        ("open", v8::Function::new(scope, open)),
        ("giveFiles", v8::Function::new(scope, give_files)),
        ("copyText", v8::Function::new(scope, copy_text)),
        ("copyFiles", v8::Function::new(scope, copy_files)),
        ("paste", v8::Function::new(scope, paste)),
        ("editText", v8::Function::new(scope, text::edit)),
        ("copyFile", v8::Function::new(scope, copy_file)),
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
    for (name, function) in natives.into_iter().chain(desktop::natives(scope)) {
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
    eprintln!("{}", arguments.get(0).to_rust_string_lossy(scope));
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

fn app(
    scope: &mut v8::PinScope,
    arguments: v8::FunctionCallbackArguments,
    mut result: v8::ReturnValue,
) {
    let app_id = arguments.get(0).to_rust_string_lossy(scope);
    let info = watched_apps(scope).info(&app_id).clone();
    let object = app_object(scope, &app_id, &info);
    result.set(object.into());
}

fn app_running(
    scope: &mut v8::PinScope,
    arguments: v8::FunctionCallbackArguments,
    mut result: v8::ReturnValue,
) {
    let program = arguments.get(0).to_rust_string_lossy(scope);
    match adler_apps::app_running(std::path::Path::new(&program)) {
        Some(id) => result.set(
            v8::String::new(scope, &id)
                .expect("app IDs are short")
                .into(),
        ),
        None => result.set_null(),
    }
}

fn list_apps(
    scope: &mut v8::PinScope,
    _: v8::FunctionCallbackArguments,
    mut result: v8::ReturnValue,
) {
    let listed = watched_apps(scope).all();
    let objects: Vec<v8::Local<v8::Value>> = listed
        .iter()
        .map(|app| app_object(scope, &app.id, &app.info).into())
        .collect();
    result.set(v8::Array::new_with_elements(scope, &objects).into());
}

fn app_language(
    scope: &mut v8::PinScope,
    arguments: v8::FunctionCallbackArguments,
    _: v8::ReturnValue,
) {
    let tag = arguments.get(0).to_rust_string_lossy(scope);
    apps(scope).set_language(&tag);
    request(scope, Request::RelistToplevels);
}

fn symbol(
    scope: &mut v8::PinScope,
    arguments: v8::FunctionCallbackArguments,
    mut result: v8::ReturnValue,
) {
    let name = arguments.get(0).to_rust_string_lossy(scope);
    let path = apps(scope)
        .symbol(&name)
        .and_then(|path| path.to_str())
        .unwrap_or_default()
        .to_owned();
    result.set(
        v8::String::new(scope, &path)
            .expect("paths are short")
            .into(),
    );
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

fn apps<'a>(scope: &'a mut v8::PinScope) -> &'a mut Apps {
    scope.get_slot_mut::<Apps>().expect("set at startup")
}

fn watched_apps<'a>(scope: &'a mut v8::PinScope) -> &'a mut Apps {
    scope.get_slot::<Watched>().expect("set at startup").start();
    apps(scope)
}

fn app_object<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    app_id: &str,
    info: &AppInfo,
) -> v8::Local<'s, v8::Object> {
    let object = v8::Object::new(scope);
    let icon = info
        .icon
        .as_deref()
        .and_then(|icon| icon.to_str())
        .unwrap_or_default();
    let file = info.file.as_deref().map(file_uri).unwrap_or_default();
    for (field, value) in [
        ("id", app_id),
        ("name", info.name.as_str()),
        ("icon", icon),
        ("file", file.as_str()),
    ] {
        let key = v8::String::new(scope, field).expect("short");
        let value = v8::String::new(scope, value).expect("names are short");
        object.set(scope, key.into(), value.into());
    }
    for (field, value) in [
        ("genericName", info.generic_name.as_deref()),
        ("description", info.comment.as_deref()),
    ] {
        let key = v8::String::new(scope, field).expect("short");
        let value = v8::String::new(scope, value.unwrap_or_default()).expect("names are short");
        object.set(scope, key.into(), value.into());
    }
    for (field, items) in [
        ("keywords", &info.keywords),
        ("categories", &info.categories),
    ] {
        let key = v8::String::new(scope, field).expect("short");
        let value = string_array(scope, items.iter().map(String::as_str));
        object.set(scope, key.into(), value.into());
    }
    let actions: Vec<v8::Local<v8::Value>> = info
        .actions
        .iter()
        .map(|action| {
            let listed = v8::Object::new(scope);
            for (field, value) in [("id", &action.id), ("name", &action.name)] {
                let key = v8::String::new(scope, field).expect("short");
                let value = v8::String::new(scope, value).expect("names are short");
                listed.set(scope, key.into(), value.into());
            }
            listed.into()
        })
        .collect();
    let key = v8::String::new(scope, "actions").expect("short");
    let actions = v8::Array::new_with_elements(scope, &actions);
    object.set(scope, key.into(), actions.into());
    for (field, value) in [
        ("launchable", info.exec.is_some()),
        ("opensFiles", info.opens_files),
    ] {
        let key = v8::String::new(scope, field).expect("short");
        let value = v8::Boolean::new(scope, value);
        object.set(scope, key.into(), value.into());
    }
    object
}

fn string_array<'s, 'a>(
    scope: &mut v8::PinScope<'s, '_>,
    items: impl Iterator<Item = &'a str>,
) -> v8::Local<'s, v8::Array> {
    let values: Vec<v8::Local<v8::Value>> = items
        .map(|item| {
            v8::String::new(scope, item)
                .expect("names are short")
                .into()
        })
        .collect();
    v8::Array::new_with_elements(scope, &values)
}

fn launch(scope: &mut v8::PinScope, arguments: v8::FunctionCallbackArguments, _: v8::ReturnValue) {
    let app_id = arguments.get(0).to_rust_string_lossy(scope);
    let uris = strings(scope, arguments.get(1));
    let action = arguments
        .get(2)
        .is_string()
        .then(|| arguments.get(2).to_rust_string_lossy(scope));
    request(
        scope,
        Request::Launch {
            app_id,
            action,
            uris,
        },
    );
}

fn open(scope: &mut v8::PinScope, arguments: v8::FunctionCallbackArguments, _: v8::ReturnValue) {
    let uri = arguments.get(0).to_rust_string_lossy(scope);
    request(scope, Request::Open(uri));
}

fn file_uri(path: &Path) -> String {
    path.as_os_str()
        .as_bytes()
        .iter()
        .fold(String::from("file://"), |mut uri, &byte| {
            if byte.is_ascii_alphanumeric() || b"-._~/".contains(&byte) {
                uri.push(char::from(byte));
            } else {
                let _ = write!(uri, "%{byte:02X}");
            }
            uri
        })
}

fn give_files(
    scope: &mut v8::PinScope,
    arguments: v8::FunctionCallbackArguments,
    _: v8::ReturnValue,
) {
    let uris = strings(scope, arguments.get(0));
    let icon = arguments
        .get(1)
        .is_string()
        .then(|| arguments.get(1).to_rust_string_lossy(scope));
    request(scope, Request::GiveFiles(uris, icon));
}

fn copy_text(
    scope: &mut v8::PinScope,
    arguments: v8::FunctionCallbackArguments,
    _: v8::ReturnValue,
) {
    let data = arguments.get(0).to_rust_string_lossy(scope);
    request(scope, Request::CopyText(data));
}

fn copy_files(
    scope: &mut v8::PinScope,
    arguments: v8::FunctionCallbackArguments,
    _: v8::ReturnValue,
) {
    let uris = strings(scope, arguments.get(0));
    let cut = arguments.get(1).boolean_value(scope);
    request(scope, Request::CopyFiles(uris, cut));
}

fn paste(scope: &mut v8::PinScope, arguments: v8::FunctionCallbackArguments, _: v8::ReturnValue) {
    if let Some(id) = arguments.get(0).uint32_value(scope) {
        let files = arguments.get(1).boolean_value(scope);
        request(scope, Request::Paste(id, files));
    }
}

fn copy_file(
    scope: &mut v8::PinScope,
    arguments: v8::FunctionCallbackArguments,
    _: v8::ReturnValue,
) {
    let path = arguments.get(0).to_rust_string_lossy(scope);
    let mime = arguments.get(1).to_rust_string_lossy(scope);
    request(scope, Request::CopyFile(path, mime));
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
