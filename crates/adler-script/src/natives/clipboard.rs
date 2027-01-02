use super::{request, strings};
use crate::desktop::Request;

pub(super) fn give_files(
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

pub(super) fn copy_text(
    scope: &mut v8::PinScope,
    arguments: v8::FunctionCallbackArguments,
    _: v8::ReturnValue,
) {
    let data = arguments.get(0).to_rust_string_lossy(scope);
    request(scope, Request::CopyText(data));
}

pub(super) fn copy_files(
    scope: &mut v8::PinScope,
    arguments: v8::FunctionCallbackArguments,
    _: v8::ReturnValue,
) {
    let uris = strings(scope, arguments.get(0));
    let cut = arguments.get(1).boolean_value(scope);
    request(scope, Request::CopyFiles(uris, cut));
}

pub(super) fn paste(
    scope: &mut v8::PinScope,
    arguments: v8::FunctionCallbackArguments,
    _: v8::ReturnValue,
) {
    if let Some(id) = arguments.get(0).uint32_value(scope) {
        let files = arguments.get(1).boolean_value(scope);
        request(scope, Request::Paste(id, files));
    }
}

pub(super) fn copy_file(
    scope: &mut v8::PinScope,
    arguments: v8::FunctionCallbackArguments,
    _: v8::ReturnValue,
) {
    let path = arguments.get(0).to_rust_string_lossy(scope);
    let mime = arguments.get(1).to_rust_string_lossy(scope);
    request(scope, Request::CopyFile(path, mime));
}
