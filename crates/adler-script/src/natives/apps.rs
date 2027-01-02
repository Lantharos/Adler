use std::fmt::Write;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

use adler_apps::{AppInfo, Apps};

use super::{request, strings};
use crate::desktop::Request;
use crate::watched::Watched;

pub(super) fn app(
    scope: &mut v8::PinScope,
    arguments: v8::FunctionCallbackArguments,
    mut result: v8::ReturnValue,
) {
    let app_id = arguments.get(0).to_rust_string_lossy(scope);
    let info = watched_apps(scope).info(&app_id).clone();
    let object = app_object(scope, &app_id, &info);
    result.set(object.into());
}

pub(super) fn app_running(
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

pub(super) fn list_apps(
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

pub(super) fn app_language(
    scope: &mut v8::PinScope,
    arguments: v8::FunctionCallbackArguments,
    _: v8::ReturnValue,
) {
    let tag = arguments.get(0).to_rust_string_lossy(scope);
    apps(scope).set_language(&tag);
    request(scope, Request::RelistToplevels);
}

pub(super) fn symbol(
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

pub(super) fn launch(
    scope: &mut v8::PinScope,
    arguments: v8::FunctionCallbackArguments,
    _: v8::ReturnValue,
) {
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
