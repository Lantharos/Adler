use kestrel_protocols::input_sources::client::kestrel_input_sources_v1::{
    self, KestrelInputSourcesV1,
};
use wayland_client::{Connection, Dispatch, QueueHandle, WEnum};

use crate::state::State;

pub struct InputSource {
    pub kind: String,
    pub id: String,
    pub engine: Option<EngineName>,
}

pub struct InputProperty {
    pub depth: u32,
    pub kind: PropertyKind,
    pub key: String,
    pub label: String,
    pub symbol: String,
    pub checked: bool,
    pub sensitive: bool,
}

#[derive(Clone, Copy)]
pub enum PropertyKind {
    Normal,
    Toggle,
    Radio,
    Menu,
    Separator,
}

impl PropertyKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Toggle => "toggle",
            Self::Radio => "radio",
            Self::Menu => "menu",
            Self::Separator => "separator",
        }
    }
}

pub struct ListedSources<'a> {
    pub sources: &'a [InputSource],
    pub current: usize,
    pub properties: &'a [InputProperty],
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
    properties: Vec<InputProperty>,
    complete: bool,
}

impl InputSources {
    pub(crate) fn new(object: KestrelInputSourcesV1) -> Self {
        Self {
            object,
            sources: Vec::new(),
            current: 0,
            properties: Vec::new(),
            complete: true,
        }
    }

    pub(crate) fn listed(&self) -> ListedSources<'_> {
        ListedSources {
            sources: &self.sources,
            current: self.current,
            properties: &self.properties,
        }
    }

    pub(crate) fn activate(&self, index: usize) {
        self.object.activate(index as u32);
    }

    pub(crate) fn activate_property(&self, key: &str, checked: bool) {
        let checked = if checked {
            kestrel_input_sources_v1::Checked::Yes
        } else {
            kestrel_input_sources_v1::Checked::No
        };
        self.object.activate_property(key.into(), checked);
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
                sources.properties.clear();
            }
            kestrel_input_sources_v1::Event::Property {
                depth,
                kind,
                key,
                label,
                symbol,
                checked,
                sensitive,
            } => {
                let Some(kind) = property_kind(kind) else {
                    return;
                };
                sources.properties.push(InputProperty {
                    depth,
                    kind,
                    key,
                    label,
                    symbol,
                    checked: matches!(
                        checked.into_result(),
                        Ok(kestrel_input_sources_v1::Checked::Yes)
                    ),
                    sensitive: sensitive != 0,
                });
            }
            kestrel_input_sources_v1::Event::Done => {
                sources.complete = true;
                state.changes.input_sources = true;
            }
            _ => {}
        }
    }
}

fn property_kind(kind: WEnum<kestrel_input_sources_v1::Kind>) -> Option<PropertyKind> {
    use kestrel_input_sources_v1::Kind;
    Some(match kind.into_result().ok()? {
        Kind::Normal => PropertyKind::Normal,
        Kind::Toggle => PropertyKind::Toggle,
        Kind::Radio => PropertyKind::Radio,
        Kind::Menu => PropertyKind::Menu,
        Kind::Separator => PropertyKind::Separator,
        _ => return None,
    })
}
