use kestrel_protocols::input_sources::client::kestrel_input_sources_v1::{
    self, KestrelInputSourcesV1,
};
use wayland_client::{Connection, Dispatch, QueueHandle};

use crate::state::State;

pub(crate) struct InputSources {
    object: KestrelInputSourcesV1,
    layouts: Vec<String>,
    current: usize,
    complete: bool,
}

impl InputSources {
    pub(crate) fn new(object: KestrelInputSourcesV1) -> Self {
        Self {
            object,
            layouts: Vec::new(),
            current: 0,
            complete: true,
        }
    }

    pub(crate) fn listed(&self) -> (&[String], usize) {
        (&self.layouts, self.current)
    }

    pub(crate) fn activate(&self, index: usize) {
        self.object.activate(index as u32);
    }
}

impl Dispatch<KestrelInputSourcesV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &KestrelInputSourcesV1,
        event: kestrel_input_sources_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(sources) = &mut state.input_sources else {
            return;
        };
        match event {
            kestrel_input_sources_v1::Event::Source { layout } => {
                if sources.complete {
                    sources.layouts.clear();
                    sources.complete = false;
                }
                sources.layouts.push(layout);
            }
            kestrel_input_sources_v1::Event::Current { index } => {
                sources.current = index as usize;
            }
            kestrel_input_sources_v1::Event::Done => {
                sources.complete = true;
                state.changes.input_sources = true;
            }
            _ => {}
        }
    }
}
