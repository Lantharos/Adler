use std::os::fd::OwnedFd;
use std::time::Instant;

use rustix::event::{PollFd, PollFlags, Timespec, poll};

use std::collections::HashMap;
use wayland_client::backend::WaylandError;
use wayland_client::globals::registry_queue_init;

use wayland_client::protocol::{wl_compositor, wl_data_device_manager, wl_seat, wl_shm};
use wayland_client::{Connection, EventQueue};
use wayland_protocols::ext::background_effect::v1::client::ext_background_effect_manager_v1;
use wayland_protocols::ext::foreign_toplevel_list::v1::client::ext_foreign_toplevel_list_v1::ExtForeignToplevelListV1;
use wayland_protocols::wp::cursor_shape::v1::client::wp_cursor_shape_manager_v1;
use wayland_protocols::wp::fractional_scale::v1::client::wp_fractional_scale_manager_v1;
use wayland_protocols::wp::linux_dmabuf::zv1::client::zwp_linux_dmabuf_v1;
use wayland_protocols::wp::linux_drm_syncobj::v1::client::wp_linux_drm_syncobj_manager_v1;
use wayland_protocols::wp::tablet::zv2::client::zwp_tablet_manager_v2::ZwpTabletManagerV2;
use wayland_protocols::wp::viewporter::client::wp_viewporter;
use wayland_protocols::xdg::activation::v1::client::xdg_activation_v1::XdgActivationV1;

use crate::Error;
use crate::input::CursorShape;
use crate::input::copy::Clipboard;
use crate::input::drop::Drops;
use crate::input::tablet::Tablets;
use crate::output::{NEWEST_OUTPUT, OLDEST_OUTPUT};
use crate::state::{PaneState, SCALE_DENOMINATOR, SessionLock, State};
use crate::surface::glass::{GlassArea, GlassDrop, GlassLens, GlassMaterial, GlassRole};
use crate::surface::pane::{Frame, Globals, Pane, SurfaceId};
use crate::surface::popup::{PopupObjects, PopupPosition, positioner};
use crate::surface::present::{Buffers, Dmabuf};
use crate::surface::previews::{PreviewArea, PreviewSources};
use kestrel_protocols::decoration::client::kestrel_decoration_v1::KestrelDecorationV1;
use kestrel_protocols::display_power::client::kestrel_display_power_manager_v1::KestrelDisplayPowerManagerV1;
use kestrel_protocols::glass::client::kestrel_glass_manager_v1;
use kestrel_protocols::input_mode::client::kestrel_input_mode_manager_v1::KestrelInputModeManagerV1;
use kestrel_protocols::lock::client::kestrel_lock_manager_v1::KestrelLockManagerV1;
use kestrel_protocols::toplevel_control::client::kestrel_toplevel_control_manager_v1::KestrelToplevelControlManagerV1;

use crate::idle::IdleWatches;
use crate::input::swipes::Swipes;
use crate::overlap::OverlapWatches;
use crate::shortcuts::{ShortcutOptions, Shortcuts};
use crate::sources::InputSources;
use crate::surface::layer::Cover;
use crate::surface::role::{Placement, Role, RoleObjects};
use crate::toplevels::{Toplevel, Toplevels, Workspaces};
use kestrel_protocols::motion::client::kestrel_motion_v1::KestrelMotionV1;

mod activation;
mod changes;
mod desktop;
mod give;
mod layers;
mod lock;
mod sheets;
mod workspaces;

pub use changes::{Changes, Wake};

pub struct WindowOptions {
    pub role: Role,
    pub width: u32,
    pub height: u32,
    pub list_toplevels: bool,
    pub reopen_lost: bool,
}

pub struct Window {
    connection: Connection,
    queue: EventQueue<State>,
    state: State,
    globals: Globals,
    buffers: Buffers,
    panes: HashMap<SurfaceId, Pane>,
    next_id: u32,
    main_device: u64,
    preferred_formats: Vec<(u32, u64)>,
    role: RoleObjects,
    activation: Option<XdgActivationV1>,
    reveal: Option<KestrelLockManagerV1>,
    shm: Option<wl_shm::WlShm>,
}

