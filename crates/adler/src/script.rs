use std::fs::File;
use std::io::Read;
use std::os::fd::AsFd;
use std::time::{Duration, Instant};

use adler_scene::taffy::prelude::*;
use adler_scene::{Fonts, Node, Scene, Visual};
use adler_script::{
    AppChanges, AppWatch, Cursor, Interface, ListedProperty, ListedSource, Request, ScreenOutput,
    Script, ScriptKey, Toplevel,
};
use adler_wayland::{
    CursorShape, DragIcon, Keysym, Motion, Peek, Placement, ShortcutOptions, ShortcutPhase,
    SurfaceId, SwipePhase, Wake, Window, syms,
};

use crate::feed::{Activation, Feed, Update};
use crate::{App, AppOptions, Error, Event};

const LAYOUT_ROUNDS: usize = 3;
const MAX_COPY_FILE_BYTES: u64 = 64 * 1024 * 1024;

pub fn run_script(
    options: AppOptions,
    interface: Interface,
    mut feeds: Vec<Box<dyn Feed>>,
) -> Result<(), Error> {
    let fonts = Fonts::find();
    let mut scene = Scene::new(
        Style {
            size: Size {
                width: percent(1.0),
                height: percent(1.0),
            },
            flex_direction: FlexDirection::Column,
            ..Default::default()
        },
        Visual::default(),
    );
    let mut watch = options
        .list_toplevels
        .then(|| AppWatch::new(None))
        .transpose()?;
    let mut changes = AppChanges::default();
    let mut refresh = None;
    let toplevel = matches!(
        options.role,
        crate::Role::Toplevel { .. } | crate::Role::Dialog { .. }
    );
    let (mut app, mut script) = App::start(options, fonts.clone(), || {
        let first: Vec<Update> = feeds.iter_mut().flat_map(|feed| feed.read()).collect();
        let topics: Vec<_> = first
            .iter()
            .map(|update| (update.topic, update.json.as_str()))
            .collect();
        let mut script = Script::new(interface, &topics, fonts)?;
        for frame in feeds.iter_mut().flat_map(|feed| feed.frames()) {
            script.frame(&mut scene, frame);
        }
        script.apply(&mut scene);
        Ok((scene, script))
    })?;
    if let Some(parent) = app.window().portal_parent() {
        for feed in &mut feeds {
            feed.portal_parent(parent);
        }
    }
    for feed in &mut feeds {
        activate(&mut app, feed.as_mut());
    }
    let mut last_launching: Option<Vec<String>> = None;
    let mut watched = Vec::with_capacity(feeds.len());
    loop {
        let mut wake = Wake {
            deadline: script.next_deadline(),
            fds: Default::default(),
        };
        watched.clear();
        for (index, feed) in feeds.iter().enumerate() {
            if let Some(fd) = feed.fd() {
                watched.push(index);
                wake.fds.push(fd);
            }
        }
        if let Some(watch) = &watch {
            wake.fds.push(watch.as_fd());
            wake.deadline = wake.deadline.into_iter().chain(refresh).min();
        }
        let tasks_index = wake.fds.len();
        wake.fds.push(script.tasks().as_fd());
        let events = match app.wait(wake)? {
            Some(events) => events,
            None if toplevel => {
                script.close_requested()?;
                if script.quitting() {
                    return app.finish();
                }
                Vec::new()
            }
            None => return Ok(()),
        };
        for event in events {
            match event {
                Event::Toplevels => {
                    relist(&app, &mut script, &mut last_launching)?;
                    for lost in app.window_mut().take_lost() {
                        let token = app.window_mut().activation_token(Some(&lost.app_id));
                        script.reopen(&lost.app_id, lost.windows.as_deref(), token.as_deref());
                    }
                }
                Event::Screen => {
                    if let Some(size) = app.window().screen_size() {
                        script.screen(size)?;
                    }
                }
                Event::Outputs => script.outputs(&outputs(app.window()))?,
                Event::Pointer(pointer) => script.pointer(pointer)?,
                Event::Inked(node, inked) => script.inked(node, &inked)?,
                Event::FileSelection(available) => script.emit(
                    "adler.clipboard.files",
                    if available { "true" } else { "false" },
                )?,
                Event::Pasted(id, mime, data) => script.pasted(id, &mime, &data)?,
                Event::Files(node, uris, position, internal) => {
                    script.files(node, &uris, position, internal)?
                }
                Event::ParentPress(node, target) => script.parent_press(node, target)?,
                Event::Dismissed(node) => script.dispatch(node, "close", &[])?,
                Event::Focus(node) => script.dispatch(node, "focus", &[])?,
                Event::Blur(node) => script.dispatch(node, "blur", &[])?,
                Event::SheetColor(node, color) => {
                    script.dispatch(node, "color", &color.map(|channel| channel as f32))?
                }
                Event::Key(key) => {
                    let root = app.keyboard_root(key.agent);
                    script.places(app.scene(), root, moves_focus(key.keysym));
                    script.key(script_key(&key, true), root)?
                }
                Event::KeyReleased(key) => {
                    script.key(script_key(&key, false), app.keyboard_root(key.agent))?
                }
                Event::Scroll(delta) => script.scroll(delta)?,
                Event::Ready(index) if index == tasks_index => script.tasks().clear_wake()?,
                Event::Ready(index) if index == watched.len() => {
                    if let Some(watch) = &mut watch {
                        watch.drain(&mut changes)?;
                        if !changes.is_empty() {
                            refresh
                                .get_or_insert_with(|| Instant::now() + Duration::from_millis(150));
                        }
                    }
                }
                Event::Ready(index) => emit(&mut script, &mut app, feeds[watched[index]].as_mut())?,
                Event::Due => {
                    if refresh.is_some_and(|deadline| deadline <= Instant::now()) {
                        refresh = None;
                        let changes = std::mem::take(&mut changes);
                        if script.apps_changed(&mut app.scene, &mut app.pictures, changes)? {
                            relist(&app, &mut script, &mut last_launching)?;
                        }
                    }
                    script.fire_due()?;
                }
                Event::Shortcut(event) => script.shortcut(
                    event.id,
                    phase_name(event.phase),
                    event.output.as_deref(),
                    event.serial,
                )?,
                Event::LockKeys(locks) => script.lock_keys(locks.caps_lock, locks.num_lock)?,
                Event::Displays(on) => {
                    script.displays(on)?;
                    if !on {
                        script.free_memory();
                    }
                }
                Event::Workspaces(count, active) => script.workspaces(count, active)?,
                Event::BoardNote(id, x, y) => script.emit(
                    "board-note",
                    &serde_json::json!({"id":id,"x":x,"y":y}).to_string(),
                )?,
                Event::WorkspacePointed(active, count) => {
                    script.workspace_pointed(active, count)?
                }
                Event::Swipe(swipe) => {
                    let (name, progress, velocity) = match swipe.phase {
                        SwipePhase::Begin => ("begin", 0.0, 0.0),
                        SwipePhase::Update(progress) => ("update", progress, 0.0),
                        SwipePhase::End { progress, velocity } => ("end", progress, velocity),
                        SwipePhase::Cancel => ("cancel", 0.0, 0.0),
                    };
                    script.swipe(swipe.id, name, progress, velocity)?
                }
                Event::Motion(motion) => script.motion(match motion {
                    Motion::Full => "full",
                    Motion::Reduced => "reduced",
                    Motion::Off => "off",
                })?,
                Event::Idle(id, idled) => script.idle(id, idled)?,
                Event::Overlap(id, windows) => script.overlap(id, &windows)?,
                Event::InputMode => {
                    let mode = app.window().input_mode();
                    script.input_mode(mode.touch, mode.tablet, mode.keyboard, mode.pen)?
                }
                Event::InputSources => {
                    if let Some(listed) = app.window().input_sources() {
                        let sources: Vec<ListedSource> = listed
                            .sources
                            .iter()
                            .map(|source| ListedSource {
                                kind: &source.kind,
                                id: &source.id,
                                engine: source.engine.as_ref().map(|engine| {
                                    [&*engine.name, &*engine.symbol, &*engine.language]
                                }),
                            })
                            .collect();
                        let properties: Vec<ListedProperty> = listed
                            .properties
                            .iter()
                            .map(|property| ListedProperty {
                                depth: property.depth,
                                kind: property.kind.name(),
                                key: &property.key,
                                label: &property.label,
                                symbol: &property.symbol,
                                checked: property.checked,
                                sensitive: property.sensitive,
                            })
                            .collect();
                        script.input_sources(&sources, listed.current, &properties)?;
                    }
                }
                Event::Modifiers(modifiers) => script.modifiers([
                    modifiers.shift,
                    modifiers.ctrl,
                    modifiers.alt,
                    modifiers.logo,
                ])?,
            }
        }
        let mut focusing = None;
        for request in script.take_requests() {
            match request {
                Request::BindShortcut {
                    id,
                    accelerator,
                    unmaskable,
                    lock_screen,
                    repeats,
                } => app.window_mut().bind_shortcut(
                    id,
                    &accelerator,
                    ShortcutOptions {
                        unmaskable,
                        lock_screen,
                        repeats,
                    },
                ),
                Request::ConsumeHeld(id, serial) => app.window_mut().consume_held(id, serial),
                Request::UnbindShortcut(id) => app.window_mut().unbind_shortcut(id),
                Request::WatchIdle { id, milliseconds } => {
                    app.window_mut().watch_idle(id, milliseconds)
                }
                Request::UnwatchIdle(id) => app.window_mut().unwatch_idle(id),
                Request::WatchOverlap { id, output, area } => {
                    app.window_mut().watch_overlap(id, output, area)
                }
                Request::UnwatchOverlap(id) => app.window_mut().unwatch_overlap(id),
                Request::Peek(mode) => app
                    .window_mut()
                    .peek(Peek::try_from(mode).unwrap_or(Peek::Off)),
                Request::RevealSession => app.window_mut().reveal_session(),
                Request::FocusLayer(id) => focusing = Some(id),
                Request::Cursor(cursor) => app.window_mut().set_cursor(match cursor {
                    Cursor::Default => CursorShape::Default,
                    Cursor::Text => CursorShape::Text,
                    Cursor::Crosshair => CursorShape::Crosshair,
                    Cursor::Hidden => CursorShape::Hidden,
                    Cursor::Move => CursorShape::Move,
                    Cursor::NorthResize => CursorShape::NorthResize,
                    Cursor::SouthResize => CursorShape::SouthResize,
                    Cursor::EastResize => CursorShape::EastResize,
                    Cursor::WestResize => CursorShape::WestResize,
                    Cursor::NorthEastResize => CursorShape::NorthEastResize,
                    Cursor::NorthWestResize => CursorShape::NorthWestResize,
                    Cursor::SouthEastResize => CursorShape::SouthEastResize,
                    Cursor::SouthWestResize => CursorShape::SouthWestResize,
                }),
                Request::MeasureToplevels => app.window_mut().measure_toplevels(),
                Request::ActivateInputSource(index) => {
                    app.window_mut().activate_input_source(index)
                }
                Request::ActivateInputProperty(key, checked) => {
                    app.window_mut().activate_input_property(&key, checked)
                }
                Request::Launch {
                    app_id,
                    action,
                    uris,
                } => {
                    let token = app.window_mut().activation_token(Some(&app_id));
                    script.launch(&app_id, action.as_deref(), &uris, token.as_deref());
                }
                Request::Open(uri) => {
                    let token = app.window_mut().activation_token(None);
                    adler_script::open(&uri, token.as_deref());
                }
                Request::Run(command) => {
                    let token = app.window_mut().activation_token(None);
                    adler_script::run(&command, token.as_deref());
                }
                Request::ForgetImage(source) => app.pictures.forget(&source),
                Request::CopyText(text) => app
                    .window_mut()
                    .copy("text/plain;charset=utf-8", text.into_bytes()),
                Request::CopyFiles(uris, cut) => app.window_mut().copy_files(&uris, cut),
                Request::Paste(id, files) => {
                    if !app.window_mut().paste(id, files) {
                        script.pasted(id, "", "")?;
                    }
                }
                Request::CopyFile(path, mime) => {
                    if let Some(bytes) = read_copy_file(&path) {
                        app.window_mut().copy(&mime, bytes);
                    }
                }
                Request::GiveFiles(uris, icon) => {
                    let agent = std::mem::take(&mut app.agent_giving);
                    let icon = icon
                        .and_then(|source| script.picture(&source))
                        .and_then(|source| app.pictures.load(&source, [DragIcon::PIXELS; 2]));
                    app.window_mut().give_files(
                        agent,
                        &uris,
                        icon.as_ref().map(|icon| DragIcon {
                            width: icon.width,
                            height: icon.height,
                            premultiplied_rgba: &icon.pixels,
                        }),
                    );
                }
                Request::Activate(id) => app.window_mut().activate_toplevel(id),
                Request::Minimize(id) => app.window_mut().minimize_toplevel(id),
                Request::SetMaximized(id, on) => app.window_mut().set_maximized(id, on),
                Request::SetAlwaysOnTop(id, on) => app.window_mut().set_always_on_top(id, on),
                Request::Close(id) => app.window_mut().close_toplevel(id),
                Request::Wait(id) => app.window_mut().wait_for_toplevel(id),
                Request::ForceQuit(id) => app.window_mut().force_quit_toplevel(id),
                Request::Arrange(id, mode, area) => {
                    app.window_mut().arrange_toplevel(id, mode, area)
                }
                Request::MoveToWorkspace(id, index) => {
                    app.window_mut().move_toplevel_to_workspace(id, index)
                }
                Request::SetSticky(id, on) => app.window_mut().set_sticky(id, on),
                Request::MoveToDisplay(id, direction) => {
                    app.window_mut().move_toplevel_to_display(id, direction)
                }
                Request::ActivateWorkspace(index) => app.window_mut().activate_workspace(index),
                Request::StepWorkspace(steps) => app.window_mut().step_workspace(steps),
                Request::SlideWorkspaces(position) => app.window_mut().slide_workspaces(position),
                Request::SettleWorkspaces(index, velocity) => {
                    app.window_mut().settle_workspaces(index, velocity)
                }
                Request::HoldSwipe {
                    id,
                    fingers,
                    vertical,
                } => app.window_mut().hold_swipe(id, fingers, vertical),
                Request::ReleaseSwipe(id) => app.window_mut().release_swipe(id),
                Request::Layer(size) => app.set_layer(size.map(|size| Placement {
                    size: (size.width, size.height),
                    exclusive_zone: size.exclusive_zone,
                    margin: size.margin,
                })),
                Request::RelistToplevels => relist(&app, &mut script, &mut last_launching)?,
                Request::MoveWindow => app.window_mut().move_window(),
                Request::MinimizeWindow => app.window_mut().minimize_window(),
                Request::ToggleMaximizeWindow => app.window_mut().toggle_maximize_window(),
                Request::Post(topic, json) => {
                    for feed in &mut feeds {
                        if feed.receive_with_activation(&topic, &json, &mut || {
                            app.window_mut().activation_token(None)
                        }) {
                            emit(&mut script, &mut app, feed.as_mut())?;
                        }
                    }
                }
            }
        }
        if script.quitting() {
            return app.finish();
        }
        script.apply(app.scene());
        app.present()?;
        report_layouts(&mut app, &mut script)?;
        if let Some(node) = focusing.and_then(|id| script.node(id)) {
            app.focus_root(node);
        }
        place(&mut app, &script);
        script.run_tasks();
    }
}

