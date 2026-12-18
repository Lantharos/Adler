mod color;
mod power;

use kestrel_protocols::color::client::kestrel_color_manager_v1::KestrelColorManagerV1;
use kestrel_protocols::color::client::kestrel_color_output_v1::KestrelColorOutputV1;
use wayland_client::protocol::{wl_output, wl_surface};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, WEnum};

use crate::state::State;
use crate::surface::pane::SurfaceId;

pub const OLDEST_OUTPUT: u32 = 2;
pub const NEWEST_OUTPUT: u32 = 4;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutputInfo {
    pub id: u32,
    pub name: String,
    pub description: String,
    pub size: (u32, u32),
    pub origin: (i32, i32),
    pub main: bool,
    pub color_mode: &'static str,
}

pub(crate) struct Output {
    name: u32,
    pub(crate) object: wl_output::WlOutput,
    connector: String,
    description: String,
    origin: (i32, i32),
    mode: (i32, i32),
    scale: i32,
    shown: Option<(u32, u32)>,
    color: Option<KestrelColorOutputV1>,
    color_mode: &'static str,
}

#[derive(Default)]
pub(crate) struct Outputs {
    list: Vec<Output>,
    main: Option<u32>,
    pub(crate) colors: Option<KestrelColorManagerV1>,
}

impl Outputs {
    pub(crate) fn add(&mut self, name: u32, object: wl_output::WlOutput, qh: &QueueHandle<State>) {
        self.main.get_or_insert(name);
        let color = self
            .colors
            .as_ref()
            .map(|colors| colors.get_output(&object, qh, name));
        self.list.push(Output {
            name,
            object,
            connector: String::new(),
            description: String::new(),
            origin: (0, 0),
            mode: (0, 0),
            scale: 1,
            shown: None,
            color,
            color_mode: color::DEFAULT,
        });
    }

    pub(crate) fn remove(&mut self, name: u32) -> bool {
        let Some(index) = self.list.iter().position(|output| output.name == name) else {
            return false;
        };
        let output = self.list.remove(index);
        if let Some(color) = output.color {
            color.destroy();
        }
        if output.object.version() >= 3 {
            output.object.release();
        }
        if self.main == Some(name) {
            self.main = self.list.first().map(|output| output.name);
        }
        true
    }

    fn entered(&mut self, object: &wl_output::WlOutput) -> bool {
        let Some(output) = self.list.iter().find(|output| output.object == *object) else {
            return false;
        };
        self.main.replace(output.name) != Some(output.name)
    }

    pub(crate) fn main(&self) -> Option<&Output> {
        self.find(self.main?)
    }

    pub(crate) fn name_of(&self, object: &wl_output::WlOutput) -> Option<u32> {
        self.list
            .iter()
            .find(|output| output.object == *object)
            .map(|output| output.name)
    }

    pub(crate) fn find(&self, name: u32) -> Option<&Output> {
        self.list.iter().find(|output| output.name == name)
    }

    pub(crate) fn size(&self) -> Option<(u32, u32)> {
        self.main()?.shown
    }

    pub(crate) fn listed(&self) -> Vec<OutputInfo> {
        self.list
            .iter()
            .filter_map(|output| {
                Some(OutputInfo {
                    id: output.name,
                    name: output.connector.clone(),
                    description: output.description.clone(),
                    origin: output.origin,
                    size: output.shown?,
                    main: Some(output.name) == self.main,
                    color_mode: output.color_mode,
                })
            })
            .collect()
    }
}

impl Dispatch<wl_output::WlOutput, u32> for State {
    fn event(
        state: &mut Self,
        _: &wl_output::WlOutput,
        event: wl_output::Event,
        &name: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let main = state.outputs.main == Some(name);
        let Some(output) = state
            .outputs
            .list
            .iter_mut()
            .find(|output| output.name == name)
        else {
            return;
        };
        match event {
            wl_output::Event::Geometry { x, y, .. } => {
                state.changes.outputs |= output.origin != (x, y);
                output.origin = (x, y);
            }
            wl_output::Event::Mode {
                flags: WEnum::Value(flags),
                width,
                height,
                ..
            } if flags.contains(wl_output::Mode::Current) => output.mode = (width, height),
            wl_output::Event::Scale { factor } => output.scale = factor,
            wl_output::Event::Name { name } => output.connector = name,
            wl_output::Event::Description { description } => output.description = description,
            wl_output::Event::Done => {
                let scale = output.scale.max(1);
                let size = Some((
                    (output.mode.0 / scale).max(0) as u32,
                    (output.mode.1 / scale).max(0) as u32,
                ));
                if output.shown != size {
                    output.shown = size;
                    state.changes.outputs = true;
                    state.changes.screen |= main;
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_surface::WlSurface, ()> for State {
    fn event(
        state: &mut Self,
        surface: &wl_surface::WlSurface,
        event: wl_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let wl_surface::Event::Enter { output } = event else {
            return;
        };
        if state.surface_ids.get(&surface.id()) == Some(&SurfaceId::MAIN)
            && state.outputs.entered(&output)
        {
            state.changes.outputs = true;
            state.changes.screen = true;
        }
    }
}
