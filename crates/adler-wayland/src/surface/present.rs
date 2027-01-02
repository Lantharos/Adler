use std::collections::HashMap;
use std::os::fd::{AsFd, OwnedFd};

use wayland_client::protocol::wl_buffer;
use wayland_client::{QueueHandle, delegate_noop};
use wayland_protocols::wp::linux_dmabuf::zv1::client::zwp_linux_buffer_params_v1;
use wayland_protocols::wp::linux_drm_syncobj::v1::client::{
    wp_linux_drm_syncobj_manager_v1, wp_linux_drm_syncobj_surface_v1,
    wp_linux_drm_syncobj_timeline_v1,
};

use crate::state::State;

pub struct Dmabuf {
    pub size: (u32, u32),
    pub fourcc: u32,
    pub modifier: u64,
    pub planes: Vec<(u32, u32)>,
    pub fd: OwnedFd,
}

struct Buffer {
    buffer: wl_buffer::WlBuffer,
    timeline: wp_linux_drm_syncobj_timeline_v1::WpLinuxDrmSyncobjTimelineV1,
}

impl Buffer {
    fn destroy(self) {
        self.buffer.destroy();
        self.timeline.destroy();
    }
}

#[derive(Default)]
pub(crate) struct Buffers {
    buffers: HashMap<u32, Buffer>,
}

impl Buffers {
    pub(crate) fn add(
        &mut self,
        id: u32,
        image: Dmabuf,
        globals: &super::pane::Globals,
        timeline: OwnedFd,
        qh: &QueueHandle<State>,
    ) {
        let params = globals.dmabuf.create_params(qh, ());
        for (plane, &(offset, stride)) in image.planes.iter().enumerate() {
            params.add(
                image.fd.as_fd(),
                plane as u32,
                offset,
                stride,
                (image.modifier >> 32) as u32,
                image.modifier as u32,
            );
        }
        let buffer = params.create_immed(
            image.size.0 as i32,
            image.size.1 as i32,
            image.fourcc,
            zwp_linux_buffer_params_v1::Flags::empty(),
            qh,
            (),
        );
        params.destroy();
        let timeline = globals.syncobj.import_timeline(timeline.as_fd(), qh, ());
        if let Some(previous) = self.buffers.insert(id, Buffer { buffer, timeline }) {
            previous.destroy();
        }
    }

    pub(crate) fn remove(&mut self, id: u32) {
        if let Some(entry) = self.buffers.remove(&id) {
            entry.destroy();
        }
    }

    pub(crate) fn clear(&mut self) {
        for (_, entry) in self.buffers.drain() {
            entry.destroy();
        }
    }

    pub(crate) fn attach(
        &self,
        surface_sync: &wp_linux_drm_syncobj_surface_v1::WpLinuxDrmSyncobjSurfaceV1,
        id: u32,
        acquire: u64,
        release: u64,
    ) -> &wl_buffer::WlBuffer {
        let entry = &self.buffers[&id];
        surface_sync.set_acquire_point(&entry.timeline, (acquire >> 32) as u32, acquire as u32);
        surface_sync.set_release_point(&entry.timeline, (release >> 32) as u32, release as u32);
        &entry.buffer
    }
}

delegate_noop!(State: ignore wl_buffer::WlBuffer);
delegate_noop!(State: wp_linux_drm_syncobj_manager_v1::WpLinuxDrmSyncobjManagerV1);
delegate_noop!(State: wp_linux_drm_syncobj_surface_v1::WpLinuxDrmSyncobjSurfaceV1);
delegate_noop!(State: wp_linux_drm_syncobj_timeline_v1::WpLinuxDrmSyncobjTimelineV1);