impl Window {
    pub fn open(options: WindowOptions) -> Result<Self, Error> {
        let connection = Connection::connect_to_env()?;
        let (globals, mut queue) = registry_queue_init::<State>(&connection)?;
        let qh = queue.handle();

        let cursor_shapes: wp_cursor_shape_manager_v1::WpCursorShapeManagerV1 =
            globals.bind(&qh, 1..=1, ())?;
        let shared = Globals {
            compositor: globals.bind::<wl_compositor::WlCompositor, _, _>(&qh, 5..=6, ())?,
            viewporter: globals.bind::<wp_viewporter::WpViewporter, _, _>(&qh, 1..=1, ())?,
            scales: globals
                .bind::<wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1, _, _>(
                    &qh,
                    1..=1,
                    (),
                )?,
            dmabuf: globals.bind::<zwp_linux_dmabuf_v1::ZwpLinuxDmabufV1, _, _>(&qh, 4..=5, ())?,
            syncobj: globals
                .bind::<wp_linux_drm_syncobj_manager_v1::WpLinuxDrmSyncobjManagerV1, _, _>(
                    &qh,
                    1..=1,
                    (),
                )?,
            effects: globals
                .bind::<ext_background_effect_manager_v1::ExtBackgroundEffectManagerV1, _, _>(
                    &qh,
                    1..=1,
                    (),
                )
                .ok(),
            kestrel_glass: globals
                .bind::<kestrel_glass_manager_v1::KestrelGlassManagerV1, _, _>(&qh, 1..=1, ())
                .ok(),
            window_manager: globals.bind(&qh, 3..=3, ()).ok(),
            window_previews: globals.bind(&qh, 1..=3, ()).ok(),
            wm_base: globals.bind(&qh, 3..=6, ()).ok(),
            seat: globals.bind::<wl_seat::WlSeat, _, _>(&qh, 1..=9, ())?,
        };

        let main = Pane::new(&shared, SurfaceId::MAIN, options.role.glass(), &qh);
        let feedback = shared.dmabuf.get_surface_feedback(&main.surface, &qh, ());
        let mut state = State::new(cursor_shapes);
        state.outputs.colors = globals.bind(&qh, 1..=1, ()).ok();
        let mut primary = true;
        for global in globals.contents().clone_list() {
            if global.interface == "wl_seat" {
                if !primary && global.version >= 2 {
                    let _: wl_seat::WlSeat = globals.registry().bind(
                        global.name,
                        global.version.min(9),
                        &qh,
                        crate::input::agent::Agent,
                    );
                }
                primary = false;
            }
            if global.interface == "wl_output" && global.version >= OLDEST_OUTPUT {
                let output = globals.registry().bind(
                    global.name,
                    global.version.min(NEWEST_OUTPUT),
                    &qh,
                    global.name,
                );
                state.outputs.add(global.name, output, &qh);
            }
        }
        let output = &state.outputs.main().ok_or("there is no output")?.object;
        let size = (options.width, options.height);
        let taskbar = options.role.glass() == GlassRole::Taskbar;
        let role = RoleObjects::new(
            options.role,
            size,
            &main.surface,
            output,
            shared.wm_base.as_ref(),
            &globals,
            &qh,
        )?;
        if role.lock().is_none() {
            main.surface.commit();
        }

        state.panes.insert(SurfaceId::MAIN, PaneState::new(size));
        if let Ok(provider) = globals
            .bind::<crate::semantics::adler_semantics_v1::AdlerSemanticsV1, _, _>(&qh, 1..=1, ())
        {
            provider.register(&main.surface);
        }
        state.surface_ids.insert(main.object(), SurfaceId::MAIN);
        if options.list_toplevels {
            let list: ExtForeignToplevelListV1 = globals.bind(&qh, 1..=1, ())?;
            let decorations = globals.bind(&qh, 1..=2, ()).ok();
            let sheets = globals.bind(&qh, 1..=1, ()).ok();
            let controls: Option<KestrelToplevelControlManagerV1> =
                globals.bind(&qh, 1..=10, ()).ok();
            state.toplevels = Some(Toplevels::new(list, controls, decorations, sheets));
            let version = if options.reopen_lost { 3 } else { 2 };
            state.launches = globals.bind(&qh, version..=version, ()).ok();
        }
        state.shortcuts = globals.bind(&qh, 3..=3, ()).ok().map(Shortcuts::new);
        let _: Option<KestrelMotionV1> = globals.bind(&qh, 1..=1, ()).ok();
        state.idle = globals.bind(&qh, 1..=2, ()).ok().map(IdleWatches::new);
        state.overlaps = globals.bind(&qh, 1..=1, ()).ok().map(OverlapWatches::new);
        if let Ok(modes) = globals.bind::<KestrelInputModeManagerV1, _, _>(&qh, 3..=3, ()) {
            modes.get_input_mode(&qh, ());
        }
        if role.shell() {
            state.input_sources = globals.bind(&qh, 1..=1, ()).ok().map(InputSources::new);
            if let Ok(power) = globals.bind::<KestrelDisplayPowerManagerV1, _, _>(&qh, 1..=1, ()) {
                power.get_power(&qh, ());
            }
            state.workspaces = globals.bind(&qh, 5..=5, ()).ok().map(Workspaces::new);
            if taskbar && let Some(workspaces) = &state.workspaces {
                workspaces.manager.manage_notes();
            }
            state.swipes = globals.bind(&qh, 1..=1, ()).ok().map(Swipes::new);
            state.clipboard = globals
                .bind(&qh, 1..=1, ())
                .ok()
                .map(|manager| Clipboard::new(manager, &shared.seat, &qh));
        }
        state.tablets = globals
            .bind::<ZwpTabletManagerV2, _, _>(&qh, 1..=1, ())
            .ok()
            .map(|manager| Tablets::new(&manager, &shared.seat, &qh));
        state.drops = globals
            .bind::<wl_data_device_manager::WlDataDeviceManager, _, _>(&qh, 3..=3, ())
            .ok()
            .map(|manager| {
                let device = manager.get_data_device(&shared.seat, &qh, ());
                Drops::new(manager, device)
            });
        while !(state.panes[&SurfaceId::MAIN].configured
            || state.session_lock == SessionLock::Refused)
            || state.formats.is_none()
        {
            queue.blocking_dispatch(&mut state)?;
        }
        let formats = state.formats.take().expect("the loop waited for formats");
        feedback.destroy();
        let reveal = (role.lock().is_some() || role.layer_shell().is_some())
            .then(|| globals.bind(&qh, 1..=3, ()).ok())
            .flatten();

        Ok(Self {
            connection,
            queue,
            state,
            globals: shared,
            buffers: Buffers::default(),
            panes: HashMap::from([(SurfaceId::MAIN, main)]),
            next_id: 1,
            main_device: formats.main_device,
            preferred_formats: formats.preferred,
            role,
            activation: globals.bind(&qh, 1..=1, ()).ok(),
            reveal,
            shm: globals.bind(&qh, 1..=1, ()).ok(),
        })
    }