fn report_layouts(app: &mut App, script: &mut Script) -> Result<(), Error> {
    for _ in 0..LAYOUT_ROUNDS {
        let layouts = app.scene().take_layouts();
        let visibility = app.scene().take_visibility();
        if layouts.is_empty() && visibility.is_empty() {
            break;
        }
        for (node, visible) in visibility {
            script.visibility(node, visible)?;
        }
        for (node, size) in layouts {
            script.layout(node, size)?;
        }
        script.apply(app.scene());
        app.present()?;
    }
    Ok(())
}

fn script_key(key: &adler_wayland::Key, pressed: bool) -> ScriptKey<'_> {
    ScriptKey {
        name: key.keysym.name().unwrap_or_default(),
        text: key.text.as_deref(),
        shift: key.modifiers.shift,
        ctrl: key.modifiers.ctrl,
        alt: key.modifiers.alt,
        logo: key.modifiers.logo,
        pressed,
        repeat: key.repeat,
    }
}

fn moves_focus(key: Keysym) -> bool {
    matches!(
        key,
        syms::Tab
            | syms::ISO_Left_Tab
            | syms::Up
            | syms::Down
            | syms::Left
            | syms::Right
            | syms::Home
            | syms::End
    )
}

fn phase_name(phase: ShortcutPhase) -> &'static str {
    match phase {
        ShortcutPhase::Pressed => "pressed",
        ShortcutPhase::Released => "released",
        ShortcutPhase::Cancelled => "cancelled",
    }
}

