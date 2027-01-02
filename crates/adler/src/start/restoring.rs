//! Keeps what a window showed, for when the desktop brings it back after a restart.

use std::fs::{self, DirBuilder, File, OpenOptions, TryLockError};
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::Value;
use tokio::time::Instant;

const MOST_BYTES: usize = 256 * 1024;
const SETTLE: Duration = Duration::from_millis(500);
const LONGEST: Duration = Duration::from_secs(2);

/// Lists the windows that come back, which the desktop sets when it starts an app again.
const COMING_BACK: &str = "SABINE_RESTORE_WINDOWS";

/// A window's place on the drive.
pub(super) struct Kept {
    place: Arc<Place>,
    waiting: Option<Waiting>,
}

struct Place {
    claim: Mutex<Claim>,
    /// What is still to be written, which an older write leaves to a newer one.
    newest: Mutex<Option<String>>,
}

/// Something newer that isn't on the drive yet.
struct Waiting {
    value: String,
    since: Instant,
    last: Instant,
}

impl Kept {
    /// Finds the place of a window that comes back, or a new one. Gives what tells the window from
    /// others, and what it kept.
    pub(super) fn start(app_id: &str, fresh: bool) -> io::Result<(String, Option<Value>, Self)> {
        let folder = dirs::state_dir()
            .ok_or_else(|| io::Error::other("there is no folder for state"))?
            .join(app_id)
            .join("windows");
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&folder)?;
        let coming_back = std::env::var(COMING_BACK).unwrap_or_default();
        let (key, claim, restored) = Claim::find(&folder, if fresh { "" } else { &coming_back })?;
        std::thread::spawn(move || clean(&folder, &coming_back));
        Ok((
            key,
            restored,
            Self {
                place: Arc::new(Place {
                    claim: Mutex::new(claim),
                    newest: Mutex::default(),
                }),
                waiting: None,
            },
        ))
    }

    pub(super) fn keep(&mut self, value: String) {
        if value.len() > MOST_BYTES {
            eprintln!("adler: the window keeps too much to bring it back");
            return;
        }
        let now = Instant::now();
        let since = self.waiting.as_ref().map_or(now, |waiting| waiting.since);
        self.waiting = Some(Waiting {
            value,
            since,
            last: now,
        });
    }

    /// Waits until what the window keeps has settled, then writes it.
    pub(super) async fn settle(&mut self) {
        let Some(waiting) = &self.waiting else {
            return std::future::pending().await;
        };
        tokio::time::sleep_until((waiting.last + SETTLE).min(waiting.since + LONGEST)).await;
        if let Some(place) = self.hand_over() {
            tokio::task::spawn_blocking(move || place.write());
        }
    }

    fn hand_over(&mut self) -> Option<Arc<Place>> {
        let waiting = self.waiting.take()?;
        *self.place.newest.lock().unwrap() = Some(waiting.value);
        Some(self.place.clone())
    }

    /// Forgets a window the person closed, and keeps one that lost the desktop.
    pub(super) fn finish(mut self, closed: bool) {
        if closed {
            self.place.newest.lock().unwrap().take();
            self.place.claim.lock().unwrap().remove();
        } else if let Some(place) = self.hand_over() {
            place.write();
        }
    }
}

impl Place {
    fn write(&self) {
        let claim = self.claim.lock().unwrap();
        let newest = self.newest.lock().unwrap().take();
        if let Some(value) = newest
            && let Err(error) = claim.write(&value)
        {
            eprintln!("adler: what the window shows can't be kept: {error}");
        }
    }
}

fn valid(key: &str) -> bool {
    key.len() == 32 && key.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// Removes windows that no running app holds and that won't come back.
fn clean(folder: &Path, coming_back: &str) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for path in entries.flatten().map(|entry| entry.path()) {
        if path
            .extension()
            .is_some_and(|extension| extension == "lock")
            && let Some(key) = path.file_stem().and_then(|name| name.to_str())
            && valid(key)
            && !coming_back.split_whitespace().any(|wanted| wanted == key)
            && let Ok(Some(abandoned)) = Claim::take(path.with_extension("json"))
        {
            abandoned.remove();
        }
    }
}

struct Claim {
    path: PathBuf,
    _lock: File,
}

impl Claim {
    fn find(folder: &Path, coming_back: &str) -> io::Result<(String, Self, Option<Value>)> {
        for key in coming_back.split_whitespace().filter(|key| valid(key)) {
            let path = folder.join(format!("{key}.json"));
            if path.is_file()
                && let Some(claim) = Self::take(path)?
            {
                if let Some(value) = claim.load() {
                    return Ok((key.to_owned(), claim, Some(value)));
                }
                claim.remove();
            }
        }
        let mut random = [0; 16];
        rustix::rand::getrandom(&mut random, rustix::rand::GetRandomFlags::empty())?;
        let key = format!("{:032x}", u128::from_ne_bytes(random));
        let claim = Self::take(folder.join(format!("{key}.json")))?
            .ok_or_else(|| io::Error::other("the window's key is taken"))?;
        Ok((key, claim, None))
    }

    fn take(path: PathBuf) -> io::Result<Option<Self>> {
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .mode(0o600)
            .open(path.with_extension("lock"))?;
        match file.try_lock() {
            Ok(()) => Ok(Some(Self { path, _lock: file })),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(error)) => Err(error),
        }
    }

    fn load(&self) -> Option<Value> {
        let mut bytes = Vec::new();
        File::open(&self.path)
            .ok()?
            .take(MOST_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .ok()?;
        (bytes.len() <= MOST_BYTES)
            .then(|| serde_json::from_slice(&bytes).ok())
            .flatten()
    }

    fn remove(&self) {
        for extension in ["json", "new", "lock"] {
            let _ = fs::remove_file(self.path.with_extension(extension));
        }
    }

    fn write(&self, value: &str) -> io::Result<()> {
        let new = self.path.with_extension("new");
        let mut file = OpenOptions::new()
            .create(true)
            .truncate(true)
            .write(true)
            .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32)
            .mode(0o600)
            .open(&new)?;
        file.write_all(value.as_bytes())?;
        file.sync_all()?;
        fs::rename(new, &self.path)
    }
}
