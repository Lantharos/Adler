use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use thermal_desktop::tray::{TrayEvent, TrayPicture};
use thermal_desktop::{TrayActivation, TrayIcon, TrayMenuItem};

use super::{Handler, Hearer};
use crate::{App, Image};

/// The app's icon beside the clock, with its menu.
///
/// Describe it from what the app knows, and show it again with [`App::show_tray`] when that changes.
///
/// ```
/// # use adler::{App, Tray, TrayItem};
/// fn show(app: &App, muted: bool) {
///     app.show_tray(Tray::new().tooltip("Soundboard").menu([
///         TrayItem::check("Mute", muted, |app, muted| show(app, muted)),
///         TrayItem::separator(),
///         TrayItem::new("Quit", App::quit),
///     ]));
/// }
/// ```
#[derive(Default)]
pub struct Tray {
    picture: Option<Picture>,
    tooltip: Option<String>,
    menu: Vec<TrayItem>,
    click: Option<Handler>,
}

#[derive(Clone)]
enum Picture {
    Named(String),
    Drawn(Image),
}

impl PartialEq for Picture {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Named(name), Self::Named(other)) => name == other,
            (Self::Drawn(image), Self::Drawn(other)) => {
                (image.width, image.height) == (other.width, other.height)
                    && image.pixels == other.pixels
            }
            _ => false,
        }
    }
}

impl Tray {
    pub fn new() -> Self {
        Self::default()
    }

    /// Draws this instead of the app's icon.
    pub fn icon(mut self, icon: Image) -> Self {
        self.picture = Some(Picture::Drawn(icon));
        self
    }

    /// Shows an icon of the system's icon theme instead of the app's own, such as
    /// `microphone-disabled-symbolic`.
    pub fn icon_name(mut self, name: impl Into<String>) -> Self {
        self.picture = Some(Picture::Named(name.into()));
        self
    }

    pub fn tooltip(mut self, tooltip: impl Into<String>) -> Self {
        self.tooltip = Some(tooltip.into());
        self
    }

    pub fn menu(mut self, items: impl IntoIterator<Item = TrayItem>) -> Self {
        self.menu = items.into_iter().collect();
        self
    }

    /// Does something when the person clicks the icon, instead of bringing the window forward.
    pub fn on_click(mut self, work: impl Fn(&App) + Send + Sync + 'static) -> Self {
        self.click = Some(Arc::new(work));
        self
    }
}

/// A line of the [`Tray`]'s menu.
pub struct TrayItem {
    label: String,
    enabled: bool,
    kind: Kind,
}

enum Kind {
    Does(Handler),
    Check(bool, Hearer<bool>),
    Menu(Vec<TrayItem>),
    Separator,
}

impl TrayItem {
    pub fn new(label: impl Into<String>, work: impl Fn(&App) + Send + Sync + 'static) -> Self {
        Self::of(label, Kind::Does(Arc::new(work)))
    }

    /// Something that is on or off. `work` hears what the person wants it to be.
    pub fn check(
        label: impl Into<String>,
        on: bool,
        work: impl Fn(&App, bool) + Send + Sync + 'static,
    ) -> Self {
        Self::of(label, Kind::Check(on, Arc::new(work)))
    }

    /// A menu of its own.
    pub fn menu(label: impl Into<String>, items: impl IntoIterator<Item = TrayItem>) -> Self {
        Self::of(label, Kind::Menu(items.into_iter().collect()))
    }

