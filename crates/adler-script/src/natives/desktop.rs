use crate::desktop::Request;
use crate::natives::request;

pub(super) fn natives<'s>(
    scope: &mut v8::PinScope<'s, '_>,
) -> impl Iterator<Item = (&'static str, Option<v8::Local<'s, v8::Function>>)> + use<'s> {
    [
        ("shortcut", v8::Function::new(scope, shortcut)),
        ("consumeHeld", v8::Function::new(scope, consume_held)),
        ("unbindShortcut", v8::Function::new(scope, unbind_shortcut)),
        (
            "inhibitShortcuts",
            v8::Function::new(scope, inhibit_shortcuts),
        ),
        ("idle", v8::Function::new(scope, watch_idle)),
        ("unwatchIdle", v8::Function::new(scope, unwatch_idle)),
        ("overlap", v8::Function::new(scope, watch_overlap)),
        ("unwatchOverlap", v8::Function::new(scope, unwatch_overlap)),
        ("peek", v8::Function::new(scope, peek)),
        ("workspace", v8::Function::new(scope, activate_workspace)),
        ("stepWorkspace", v8::Function::new(scope, step_workspace)),
        (
            "slideWorkspaces",
            v8::Function::new(scope, slide_workspaces),
        ),
        (
            "settleWorkspaces",
            v8::Function::new(scope, settle_workspaces),
        ),
        ("swipe", v8::Function::new(scope, hold_swipe)),
        ("releaseSwipe", v8::Function::new(scope, release_swipe)),
    ]
    .into_iter()
}

fn shortcut(
    scope: &mut v8::PinScope,
    arguments: v8::FunctionCallbackArguments,
    _: v8::ReturnValue,
) {
    let Some(id) = arguments.get(0).uint32_value(scope) else {
        return;
    };
    let accelerator = arguments.get(1).to_rust_string_lossy(scope);
    let unmaskable = arguments.get(2).boolean_value(scope);
    let lock_screen = arguments.get(3).boolean_value(scope);
    let repeats = arguments.get(4).boolean_value(scope);
    request(
        scope,
        Request::BindShortcut {
            id,
            accelerator,
            unmaskable,
            lock_screen,
            repeats,
        },
    );
}

fn consume_held(
    scope: &mut v8::PinScope,
    arguments: v8::FunctionCallbackArguments,
    _: v8::ReturnValue,
) {
    if let (Some(id), Some(serial)) = (
        arguments.get(0).uint32_value(scope),
        arguments.get(1).uint32_value(scope),
    ) {
        request(scope, Request::ConsumeHeld(id, serial));
    }
}

fn unbind_shortcut(
    scope: &mut v8::PinScope,
    arguments: v8::FunctionCallbackArguments,
    _: v8::ReturnValue,
) {
    if let Some(id) = arguments.get(0).uint32_value(scope) {
        request(scope, Request::UnbindShortcut(id));
    }
}

fn inhibit_shortcuts(
    scope: &mut v8::PinScope,
    arguments: v8::FunctionCallbackArguments,
    _: v8::ReturnValue,
) {
    let on = arguments.get(0).boolean_value(scope);
    request(scope, Request::InhibitShortcuts(on));
}

fn watch_idle(
    scope: &mut v8::PinScope,
    arguments: v8::FunctionCallbackArguments,
    _: v8::ReturnValue,
) {
    let (Some(id), Some(milliseconds)) = (
        arguments.get(0).uint32_value(scope),
        arguments.get(1).uint32_value(scope),
    ) else {
        return;
    };
    request(scope, Request::WatchIdle { id, milliseconds });
}

fn unwatch_idle(
    scope: &mut v8::PinScope,
    arguments: v8::FunctionCallbackArguments,
    _: v8::ReturnValue,
) {
    if let Some(id) = arguments.get(0).uint32_value(scope) {
        request(scope, Request::UnwatchIdle(id));
    }
}

fn watch_overlap(
    scope: &mut v8::PinScope,
    arguments: v8::FunctionCallbackArguments,
    _: v8::ReturnValue,
) {
    let (Some(id), Some(output)) = (
        arguments.get(0).uint32_value(scope),
        arguments.get(1).uint32_value(scope),
    ) else {
        return;
    };
    let area =
        [2, 3, 4, 5].map(|index| arguments.get(index).int32_value(scope).unwrap_or_default());
    request(scope, Request::WatchOverlap { id, output, area });
}

fn unwatch_overlap(
    scope: &mut v8::PinScope,
    arguments: v8::FunctionCallbackArguments,
    _: v8::ReturnValue,
) {
    if let Some(id) = arguments.get(0).uint32_value(scope) {
        request(scope, Request::UnwatchOverlap(id));
    }
}

fn peek(scope: &mut v8::PinScope, arguments: v8::FunctionCallbackArguments, _: v8::ReturnValue) {
    let mode = arguments.get(0).uint32_value(scope).unwrap_or_default();
    request(scope, Request::Peek(mode));
}

fn activate_workspace(
    scope: &mut v8::PinScope,
    arguments: v8::FunctionCallbackArguments,
    _: v8::ReturnValue,
) {
    if let Some(index) = arguments.get(0).uint32_value(scope) {
        request(scope, Request::ActivateWorkspace(index));
    }
}

fn step_workspace(
    scope: &mut v8::PinScope,
    arguments: v8::FunctionCallbackArguments,
    _: v8::ReturnValue,
) {
    if let Some(steps) = arguments.get(0).int32_value(scope) {
        request(scope, Request::StepWorkspace(steps));
    }
}

fn slide_workspaces(
    scope: &mut v8::PinScope,
    arguments: v8::FunctionCallbackArguments,
    _: v8::ReturnValue,
) {
    if let Some(position) = arguments.get(0).number_value(scope) {
        request(scope, Request::SlideWorkspaces(position as f32));
    }
}

fn settle_workspaces(
    scope: &mut v8::PinScope,
    arguments: v8::FunctionCallbackArguments,
    _: v8::ReturnValue,
) {
    let (Some(index), Some(velocity)) = (
        arguments.get(0).uint32_value(scope),
        arguments.get(1).number_value(scope),
    ) else {
        return;
    };
    request(scope, Request::SettleWorkspaces(index, velocity as f32));
}

fn hold_swipe(
    scope: &mut v8::PinScope,
    arguments: v8::FunctionCallbackArguments,
    _: v8::ReturnValue,
) {
    let (Some(id), Some(fingers)) = (
        arguments.get(0).uint32_value(scope),
        arguments.get(1).uint32_value(scope),
    ) else {
        return;
    };
    let vertical = arguments.get(2).boolean_value(scope);
    request(
        scope,
        Request::HoldSwipe {
            id,
            fingers,
            vertical,
        },
    );
}

fn release_swipe(
    scope: &mut v8::PinScope,
    arguments: v8::FunctionCallbackArguments,
    _: v8::ReturnValue,
) {
    if let Some(id) = arguments.get(0).uint32_value(scope) {
        request(scope, Request::ReleaseSwipe(id));
    }
}
