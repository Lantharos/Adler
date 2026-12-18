use std::env;
use std::os::fd::{BorrowedFd, FromRawFd, OwnedFd, RawFd};
use std::sync::atomic::{AtomicBool, Ordering};

const READY_FD: &str = "LOCK_READY_FD";
static ANNOUNCED: AtomicBool = AtomicBool::new(false);

pub(crate) fn announce_locked() {
    if ANNOUNCED.swap(true, Ordering::AcqRel) {
        return;
    }
    let Some(fd) = env::var(READY_FD)
        .ok()
        .and_then(|fd| fd.parse::<RawFd>().ok())
        .filter(|&fd| fd > 2)
    else {
        return;
    };
    if rustix::fs::fcntl_getfl(unsafe { BorrowedFd::borrow_raw(fd) }).is_err() {
        return;
    }
    let ready = unsafe { OwnedFd::from_raw_fd(fd) };
    if let Err(error) = rustix::io::write(&ready, b"\n") {
        eprintln!("adler: whoever asked for the lock wasn't told it holds: {error}");
    }
}
