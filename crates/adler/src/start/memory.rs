use std::ffi::c_int;

/// The size from which a buffer has memory of its own, in bytes.
const LARGE: c_int = 128 * 1024;

/// Gives large buffers back to the system as soon as they're freed. Left to itself, glibc raises
/// its limit with the first large one and then holds on to tens of megabytes an app is done with.
pub(super) fn give_back_large_buffers() {
    unsafe { libc::mallopt(libc::M_MMAP_THRESHOLD, LARGE) };
}
