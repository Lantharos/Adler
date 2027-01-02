use std::collections::HashMap;

use wayland_client::backend::ObjectId;
use wayland_client::globals::GlobalListContents;
use wayland_client::protocol::{wl_callback, wl_compositor, wl_registry};
use wayland_client::{Connection, Dispatch, QueueHandle, delegate_noop};
use wayland_protocols::wp::fractional_scale::v1::client::{
    wp_fractional_scale_manager_v1, wp_fractional_scale_v1,
};
use wayland_protocols::wp::viewporter::client::{wp_viewport, wp_viewporter};
use wayland_protocols::xdg::shell::client::xdg_wm_base;

use wayland_client::protocol::{wl_keyboard, wl_pointer};
use wayland_protocols::wp::cursor_shape::v1::client::{
    wp_cursor_shape_device_v1, wp_cursor_shape_manager_v1,
};

use crate::Changes;
use crate::activation::LostApp;
use crate::idle::IdleWatches;
use crate::inhibit::ShortcutInhibit;
use crate::input::keyboard::Keyboard;
use crate::input::pointing::lock::PointerLock;
use crate::input::pointing::swipes::Swipes;
use crate::input::pointing::tablet::Tablets;
use crate::input::pointing::touch::Touch;
use crate::input::seat::OwnCursor;
use crate::input::text::TextInput;
use crate::input::transfer::copy::Clipboard;
use crate::input::transfer::drop::Drops;
use crate::input::transfer::give::Given;
use crate::input::transfer::primary::Primary;
use crate::input::{CursorShape, InputEvent};
use crate::input_mode::InputMode;
use crate::motion::Motion;
use crate::output::{NEWEST_OUTPUT, OLDEST_OUTPUT, Outputs};
use crate::overlap::OverlapWatches;
use crate::shortcuts::Shortcuts;
use crate::sources::InputSources;
use crate::surface::dmabuf::{DmabufFormats, FeedbackBuilder};
use crate::surface::glass::GlassMaterial;
use crate::surface::pane::SurfaceId;
use crate::toplevels::{Toplevels, Workspaces};
use kestrel_protocols::activation::client::kestrel_activation_v1::KestrelActivationV1;

pub(crate) const SCALE_DENOMINATOR: u32 = 120;

pub(crate) struct PaneState {
    pub(crate) configured: bool,
    pub(crate) size: (u32, u32),
    pub(crate) popup_origin: [i32; 2],
    pub(crate) popup_margin: u32,
    pub(crate) parent_margin: u32,
    pub(crate) pending_size: (u32, u32),
    pub(crate) scale: u32,
    pub(crate) presented: bool,
    pub(crate) asked: Option<(u32, u32)>,
    pub(crate) unacked: Option<u32>,
}

impl PaneState {
    pub(crate) fn new(size: (u32, u32)) -> Self {
        Self {
            configured: false,
            size,
            pending_size: size,
            popup_origin: [0; 2],
            popup_margin: 0,
            parent_margin: 0,
            scale: SCALE_DENOMINATOR,
            presented: false,
            asked: None,
            unacked: None,
        }
    }

    pub(crate) fn answers(&self, size: (u32, u32)) -> bool {
        self.asked.is_none_or(|(width, height)| {
            (width == 0 || width == size.0) && (height == 0 || height == size.1)
        })
    }

