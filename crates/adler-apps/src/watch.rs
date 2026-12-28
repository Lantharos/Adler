use std::collections::{HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::io;
use std::mem::MaybeUninit;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::path::{Path, PathBuf};

use rustix::fs::inotify::{self, CreateFlags, ReadFlags, Reader, WatchFlags};

use crate::chosen::{self, Chosen, STYLED_NOW};
use crate::entry::list;
use crate::icons::{self, ICON_SIZES};
use crate::{Apps, data_folders};

#[derive(Default)]
pub struct AppChanges {
    entries: HashSet<String>,
    icons: HashSet<String>,
    names: bool,
    own_icons: bool,
    styled: bool,
    retry: bool,
    rescan: bool,
}

impl AppChanges {
    pub fn changed_icon(&self, name: &str) -> bool {
        self.rescan || self.icons.contains(name) || self.entries.contains(name)
    }

    pub fn changed_path(&self, path: &Path) -> bool {
        path.file_stem()
            .and_then(|s| s.to_str())
            .is_some_and(|name| self.changed_icon(name))
    }

    pub fn retry_missing(&self) -> bool {
        self.retry
    }

    /// Whether the apps installed or the icons they're drawn from changed.
    pub fn changed_sources(&self) -> bool {
        self.retry
            || self.rescan
            || self.own_icons
            || !self.entries.is_empty()
            || !self.icons.is_empty()
    }

    pub fn is_empty(&self) -> bool {
        !self.changed_sources() && !self.names && !self.styled
    }

    fn changed_choice(&self) -> bool {
        self.rescan || self.names || self.own_icons || self.styled
    }

    fn record(&mut self, prefix: &str, name: &str) {
        if let Some(stem) = name.strip_suffix(".desktop") {
            self.entries.insert(format!("{prefix}{stem}"));
            self.entries.insert(stem.to_owned());
        } else if name == "icon-theme.cache" || name == "index.theme" {
            self.retry = true;
        } else if let Some((icon, "png" | "svg")) = name.rsplit_once('.') {
            self.icons.insert(icon.to_owned());
        }
    }
}

impl Apps {
    pub fn invalidate(&mut self, changes: &AppChanges) -> bool {
        if changes.changed_choice() {
            self.known.clear();
            self.chosen = Some(Chosen::read());
            return true;
        }
        let listed = !changes.entries.is_empty();
        let mut updated = listed;
        let folders = data_folders();
        self.known.retain(|id, info| {
            let entry = info
                .file
                .as_deref()
                .and_then(Path::file_stem)
                .and_then(OsStr::to_str);
            if changes.entries.contains(id)
                || entry.map_or(listed, |name| changes.entries.contains(name))
            {
                return false;
            }
            if !info.icon_chosen
                && let Some(name) = &info.icon_name
                && (changes.icons.contains(name)
                    || info
                        .icon
                        .as_deref()
                        .is_some_and(|path| changes.changed_path(path))
                    || (changes.retry && info.icon.is_none()))
            {
                let icon = icons::app_icon(&folders, name);
                updated |= icon != info.icon;
                info.icon = icon;
            }
            true
        });
        updated
    }
}

enum Holds {
    Icons,
    Entries(String),
    Names,
    OwnIcons,
    Styled,
}

#[derive(Default)]
struct Folder {
    holds: Option<Holds>,
    children: HashSet<OsString>,
}

pub struct AppWatch {
    fd: OwnedFd,
    folders: HashMap<i32, Folder>,
}

impl AsFd for AppWatch {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.fd.as_fd()
    }
}

impl AppWatch {
    pub fn new() -> io::Result<Self> {
        let mut watch = Self {
            fd: inotify::init(CreateFlags::CLOEXEC | CreateFlags::NONBLOCK)?,
            folders: HashMap::new(),
        };
        for data in data_folders() {
            watch.add_applications(data.join("applications"));
            watch.add(&data.join("pixmaps"), Holds::Icons);
            let theme = data.join("icons/hicolor");
            watch.add(&theme, Holds::Icons);
            for size in ICON_SIZES.into_iter().chain(["symbolic"]) {
                watch.add(&theme.join(size).join("apps"), Holds::Icons);
            }
        }
        for (folder, holds) in [
            (chosen::own_folder(), Holds::Names),
            (chosen::own_icons_folder(), Holds::OwnIcons),
            (chosen::styled_icons(), Holds::Styled),
        ] {
            if let Some(folder) = folder {
                watch.add(&folder, holds);
            }
        }
        Ok(watch)
    }

    fn add_applications(&mut self, folder: PathBuf) {
        let mut pending = vec![(String::new(), folder)];
        while let Some((prefix, folder)) = pending.pop() {
            pending.extend(list(&folder, &prefix).folders);
            self.add(&folder, Holds::Entries(prefix));
        }
    }

    fn add(&mut self, path: &Path, holds: Holds) {
        let events = WatchFlags::CREATE
            | WatchFlags::DELETE
            | WatchFlags::MOVED_TO
            | WatchFlags::MOVED_FROM
            | WatchFlags::CLOSE_WRITE
            | WatchFlags::MOVE_SELF
            | WatchFlags::DELETE_SELF
            | WatchFlags::ONLYDIR;
        for parent in path.ancestors() {
            let Ok(wd) = inotify::add_watch(&self.fd, parent, events) else {
                continue;
            };
            let folder = self.folders.entry(wd).or_default();
            if let Some(child) = path.strip_prefix(parent).unwrap().iter().next() {
                folder.children.insert(child.to_owned());
            } else {
                folder.holds = Some(holds);
            }
            return;
        }
    }

    pub fn drain(&mut self, changes: &mut AppChanges) -> io::Result<()> {
        let mut buffer = [MaybeUninit::uninit(); 8192];
        let mut reader = Reader::new(&self.fd, &mut buffer);
        loop {
            let event = match reader.next() {
                Ok(event) => event,
                Err(rustix::io::Errno::AGAIN) => return Ok(()),
                Err(error) => return Err(error.into()),
            };
            let name = event.file_name().and_then(|name| name.to_str().ok());
            let folder = self.folders.get(&event.wd());
            if event.events().intersects(
                ReadFlags::QUEUE_OVERFLOW
                    | ReadFlags::IGNORED
                    | ReadFlags::DELETE_SELF
                    | ReadFlags::MOVE_SELF,
            ) || folder.zip(name).is_some_and(|(folder, name)| {
                folder.children.contains(OsStr::new(name))
                    || matches!(folder.holds, Some(Holds::Entries(_)))
                        && event.events().contains(ReadFlags::ISDIR)
            }) {
                *self = Self::new()?;
                changes.rescan = true;
                return Ok(());
            }
            let (Some(holds), Some(name)) = (folder.and_then(|folder| folder.holds.as_ref()), name)
            else {
                continue;
            };
            match holds {
                Holds::Icons => changes.record("", name),
                Holds::Entries(prefix) => changes.record(prefix, name),
                Holds::Names => changes.names |= name == chosen::NAMES,
                Holds::OwnIcons => changes.own_icons = true,
                Holds::Styled => changes.styled |= name == STYLED_NOW,
            }
        }
    }
}
