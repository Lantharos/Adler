use std::{io, os::unix::process::CommandExt, process::Command};

use rustix::process::{Signal, set_parent_process_death_signal};

/// Ends the program when this one ends, however that happens.
pub fn with_us(command: &mut Command) -> &mut Command {
    unsafe {
        command.pre_exec(|| {
            set_parent_process_death_signal(Some(Signal::TERM)).map_err(io::Error::from)
        })
    }
}
