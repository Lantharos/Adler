use std::time::{Duration, Instant};

use adler_script::{ListedProperty, ListedSource, ScriptKey};
use adler_wayland::{Asker, Keysym, Motion, ShortcutPhase, SwipePhase, syms};

use super::Running;
use super::listed::{outputs, relist};
use crate::{Error, Event};

impl Running {
    /// Tells the script about something that happened. `watched` says which feeds a wakeup can be
    /// about, and after them come the installed apps and the engine's own tasks.
    pub(super) fn handle(&mut self, event: Event, watched: &[usize]) -> Result<(), Error> {
        #[cfg(debug_assertions)]
        if let Some(draft) = &mut self.draft {
            draft.event(&event);
        }
        match event {
            Event::Toplevels => {
                relist(&self.app, &mut self.script, &mut self.launching)?;
                for lost in self.app.window_mut().take_lost() {
                    let token = self.app.window_mut().activation_token(Some(&lost.app_id));
                    self.script
                        .reopen(&lost.app_id, lost.windows.as_deref(), token.as_deref());
                }
            }
            Event::Screen => {
                if let Some(size) = self.app.window().screen_size() {
                    self.script.screen(size)?;
                }
            }
            Event::PortalParent => {
                let parent = self.app.window().portal_parent().unwrap_or_default();
                for feed in &mut self.feeds {
                    feed.portal_parent(parent);
                }
            }
            Event::Outputs => self.script.outputs(&outputs(self.app.window()))?,
            Event::Pointer(pointer) => self.script.pointer(pointer)?,
            Event::Inked(node, inked) => self.script.inked(node, &inked)?,
            Event::FileSelection(available) => self.script.emit(
                "adler.clipboard.files",
                if available { "true" } else { "false" },
            )?,
            Event::Pasted(Asker::Script(id), mime, data) => self.script.pasted(id, &mime, &data)?,
            Event::Pasted(Asker::Document(id), _, text) => self.script.pasted_text(id, &text),
            Event::TextDropped(node, text, at, own) => {
                self.script.text_dropped(node, &text, at, own)
            }
            Event::SelectText(node, places) => {
                if !self.script.select_read(node, places)
                    && let Some(edited) = &self.edited
                {
                    self.script.select_field(&edited.text, places)?;
                }
            }
            Event::ReplaceText(node, text) => {
                if !self.script.replace_read(node, &text) && self.edited.is_some() {
                    self.script.composed([0, 0], &text, "", None)?;
                }
            }
            Event::Composed(composed) => self.script.composed(
                [composed.before, composed.after],
                &composed.commit,
                &composed.preedit,
                composed.marked,
            )?,
            Event::Files(node, uris, position, internal) => {
                self.script.files(node, &uris, position, internal)?
            }
            Event::ParentPress(node, target) => self.script.parent_press(node, target)?,
            Event::Dismissed(node) => self.script.dispatch(node, "close", &[])?,
            Event::Focus(node) => self.script.dispatch(node, "focus", &[])?,
            Event::Blur(node) => self.script.dispatch(node, "blur", &[])?,
            Event::SheetColor(node, color) => {
                self.script
                    .dispatch(node, "color", &color.map(|channel| channel as f32))?
            }
            Event::Key(key) => {
                let root = self.app.keyboard_root(key.agent);
                self.script
                    .places(self.app.scene(), root, moves_focus(key.keysym));
                self.script.key(script_key(&key, true), root)?
            }
            Event::KeyReleased(key) => self
                .script
                .key(script_key(&key, false), self.app.keyboard_root(key.agent))?,
            Event::Scroll(delta) => self.script.scroll(delta)?,
            Event::Ready(index)
                if index == watched.len() + usize::from(self.script.app_watch().is_some()) =>
            {
                self.script.tasks().clear_wake()?
            }
            Event::Ready(index) if index == watched.len() => {
                self.script.read_app_changes(&mut self.changes)?;
                if !self.changes.is_empty() {
                    self.refresh
                        .get_or_insert_with(|| Instant::now() + Duration::from_millis(150));
                }
            }
            Event::Ready(index) => self.read_feed(watched[index])?,
            Event::Due => {
                if self
                    .refresh
                    .is_some_and(|deadline| deadline <= Instant::now())
                {
                    self.refresh = None;
                    let changes = std::mem::take(&mut self.changes);
                    if self.script.apps_changed(
                        &mut self.app.scene,
                        &mut self.app.pictures,
                        changes,
                    )? {
                        relist(&self.app, &mut self.script, &mut self.launching)?;
                    }
                }
                self.script.fire_due()?;
            }
            Event::Shortcut(event) => self.script.shortcut(
                event.id,
                phase_name(event.phase),
                event.output.as_deref(),
                event.serial,
            )?,
            Event::LockKeys(locks) => self.script.lock_keys(locks.caps_lock, locks.num_lock)?,
            Event::Displays(on) => {
                self.script.displays(on)?;
                if !on {
                    self.script.free_memory();
                }
            }
            Event::WindowFocus(focused) => self.script.window_focus(focused)?,
            Event::WindowShown(shown) => self.script.window_shown(shown)?,
            Event::Workspaces(count, active) => self.script.workspaces(count, active)?,
            Event::BoardNote(id, x, y) => self.script.emit(
                "board-note",
                &serde_json::json!({"id":id,"x":x,"y":y}).to_string(),
            )?,
            Event::WorkspacePointed(active, count) => {
                self.script.workspace_pointed(active, count)?
            }
            Event::Swipe(swipe) => {
                let (name, progress, velocity) = match swipe.phase {
                    SwipePhase::Begin => ("begin", 0.0, 0.0),
                    SwipePhase::Update(progress) => ("update", progress, 0.0),
                    SwipePhase::End { progress, velocity } => ("end", progress, velocity),
                    SwipePhase::Cancel => ("cancel", 0.0, 0.0),
                };
                self.script.swipe(swipe.id, name, progress, velocity)?
            }
            Event::Motion(motion) => self.script.motion(match motion {
                Motion::Full => "full",
                Motion::Reduced => "reduced",
                Motion::Off => "off",
            })?,
            Event::Idle(id, idled) => self.script.idle(id, idled)?,
            Event::Overlap(id, windows) => self.script.overlap(id, &windows)?,
            Event::InputMode => {
                let mode = self.app.window().input_mode();
                self.script
                    .input_mode(mode.touch, mode.tablet, mode.keyboard, mode.pen)?
            }
            Event::InputSources => {
                if let Some(listed) = self.app.window().input_sources() {
                    let sources: Vec<ListedSource> = listed
                        .sources
                        .iter()
                        .map(|source| ListedSource {
                            kind: &source.kind,
                            id: &source.id,
                            engine: source
                                .engine
                                .as_ref()
                                .map(|engine| [&*engine.name, &*engine.symbol, &*engine.language]),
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
                    self.script
                        .input_sources(&sources, listed.current, &properties)?;
                }
            }
            Event::Modifiers(modifiers) => self.script.modifiers([
                modifiers.shift,
                modifiers.ctrl,
                modifiers.alt,
                modifiers.logo,
            ])?,
        }
        Ok(())
    }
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
