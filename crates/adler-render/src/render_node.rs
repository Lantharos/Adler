use std::fs::OpenOptions;
use std::os::fd::{AsFd, AsRawFd, BorrowedFd, OwnedFd};
use std::sync::Mutex;

use drm::control::{Device as _, syncobj};

use drm_ffi::{
    DRM_SYNCOBJ_FD_TO_HANDLE_FLAGS_IMPORT_SYNC_FILE, DRM_SYNCOBJ_FD_TO_HANDLE_FLAGS_TIMELINE,
    drm_syncobj_handle,
};
use rustix::ioctl::{Opcode, Updater, ioctl, opcode};

use crate::Error;

const FD_TO_HANDLE: Opcode = opcode::read_write::<drm_syncobj_handle>(b'd', 0xC2);

pub(crate) struct RenderNode {
    fd: OwnedFd,
    virtio_fence: Option<Mutex<syncobj::Handle>>,
}

impl AsFd for RenderNode {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.fd.as_fd()
    }
}

impl drm::Device for RenderNode {}
impl drm::control::Device for RenderNode {}

impl RenderNode {
    pub(crate) fn open(minor: i64) -> Result<Self, Error> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(format!("/dev/dri/renderD{minor}"))?;
        let mut node = Self {
            fd: file.into(),
            virtio_fence: None,
        };
        if drm::Device::get_driver(&node)?.name() == "virtio_gpu" {
            node.virtio_fence = Some(Mutex::new(node.create_syncobj(false)?));
        }
        Ok(node)
    }

    pub(crate) fn create_timeline(&self) -> Result<(syncobj::Handle, OwnedFd), Error> {
        let handle = self.create_syncobj(false)?;
        let fd = self.syncobj_to_fd(handle, false)?;
        Ok((handle, fd))
    }

    pub(crate) fn signal_after(
        &self,
        timeline: syncobj::Handle,
        point: u64,
        sync_file: OwnedFd,
    ) -> Result<(), Error> {
        if let Some(fence) = &self.virtio_fence {
            let binary = fence.lock().expect("virtio fence import");
            self.import_fence(*binary, 0, sync_file.as_fd())?;
            self.syncobj_timeline_transfer(*binary, timeline, 0, point)?;
            Ok(())
        } else {
            self.import_fence(timeline, point, sync_file.as_fd())
        }
    }

    fn import_fence(
        &self,
        handle: syncobj::Handle,
        point: u64,
        sync_file: BorrowedFd<'_>,
    ) -> Result<(), Error> {
        let mut import = drm_syncobj_handle {
            handle: handle.into(),
            flags: DRM_SYNCOBJ_FD_TO_HANDLE_FLAGS_IMPORT_SYNC_FILE,
            fd: sync_file.as_raw_fd(),
            pad: 0,
            point,
        };
        if point != 0 {
            import.flags |= DRM_SYNCOBJ_FD_TO_HANDLE_FLAGS_TIMELINE;
        }
        unsafe { ioctl(&self.fd, Updater::<FD_TO_HANDLE, _>::new(&mut import))? };
        Ok(())
    }

    pub(crate) fn reached(&self, timeline: syncobj::Handle, point: u64) -> Result<bool, Error> {
        let mut signalled = [0];
        self.syncobj_timeline_query(&[timeline], &mut signalled, false)?;
        Ok(signalled[0] >= point)
    }

    pub(crate) fn notify_when_signalled(
        &self,
        timeline: syncobj::Handle,
        point: u64,
        eventfd: BorrowedFd<'_>,
    ) -> Result<(), Error> {
        Ok(self.syncobj_eventfd(timeline, point, eventfd, false)?)
    }

    pub(crate) fn destroy_timeline(&self, timeline: syncobj::Handle) {
        let _ = self.destroy_syncobj(timeline);
    }
}
