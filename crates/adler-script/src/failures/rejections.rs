//! Promises that failed without anything waiting for them. A handler may still be added while the
//! script goes on, so they are only looked at once it has finished.

use crate::Error;
use crate::runtime::{Script, UNHANDLED};
use smallvec::smallvec;

#[derive(Default)]
pub(crate) struct Rejections(Vec<(v8::Global<v8::Promise>, v8::Global<v8::Value>)>);

pub(crate) extern "C" fn noticed(message: v8::PromiseRejectMessage) {
    v8::callback_scope!(unsafe let scope, &message);
    let promise = v8::Global::new(scope, message.get_promise());
    match message.get_event() {
        v8::PromiseRejectEvent::PromiseRejectWithNoHandler => {
            let reason = match message.get_value() {
                Some(reason) => reason,
                None => v8::undefined(scope).into(),
            };
            let reason = v8::Global::new(scope, reason);
            rejections(scope).push((promise, reason));
        }
        v8::PromiseRejectEvent::PromiseHandlerAddedAfterReject => {
            rejections(scope).retain(|(rejected, _)| *rejected != promise);
        }
        _ => (),
    }
}

fn rejections(
    isolate: &mut v8::Isolate,
) -> &mut Vec<(v8::Global<v8::Promise>, v8::Global<v8::Value>)> {
    &mut isolate
        .get_slot_mut::<Rejections>()
        .expect("set at startup")
        .0
}

impl Script {
    /// Tells the script about the promises that failed unnoticed since the last call.
    pub(crate) fn report_rejections(&mut self) {
        while let Some((_, reason)) = rejections(&mut self.isolate).pop() {
            self.unhandled(reason)
                .expect("calls only fail before the script has started");
        }
    }

    /// Hands the script an error nothing in it caught.
    pub(crate) fn unhandled(&mut self, thrown: v8::Global<v8::Value>) -> Result<(), Error> {
        self.call(UNHANDLED, |scope| smallvec![v8::Local::new(scope, thrown)])
    }
}
