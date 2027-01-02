use std::collections::VecDeque;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::sync::Arc;

use rustix::fs::{OFlags, fcntl_setfl};
use rustix::io::Errno;
use rustix::pipe::{PipeFlags, pipe_with};
use wayland_client::protocol::wl_data_offer::WlDataOffer;

use crate::input::Asker;

const READ_CHUNK: usize = 64 * 1024;
/// This much is read before the window looks at other things again.
const AT_ONCE: usize = 4 * 1024 * 1024;
const MAX_BYTES: usize = 256 * 1024 * 1024;

/// What data from another program is for.
pub(super) enum Transfer {
    /// The files someone dropped, and those this program gave itself.
    Drop(WlDataOffer, Option<Arc<[u8]>>),
    DropText(WlDataOffer),
    Paste(Asker, String),
}

struct Receiving {
    transfer: Transfer,
    pipe: OwnedFd,
    data: Vec<u8>,
}

/// Data on its way from other programs, one after another.
#[derive(Default)]
pub(crate) struct Incoming(VecDeque<Receiving>);

impl Incoming {
    /// Waits for the data that `ask` has written to a pipe. Says whether there is such a pipe.
    pub(super) fn start(&mut self, transfer: Transfer, ask: impl FnOnce(BorrowedFd)) -> bool {
        let Ok((pipe, writer)) = pipe_with(PipeFlags::CLOEXEC) else {
            return false;
        };
        if fcntl_setfl(&pipe, OFlags::NONBLOCK).is_err() {
            return false;
        }
        ask(writer.as_fd());
        self.0.push_back(Receiving {
            transfer,
            pipe,
            data: Vec::new(),
        });
        true
    }

    pub(super) fn pipe(&self) -> Option<BorrowedFd<'_>> {
        self.0.front().map(|receiving| receiving.pipe.as_fd())
    }

    /// Reads on. Once everything is there it is what it was for, and the data unless that failed.
    pub(super) fn read(&mut self) -> Option<(Transfer, Option<Vec<u8>>)> {
        let receiving = self.0.front_mut()?;
        let mut chunk = [0; READ_CHUNK];
        let most = receiving.data.len() + AT_ONCE;
        let whole = loop {
            match rustix::io::read(&receiving.pipe, &mut chunk) {
                Ok(0) => break true,
                Ok(read) if receiving.data.len() + read > MAX_BYTES => break false,
                Ok(read) => receiving.data.extend_from_slice(&chunk[..read]),
                Err(Errno::AGAIN) => return None,
                Err(_) => break false,
            }
            if receiving.data.len() >= most {
                return None;
            }
        };
        let receiving = self.0.pop_front()?;
        Some((receiving.transfer, whole.then_some(receiving.data)))
    }
}
