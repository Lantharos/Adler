use std::os::fd::AsFd;
use std::time::Instant;

use adler_scene::taffy::prelude::*;
use adler_scene::{Fonts, Scene, Visual};
use adler_script::{AppChanges, Delivery, EditedText, Interface, Script};
use adler_wayland::{Motion, Wake};

use crate::feed::{Ask, Feed, Update};
use crate::{App, AppOptions, Error, Event, Role};
use placed::{place, place_text, tell_field};

#[cfg(debug_assertions)]
mod draft;
mod events;
mod listed;
mod placed;
mod requests;

const LAYOUT_ROUNDS: usize = 3;

/// Opens a window for an interface and runs it until it closes.
pub fn run_script(
    options: AppOptions,
    interface: Interface,
    feeds: Vec<Box<dyn Feed>>,
) -> Result<(), Error> {
    Running::start(options, interface, feeds)?.run()
}

/// Starts the engine interfaces run on, for programs that wait for something before they open one.
pub fn warm_up() {
    adler_script::start_engine();
}

/// An interface in its window, with the feeds behind it.
struct Running {
    app: App,
    script: Script,
    feeds: Vec<Box<dyn Feed>>,
    /// Whether the script decides what happens when the window should close.
    closes_itself: bool,
    launching: Option<Vec<String>>,
    /// Changes to the installed apps, which are looked at together at `refresh`.
    changes: AppChanges,
    refresh: Option<Instant>,
    edited: Option<EditedText>,
    /// Whether screen readers don't know that yet.
    field_changed: bool,
    /// The layer that gets the keyboard once it is on screen.
    focusing: Option<u32>,
    quitting: bool,
    #[cfg(debug_assertions)]
    draft: Option<draft::Draft>,
}

impl Running {
    fn start(
        options: AppOptions,
        interface: Interface,
        mut feeds: Vec<Box<dyn Feed>>,
    ) -> Result<Self, Error> {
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
        #[cfg(debug_assertions)]
        let mut draft = draft::Draft::wanted()?;
        let closes_itself = matches!(options.role, Role::Toplevel { .. } | Role::Dialog { .. });
        let (app, script) = App::start(options, fonts.clone(), || {
            let mut script = Script::new(fonts);
            for feed in &mut feeds {
                feed.prepare()?;
            }
            let mut first = Vec::new();
            let mut later = Vec::new();
            for feed in &mut feeds {
                first.extend(feed.read());
                for delivery in feed.deliveries() {
                    match delivery {
                        Delivery::Topic(topic, json) => first.push(Update { topic, json }),
                        delivery => later.push(delivery),
                    }
                }
            }
            let topics: Vec<_> = first
                .iter()
                .map(|update| (update.topic, update.json.as_str()))
                .collect();
            #[cfg(debug_assertions)]
            match &mut draft {
                Some(draft) => {
                    draft.read(&first, &[]);
                    draft.start(&mut script);
                }
                None => script.start(interface, &topics)?,
            }
            #[cfg(not(debug_assertions))]
            script.start(interface, &topics)?;
            script.deliver(later)?;
            for feed in &mut feeds {
                for frame in feed.frames() {
                    script.frame(&mut scene, frame);
                }
                for update in feed.grids() {
                    scene.update_grid(update);
                }
            }
            script.apply(&mut scene);
            Ok((scene, script))
        })?;
        let mut running = Self {
            app,
            script,
            feeds,
            closes_itself,
            launching: None,
            changes: AppChanges::default(),
            refresh: None,
            edited: None,
            field_changed: false,
            focusing: None,
            quitting: false,
            #[cfg(debug_assertions)]
            draft,
        };
        for index in 0..running.feeds.len() {
            for update in running.feeds[index].screens() {
                running.app.change_screen(update);
            }
            running.answer(index)?;
        }
        Ok(running)
    }

    fn run(mut self) -> Result<(), Error> {
        let mut watched = Vec::with_capacity(self.feeds.len());
        loop {
            let mut wake = Wake {
                deadline: self.script.next_deadline(),
                fds: Default::default(),
            };
            watched.clear();
            for (index, feed) in self.feeds.iter().enumerate() {
                if let Some(fd) = feed.fd() {
                    watched.push(index);
                    wake.fds.push(fd);
                }
            }
            if let Some(watch) = self.script.app_watch() {
                wake.fds.push(watch.as_fd());
                wake.deadline = wake.deadline.into_iter().chain(self.refresh).min();
            }
            wake.fds.push(self.script.tasks().as_fd());
            #[cfg(debug_assertions)]
            let renewed = wake.fds.len();
            #[cfg(debug_assertions)]
            wake.fds.extend(self.draft.as_ref().map(AsFd::as_fd));
            let events = match self.app.wait(wake)? {
                Some(events) => events,
                None if self.closes_itself && self.script.loaded() => {
                    self.script.close_requested()?;
                    Vec::new()
                }
                None => return Ok(()),
            };
            self.report_screens()?;
            for event in events {
                #[cfg(debug_assertions)]
                if matches!(event, Event::Ready(index) if index == renewed) {
                    self.renew()?;
                    continue;
                }
                self.handle(event, &watched)?;
            }
            for request in self.script.take_requests() {
                self.carry_out(request)?;
            }
            if self.quitting || self.script.quitting() {
                return self.app.finish();
            }
            self.show()?;
            self.script.run_tasks();
        }
    }