fn read_copy_file(path: &str) -> Option<Vec<u8>> {
    let file = File::open(path).ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(MAX_COPY_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    (bytes.len() as u64 <= MAX_COPY_FILE_BYTES).then_some(bytes)
}

fn relist(
    app: &App,
    script: &mut Script,
    last_launching: &mut Option<Vec<String>>,
) -> Result<(), Error> {
    script.toplevels(&toplevels(app.window().toplevels()))?;
    let launching = app.window().launching();
    if last_launching.as_deref() != Some(launching.as_slice()) {
        script.launching(&launching)?;
        *last_launching = Some(launching);
    }
    Ok(())
}

fn activate(app: &mut App, feed: &mut dyn Feed) {
    match feed.take_activation() {
        Some(Activation::Request) => app.window_mut().activate(None),
        Some(Activation::Token(token)) => app.window_mut().activate(Some(token)),
        None => (),
    }
}

fn emit(script: &mut Script, app: &mut App, feed: &mut dyn Feed) -> Result<(), Error> {
    let updates = feed.read();
    activate(app, feed);
    let scene = app.scene();
    for frame in feed.frames() {
        script.frame(scene, frame);
    }
    for update in updates {
        script.emit(update.topic, &update.json)?;
    }
    Ok(())
}

fn toplevels<'a>(listed: impl Iterator<Item = &'a adler_wayland::Toplevel>) -> Vec<Toplevel<'a>> {
    listed
        .map(|toplevel| Toplevel {
            id: toplevel.id,
            identifier: &toplevel.identifier,
            title: &toplevel.title,
            app_id: &toplevel.app_id,
            activated: toplevel.state.activated,
            minimized: toplevel.state.minimized,
            decorated: toplevel.state.decorated,
            maximized: toplevel.state.maximized,
            always_on_top: toplevel.state.always_on_top,
            urgent: toplevel.state.urgent,
            x11: toplevel.state.x11,
            enlarged: toplevel.state.enlarged,
            output: toplevel.output,
            fullscreen: toplevel.state.fullscreen,
            game: toplevel.state.game,
            not_responding: toplevel.state.not_responding,
            sticky: toplevel.state.sticky,
            workspace: toplevel.workspace,
            displays: toplevel.displays,
            work_area: toplevel.work_area,
            tileable: toplevel.tileable,
            interaction: toplevel.interaction,
            icon_name: toplevel.icon.name.as_deref(),
            icon_pixels: toplevel
                .icon
                .images
                .iter()
                .max_by_key(|image| image.size)
                .map(|image| (image.size, &image.pixels)),
            place: toplevel.place.map(|place| (place.output, place.rect)),
            pid: toplevel.pid,
        })
        .collect()
}

fn place(app: &mut App, script: &Script) {
    let represented: Vec<(SurfaceId, Node, u32)> = script
        .represented()
        .filter_map(|(node, id)| {
            let root = app.scene().root_of(node);
            Some((app.surface_of(root)?, node, id))
        })
        .collect();
    app.placed
        .retain(|id, _| represented.iter().any(|&(_, _, shown)| shown == *id));
    for (surface, node, id) in represented {
        let Some([x, y, width, height]) = app.scene().rect(node) else {
            continue;
        };
        let rect = [
            x.round() as i32,
            y.round() as i32,
            width.round() as i32,
            height.round() as i32,
        ];
        if app.placed.insert(id, (surface, rect)) != Some((surface, rect)) {
            app.window().place_toplevel(id, surface, rect);
        }
    }
}

fn outputs(window: &Window) -> Vec<ScreenOutput> {
    window
        .outputs()
        .into_iter()
        .map(|output| ScreenOutput {
            id: output.id,
            name: output.name,
            description: output.description,
            size: output.size,
            origin: output.origin,
            main: output.main,
        })
        .collect()
}
