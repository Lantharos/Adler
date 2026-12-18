use std::fs::File;
use std::os::unix::fs::FileExt;
use std::sync::Arc;

use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, WEnum, event_created_child};
use wayland_protocols::ext::foreign_toplevel_list::v1::client::{
    ext_foreign_toplevel_handle_v1::{self, ExtForeignToplevelHandleV1},
    ext_foreign_toplevel_list_v1::{self, ExtForeignToplevelListV1},
};

use kestrel_protocols::alert_shell::client::kestrel_alert_sheet_manager_v1::KestrelAlertSheetManagerV1;
use kestrel_protocols::decoration::client::kestrel_decoration_manager_v1::KestrelDecorationManagerV1;
use kestrel_protocols::toplevel_control::client::{
    kestrel_toplevel_control_manager_v1::KestrelToplevelControlManagerV1,
    kestrel_toplevel_control_v1::{self, KestrelToplevelControlV1},
};

use crate::state::State;

mod workspaces;

pub use kestrel_protocols::toplevel_control::client::kestrel_toplevel_control_manager_v1::Peek;
pub(crate) use workspaces::Workspaces;

const GEOMETRY_SINCE: u32 = 8;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Toplevel {
    pub id: u32,
    pub identifier: String,
    pub title: String,
    pub app_id: String,
    pub state: WindowState,
    pub icon: WindowIcon,
    pub output: Option<u32>,
    pub place: Option<Place>,
    pub pid: Option<u32>,
    pub workspace: Option<u32>,
    pub displays: u32,
    pub work_area: Option<[i32; 4]>,
    pub tileable: bool,
    pub interaction: Option<[i32; 7]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    pub output: u32,
    pub rect: [i32; 4],
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WindowIcon {
    pub name: Option<String>,
    pub images: Vec<IconImage>,
}

const MAX_ICON_SIZE: u32 = 1024;

#[derive(Clone, Debug, Eq)]
pub struct IconImage {
    pub size: u32,
    pub scale: i32,
    pub pixels: Arc<[u8]>,
}

impl PartialEq for IconImage {
    fn eq(&self, other: &Self) -> bool {
        self.size == other.size
            && self.scale == other.scale
            && (Arc::ptr_eq(&self.pixels, &other.pixels) || self.pixels == other.pixels)
    }
}

impl IconImage {
    fn read(file: File, size: u32, scale: i32) -> Option<Self> {
        if size == 0 || size > MAX_ICON_SIZE {
            return None;
        }
        let len = (size as usize).checked_mul(size as usize)?.checked_mul(4)?;
        let mut pixels = vec![0; len];
        file.read_exact_at(&mut pixels, 0).ok()?;
        for pixel in pixels.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
        Some(Self {
            size,
            scale,
            pixels: pixels.into(),
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WindowState {
    pub activated: bool,
    pub minimized: bool,
    pub decorated: bool,
    pub maximized: bool,
    pub always_on_top: bool,
    pub urgent: bool,
    pub x11: bool,
    pub enlarged: bool,
    pub fullscreen: bool,
    pub game: bool,
    pub not_responding: bool,
    pub sticky: bool,
}

impl From<kestrel_toplevel_control_v1::State> for WindowState {
    fn from(flags: kestrel_toplevel_control_v1::State) -> Self {
        use kestrel_toplevel_control_v1::State as Flag;
        Self {
            activated: flags.contains(Flag::Activated),
            minimized: flags.contains(Flag::Minimized),
            decorated: flags.contains(Flag::Decorated),
            maximized: flags.contains(Flag::Maximized),
            always_on_top: flags.contains(Flag::AlwaysOnTop),
            urgent: flags.contains(Flag::Urgent),
            x11: flags.contains(Flag::X11),
            enlarged: flags.contains(Flag::Enlarged),
            fullscreen: flags.contains(Flag::Fullscreen),
            game: flags.contains(Flag::Game),
            not_responding: flags.contains(Flag::NotResponding),
            sticky: flags.contains(Flag::Sticky),
        }
    }
}

pub(crate) struct Entry {
    handle: ExtForeignToplevelHandleV1,
    control: Option<KestrelToplevelControlV1>,
    icon_images: Vec<IconImage>,
    pending: Toplevel,
    pub(crate) shown: Option<Toplevel>,
}

pub(crate) struct Toplevels {
    _list: ExtForeignToplevelListV1,
    controls: Option<KestrelToplevelControlManagerV1>,
    pub(crate) decorations: Option<KestrelDecorationManagerV1>,
    pub(crate) sheets: Option<KestrelAlertSheetManagerV1>,
    pub(crate) entries: Vec<Entry>,
    next_id: u32,
}

impl Toplevels {
    pub(crate) fn new(
        list: ExtForeignToplevelListV1,
        controls: Option<KestrelToplevelControlManagerV1>,
        decorations: Option<KestrelDecorationManagerV1>,
        sheets: Option<KestrelAlertSheetManagerV1>,
    ) -> Self {
        Self {
            _list: list,
            controls,
            decorations,
            sheets,
            entries: Vec::new(),
            next_id: 1,
        }
    }

    pub(crate) fn list(&self) -> Vec<Toplevel> {
        self.entries
            .iter()
            .filter_map(|entry| entry.shown.clone())
            .collect()
    }

    pub(crate) fn handle(&self, id: u32) -> Option<&ExtForeignToplevelHandleV1> {
        self.entries
            .iter()
            .find(|entry| entry.pending.id == id)
            .map(|entry| &entry.handle)
    }

    pub(crate) fn control(&self, id: u32) -> Option<&KestrelToplevelControlV1> {
        self.entries
            .iter()
            .find(|entry| entry.pending.id == id)
            .and_then(|entry| entry.control.as_ref())
    }

    pub(crate) fn measure(&self) {
        for control in self
            .entries
            .iter()
            .filter_map(|entry| entry.control.as_ref())
        {
            if control.version() >= GEOMETRY_SINCE {
                control.get_geometry();
            }
        }
    }

    pub(crate) fn activate(&self, id: u32) {
        if let Some(control) = self.control(id) {
            control.activate();
        }
    }

    pub(crate) fn minimize(&self, id: u32) {
        if let Some(control) = self.control(id) {
            control.minimize();
        }
    }

    pub(crate) fn set_always_on_top(&self, id: u32, on: bool) {
        if let Some(control) = self.control(id) {
            control.set_always_on_top(u32::from(on));
        }
    }

    pub(crate) fn place(&self, id: u32, surface: &WlSurface, rect: [i32; 4]) {
        if let Some(control) = self.control(id) {
            control.set_rectangle(surface, rect[0], rect[1], rect[2], rect[3]);
        }
    }

    pub(crate) fn peek(&self, mode: Peek) {
        if let Some(controls) = self
            .controls
            .as_ref()
            .filter(|controls| controls.version() >= 5)
        {
            controls.peek(mode);
        }
    }

    pub(crate) fn wait(&self, id: u32) {
        if let Some(control) = self.control(id) {
            control.wait();
        }
    }

    pub(crate) fn force_quit(&self, id: u32) {
        if let Some(control) = self.control(id) {
            control.force_quit();
        }
    }

    pub(crate) fn close(&self, id: u32) {
        if let Some(control) = self.control(id) {
            control.close();
        }
    }

    fn entry(&mut self, handle: &ExtForeignToplevelHandleV1) -> Option<&mut Entry> {
        self.entries
            .iter_mut()
            .find(|entry| entry.handle == *handle)
    }
}

impl Dispatch<ExtForeignToplevelListV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &ExtForeignToplevelListV1,
        event: ext_foreign_toplevel_list_v1::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        let ext_foreign_toplevel_list_v1::Event::Toplevel { toplevel } = event else {
            return;
        };
        let Some(toplevels) = &mut state.toplevels else {
            return;
        };
        let id = toplevels.next_id;
        toplevels.next_id += 1;
        let control = toplevels
            .controls
            .as_ref()
            .map(|manager| manager.get_control(&toplevel, qh, toplevel.clone()));
        toplevels.entries.push(Entry {
            handle: toplevel,
            control,
            icon_images: Vec::new(),
            pending: Toplevel {
                id,
                ..Toplevel::default()
            },
            shown: None,
        });
    }

    event_created_child!(State, ExtForeignToplevelListV1, [
        ext_foreign_toplevel_list_v1::EVT_TOPLEVEL_OPCODE => (ExtForeignToplevelHandleV1, ()),
    ]);
}

impl Dispatch<ExtForeignToplevelHandleV1, ()> for State {
    fn event(
        state: &mut Self,
        handle: &ExtForeignToplevelHandleV1,
        event: ext_foreign_toplevel_handle_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(toplevels) = &mut state.toplevels else {
            return;
        };
        match event {
            ext_foreign_toplevel_handle_v1::Event::Title { title } => {
                if let Some(entry) = toplevels.entry(handle) {
                    entry.pending.title = title;
                }
            }
            ext_foreign_toplevel_handle_v1::Event::Identifier { identifier } => {
                if let Some(entry) = toplevels.entry(handle) {
                    entry.pending.identifier = identifier;
                }
            }
            ext_foreign_toplevel_handle_v1::Event::AppId { app_id } => {
                if let Some(entry) = toplevels.entry(handle) {
                    entry.pending.app_id = app_id;
                }
            }
            ext_foreign_toplevel_handle_v1::Event::Done => {
                if let Some(entry) = toplevels.entry(handle)
                    && entry.shown.as_ref() != Some(&entry.pending)
                {
                    entry.shown = Some(entry.pending.clone());
                    state.changes.toplevels = true;
                }
            }
            ext_foreign_toplevel_handle_v1::Event::Closed => {
                toplevels.entries.retain(|entry| {
                    let closed = entry.handle == *handle;
                    if closed {
                        if let Some(control) = &entry.control {
                            control.destroy();
                        }
                        entry.handle.destroy();
                    }
                    !closed
                });
                state.changes.toplevels = true;
            }
            _ => {}
        }
    }
}

impl Dispatch<KestrelToplevelControlV1, ExtForeignToplevelHandleV1> for State {
    fn event(
        state: &mut Self,
        _: &KestrelToplevelControlV1,
        event: kestrel_toplevel_control_v1::Event,
        handle: &ExtForeignToplevelHandleV1,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let kestrel_toplevel_control_v1::Event::Geometry {
            output,
            x,
            y,
            width,
            height,
        } = event
        {
            let place = output
                .and_then(|output| state.outputs.name_of(&output))
                .map(|output| Place {
                    output,
                    rect: [x, y, width, height],
                });
            if let Some(entry) = state
                .toplevels
                .as_mut()
                .and_then(|toplevels| toplevels.entry(handle))
            {
                entry.pending.place = place;
                if let Some(shown) = &mut entry.shown
                    && shown.place != place
                {
                    shown.place = place;
                    state.changes.toplevels = true;
                }
            }
            return;
        }
        let output = match &event {
            kestrel_toplevel_control_v1::Event::Output { output } => output
                .as_ref()
                .and_then(|output| state.outputs.name_of(output)),
            _ => None,
        };
        let Some(entry) = state
            .toplevels
            .as_mut()
            .and_then(|toplevels| toplevels.entry(handle))
        else {
            return;
        };
        match event {
            kestrel_toplevel_control_v1::Event::Output { .. } => entry.pending.output = output,
            kestrel_toplevel_control_v1::Event::Process { pid } => entry.pending.pid = Some(pid),
            kestrel_toplevel_control_v1::Event::WorkArea {
                x,
                y,
                width,
                height,
                tileable,
            } => {
                entry.pending.work_area = Some([x, y, width, height]);
                entry.pending.tileable = tileable != 0;
            }
            kestrel_toplevel_control_v1::Event::Interaction {
                edges,
                x,
                y,
                width,
                height,
                columns,
                rows,
            } => {
                entry.pending.interaction =
                    Some([x, y, width, height, edges as i32, columns, rows]);
            }
            kestrel_toplevel_control_v1::Event::Workspace { index } => {
                entry.pending.workspace = u32::try_from(index).ok()
            }
            kestrel_toplevel_control_v1::Event::Displays {
                directions: WEnum::Value(directions),
            } => entry.pending.displays = directions.bits(),
            kestrel_toplevel_control_v1::Event::State {
                state: WEnum::Value(flags),
            } => entry.pending.state = WindowState::from(flags),
            kestrel_toplevel_control_v1::Event::IconBuffer { fd, size, scale } => {
                entry
                    .icon_images
                    .extend(IconImage::read(File::from(fd), size, scale));
                return;
            }
            kestrel_toplevel_control_v1::Event::Icon { name } => {
                entry.pending.icon = WindowIcon {
                    name,
                    images: std::mem::take(&mut entry.icon_images),
                };
            }
            _ => return,
        }
        if let Some(shown) = &mut entry.shown
            && (
                shown.pid,
                shown.state,
                &shown.icon,
                shown.output,
                shown.workspace,
                shown.displays,
                shown.work_area,
                shown.tileable,
                shown.interaction,
            ) != (
                entry.pending.pid,
                entry.pending.state,
                &entry.pending.icon,
                entry.pending.output,
                entry.pending.workspace,
                entry.pending.displays,
                entry.pending.work_area,
                entry.pending.tileable,
                entry.pending.interaction,
            )
        {
            shown.pid = entry.pending.pid;
            shown.state = entry.pending.state;
            shown.icon = entry.pending.icon.clone();
            shown.output = entry.pending.output;
            shown.workspace = entry.pending.workspace;
            shown.displays = entry.pending.displays;
            shown.work_area = entry.pending.work_area;
            shown.tileable = entry.pending.tileable;
            shown.interaction = entry.pending.interaction;
            state.changes.toplevels = true;
        }
    }
}

wayland_client::delegate_noop!(State: KestrelToplevelControlManagerV1);
