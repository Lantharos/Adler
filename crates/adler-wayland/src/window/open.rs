use super::{Window, WindowOptions, main_surface};
use crate::Error;
use crate::idle::IdleWatches;
use crate::inhibit::ShortcutInhibit;
use crate::input::pointing::lock::PointerLock;
use crate::input::pointing::swipes::Swipes;
use crate::input::pointing::tablet::Tablets;
use crate::input::text::TextInput;
use crate::input::transfer::copy::Clipboard;
use crate::input::transfer::drop::Drops;
use crate::input::transfer::primary::Primary;
use crate::output::{NEWEST_OUTPUT, OLDEST_OUTPUT, Outputs};
use crate::overlap::OverlapWatches;
use crate::shortcuts::Shortcuts;
use crate::sources::InputSources;
use crate::state::{PaneState, SessionLock, State};
use crate::surface::glass::GlassRole;
use crate::surface::pane::{Globals, Pane, SurfaceId};
use crate::surface::present::Buffers;
use crate::surface::role::RoleObjects;
use crate::toplevels::{Toplevels, Workspaces};
use kestrel_protocols::display_power::client::kestrel_display_power_manager_v1::KestrelDisplayPowerManagerV1;
use kestrel_protocols::glass::client::kestrel_glass_manager_v1;
use kestrel_protocols::input_mode::client::kestrel_input_mode_manager_v1::KestrelInputModeManagerV1;
use kestrel_protocols::motion::client::kestrel_motion_v1::KestrelMotionV1;
use kestrel_protocols::toplevel_control::client::kestrel_toplevel_control_manager_v1::KestrelToplevelControlManagerV1;
use std::collections::HashMap;
use wayland_client::Connection;
use wayland_client::globals::registry_queue_init;
use wayland_client::protocol::{wl_compositor, wl_data_device_manager, wl_seat};
use wayland_protocols::ext::background_effect::v1::client::ext_background_effect_manager_v1;
use wayland_protocols::ext::foreign_toplevel_list::v1::client::ext_foreign_toplevel_list_v1::ExtForeignToplevelListV1;
use wayland_protocols::wp::cursor_shape::v1::client::wp_cursor_shape_manager_v1;
use wayland_protocols::wp::fractional_scale::v1::client::wp_fractional_scale_manager_v1;
use wayland_protocols::wp::linux_dmabuf::zv1::client::zwp_linux_dmabuf_v1;
use wayland_protocols::wp::linux_drm_syncobj::v1::client::wp_linux_drm_syncobj_manager_v1;
use wayland_protocols::wp::tablet::zv2::client::zwp_tablet_manager_v2::ZwpTabletManagerV2;
use wayland_protocols::wp::viewporter::client::wp_viewporter;

impl Window {
    pub fn open(options: WindowOptions) -> Result<Self, Error> {
        let connection = Connection::connect_to_env()
            .map_err(|problem| format!("no Wayland desktop to open a window on: {problem}"))?;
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
                .bind::<kestrel_glass_manager_v1::KestrelGlassManagerV1, _, _>(&qh, 2..=2, ())
                .ok(),
            window_manager: globals.bind(&qh, 4..=4, ()).ok(),
            window_previews: globals.bind(&qh, 4..=4, ()).ok(),
            wm_base: globals.bind(&qh, 3..=6, ()).ok(),
            seat: globals.bind::<wl_seat::WlSeat, _, _>(&qh, 1..=9, ())?,
        };

        let mut main = Pane::new(&shared, SurfaceId::MAIN, options.role.glass(), &qh);
        let feedback = shared.dmabuf.get_surface_feedback(&main.surface, &qh, ());
        let outputs = Outputs::new(globals.bind(&qh, 3..=3, ())?);
        let mut state = State::new(cursor_shapes, outputs);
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
        let size = (options.width, options.height);
        let taskbar = options.role.glass() == GlassRole::Taskbar;
        let role = RoleObjects::new(
            options.role,
            size,
            &main.surface,
            shared.wm_base.as_ref(),
            &globals,
            &qh,
        )?;

        let exporting = matches!(
            &role,
            RoleObjects::Toplevel { objects: Some(objects), .. } if objects.exported.is_some()
        );
        state.panes.insert(SurfaceId::MAIN, PaneState::new(size));
        if let Ok(provider) = globals
            .bind::<kestrel_protocols::semantics::client::adler_semantics_v1::AdlerSemanticsV1, _, _>(&qh, 1..=1, ())
        {
            provider.register(&main.surface);
        }
        state.surface_ids.insert(main.object(), SurfaceId::MAIN);
        if options.list_toplevels {
            let list: ExtForeignToplevelListV1 = globals.bind(&qh, 1..=1, ())?;
            let decorations = globals.bind(&qh, 2..=2, ()).ok();
            let sheets = globals.bind(&qh, 1..=1, ()).ok();
            let controls: Option<KestrelToplevelControlManagerV1> =
                globals.bind(&qh, 17..=17, ()).ok();
            state.toplevels = Some(Toplevels::new(list, controls, decorations, sheets));
            let version = if options.reopen_lost { 4 } else { 2 };
            state.launches = globals.bind(&qh, version..=version, ()).ok();
        }
        state.shortcuts = globals.bind(&qh, 3..=3, ()).ok().map(Shortcuts::new);
        state.has_motion = globals
            .bind::<KestrelMotionV1, _, _>(&qh, 1..=1, ())
            .is_ok();
        state.inhibit = globals.bind(&qh, 1..=1, ()).ok().map(ShortcutInhibit::new);
        state.lock = globals
            .bind(&qh, 1..=1, ())
            .ok()
            .zip(globals.bind(&qh, 1..=1, ()).ok())
            .map(|(constraints, movement)| PointerLock::new(constraints, movement));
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
        state.text = globals
            .bind(&qh, 1..=1, ())
            .ok()
            .map(|manager| TextInput::new(&manager, &shared.seat, &qh));
        state.drops = globals
            .bind::<wl_data_device_manager::WlDataDeviceManager, _, _>(&qh, 3..=3, ())
            .ok()
            .map(|manager| {
                let device = manager.get_data_device(&shared.seat, &qh, ());
                Drops::new(manager, device)
            });
        state.primary = globals
            .bind(&qh, 1..=1, ())
            .ok()
            .map(|manager| Primary::new(manager, &shared.seat, &qh));
        let mut placed = false;
        while !(state.panes[&SurfaceId::MAIN].configured
            || state.session_lock == SessionLock::Refused)
            || state.formats.is_none()
            || (exporting && state.portal_parent.is_none())
        {
            placed = placed || main_surface::place(&mut main, &role, &mut state, true, &qh);
            queue.blocking_dispatch(&mut state)?;
        }
        let formats = state.formats.take().expect("the loop waited for formats");
        feedback.destroy();
        let reveal = (role.lock().is_some() || role.layer_shell().is_some())
            .then(|| globals.bind(&qh, 3..=3, ()).ok())
            .flatten();
        let (activation, shm) = (
            globals.bind(&qh, 1..=1, ()).ok(),
            globals.bind(&qh, 1..=1, ()).ok(),
        );

        Ok(Self {
            connection,
            queue,
            state,
            globals: shared,
            available: globals,
            opening_size: size,
            buffers: Buffers::default(),
            panes: HashMap::from([(SurfaceId::MAIN, main)]),
            next_id: 1,
            main_device: formats.main_device,
            preferred_formats: formats.preferred,
            role,
            activation,
            reveal,
            shm,
        })
    }
}
