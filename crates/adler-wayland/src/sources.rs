use kestrel_protocols::input_sources::client::kestrel_input_sources_v1::{
    self, KestrelInputSourcesV1,
};
use wayland_client::{Connection, Dispatch, QueueHandle};

use crate::state::State;

pub struct InputSource {
    pub kind: String,
    pub id: String,
    pub engine: Option<EngineName>,
}

pub struct EngineName {
    pub name: String,
    pub symbol: String,
    pub language: String,
}

pub(crate) struct InputSources {
    object: KestrelInputSourcesV1,
    sources: Vec<InputSource>,
    current: usize,
    complete: bool,
}

impl InputSources {
    pub(crate) fn new(object: KestrelInputSourcesV1) -> Self {
        Self {
            object,
            sources: Vec::new(),
            current: 0,
            complete: true,
        }
    }

    pub(crate) fn listed(&self) -> (&[InputSource], usize) {
        (&self.sources, self.current)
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
            kestrel_input_sources_v1::Event::Source { kind, id } => {
                if sources.complete {
                    sources.sources.clear();
                    sources.complete = false;
                }
                sources.sources.push(InputSource {
                    kind,
                    id,
                    engine: None,
                });
            }
            kestrel_input_sources_v1::Event::Engine {
                name,
                symbol,
                language,
            } => {
                if let Some(source) = sources.sources.last_mut() {
                    source.engine = Some(EngineName {
                        name,
                        symbol,
                        language,
                    });
                }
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
