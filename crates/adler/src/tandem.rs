use std::os::fd::{BorrowedFd, FromRawFd};
use std::os::unix::net::UnixDatagram;
use std::sync::atomic::{AtomicBool, Ordering};

use adler_scene::Scene;
use rustix::io::{FdFlags, fcntl_getfd, fcntl_setfd};
use serde_json::json;

pub(crate) fn connect() -> Option<UnixDatagram> {
    static CLAIMED: AtomicBool = AtomicBool::new(false);
    let fd: i32 = std::env::var("TANDEM_ADLER_FD").ok()?.parse().ok()?;
    if fd < 3 || CLAIMED.swap(true, Ordering::Relaxed) {
        return None;
    }
    let borrowed = unsafe { BorrowedFd::borrow_raw(fd) };
    if !fcntl_getfd(borrowed).ok()?.is_empty() {
        return None;
    }
    fcntl_setfd(borrowed, FdFlags::CLOEXEC).ok()?;
    let socket = unsafe { UnixDatagram::from_raw_fd(fd) };
    socket.set_nonblocking(true).ok()?;
    socket.send(&std::process::id().to_le_bytes()).ok()?;
    Some(socket)
}

pub(crate) fn reply(socket: &UnixDatagram, scene: &Scene, scale: f32) {
    let mut request = [0; 8];
    if socket.recv(&mut request).ok() != Some(request.len()) {
        return;
    }
    let mut bytes = request.to_vec();
    bytes.push(b'[');
    scene.inspect(|id, parent, text, bounds, click| {
        if bytes.len() > 120_000 || text.len() > 4096 {
            return;
        }
        if bytes.len() > 9 {
            bytes.push(b',')
        }
        let node = json!({
            "id": id.to_string(),
            "parent": parent.map(|p| p.to_string()),
            "text": text,
            "bounds": bounds.map(|v| v*scale),
            "click": click
        });
        serde_json::to_writer(&mut bytes, &node).expect("writing to memory");
    });
    bytes.push(b']');
    let _ = socket.send(&bytes);
}
