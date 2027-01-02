use std::fs::File;
use std::io::Read;
use std::sync::Arc;

use adler_script::{Call, Cursor, Delivery, Request};
use adler_wayland::{
    Asker, CursorShape, DRAG_ICON_PIXELS, Peek, Placement, PointerPicture, ShortcutOptions,
};

use super::Running;
use super::listed::relist;
use crate::Error;

const MAX_COPY_FILE_BYTES: u64 = 64 * 1024 * 1024;

impl Running {
    /// Does what the script asked for.
    pub(super) fn carry_out(&mut self, request: Request) -> Result<(), Error> {
        match request {
            Request::BindShortcut {
                id,
                accelerator,
                unmaskable,
                lock_screen,
                repeats,
            } => self.app.window_mut().bind_shortcut(
                id,
                &accelerator,
                ShortcutOptions {
                    unmaskable,
                    lock_screen,
                    repeats,
                },
            ),
            Request::ConsumeHeld(id, serial) => self.app.window_mut().consume_held(id, serial),
            Request::UnbindShortcut(id) => self.app.window_mut().unbind_shortcut(id),
            Request::InhibitShortcuts(on) => self.app.window_mut().inhibit_shortcuts(on),
            Request::WatchIdle { id, milliseconds } => {
                self.app.window_mut().watch_idle(id, milliseconds)
            }
            Request::UnwatchIdle(id) => self.app.window_mut().unwatch_idle(id),
            Request::WatchOverlap { id, output, area } => {
                self.app.window_mut().watch_overlap(id, output, area)
            }
            Request::UnwatchOverlap(id) => self.app.window_mut().unwatch_overlap(id),
            Request::Peek(mode) => self
                .app
                .window_mut()
                .peek(Peek::try_from(mode).unwrap_or(Peek::Off)),
            Request::RevealSession => self.app.window_mut().reveal_session(),
            Request::FocusLayer(id) => self.focusing = Some(id),
            Request::RefreshHover => self.app.hover_stale = true,
            Request::Cursor(cursor) => self.app.window_mut().set_cursor(match cursor {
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
            Request::MeasureToplevels => self.app.window_mut().measure_toplevels(),
            Request::ActivateInputSource(index) => {
                self.app.window_mut().activate_input_source(index)
            }
            Request::ActivateInputProperty(key, checked) => {
                self.app.window_mut().activate_input_property(&key, checked)
            }
            Request::Launch {
                app_id,
                action,
                uris,
            } => {
                let token = self.app.window_mut().activation_token(Some(&app_id));
                self.script
                    .launch(&app_id, action.as_deref(), &uris, token.as_deref());
            }
            Request::Open(uri) => {
                let token = self.app.window_mut().activation_token(None);
                adler_script::open(&uri, token.as_deref());
            }
            Request::Run(command) => {
                let token = self.app.window_mut().activation_token(None);
                adler_script::run(&command, token.as_deref());
            }
            Request::ForgetImage(source) => self.app.pictures.forget(&source),
            Request::CopyText(text) => self
                .app
                .window_mut()
                .copy("text/plain;charset=utf-8", text.into_bytes()),
            Request::CopyFiles(uris, cut) => self.app.window_mut().copy_files(&uris, cut),
            Request::Paste(id, files) => {
                if !self.app.window_mut().paste(Asker::Script(id), files) {
                    self.script.pasted(id, "", "")?;
                }
            }
            Request::PasteText(document) => {
                self.app
                    .window_mut()
                    .paste(Asker::Document(document), false);
            }
            Request::PasteSelected(document) => {
                self.app
                    .window_mut()
                    .paste_selected(Asker::Document(document));
            }
            Request::OfferSelected(selection) => self
                .app
                .window_mut()
                .offer_selected(Arc::new(move || selection.text())),
            Request::GiveText(selection) => {
                let agent = std::mem::take(&mut self.app.agent_giving);
                self.app.scene().cancel_grab();
                self.app
                    .window_mut()
                    .give_text(agent, Arc::new(move || selection.text()));
            }
            Request::CopyFile(path, mime) => {
                if let Some(bytes) = read_copy_file(&path) {
                    self.app.window_mut().copy(&mime, bytes);
                }
            }
            Request::GiveFiles(uris, icon) => {
                let agent = std::mem::take(&mut self.app.agent_giving);
                let icon = icon
                    .and_then(|source| self.script.picture(&source))
                    .and_then(|source| self.app.pictures.load(&source, [DRAG_ICON_PIXELS; 2]));
                self.app.window_mut().give_files(
                    agent,
                    &uris,
                    icon.as_ref().map(|icon| PointerPicture {
                        width: icon.width,
                        height: icon.height,
                        premultiplied_rgba: &icon.pixels,
                    }),
                );
            }
            Request::Activate(id) => self.app.window_mut().activate_toplevel(id),
            Request::Minimize(id) => self.app.window_mut().minimize_toplevel(id),
            Request::SetMaximized(id, on) => self.app.window_mut().set_maximized(id, on),
            Request::SetAlwaysOnTop(id, on) => self.app.window_mut().set_always_on_top(id, on),
            Request::Close(id) => self.app.window_mut().close_toplevel(id),
            Request::Wait(id) => self.app.window_mut().wait_for_toplevel(id),
            Request::ForceQuit(id) => self.app.window_mut().force_quit_toplevel(id),
            Request::Arrange(id, mode, area) => {
                self.app.window_mut().arrange_toplevel(id, mode, area)
            }
            Request::MoveToWorkspace(id, index) => {
                self.app.window_mut().move_toplevel_to_workspace(id, index)
            }
            Request::SetSticky(id, on) => self.app.window_mut().set_sticky(id, on),
            Request::MoveToDisplay(id, direction) => self
                .app
                .window_mut()
                .move_toplevel_to_display(id, direction),
            Request::ActivateWorkspace(index) => self.app.window_mut().activate_workspace(index),
            Request::StepWorkspace(steps) => self.app.window_mut().step_workspace(steps),
            Request::SlideWorkspaces(position) => self.app.window_mut().slide_workspaces(position),
            Request::SettleWorkspaces(index, velocity) => {
                self.app.window_mut().settle_workspaces(index, velocity)
            }
            Request::HoldSwipe {
                id,
                fingers,
                vertical,
            } => self.app.window_mut().hold_swipe(id, fingers, vertical),
            Request::ReleaseSwipe(id) => self.app.window_mut().release_swipe(id),
            Request::EditText(next) => {
                self.edited = next;
                self.field_changed = true;
            }
            Request::Layer(size) => self.app.set_layer(size.map(|size| Placement {
                size: (size.width, size.height),
                exclusive_zone: size.exclusive_zone,
                margin: size.margin,
            })),
            Request::RelistToplevels => relist(&self.app, &mut self.script, &mut self.launching)?,
            Request::MoveWindow => {
                self.app.scene().cancel_pointer_press();
                self.app.window_mut().move_window();
            }
            Request::MinimizeWindow => self.app.window_mut().minimize_window(),
            Request::HideWindow => self.hide()?,
            Request::ToggleMaximizeWindow => self.app.window_mut().toggle_maximize_window(),
            Request::Command(call) => {
                let unknown = self
                    .feeds
                    .iter_mut()
                    .try_fold(call, |call, feed| feed.command(call).ok_or(()));
                if let Ok(Call { id, name, .. }) = unknown {
                    let reason = format!("the program has no command named {name}");
                    self.script.deliver(vec![Delivery::Refusal(id, reason)])?;
                }
            }
            Request::Keep(json) => {
                #[cfg(debug_assertions)]
                if let Some(draft) = &mut self.draft {
                    draft.keep(&json);
                }
                for feed in &mut self.feeds {
                    feed.keep(&json);
                }
            }
            Request::Post(topic, json) => {
                for index in 0..self.feeds.len() {
                    let window = self.app.window_mut();
                    if self.feeds[index].receive_with_activation(&topic, &json, &mut || {
                        window.activation_token(None)
                    }) {
                        self.read_feed(index)?;
                    }
                }
            }
        }
        Ok(())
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
