use std::collections::{BTreeMap, HashMap};
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::sync::Mutex;

use adler_shell::{
    Ask, Delivery, Frame, GridCursor, GridPicture, GridRow, GridUpdate, ScreenUpdate,
};
use rustix::event::{EventfdFlags, eventfd};
use rustix::io::{read, write};

/// What the app has for its window, until the window's thread takes it.
pub(crate) struct Mailbox {
    signal: OwnedFd,
    pending: Mutex<Pending>,
}

#[derive(Default)]
pub(crate) struct Pending {
    pub(crate) deliveries: Vec<Delivery>,
    /// Where each topic is in `deliveries`.
    topics: HashMap<&'static str, usize>,
    pub(crate) asks: Vec<Ask>,
    pub(crate) frames: Vec<Frame>,
    grids: BTreeMap<u32, Grid>,
    pub(crate) screens: Vec<ScreenUpdate>,
}

/// What changed in a grid since it was last shown.
#[derive(Default)]
struct Grid {
    rows: u16,
    changed: BTreeMap<u16, GridRow>,
    cursor: Option<GridCursor>,
    pictures: Option<Vec<GridPicture>>,
}

impl Pending {
    fn is_empty(&self) -> bool {
        self.deliveries.is_empty()
            && self.asks.is_empty()
            && self.frames.is_empty()
            && self.grids.is_empty()
            && self.screens.is_empty()
    }

    pub(crate) fn take_grids(&mut self) -> Vec<GridUpdate> {
        std::mem::take(&mut self.grids)
            .into_iter()
            .map(|(number, grid)| GridUpdate {
                grid: number,
                rows: grid.rows,
                changed: grid.changed.into_iter().collect(),
                cursor: grid.cursor,
                pictures: grid.pictures,
            })
            .collect()
    }
}

impl Mailbox {
    pub(crate) fn new() -> std::io::Result<Self> {
        Ok(Self {
            signal: eventfd(0, EventfdFlags::CLOEXEC)?,
            pending: Mutex::default(),
        })
    }

    /// Takes the place of an older value that wasn't shown yet, so nothing is drawn for it.
    pub(crate) fn topic(&self, name: &'static str, json: String) {
        self.change(|pending| {
            let value = Delivery::Topic(name, json);
            match pending.topics.get(name) {
                Some(&at) => pending.deliveries[at] = value,
                None => {
                    pending.topics.insert(name, pending.deliveries.len());
                    pending.deliveries.push(value);
                }
            }
        });
    }

    pub(crate) fn holds(&self, topic: &str) -> bool {
        self.pending.lock().unwrap().topics.contains_key(topic)
    }

    pub(crate) fn deliver(&self, delivery: Delivery) {
        self.change(|pending| pending.deliveries.push(delivery));
    }

    pub(crate) fn ask(&self, ask: Ask) {
        self.change(|pending| pending.asks.push(ask));
    }

    pub(crate) fn frame(&self, frame: Frame) {
        self.change(
            |pending| match pending.frames.iter_mut().find(|old| old.name == frame.name) {
                Some(old) => *old = frame,
                None => pending.frames.push(frame),
            },
        );
    }

    pub(crate) fn grid(&self, update: GridUpdate) {
        self.change(|pending| {
            let grid = pending.grids.entry(update.grid).or_default();
            grid.rows = update.rows;
            grid.cursor = update.cursor;
            grid.changed.extend(update.changed);
            if update.pictures.is_some() {
                grid.pictures = update.pictures;
            }
        });
    }

    pub(crate) fn screen(&self, update: ScreenUpdate) {
        self.change(|pending| pending.screens.push(update));
    }

    fn change(&self, add: impl FnOnce(&mut Pending)) {
        let mut pending = self.pending.lock().unwrap();
        let wake = pending.is_empty();
        add(&mut pending);
        if wake {
            write(&self.signal, &1_u64.to_ne_bytes()).expect("the window's thread can be woken");
        }
    }

    pub(crate) fn fd(&self) -> BorrowedFd<'_> {
        self.signal.as_fd()
    }

    pub(crate) fn take(&self) -> Pending {
        let mut pending = self.pending.lock().unwrap();
        if !pending.is_empty() {
            read(&self.signal, &mut [0; 8]).expect("the wakeup is there to read");
        }
        std::mem::take(&mut pending)
    }
}