    pub fn main_device(&self) -> u64 {
        self.main_device
    }

    pub fn preferred_formats(&self) -> &[(u32, u64)] {
        &self.preferred_formats
    }

    pub fn popup_origin(&self, id: SurfaceId) -> [i32; 2] {
        self.state.panes[&id].popup_origin
    }

    pub fn logical_size(&self, id: SurfaceId) -> (u32, u32) {
        self.state.panes[&id].size
    }

    pub fn scale(&self, id: SurfaceId) -> f32 {
        self.state.panes[&id].scale as f32 / SCALE_DENOMINATOR as f32
    }

    pub fn physical_size(&self, id: SurfaceId) -> (u32, u32) {
        self.physical_of(id, self.state.panes[&id].size)
    }

    pub fn physical_of(&self, id: SurfaceId, (width, height): (u32, u32)) -> (u32, u32) {
        let scale = self.state.panes[&id].scale;
        let scaled =
            |length: u32| ((length * scale + SCALE_DENOMINATOR / 2) / SCALE_DENOMINATOR).max(1);
        (scaled(width), scaled(height))
    }

    pub fn open_popup(
        &mut self,
        parent: SurfaceId,
        position: PopupPosition,
        grab: bool,
        parent_press: bool,
    ) -> Result<SurfaceId, Error> {
        let wm_base = self
            .globals
            .wm_base
            .as_ref()
            .ok_or("the compositor has no xdg-shell")?;
        let qh = self.queue.handle();
        let id = SurfaceId(self.next_id);
        self.next_id += 1;
        let mut pane = Pane::new(&self.globals, id, GlassRole::Transient, &qh);
        let xdg_surface = wm_base.get_xdg_surface(&pane.surface, &qh, id);
        let mut state = PaneState::new(position.size);
        state.popup_margin = position.margin;
        state.parent_margin = self
            .state
            .panes
            .get(&parent)
            .map_or(0, |parent| parent.popup_margin);
        let placed = positioner(wm_base, position.relative_to(state.parent_margin), &qh);
        let parent_surface = match parent {
            SurfaceId::MAIN => self.role.xdg_surface(),
            other => self.panes[&other]
                .popup
                .as_ref()
                .map(|popup| &popup.xdg_surface),
        };
        let popup = xdg_surface.get_popup(parent_surface, &placed, &qh, id);
        placed.destroy();
        match self.decoration(parent) {
            Some((decoration, _)) => decoration.get_popup(&popup),
            None if parent == SurfaceId::MAIN => self.role.hold(&popup),
            None => {
                let pane = &self.panes[&parent];
                let layer = pane.layer.as_ref().map(|layer| &layer.surface);
                if let Some(layer) = layer.or_else(|| pane.cover.as_ref()?.layer()) {
                    layer.get_popup(&popup);
                }
            }
        }
        if grab {
            popup.grab(&self.globals.seat, self.state.last_serial);
            if parent_press && let Some(manager) = &self.globals.window_manager {
                manager.handle_parent_press(&popup);
            }
        }
        pane.surface.commit();
        pane.popup = Some(PopupObjects::new(xdg_surface, popup));
        self.state.panes.insert(id, state);
        self.state.surface_ids.insert(pane.object(), id);
        self.panes.insert(id, pane);
        Ok(id)
    }

