use std::env;
use std::os::fd::{BorrowedFd, FromRawFd, OwnedFd, RawFd};
use std::sync::LazyLock;
use std::sync::atomic::{AtomicBool, Ordering};

use rustix::io::FdFlags;

const READY_FD: &str = "LOCK_READY_FD";
static LOCKED: AtomicBool = AtomicBool::new(false);
static ASKER: LazyLock<Option<OwnedFd>> = LazyLock::new(|| {
    let fd = env::var(READY_FD)
        .ok()?
        .parse::<RawFd>()
        .ok()
        .filter(|&fd| fd > 2)?;
    rustix::io::fcntl_setfd(unsafe { BorrowedFd::borrow_raw(fd) }, FdFlags::CLOEXEC).ok()?;
    Some(unsafe { OwnedFd::from_raw_fd(fd) })
});

/// Tells whoever asked for the lock that it holds and is drawn.
pub(crate) fn announce_locked() {
    if !LOCKED.swap(true, Ordering::AcqRel) {
        tell();
    }
}

/// Tells whoever asked for the lock that it's about to go, so asking for it
/// again isn't taken for the one that is leaving.
pub(crate) fn announce_lifting() {
    if LOCKED.load(Ordering::Acquire) {
        tell();
    }
}

fn tell() {
    if let Some(asker) = &*ASKER
        && let Err(error) = rustix::io::write(asker, b"\n")
    {
        eprintln!("adler: whoever asked for the lock wasn't told how it goes: {error}");
    }
}
