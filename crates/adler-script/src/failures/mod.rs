mod rejections;

use std::collections::HashSet;
use std::sync::OnceLock;

pub(crate) use rejections::{Rejections, noticed};

static REPORT: OnceLock<fn(&str)> = OnceLock::new();

/// Hands every error the program's script doesn't catch to `report`: its message, then V8's stack. An
/// error that keeps coming from the same place is reported once.
pub fn report_script_errors(report: fn(&str)) {
    REPORT.get_or_init(|| report);
}

#[derive(Default)]
pub(crate) struct Failures {
    reported: HashSet<String>,
}

impl Failures {
    pub(crate) fn add(&mut self, error: &str) {
        eprintln!("adler: {error}");
        let Some(report) = REPORT.get() else {
            return;
        };
        let place = error.split_once('\n').map_or(error, |(_, stack)| stack);
        if self.reported.insert(place.to_owned()) {
            report(error);
        }
    }
}

pub(crate) fn failed(isolate: &mut v8::Isolate, error: &str) {
    #[cfg(debug_assertions)]
    let error = &crate::draft::located(isolate, error);
    isolate
        .get_slot_mut::<Failures>()
        .expect("set at startup")
        .add(error);
}

/// An error with its stack when it has one, or whatever else was thrown.
pub(crate) fn describe(scope: &mut v8::PinScope, thrown: v8::Local<v8::Value>) -> String {
    v8::tc_scope!(let scope, scope);
    let stack = v8::Local::<v8::Object>::try_from(thrown)
        .ok()
        .filter(|_| thrown.is_native_error())
        .and_then(|error| {
            let key = v8::String::new(scope, "stack").expect("short");
            error.get(scope, key.into())
        });
    stack.unwrap_or(thrown).to_rust_string_lossy(scope)
}