    pub fn open_decoration(&mut self, toplevel: u32) -> Option<SurfaceId> {
        let qh = self.queue.handle();
        let toplevels = self.state.toplevels.as_ref()?;
        let manager = toplevels.decorations.as_ref()?;
        let handle = toplevels.handle(toplevel)?;
        let id = SurfaceId(self.next_id);
        self.next_id += 1;
        let mut pane = Pane::new(&self.globals, id, GlassRole::Window, &qh);
        pane.decoration = Some((
            manager.get_decoration(&pane.surface, handle, &qh, id),
            toplevel,
        ));
        self.state.panes.insert(id, PaneState::new((0, 0)));
        self.state.surface_ids.insert(pane.object(), id);
        self.panes.insert(id, pane);
        Some(id)
    }

    pub fn move_by_decoration(&self, id: SurfaceId) {
        if let Some((decoration, _)) = self.decoration(id) {
            decoration._move(&self.globals.seat, self.state.last_serial);
        }
    }

    pub fn toggle_maximized_by_decoration(&self, id: SurfaceId) {
        if let Some((decoration, _)) = self.decoration(id) {
            decoration.toggle_maximized();
        }
    }

    pub fn toggle_maximized(&self, toplevel: u32) {
        if let Some((decoration, _)) = self
            .panes
            .values()
            .filter_map(|pane| pane.decoration.as_ref())
            .find(|(_, decorated)| *decorated == toplevel)
        {
            decoration.toggle_maximized();
        }
    }

