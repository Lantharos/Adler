mod color;
mod power;

use kestrel_protocols::color::client::kestrel_color_manager_v1::KestrelColorManagerV1;
use kestrel_protocols::color::client::kestrel_color_output_v1::KestrelColorOutputV1;
use wayland_client::protocol::{wl_output, wl_surface};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, delegate_noop};
use wayland_protocols::xdg::xdg_output::zv1::client::zxdg_output_manager_v1::ZxdgOutputManagerV1;
use wayland_protocols::xdg::xdg_output::zv1::client::zxdg_output_v1::{self, ZxdgOutputV1};

use crate::Changes;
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

#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct Area {
    origin: (i32, i32),
    size: (u32, u32),
}

pub(crate) struct Output {
    pub(crate) name: u32,
    pub(crate) object: wl_output::WlOutput,
    logical: ZxdgOutputV1,
    connector: String,
    description: String,
    pending: Area,
    area: Area,
    color: Option<KestrelColorOutputV1>,
    color_mode: &'static str,
}

impl Output {
    fn size(&self) -> Option<(u32, u32)> {
        (self.area.size.0 > 0).then_some(self.area.size)
    }
}

pub(crate) struct Outputs {
    list: Vec<Output>,
    main: Option<u32>,
    logical: ZxdgOutputManagerV1,
    colors: Option<KestrelColorManagerV1>,
}

impl Outputs {
    pub(crate) fn new(logical: ZxdgOutputManagerV1, colors: Option<KestrelColorManagerV1>) -> Self {
        Self {
            list: Vec::new(),
            main: None,
            logical,
            colors,
        }
    }

    pub(crate) fn add(&mut self, name: u32, object: wl_output::WlOutput, qh: &QueueHandle<State>) {
        self.main.get_or_insert(name);
        let color = self
            .colors
            .as_ref()
            .map(|colors| colors.get_output(&object, qh, name));
        self.list.push(Output {
            name,
            logical: self.logical.get_xdg_output(&object, qh, name),
            object,
            connector: String::new(),
            description: String::new(),
            pending: Area::default(),
            area: Area::default(),
            color,
            color_mode: color::DEFAULT,
        });
    }

    pub(crate) fn remove(&mut self, name: u32, changes: &mut Changes) {
        let Some(index) = self.list.iter().position(|output| output.name == name) else {
            return;
        };
        let output = self.list.remove(index);
        if let Some(color) = output.color {
            color.destroy();
        }
        output.logical.destroy();
        if output.object.version() >= 3 {
            output.object.release();
        }
        changes.outputs = true;
        if self.main == Some(name) {
            self.main = self.list.first().map(|output| output.name);
            changes.screen = true;
        }
    }

    fn output_mut(&mut self, name: u32) -> Option<&mut Output> {
        self.list.iter_mut().find(|output| output.name == name)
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
        self.main()?.size()
    }

    pub(crate) fn listed(&self) -> Vec<OutputInfo> {
        self.list
            .iter()
            .filter_map(|output| {
                Some(OutputInfo {
                    id: output.name,
                    name: output.connector.clone(),
                    description: output.description.clone(),
                    origin: output.area.origin,
                    size: output.size()?,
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
        let Some(output) = state.outputs.output_mut(name) else {
            return;
        };
        match event {
            wl_output::Event::Name { name } => output.connector = name,
            wl_output::Event::Description { description } => output.description = description,
            wl_output::Event::Done if output.area != output.pending => {
                state.changes.outputs = true;
                state.changes.screen |= main && output.area.size != output.pending.size;
                output.area = output.pending;
            }
            _ => {}
        }
    }
}

impl Dispatch<ZxdgOutputV1, u32> for State {
    fn event(
        state: &mut Self,
        _: &ZxdgOutputV1,
        event: zxdg_output_v1::Event,
        &name: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(output) = state.outputs.output_mut(name) else {
            return;
        };
        match event {
            zxdg_output_v1::Event::LogicalPosition { x, y } => output.pending.origin = (x, y),
            zxdg_output_v1::Event::LogicalSize { width, height } => {
                output.pending.size = (width.max(0) as u32, height.max(0) as u32);
            }
            _ => {}
        }
    }
}

delegate_noop!(State: ZxdgOutputManagerV1);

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
