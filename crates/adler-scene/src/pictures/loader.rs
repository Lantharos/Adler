use std::collections::VecDeque;
use std::io;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::panic::catch_unwind;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use rustix::event::{EventfdFlags, PollFd, PollFlags, Timespec, eventfd, poll};

use super::decode::{Decoded, decode};
use super::image::Fit;

const WORKERS: usize = 4;
const UNPOISONED: &str = "nothing panics while holding the lock";

pub(super) struct Job {
    pub(super) ticket: u64,
    pub(super) source: Arc<str>,
    pub(super) fit: Fit,
    pub(super) size: [f32; 2],
}

pub(super) struct Done {
    pub(super) ticket: u64,
    pub(super) source: Arc<str>,
    pub(super) decoded: Option<Decoded>,
}

#[derive(Default)]
struct Queue {
    waiting: VecDeque<Job>,
    workers: usize,
}

struct Shared {
    queue: Mutex<Queue>,
    done: Mutex<Vec<Done>>,
    ready: OwnedFd,
}

pub(super) struct Loader(Arc<Shared>);

impl Loader {
    pub(super) fn new() -> io::Result<Self> {
        Ok(Self(Arc::new(Shared {
            queue: Mutex::default(),
            done: Mutex::default(),
            ready: eventfd(0, EventfdFlags::CLOEXEC | EventfdFlags::NONBLOCK)?,
        })))
    }

    pub(super) fn load(&self, job: Job) {
        let mut queue = self.0.queue.lock().expect(UNPOISONED);
        queue.waiting.push_back(job);
        if queue.workers < WORKERS {
            queue.workers += 1;
            let shared = self.0.clone();
            thread::spawn(move || shared.work());
        }
    }

    pub(super) fn wait(&self, longest: Duration) -> bool {
        let longest = Timespec::try_from(longest).expect("a wait is a few milliseconds");
        poll(
            &mut [PollFd::new(&self.0.ready, PollFlags::IN)],
            Some(&longest),
        )
        .is_ok_and(|ready| ready > 0)
    }

    pub(super) fn wake(&self) {
        self.0.wake();
    }

    pub(super) fn take(&self) -> Vec<Done> {
        let _ = rustix::io::read(&self.0.ready, &mut [0; 8]);
        std::mem::take(&mut self.0.done.lock().expect(UNPOISONED))
    }
}

impl AsFd for Loader {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.0.ready.as_fd()
    }
}

impl Shared {
    fn next(&self) -> Option<Job> {
        let mut queue = self.queue.lock().expect(UNPOISONED);
        let job = queue.waiting.pop_front();
        if job.is_none() {
            queue.workers -= 1;
        }
        job
    }

    fn work(&self) {
        while let Some(job) = self.next() {
            let decoded = catch_unwind(|| decode(&job.source, job.fit, job.size))
                .unwrap_or_else(|_| Err("the decoder panicked".into()))
                .inspect_err(|error| eprintln!("adler: couldn't load an image: {error}"))
                .ok();
            self.done.lock().expect(UNPOISONED).push(Done {
                ticket: job.ticket,
                source: job.source,
                decoded,
            });
            self.wake();
        }
    }

    fn wake(&self) {
        let _ = rustix::io::write(&self.ready, &1u64.to_ne_bytes());
    }
}