    fn decoration(&self, id: SurfaceId) -> Option<&(KestrelDecorationV1, u32)> {
        self.panes.get(&id)?.decoration.as_ref()
    }

    pub fn set_popup_input(&self, id: SurfaceId, [x, y, width, height]: [i32; 4]) {
        let region = self
            .globals
            .compositor
            .create_region(&self.queue.handle(), ());
        if width > 0 && height > 0 {
            region.add(x, y, width, height);
        }
        self.panes[&id].surface.set_input_region(Some(&region));
        region.destroy();
    }

    pub fn move_popup(&mut self, id: SurfaceId, position: PopupPosition) {
        let qh = self.queue.handle();
        if let (Some(wm_base), Some(popup)) = (
            &self.globals.wm_base,
            self.panes.get_mut(&id).and_then(|pane| pane.popup.as_mut()),
        ) {
            popup.reposition(
                wm_base,
                position.relative_to(self.state.panes[&id].parent_margin),
                &qh,
            );
        }
    }

    pub fn close_surface(&mut self, id: SurfaceId) {
        if let Some(pane) = self.panes.remove(&id) {
            self.state.surface_ids.remove(&pane.object());
            self.state.panes.remove(&id);
            self.state.glass_materials.remove(&id);
            if self.state.pointer_surface == id {
                self.state.pointer_surface = SurfaceId::MAIN;
            }
            if self.state.keyboard_surface == Some(id) {
                self.state.keyboard_surface = None;
            }
            pane.destroy();
        }
    }

