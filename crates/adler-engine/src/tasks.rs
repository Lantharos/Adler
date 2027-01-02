use std::collections::HashMap;
use std::ffi::c_void;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, OnceLock};
use std::thread::{self, ThreadId};
use std::time::{Duration, Instant};

use rustix::event::{EventfdFlags, eventfd};
use v8::{PlatformImpl, Task};

pub(crate) static TASKS: LazyLock<Tasks> = LazyLock::new(|| {
    let tasks = Tasks::new();
    tasks.thread.get_or_init(|| thread::current().id());
    tasks
});

type Registry = Mutex<HashMap<usize, Arc<Tasks>>>;
static ISOLATES: OnceLock<Registry> = OnceLock::new();

pub struct IsolateTasks {
    key: usize,
    tasks: Arc<Tasks>,
}

impl IsolateTasks {
    pub fn create(params: v8::CreateParams) -> (v8::OwnedIsolate, Self) {
        let registry = ISOLATES.get_or_init(Registry::default);
        let isolate = v8::Isolate::new(params);
        // UnsafeRawIsolatePtr is a transparent pointer. We only compare its address
        // with the isolate argument V8 supplies to PlatformImpl.
        let key = unsafe {
            std::mem::transmute::<v8::UnsafeRawIsolatePtr, *mut c_void>(
                isolate.as_raw_isolate_ptr(),
            )
        }
        .addr();
        let tasks = for_isolate(registry, key);
        tasks.thread.get_or_init(|| thread::current().id());
        (isolate, Self { key, tasks })
    }

    /// Wakes what waits for these tasks, from any thread.
    pub fn waker(&self) -> impl Fn() + Send + Sync + 'static {
        let tasks = self.tasks.clone();
        move || tasks.wake()
    }

    pub fn queue(&self) -> &Tasks {
        &self.tasks
    }
}

impl Drop for IsolateTasks {
    fn drop(&mut self) {
        if let Some(registry) = ISOLATES.get() {
            registry.lock().expect("never poisoned").remove(&self.key);
        }
    }
}

fn for_isolate(registry: &Registry, key: usize) -> Arc<Tasks> {
    registry
        .lock()
        .expect("never poisoned")
        .entry(key)
        .or_insert_with(|| Arc::new(Tasks::new()))
        .clone()
}

pub struct Tasks {
    waiting: Mutex<Vec<(Instant, Task)>>,
    wake: OwnedFd,
    thread: OnceLock<ThreadId>,
}

impl Tasks {
    fn new() -> Self {
        Self {
            waiting: Mutex::default(),
            wake: eventfd(0, EventfdFlags::CLOEXEC | EventfdFlags::NONBLOCK)
                .expect("room for one more fd"),
            thread: OnceLock::new(),
        }
    }

    pub fn next_deadline(&self) -> Option<Instant> {
        self.waiting().first().map(|&(due, _)| due)
    }

    fn wake(&self) {
        rustix::io::write(&self.wake, &1u64.to_ne_bytes()).expect("an open eventfd");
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
        if index == 0 && self.thread.get() != Some(&thread::current().id()) {
            self.wake();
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
    fn post(&self, isolate: *mut c_void, task: Task, delay: Duration) {
        if let Some(registry) = ISOLATES.get() {
            for_isolate(registry, isolate.addr()).add(task, delay);
        } else {
            self.0.add(task, delay);
        }
    }

    pub(crate) fn on(tasks: &'static Tasks) -> Self {
        Self(tasks)
    }
}

impl PlatformImpl for Foreground {
    fn post_task(&self, isolate: *mut c_void, task: Task) {
        self.post(isolate, task, Duration::ZERO);
    }

    fn post_non_nestable_task(&self, isolate: *mut c_void, task: Task) {
        self.post(isolate, task, Duration::ZERO);
    }

    fn post_delayed_task(&self, isolate: *mut c_void, task: Task, seconds: f64) {
        self.post(isolate, task, Duration::from_secs_f64(seconds));
    }

    fn post_non_nestable_delayed_task(&self, isolate: *mut c_void, task: Task, seconds: f64) {
        self.post(isolate, task, Duration::from_secs_f64(seconds));
    }
}
