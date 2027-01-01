use std::fs::File;
use std::io::Read;
use std::os::fd::AsFd;
use std::time::{Duration, Instant};

use adler_scene::taffy::prelude::*;
use adler_scene::{Fonts, Scene, Visual};
use adler_script::{
    AppChanges, Cursor, Interface, ListedProperty, ListedSource, Request, Script, ScriptKey,
};
use adler_wayland::{
    CursorShape, DRAG_ICON_PIXELS, Keysym, Motion, Peek, Placement, PointerPicture,
    ShortcutOptions, ShortcutPhase, SwipePhase, Wake, syms,
};

use crate::feed::{Activation, Feed, Update};
use crate::{App, AppOptions, Error, Event};
use listed::{outputs, relist};
use placed::{place, place_text};

mod listed;
mod placed;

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
        for update in feeds.iter_mut().flat_map(|feed| feed.grids()) {
            scene.update_grid(update);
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
        for update in feed.screens() {
            app.change_screen(update);
        }
        activate(&mut app, feed.as_mut());
    }
    let mut last_launching: Option<Vec<String>> = None;
    let mut watched = Vec::with_capacity(feeds.len());
    let mut edited = None;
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
        if let Some(watch) = script.app_watch() {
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
        report_screens(&mut app, &mut script, &mut feeds)?;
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
                Event::Composed(composed) => script.composed(
                    [composed.before, composed.after],
                    &composed.commit,
                    &composed.preedit,
                    composed.marked,
                )?,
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
                    script.read_app_changes(&mut changes)?;
                    if !changes.is_empty() {
                        refresh.get_or_insert_with(|| Instant::now() + Duration::from_millis(150));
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
                Event::WindowFocus(focused) => script.window_focus(focused)?,
                Event::WindowShown(shown) => script.window_shown(shown)?,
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
                Request::InhibitShortcuts(on) => app.window_mut().inhibit_shortcuts(on),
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
                Request::RefreshHover => app.hover_stale = true,
                Request::Cursor(cursor) => app.window_mut().set_cursor(match cursor {
                    Cursor::Default => CursorShape::Default,
                    Cursor::Text => CursorShape::Text,
                    Cursor::Pointer => CursorShape::Pointer,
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
                        .and_then(|source| app.pictures.load(&source, [DRAG_ICON_PIXELS; 2]));
                    app.window_mut().give_files(
                        agent,
                        &uris,
                        icon.as_ref().map(|icon| PointerPicture {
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
                Request::EditText(next) => edited = next,
                Request::Layer(size) => app.set_layer(size.map(|size| Placement {
                    size: (size.width, size.height),
                    exclusive_zone: size.exclusive_zone,
                    margin: size.margin,
                })),
                Request::RelistToplevels => relist(&app, &mut script, &mut last_launching)?,
                Request::MoveWindow => {
                    app.scene().cancel_pointer_press();
                    app.window_mut().move_window();
                }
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
        if let Some(text) = app.scene().take_selected() {
            script.selected(&text)?;
            script.apply(app.scene());
        }
        present(&mut app, &mut script)?;
        report_screens(&mut app, &mut script, &mut feeds)?;
        if let Some(node) = focusing.and_then(|id| script.node(id)) {
            app.focus_root(node);
        }
        place(&mut app, &script);
        place_text(&mut app, &script, edited.as_ref());
        script.run_tasks();
    }
}

fn present(app: &mut App, script: &mut Script) -> Result<(), Error> {
    settle_layouts(app, script)?;
    app.present()?;
    for _ in 0..LAYOUT_ROUNDS {
        if !report_layouts(app, script)? {
            break;
        }
        settle_layouts(app, script)?;
        app.present()?;
    }
    Ok(())
}

fn settle_layouts(app: &mut App, script: &mut Script) -> Result<(), Error> {
    for _ in 0..LAYOUT_ROUNDS {
        if !app.lay_out() || !report_layouts(app, script)? {
            break;
        }
    }
    Ok(())
}

fn report_layouts(app: &mut App, script: &mut Script) -> Result<bool, Error> {
    let layouts = app.scene().take_layouts();
    let visibility = app.scene().take_visibility();
    let fits = app.scene().take_grid_fits();
    if layouts.is_empty() && visibility.is_empty() && fits.is_empty() {
        return Ok(false);
    }
    for (node, visible) in visibility {
        script.visibility(node, visible)?;
    }
    for (node, size) in layouts {
        script.layout(node, size)?;
    }
    for (node, fit) in fits {
        script.grid_fit(node, fit)?;
    }
    script.apply(app.scene());
    Ok(true)
}

fn report_screens(
    app: &mut App,
    script: &mut Script,
    feeds: &mut [Box<dyn Feed>],
) -> Result<(), Error> {
    for (screen, event) in app.take_screen_events() {
        for feed in feeds.iter_mut() {
            feed.on_screen(screen, event);
        }
    }
    for (node, held) in app.take_handed() {
        script.dispatch(node, "hold", &[f32::from(u8::from(held))])?;
    }
    Ok(())
}

fn script_key(key: &adler_wayland::Key, pressed: bool) -> ScriptKey<'_> {
    ScriptKey {
        name: key.keysym.name().unwrap_or_default(),
        text: key.text.as_deref(),
        code: key.code,
        base: key.base,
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
    for update in feed.grids() {
        scene.update_grid(update);
    }
    for update in feed.screens() {
        app.change_screen(update);
    }
    for update in updates {
        script.emit(update.topic, &update.json)?;
    }
    Ok(())
}
