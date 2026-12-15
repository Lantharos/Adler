use std::env;
use std::os::fd::{FromRawFd, OwnedFd, RawFd};

const READY_FD: &str = "LOCK_READY_FD";

pub(crate) fn announce_locked() {
    let Some(fd) = env::var(READY_FD)
        .ok()
        .and_then(|fd| fd.parse::<RawFd>().ok())
    else {
        return;
    };
    let ready = unsafe { OwnedFd::from_raw_fd(fd) };
    if let Err(error) = rustix::io::write(&ready, b"\n") {
        eprintln!("adler: whoever asked for the lock wasn't told it holds: {error}");
    }
}
