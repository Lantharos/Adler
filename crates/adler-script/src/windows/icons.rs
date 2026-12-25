use std::collections::HashMap;
use std::sync::Arc;

use adler_apps::AppChanges;
use adler_scene::{Image, Source};

use crate::desktop::Toplevel;

const MAX_CACHED_NAMES: usize = 512;
const PREFIX: &str = "window-icon:";

struct WindowIcon {
    source: String,
    image: Image,
}

#[derive(Default)]
pub(super) struct WindowIcons {
    named: HashMap<String, Option<String>>,
    drawn: HashMap<u32, WindowIcon>,
}

impl WindowIcons {
    pub(super) fn of(&mut self, toplevel: &Toplevel) -> String {
        if let Some(path) = toplevel.icon_name.and_then(|name| self.named(name)) {
            self.drawn.remove(&toplevel.id);
            return path;
        }
        let Some((size, pixels)) = toplevel.icon_pixels.filter(|&(size, _)| size > 0) else {
            self.drawn.remove(&toplevel.id);
            return String::new();
        };
        if let Some(icon) = self.drawn.get(&toplevel.id)
            && Arc::ptr_eq(&icon.image.pixels, pixels)
        {
            return icon.source.clone();
        }
        let image = Image::from_premultiplied_arc(size, size, pixels.clone());
        let source = format!("{PREFIX}{}", image.id);
        self.drawn.insert(
            toplevel.id,
            WindowIcon {
                source: source.clone(),
                image,
            },
        );
        source
    }

    fn named(&mut self, name: &str) -> Option<String> {
        if !self.named.contains_key(name) {
            if self.named.len() >= MAX_CACHED_NAMES {
                self.named.clear();
            }
            let path = crate::find_icon(name, None).map(|path| path.to_string_lossy().into_owned());
            self.named.insert(name.to_owned(), path);
        }
        self.named[name].clone()
    }

    pub(super) fn keep(&mut self, open: &[Toplevel]) {
        self.drawn
            .retain(|id, _| open.iter().any(|toplevel| toplevel.id == *id));
    }

    pub(super) fn invalidate(&mut self, changes: &AppChanges) -> bool {
        let before = self.named.len();
        self.named.retain(|name, path| {
            !(changes.changed_icon(name) || changes.retry_missing() && path.is_none())
        });
        before != self.named.len()
    }

    pub(super) fn source(&self, source: &str) -> Option<Source> {
        if source.is_empty() {
            return None;
        }
        if !source.starts_with(PREFIX) {
            return Some(Source::Stored(source.into()));
        }
        self.drawn
            .values()
            .find(|icon| icon.source == source)
            .map(|icon| Source::Pixels(icon.image.clone()))
    }
}