    pub(crate) fn settle(&mut self, size: (u32, u32), changes: &mut Changes, id: SurfaceId) {
        self.size = size;
        self.asked = None;
        self.configured = true;
        changes.resize(id);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SessionLock {
    Pending,
    Locked,
    Refused,
}

pub(crate) struct State {
    pub(crate) agent: crate::input::agent::Devices,
    pub(crate) panes: HashMap<SurfaceId, PaneState>,
    pub(crate) surface_ids: HashMap<ObjectId, SurfaceId>,
    pub(crate) keyboard_surface: Option<SurfaceId>,
    pub(crate) pointer_surface: SurfaceId,
    pub(crate) maximized: bool,
    pub(crate) suspended: bool,
    pub(crate) mouse_surface: SurfaceId,
    pub(crate) last_serial: u32,
    pub(crate) changes: Changes,
    pub(crate) input: Vec<InputEvent>,
    pub(crate) keyboard: Keyboard,
    pub(crate) keyboard_proxy: Option<wl_keyboard::WlKeyboard>,
    pub(crate) pointer: Option<wl_pointer::WlPointer>,
    pub(crate) scroll: crate::input::pointing::scroll::ScrollAxes,
    pub(crate) touch: Touch,
    pub(crate) tablets: Option<Tablets>,
    pub(crate) text: Option<TextInput>,
    pub(crate) cursor_shapes: wp_cursor_shape_manager_v1::WpCursorShapeManagerV1,
    pub(crate) cursor_device: Option<wp_cursor_shape_device_v1::WpCursorShapeDeviceV1>,
    pub(crate) cursor: CursorShape,
    pub(crate) own_cursor: Option<OwnCursor>,
    pub(crate) lock: Option<PointerLock>,
    pub(crate) enter_serial: Option<u32>,
    pub(crate) feedback: FeedbackBuilder,
    pub(crate) formats: Option<DmabufFormats>,
    pub(crate) portal_parent: Option<String>,
    pub(crate) blurs: bool,
    pub(crate) glass_materials: HashMap<SurfaceId, GlassMaterial>,
    pub(crate) toplevels: Option<Toplevels>,
    pub(crate) workspaces: Option<Workspaces>,
    pub(crate) swipes: Option<Swipes>,
    pub(crate) motion: Motion,
    pub(crate) has_motion: bool,
    pub(crate) shortcuts: Option<Shortcuts>,
    pub(crate) inhibit: Option<ShortcutInhibit>,
    pub(crate) idle: Option<IdleWatches>,
    pub(crate) overlaps: Option<OverlapWatches>,
    pub(crate) input_mode: InputMode,
    pub(crate) input_sources: Option<InputSources>,
    pub(crate) token: Option<String>,
    pub(crate) outputs: Outputs,
    pub(crate) lock_output: Option<u32>,
    pub(crate) main_lost: bool,
    pub(crate) displays_on: bool,
    pub(crate) session_lock: SessionLock,
    pub(crate) drops: Option<Drops>,
    pub(crate) given: Option<Given>,
    pub(crate) primary: Option<Primary>,
    pub(crate) clipboard: Option<Clipboard>,
    pub(crate) launching: Vec<(String, String)>,
    pub(crate) launches: Option<KestrelActivationV1>,
    pub(crate) lost: Vec<LostApp>,
}

impl State {
    pub(crate) fn lock_drawn(&self) -> bool {
        self.session_lock == SessionLock::Locked && self.panes.values().all(|pane| pane.presented)
    }

    pub(crate) fn new(
        cursor_shapes: wp_cursor_shape_manager_v1::WpCursorShapeManagerV1,
        outputs: Outputs,
    ) -> Self {
        Self {
            panes: HashMap::new(),
            surface_ids: HashMap::new(),
            keyboard_surface: None,
            pointer_surface: SurfaceId::MAIN,
            mouse_surface: SurfaceId::MAIN,
            agent: Default::default(),
            maximized: false,
            suspended: false,
            last_serial: 0,
            changes: Changes::default(),
            input: Vec::new(),
            keyboard: Keyboard::default(),
            keyboard_proxy: None,
            pointer: None,
            scroll: Default::default(),
            touch: Touch::default(),
            tablets: None,
            text: None,
            cursor_shapes,
            cursor_device: None,
            cursor: CursorShape::Default,
            own_cursor: None,
            lock: None,
            enter_serial: None,
            feedback: FeedbackBuilder::default(),
            formats: None,
            portal_parent: None,
            blurs: false,
            glass_materials: HashMap::new(),
            toplevels: None,
            workspaces: None,
            swipes: None,
            motion: Motion::Full,
            has_motion: false,
            input_sources: None,
            shortcuts: None,
            inhibit: None,
            idle: None,
            overlaps: None,
            input_mode: InputMode::default(),
            token: None,
            outputs,
            lock_output: None,
            main_lost: false,
            displays_on: true,
            session_lock: SessionLock::Pending,
            drops: None,
            given: None,
            primary: None,
            clipboard: None,
            launching: Vec::new(),
            launches: None,
            lost: Vec::new(),
        }
    }

    pub(crate) fn lose(&mut self, id: SurfaceId) {
        self.main_lost |= id == SurfaceId::MAIN;
        self.changes.lost.push(id);
    }
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State {
    fn event(
        state: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        match event {
            wl_registry::Event::Global {
                name,
                interface,
                version,
            } if interface == "wl_output" && version >= OLDEST_OUTPUT => {
                let output = registry.bind(name, version.min(NEWEST_OUTPUT), qh, name);
                state.outputs.add(name, output, qh);
            }
            wl_registry::Event::GlobalRemove { name } => {
                state.outputs.remove(name, &mut state.changes);
                if state.lock_output == Some(name) {
                    state.lock_output = None;
                    state.lose(SurfaceId::MAIN);
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<xdg_wm_base::XdgWmBase, ()> for State {
    fn event(
        _: &mut Self,
        wm_base: &xdg_wm_base::XdgWmBase,
        event: xdg_wm_base::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_wm_base::Event::Ping { serial } = event {
            wm_base.pong(serial);
        }
    }
}

impl Dispatch<wp_fractional_scale_v1::WpFractionalScaleV1, SurfaceId> for State {
    fn event(
        state: &mut Self,
        _: &wp_fractional_scale_v1::WpFractionalScaleV1,
        event: wp_fractional_scale_v1::Event,
        id: &SurfaceId,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wp_fractional_scale_v1::Event::PreferredScale { scale } = event
            && let Some(pane) = state.panes.get_mut(id)
            && pane.scale != scale
        {
            pane.scale = scale;
            state.changes.resize(*id);
        }
    }
}

impl Dispatch<wl_callback::WlCallback, SurfaceId> for State {
    fn event(
        state: &mut Self,
        _: &wl_callback::WlCallback,
        event: wl_callback::Event,
        id: &SurfaceId,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_callback::Event::Done { .. } = event {
            state.changes.frames.push(*id);
        }
    }
}

delegate_noop!(State: wl_compositor::WlCompositor);
delegate_noop!(State: wp_viewporter::WpViewporter);
delegate_noop!(State: wp_viewport::WpViewport);
delegate_noop!(State: wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1);
