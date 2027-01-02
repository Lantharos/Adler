use super::request;
use crate::deliveries::Call;
use crate::desktop::Request;

pub(super) fn command(
    scope: &mut v8::PinScope,
    arguments: v8::FunctionCallbackArguments,
    _: v8::ReturnValue,
) {
    let Some(id) = arguments.get(0).uint32_value(scope) else {
        return;
    };
    let name = arguments.get(1).to_rust_string_lossy(scope);
    let values = arguments.get(2).to_rust_string_lossy(scope);
    let bytes = named_bytes(scope, arguments.get(3));
    request(
        scope,
        Request::Command(Call {
            id,
            name,
            values,
            bytes,
        }),
    );
}

/// Reads names and byte arrays that take turns in one list.
fn named_bytes(scope: &mut v8::PinScope, listed: v8::Local<v8::Value>) -> Vec<(String, Vec<u8>)> {
    let Ok(listed) = v8::Local::<v8::Array>::try_from(listed) else {
        return Vec::new();
    };
    (0..listed.length() / 2)
        .filter_map(|index| {
            let name = listed.get_index(scope, index * 2)?;
            let view = listed.get_index(scope, index * 2 + 1)?;
            let view = v8::Local::<v8::ArrayBufferView>::try_from(view).ok()?;
            let mut bytes = vec![0; view.byte_length()];
            view.copy_contents(&mut bytes);
            Some((name.to_rust_string_lossy(scope), bytes))
        })
        .collect()
}

pub(super) fn keep(
    scope: &mut v8::PinScope,
    arguments: v8::FunctionCallbackArguments,
    _: v8::ReturnValue,
) {
    let json = arguments.get(0).to_rust_string_lossy(scope);
    request(scope, Request::Keep(json));
}