    pub fn separator() -> Self {
        Self::of("", Kind::Separator)
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    fn of(label: impl Into<String>, kind: Kind) -> Self {
        Self {
            label: label.into(),
            enabled: true,
            kind,
        }
    }
}

#[derive(Clone)]
enum Does {
    Work(Handler),
    Check(Hearer<bool>),
}

/// What the items of a menu do, by the ids they have outside.
type Items = HashMap<String, Does>;

pub(super) struct ShownTray {
    tray: thermal_desktop::tray::Tray,
    picture: Option<Picture>,
    tooltip: Option<String>,
    menu: Vec<TrayMenuItem>,
    work: Arc<Mutex<Work>>,
}

#[derive(Default)]
struct Work {
    click: Option<Handler>,
    items: Items,
}

fn describe(menu: Vec<TrayItem>, place: &str, items: &mut Items) -> Vec<TrayMenuItem> {
    menu.into_iter()
        .enumerate()
        .map(|(at, item)| {
            let id = format!("{place}{at}");
            match item.kind {
                Kind::Does(work) => {
                    items.insert(id.clone(), Does::Work(work));
                    TrayMenuItem::new(id, item.label)
                }
                Kind::Check(on, work) => {
                    items.insert(id.clone(), Does::Check(work));
                    TrayMenuItem::checkbox(id, item.label, on)
                }
                Kind::Menu(menu) => {
                    let menu = describe(menu, &format!("{id}."), items);
                    TrayMenuItem::submenu(id, item.label, menu)
                }
                Kind::Separator => TrayMenuItem::separator(),
            }
            .enabled(item.enabled)
        })
        .collect()
}

/// The picture's colours without the transparency worked into them.
fn straight(image: &Image) -> Vec<u8> {
    let mut pixels = image.pixels.to_vec();
    for [red, green, blue, alpha] in pixels.as_chunks_mut::<4>().0 {
        let whole = u32::from(*alpha).max(1);
        for channel in [red, green, blue] {
            *channel = (u32::from(*channel) * 255 / whole).min(255) as u8;
        }
    }
    pixels
}

impl App {
    /// Shows the app's icon in the tray, or changes what it shows. Only what differs from last time
    /// reaches the desktop.
    pub fn show_tray(&self, tray: Tray) {
        let mut items = Items::new();
        let menu = describe(tray.menu, "", &mut items);
        let work = Work {
            click: tray.click,
            items,
        };
        let mut shown = self.shared().desktop.tray.lock().unwrap();
        let Some(shown) = &mut *shown else {
            *shown = Some(self.open_tray(tray.picture, tray.tooltip, menu, work));
            return;
        };
        *shown.work.lock().unwrap() = work;
        if shown.picture != tray.picture {
            shown.tray.set_picture(self.draw(&tray.picture));
            shown.picture = tray.picture;
        }
        if shown.tooltip != tray.tooltip {
            shown.tray.set_tooltip(tray.tooltip.clone());
            shown.tooltip = tray.tooltip;
        }
        if shown.menu != menu {
            shown.tray.set_menu(menu.clone());
            shown.menu = menu;
        }
    }

    /// Takes the app's icon out of the tray.
    pub fn hide_tray(&self) {
        self.shared().desktop.tray.lock().unwrap().take();
    }

    fn open_tray(
        &self,
        picture: Option<Picture>,
        tooltip: Option<String>,
        menu: Vec<TrayMenuItem>,
        work: Work,
    ) -> ShownTray {
        let mut icon = TrayIcon::new(self.id(), &self.shared().title).menu(menu.clone());
        icon.tooltip.clone_from(&tooltip);
        let work = Arc::new(Mutex::new(work));
        let (app, heard) = (self.clone(), work.clone());
        let events = Arc::new(move |event| match event {
            TrayEvent::Activated(activation) => app.tray_activated(&heard, activation),
            TrayEvent::Failed(message) => eprintln!("adler: {message}"),
        });
        ShownTray {
            tray: thermal_desktop::tray::Tray::show(&icon, self.draw(&picture), events),
            picture,
            tooltip,
            menu,
            work,
        }
    }

    fn draw(&self, picture: &Option<Picture>) -> impl FnOnce() -> TrayPicture + Send + 'static {
        let picture = picture
            .clone()
            .unwrap_or_else(|| Picture::Named(self.id().to_owned()));
        move || match picture {
            Picture::Named(name) => TrayPicture::Named(name),
            Picture::Drawn(image) => TrayPicture::Pixels {
                rgba: straight(&image),
                width: image.width,
                height: image.height,
            },
        }
    }

    fn tray_activated(&self, work: &Mutex<Work>, activation: TrayActivation) {
        let token = activation.activation_token;
        let work = work.lock().unwrap();
        let Some(item) = activation.item_id else {
            let click = work.click.clone().unwrap_or_else(|| Arc::new(App::present));
            return self.clicked(token, move |app| click(app));
        };
        match work.items.get(&item).cloned() {
            Some(Does::Work(work)) => self.clicked(token, move |app| work(app)),
            Some(Does::Check(work)) => {
                let on = activation.checked.unwrap_or_default();
                self.clicked(token, move |app| work(app, on));
            }
            None => (),
        }
    }
}
