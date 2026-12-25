use std::os::fd::{AsFd, BorrowedFd, OwnedFd};

use rustix::event::{EventfdFlags, eventfd};

use super::Target;
use crate::Error;
use crate::gpu::Gpu;

pub(crate) struct Releases(OwnedFd);

impl Releases {
    pub(crate) fn new() -> Result<Self, Error> {
        Ok(Self(eventfd(
            0,
            EventfdFlags::CLOEXEC | EventfdFlags::NONBLOCK,
        )?))
    }

    pub(crate) fn watch(&self, gpu: &Gpu, targets: &mut [Target]) -> Result<(), Error> {
        for target in targets {
            if target.watched != target.point {
                gpu.render_node.notify_when_signalled(
                    target.timeline,
                    target.point,
                    self.0.as_fd(),
                )?;
                target.watched = target.point;
            }
        }
        Ok(())
    }

    pub(crate) fn clear(&self) -> Result<(), Error> {
        rustix::io::read(&self.0, &mut [0u8; 8])?;
        Ok(())
    }
}

impl AsFd for Releases {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.0.as_fd()
    }
}