    fn show(&mut self) -> Result<(), Error> {
        self.script.report_documents()?;
        self.script.apply(self.app.scene());
        if std::mem::take(&mut self.field_changed) {
            tell_field(&mut self.app, &self.script, self.edited.as_ref());
        }
        if let Some(text) = self.app.scene().take_selected() {
            self.script.selected(&text)?;
            self.script.apply(self.app.scene());
        }
        self.present()?;
        self.report_screens()?;
        if let Some(node) = self.focusing.take().and_then(|id| self.script.node(id)) {
            self.app.focus_root(node);
        }
        place(&mut self.app, &self.script);
        let typed = self.script.edited_document();
        place_text(
            &mut self.app,
            &self.script,
            typed.as_ref().or(self.edited.as_ref()),
        );
        Ok(())
    }

    fn present(&mut self) -> Result<(), Error> {
        self.settle_layouts()?;
        self.app.present()?;
        for _ in 0..LAYOUT_ROUNDS {
            if !self.report_layouts()? {
                break;
            }
            self.settle_layouts()?;
            self.app.present()?;
        }
        Ok(())
    }

    fn settle_layouts(&mut self) -> Result<(), Error> {
        for _ in 0..LAYOUT_ROUNDS {
            if !self.app.lay_out() || !self.report_layouts()? {
                break;
            }
        }
        Ok(())
    }

    fn report_layouts(&mut self) -> Result<bool, Error> {
        let scene = self.app.scene();
        let layouts = scene.take_layouts();
        let visibility = scene.take_visibility();
        let fits = scene.take_grid_fits();
        let scrolled = self.script.report_scrolled()?;
        if layouts.is_empty() && visibility.is_empty() && fits.is_empty() && !scrolled {
            return Ok(false);
        }
        for (node, visible) in visibility {
            self.script.visibility(node, visible)?;
        }
        for (node, size) in layouts {
            self.script.layout(node, size)?;
        }
        for (node, fit) in fits {
            self.script.grid_fit(node, fit)?;
        }
        self.script.apply(self.app.scene());
        Ok(true)
    }

    fn report_screens(&mut self) -> Result<(), Error> {
        for (screen, event) in self.app.take_screen_events() {
            for feed in &mut self.feeds {
                feed.on_screen(screen, event);
            }
        }
        for (node, held) in self.app.take_handed() {
            self.script
                .dispatch(node, "hold", &[f32::from(u8::from(held))])?;
        }
        Ok(())
    }

    fn read_feed(&mut self, index: usize) -> Result<(), Error> {
        let feed = &mut self.feeds[index];
        let updates = feed.read();
        let scene = self.app.scene();
        for frame in feed.frames() {
            self.script.frame(scene, frame);
        }
        for update in feed.grids() {
            scene.update_grid(update);
        }
        for update in feed.screens() {
            self.app.change_screen(update);
        }
        let deliveries = feed.deliveries();
        #[cfg(debug_assertions)]
        if let Some(draft) = &mut self.draft {
            draft.read(&updates, &deliveries);
        }
        for update in updates {
            self.script.emit(update.topic, &update.json)?;
        }
        self.script.deliver(deliveries)?;
        self.answer(index)
    }

    fn hide(&mut self) -> Result<(), Error> {
        match self.app.hide()? {
            Some(hidden) => {
                self.handle(hidden, &[])?;
                self.handle(Event::PortalParent, &[])
            }
            None => Ok(()),
        }
    }

    fn reveal(&mut self) -> Result<(), Error> {
        match self.app.reveal()? {
            Some(shown) => self.handle(shown, &[]),
            None => Ok(()),
        }
    }

    /// Does what a feed asks the window for.
    fn answer(&mut self, index: usize) -> Result<(), Error> {
        for ask in self.feeds[index].asks() {
            let window = self.app.window_mut();
            match ask {
                Ask::Present(token) => {
                    self.reveal()?;
                    self.app.window_mut().activate(token);
                }
                Ask::Hide => self.hide()?,
                Ask::Token(receive) => receive(window.activation_token(None)),
                Ask::Open(uri) => {
                    adler_script::open(&uri, window.activation_token(None).as_deref())
                }
                Ask::MoveLess(less) => {
                    if window.has_motion() {
                        continue;
                    }
                    self.app.scene().set_reduced(less);
                    self.handle(
                        Event::Motion(match less {
                            true => Motion::Reduced,
                            false => Motion::Full,
                        }),
                        &[],
                    )?;
                }
                Ask::Quit => self.quitting = true,
            }
        }
        Ok(())
    }
}
