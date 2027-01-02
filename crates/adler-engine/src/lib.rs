#[cfg(debug_assertions)]
mod draft;
mod icu;
mod interface;
mod tasks;

use std::sync::Once;

#[cfg(debug_assertions)]
pub use draft::{Draft, SourceMap};
pub use interface::{Interface, compile};
pub use tasks::{IsolateTasks, Tasks};

use tasks::{Foreground, TASKS};

/// The threads V8 compiles code and collects garbage on.
#[derive(Clone, Copy)]
pub enum Workers {
    One = 1,
    PerCore = 0,
}

/// Starts V8. Single-isolate programs use the returned task queue. Programs
/// with multiple isolates use [`IsolateTasks::create`] for each window.
pub fn start(workers: Workers) -> &'static Tasks {
    static ENGINE: Once = Once::new();
    ENGINE.call_once(|| {
        icu::use_every_language();
        let platform =
            v8::new_custom_platform(workers as u32, false, false, Foreground::on(&TASKS));
        v8::V8::initialize_platform(platform.make_shared());
        v8::V8::initialize();
    });
    &TASKS
}
