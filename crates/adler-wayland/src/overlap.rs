use std::collections::HashMap;

use kestrel_protocols::window_overlap::client::{
    kestrel_window_overlap_manager_v1::KestrelWindowOverlapManagerV1,
    kestrel_window_overlap_v1::{self, KestrelWindowOverlapV1},
};
use wayland_client::protocol::wl_output::WlOutput;
use wayland_client::{Connection, Dispatch, QueueHandle, delegate_noop};

use crate::state::State;

pub(crate) struct OverlapWatches {
    manager: KestrelWindowOverlapManagerV1,
    watching: HashMap<u32, Watch>,
}

struct Watch {
    object: KestrelWindowOverlapV1,
    windows: Vec<[i32; 4]>,
}

impl OverlapWatches {
    pub(crate) fn new(manager: KestrelWindowOverlapManagerV1) -> Self {
        Self {
            manager,
            watching: HashMap::new(),
        }
    }

    pub(crate) fn watch(
        &mut self,
        id: u32,
        output: &WlOutput,
        [x, y, width, height]: [i32; 4],
        qh: &QueueHandle<State>,
    ) {
        let watch = self.watching.entry(id).or_insert_with(|| Watch {
            object: self.manager.get_overlap(output, qh, id),
            windows: Vec::new(),
        });
        watch.object.set_area(x, y, width, height);
    }

    pub(crate) fn unwatch(&mut self, id: u32) {
        if let Some(watch) = self.watching.remove(&id) {
            watch.object.destroy();
        }
    }
}

impl Dispatch<KestrelWindowOverlapV1, u32> for State {
    fn event(
        state: &mut Self,
        _: &KestrelWindowOverlapV1,
        event: kestrel_window_overlap_v1::Event,
        &id: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(watch) = state
            .overlaps
            .as_mut()
            .and_then(|overlaps| overlaps.watching.get_mut(&id))
        else {
            return;
        };
        match event {
            kestrel_window_overlap_v1::Event::Window {
                x,
                y,
                width,
                height,
            } => watch.windows.push([x, y, width, height]),
            kestrel_window_overlap_v1::Event::Done => {
                state
                    .changes
                    .overlaps
                    .push((id, std::mem::take(&mut watch.windows)));
            }
            _ => {}
        }
    }
}

delegate_noop!(State: KestrelWindowOverlapManagerV1);
