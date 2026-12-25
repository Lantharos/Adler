use std::ffi::c_void;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::thread::{self, ThreadId};
use std::time::{Duration, Instant};

use rustix::event::{EventfdFlags, eventfd};
use v8::{PlatformImpl, Task};

pub(crate) static TASKS: LazyLock<Tasks> = LazyLock::new(|| Tasks {
    waiting: Mutex::default(),
    wake: eventfd(0, EventfdFlags::CLOEXEC | EventfdFlags::NONBLOCK).expect("room for one more fd"),
    thread: thread::current().id(),
});

pub struct Tasks {
    waiting: Mutex<Vec<(Instant, Task)>>,
    wake: OwnedFd,
    thread: ThreadId,
}

impl Tasks {
    pub fn next_deadline(&self) -> Option<Instant> {
        self.waiting().first().map(|&(due, _)| due)
    }

    pub fn clear_wake(&self) -> rustix::io::Result<()> {
        rustix::io::read(&self.wake, &mut [0u8; 8])?;
        Ok(())
    }

    pub fn run_due(&self, isolate: &mut v8::Isolate) {
        let due: Vec<(Instant, Task)> = {
            let now = Instant::now();
            let mut waiting = self.waiting();
            let count = waiting.partition_point(|&(due, _)| due <= now);
            waiting.drain(..count).collect()
        };
        if due.is_empty() {
            return;
        }
        for (_, task) in due {
            task.run();
        }
        isolate.perform_microtask_checkpoint();
    }

    fn waiting(&self) -> MutexGuard<'_, Vec<(Instant, Task)>> {
        self.waiting.lock().expect("never poisoned")
    }

    fn add(&self, task: Task, delay: Duration) {
        let due = Instant::now() + delay;
        let index = {
            let mut waiting = self.waiting();
            let index = waiting.partition_point(|&(other, _)| other <= due);
            waiting.insert(index, (due, task));
            index
        };
        if index == 0 && thread::current().id() != self.thread {
            rustix::io::write(&self.wake, &1u64.to_ne_bytes()).expect("an open eventfd");
        }
    }
}

impl AsFd for Tasks {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.wake.as_fd()
    }
}

pub(crate) struct Foreground(&'static Tasks);

impl Foreground {
    pub(crate) fn on(tasks: &'static Tasks) -> Self {
        Self(tasks)
    }
}

impl PlatformImpl for Foreground {
    fn post_task(&self, _: *mut c_void, task: Task) {
        self.0.add(task, Duration::ZERO);
    }

    fn post_non_nestable_task(&self, _: *mut c_void, task: Task) {
        self.0.add(task, Duration::ZERO);
    }

    fn post_delayed_task(&self, _: *mut c_void, task: Task, seconds: f64) {
        self.0.add(task, Duration::from_secs_f64(seconds));
    }

    fn post_non_nestable_delayed_task(&self, _: *mut c_void, task: Task, seconds: f64) {
        self.0.add(task, Duration::from_secs_f64(seconds));
    }
}
