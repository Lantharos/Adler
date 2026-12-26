mod icu;
mod interface;
mod tasks;

use std::sync::Once;

pub use interface::{Interface, compile};
pub use tasks::Tasks;

use tasks::{Foreground, TASKS};

/// The threads V8 compiles code and collects garbage on.
#[derive(Clone, Copy)]
pub enum Workers {
    One = 1,
    PerCore = 0,
}

/// Starts V8 on the thread that will run the program's one isolate. The
/// program waits for the returned tasks beside its own events and runs them
/// while nothing else is due.
pub fn start(workers: Workers) -> &'static Tasks {
    static ENGINE: Once = Once::new();
    ENGINE.call_once(|| {
        icu::use_system_data();
        let platform =
            v8::new_custom_platform(workers as u32, false, false, Foreground::on(&TASKS));
        v8::V8::initialize_platform(platform.make_shared());
        v8::V8::initialize();
    });
    &TASKS
}
