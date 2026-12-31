mod decode;
mod image;
mod loader;

use std::os::fd::{AsFd, BorrowedFd};
use std::sync::Arc;
use std::time::{Duration, Instant};

use foldhash::HashMap;

use crate::{Color, Error};
use decode::decode;
pub(crate) use image::next_id;
pub use image::{Fit, Image};
use loader::{Job, Loader};

const BUDGET_BYTES: usize = 64 * 1024 * 1024;
const LEAST_GROWTH: f32 = 1.25;
const PATIENCE: Duration = Duration::from_millis(4);
const GLASS_ICONS: &str = "/kestrel/app-icons/glass-";

#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    Pixels(Image),
    Stored(Arc<str>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub source: Source,
    pub fit: Fit,
    pub tint: Option<Color>,
    pub pixelated: bool,
}

impl Picture {
    /// Whether this is an app's icon drawn as a plate of glass.
    pub(crate) fn is_glass(&self) -> bool {
        matches!(&self.source, Source::Stored(source) if source.contains(GLASS_ICONS))
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Detail {
    #[default]
    Unknown,
    Loading(u64),
    Reduced,
    Full,
}

#[derive(Default)]
pub(crate) struct Shown {
    pub(crate) image: Option<Image>,
    detail: Detail,
}

impl Shown {
    pub(crate) fn look_again(&mut self) {
        self.detail = Detail::Unknown;
    }

    pub(crate) fn awaits(&self, finished: &[u64]) -> bool {
        matches!(self.detail, Detail::Loading(ticket) if finished.contains(&ticket))
    }

    pub(crate) fn failed(&self) -> bool {
        self.detail == Detail::Full && self.image.is_none()
    }

    fn settled(&self, fit: Fit, size: [f32; 2]) -> bool {
        match self.detail {
            Detail::Unknown => false,
            Detail::Loading(_) | Detail::Full => true,
            Detail::Reduced => self
                .image
                .as_ref()
                .is_some_and(|image| image.covers(fit, size)),
        }
    }
}

#[derive(Default)]
struct Stored {
    image: Option<Image>,
    full: bool,
    loading: Option<u64>,
    used: u64,
}

impl Stored {
    fn enough(&self, fit: Fit, size: [f32; 2]) -> bool {
        self.full
            || self
                .image
                .as_ref()
                .is_some_and(|image| image.covers(fit, size))
    }
}

pub struct Pictures {
    stored: HashMap<Arc<str>, Stored>,
    loader: Loader,
    tickets: u64,
    loading: usize,
    asked: bool,
    clock: u64,
}

impl AsFd for Pictures {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.loader.as_fd()
    }
}

impl Pictures {
    pub fn new() -> Result<Self, Error> {
        Ok(Self {
            stored: HashMap::default(),
            loader: Loader::new()?,
            tickets: 0,
            loading: 0,
            asked: false,
            clock: 0,
        })
    }

    pub fn load(&self, source: &Source, size: [f32; 2]) -> Option<Image> {
        let source = match source {
            Source::Pixels(image) => return Some(image.clone()),
            Source::Stored(source) => source,
        };
        match self.stored.get(source) {
            Some(stored) if stored.enough(Fit::Contain, size) => stored.image.clone(),
            _ => decode(source, Fit::Contain, size)
                .ok()
                .map(|decoded| decoded.image),
        }
    }

    pub fn forget(&mut self, source: &str) {
        self.stored.remove(source);
    }

    pub(crate) fn forget_where(&mut self, unwanted: impl Fn(&str, bool) -> bool) {
        self.stored
            .retain(|source, stored| !unwanted(source, stored.full && stored.image.is_none()));
    }

    pub(crate) fn show(
        &mut self,
        shown: &mut Shown,
        source: &Arc<str>,
        fit: Fit,
        size: [f32; 2],
    ) -> Option<Image> {
        if !shown.settled(fit, size) {
            self.look_up(shown, source, fit, size);
        }
        shown.image.clone()
    }

    fn look_up(&mut self, shown: &mut Shown, source: &Arc<str>, fit: Fit, size: [f32; 2]) {
        self.clock += 1;
        let stored = self.stored.entry(source.clone()).or_default();
        stored.used = self.clock;
        if stored.enough(fit, size) {
            shown.image = stored.image.clone();
            shown.detail = if stored.full {
                Detail::Full
            } else {
                Detail::Reduced
            };
            return;
        }
        let size = match &stored.image {
            Some(smaller) => {
                shown.image = Some(smaller.clone());
                let natural = [smaller.width as f32, smaller.height as f32];
                let growth = fit.scale(natural, size);
                size.map(|side| side * (LEAST_GROWTH / growth).max(1.0))
            }
            None => size,
        };
        let ticket = *stored.loading.get_or_insert_with(|| {
            self.tickets += 1;
            self.loading += 1;
            self.asked = true;
            self.loader.load(Job {
                ticket: self.tickets,
                source: source.clone(),
                fit,
                size,
            });
            self.tickets
        });
        shown.detail = Detail::Loading(ticket);
    }

    pub(crate) fn wait(&mut self) -> Vec<u64> {
        let mut finished = Vec::new();
        if std::mem::take(&mut self.asked) {
            let deadline = Instant::now() + PATIENCE;
            while self.loading > 0
                && self
                    .loader
                    .wait(deadline.saturating_duration_since(Instant::now()))
            {
                finished.extend(self.finished());
            }
        }
        finished
    }

    /// Wakes whoever waits on these pictures, for a surface that was already drawn without one that has
    /// arrived since.
    pub(crate) fn wake(&self) {
        self.loader.wake();
    }

    pub(crate) fn finished(&mut self) -> Vec<u64> {
        let done = self.loader.take();
        self.loading -= done.len();
        self.make_room(
            done.iter()
                .filter_map(|done| Some(done.decoded.as_ref()?.image.pixels.len()))
                .sum(),
        );
        done.into_iter()
            .map(|done| {
                if let Some(stored) = self
                    .stored
                    .get_mut(&done.source)
                    .filter(|stored| stored.loading == Some(done.ticket))
                {
                    stored.loading = None;
                    stored.full = done.decoded.as_ref().is_none_or(|decoded| decoded.full);
                    stored.image = done.decoded.map(|decoded| decoded.image);
                }
                done.ticket
            })
            .collect()
    }

    fn make_room(&mut self, needed: usize) {
        let mut held = needed;
        let mut idle = Vec::new();
        for (source, stored) in &mut self.stored {
            let Some(image) = &stored.image else {
                continue;
            };
            held += image.pixels.len();
            if Arc::strong_count(&image.pixels) > 1 {
                stored.used = self.clock;
            } else {
                idle.push((stored.used, image.pixels.len(), source.clone()));
            }
        }
        idle.sort_unstable_by_key(|(used, _, _)| *used);
        for (_, bytes, source) in idle {
            if held <= BUDGET_BYTES {
                break;
            }
            self.stored.remove(&source);
            held -= bytes;
        }
    }
}