    pub fn wait(&mut self, wake: Wake<'_>) -> Result<Changes, Error> {
        self.queue.dispatch_pending(&mut self.state)?;
        let mut ready = Vec::new();
        let mut due = false;
        while self.state.changes.is_empty()
            && self.state.input.is_empty()
            && ready.is_empty()
            && !due
        {
            let mut want_write = false;
            match self.connection.flush() {
                Ok(()) => {}
                Err(WaylandError::Io(error)) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    want_write = true;
                }
                Err(error) => return Err(error.into()),
            }
            if let Some(guard) = self.queue.prepare_read() {
                let wake_at = [
                    self.state.keyboard.next_repeat(),
                    self.state.agent.keyboard.next_repeat(),
                    wake.deadline,
                ]
                .into_iter()
                .flatten()
                .min();
                let timeout = wake_at.map(|at| {
                    let left = at.saturating_duration_since(Instant::now());
                    Timespec {
                        tv_sec: left.as_secs() as i64,
                        tv_nsec: i64::from(left.subsec_nanos()),
                    }
                });
                let connection = guard.connection_fd();
                let dropped = self.state.drops.as_ref().and_then(Drops::pipe);
                let other = self.state.agent.drops.as_ref().and_then(Drops::pipe);
                let conn_flags = if want_write {
                    PollFlags::IN | PollFlags::OUT
                } else {
                    PollFlags::IN
                };
                let mut fds: Vec<PollFd> =
                    Vec::with_capacity(2 + usize::from(dropped.is_some()) + wake.fds.len());
                fds.push(PollFd::new(&connection, conn_flags));
                if let Some(dropped) = &dropped {
                    fds.push(PollFd::new(dropped, PollFlags::IN));
                }
                if let Some(fd) = &other {
                    fds.push(PollFd::new(fd, PollFlags::IN));
                }
                for fd in &wake.fds {
                    fds.push(PollFd::new(fd, PollFlags::IN));
                }
                match poll(&mut fds, timeout.as_ref()) {
                    Ok(_) => {}
                    Err(rustix::io::Errno::INTR) => continue,
                    Err(error) => return Err(error.into()),
                }
                let first_wake = 1 + usize::from(dropped.is_some()) + usize::from(other.is_some());
                let other_receiving = other.is_some() && !fds[first_wake - 1].revents().is_empty();
                let receiving = dropped.is_some() && !fds[1].revents().is_empty();
                ready.extend(
                    fds[first_wake..]
                        .iter()
                        .enumerate()
                        .filter(|(_, fd)| !fd.revents().is_empty())
                        .map(|(index, _)| index),
                );
                if fds[0].revents().contains(PollFlags::IN)
                    || fds[0].revents().contains(PollFlags::HUP)
                    || fds[0].revents().contains(PollFlags::ERR)
                {
                    match guard.read() {
                        Ok(_) => {}
                        Err(WaylandError::Io(error))
                            if error.kind() == std::io::ErrorKind::WouldBlock => {}
                        Err(error) => return Err(error.into()),
                    }
                }
                if other_receiving && let Some(drops) = self.state.agent.drops.as_mut() {
                    drops.read(&mut self.state.changes.agent_input);
                }
                if receiving && let Some(drops) = self.state.drops.as_mut() {
                    drops.read(&mut self.state.input);
                }
            }
            self.queue.dispatch_pending(&mut self.state)?;
            let now = Instant::now();
            self.state.keyboard.fire_repeats(now, &mut self.state.input);
            self.state
                .agent
                .keyboard
                .fire_repeats(now, &mut self.state.changes.agent_input);
            due = wake.deadline.is_some_and(|deadline| deadline <= now);
        }
        let mut changes = std::mem::take(&mut self.state.changes);
        changes.input = std::mem::take(&mut self.state.input);
        changes.ready = ready;
        changes.due = due;
        Ok(changes)
    }

    pub fn accept_drop(&mut self, accept: bool, agent: bool) {
        let drops = if agent {
            &mut self.state.agent.drops
        } else {
            &mut self.state.drops
        };
        if let Some(drops) = drops.as_mut() {
            drops.accept(accept);
        }
    }

    pub fn set_cursor(&mut self, cursor: CursorShape) {
        if self.state.cursor != cursor {
            self.state.cursor = cursor;
            self.state.apply_cursor();
        }
    }

    pub fn toplevels(&self) -> Vec<Toplevel> {
        self.state
            .toplevels
            .as_ref()
            .map(Toplevels::list)
            .unwrap_or_default()
    }

    pub fn measure_toplevels(&self) {
        if let Some(toplevels) = &self.state.toplevels {
            toplevels.measure();
        }
    }

    pub fn activate_toplevel(&self, id: u32) {
        if let Some(toplevels) = &self.state.toplevels {
            toplevels.activate(id);
        }
    }

    pub fn minimize_toplevel(&self, id: u32) {
        if let Some(toplevels) = &self.state.toplevels {
            toplevels.minimize(id);
        }
    }

    pub fn set_always_on_top(&self, id: u32, on: bool) {
        if let Some(toplevels) = &self.state.toplevels {
            toplevels.set_always_on_top(id, on);
        }
    }

    pub fn wait_for_toplevel(&self, id: u32) {
        if let Some(toplevels) = &self.state.toplevels {
            toplevels.wait(id);
        }
    }

    pub fn force_quit_toplevel(&self, id: u32) {
        if let Some(toplevels) = &self.state.toplevels {
            toplevels.force_quit(id);
        }
    }

    pub fn close_toplevel(&self, id: u32) {
        if let Some(toplevels) = &self.state.toplevels {
            toplevels.close(id);
        }
    }

    pub fn place_toplevel(&self, id: u32, surface: SurfaceId, rect: [i32; 4]) {
        if let (Some(toplevels), Some(pane)) = (&self.state.toplevels, self.panes.get(&surface)) {
            toplevels.place(id, &pane.surface, rect);
        }
    }

    pub fn bind_shortcut(&mut self, id: u32, accelerator: &str, options: ShortcutOptions) {
        let qh = self.queue.handle();
        if let Some(shortcuts) = &mut self.state.shortcuts {
            shortcuts.bind(id, accelerator, options, &qh);
        }
    }

    pub fn watch_idle(&mut self, id: u32, milliseconds: u32) {
        let qh = self.queue.handle();
        if let Some(idle) = &mut self.state.idle {
            idle.watch(id, milliseconds, &self.globals.seat, &qh);
        }
    }

    pub fn unwatch_idle(&mut self, id: u32) {
        if let Some(idle) = &mut self.state.idle {
            idle.unwatch(id);
        }
    }

    pub fn consume_held(&self, id: u32, serial: u32) {
        if let Some(shortcuts) = &self.state.shortcuts {
            shortcuts.consume_held(id, serial);
        }
    }

    pub fn unbind_shortcut(&mut self, id: u32) {
        if let Some(shortcuts) = &mut self.state.shortcuts {
            shortcuts.unbind(id);
        }
    }

    pub fn displays_on(&self) -> bool {
        self.state.displays_on
    }

    pub fn agent_keyboard_surface(&self) -> Option<SurfaceId> {
        self.state.agent.focus
    }
    pub fn keyboard_surface(&self) -> Option<SurfaceId> {
        self.state.keyboard_surface
    }

    pub fn screen_size(&self) -> Option<(u32, u32)> {
        self.state.outputs.size()
    }

    pub fn glass_material(&self, id: SurfaceId) -> GlassMaterial {
        self.state
            .glass_materials
            .get(&id)
            .copied()
            .unwrap_or_default()
    }

    pub fn set_glass(
        &mut self,
        id: SurfaceId,
        areas: &[GlassArea],
        lenses: &[GlassLens],
        drop: Option<GlassDrop>,
    ) -> bool {
        let qh = self.queue.handle();
        self.panes
            .get_mut(&id)
            .expect("the surface is open")
            .set_glass(areas, lenses, drop, &self.globals, &qh)
    }

    pub fn set_previews(&mut self, id: SurfaceId, areas: &[PreviewArea]) {
        let (Some(manager), Some(toplevels)) =
            (&self.globals.window_previews, &self.state.toplevels)
        else {
            return;
        };
        let qh = self.queue.handle();
        let pane = self.panes.get_mut(&id).expect("the surface is open");
        let surface = pane.surface.clone();
        let sources = PreviewSources {
            manager,
            toplevels,
            surface: &surface,
        };
        pane.previews.set(areas, sources, &qh);
    }

    pub fn add_buffer(&mut self, buffer: u32, image: Dmabuf, timeline: OwnedFd) {
        self.buffers
            .add(buffer, image, &self.globals, timeline, &self.queue.handle());
    }

    pub fn remove_buffer(&mut self, buffer: u32) {
        self.buffers.remove(buffer);
    }

    pub fn request_frame(&mut self, id: SurfaceId) {
        self.panes[&id].request_frame(id, &self.queue.handle());
    }

    pub fn present(&mut self, id: SurfaceId, frame: Frame, damage: &[[i32; 4]]) {
        let size = self.state.panes[&id].size;
        self.panes[&id].present(id, size, frame, &self.buffers, damage, &self.queue.handle());
    }

    pub fn show_layer(&mut self, placement: Placement) {
        self.role.resize_layer(placement);
        for pane in self.panes.values() {
            if let Some(Cover::Layer(cover)) = &pane.cover {
                self.role.place_cover(cover);
            }
        }
        for (&id, pane) in &self.panes {
            if id == SurfaceId::MAIN || matches!(pane.cover, Some(Cover::Layer(_))) {
                pane.commit();
            }
        }
    }

    pub fn hide_layer(&mut self) {
        for (id, pane) in &self.panes {
            if *id != SurfaceId::MAIN && !matches!(pane.cover, Some(Cover::Layer(_))) {
                continue;
            }
            pane.surface.attach(None, 0, 0);
            pane.commit();
            if let Some(shown) = self.state.panes.get_mut(id) {
                shown.size = (0, 0);
            }
        }
    }

    pub fn commit(&mut self, id: SurfaceId) {
        self.panes[&id].commit();
    }
}
