use std::cell::{Ref, RefCell};
use std::path::PathBuf;
use std::{fs, io};

#[adler::data]
pub struct Task {
    pub id: u32,
    pub title: String,
    pub done: bool,
}

/// The tasks, kept in a file of their own.
pub struct Tasks {
    file: PathBuf,
    all: RefCell<Vec<Task>>,
}

impl Tasks {
    pub fn open(folder: PathBuf) -> adler::Result<Self> {
        fs::create_dir_all(&folder)?;
        let file = folder.join("tasks.json");
        let all = match fs::read(&file) {
            Ok(text) => serde_json::from_slice(&text)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => Vec::new(),
            Err(error) => return Err(error.into()),
        };
        Ok(Self {
            file,
            all: RefCell::new(all),
        })
    }

    pub fn all(&self) -> Ref<'_, Vec<Task>> {
        self.all.borrow()
    }

    pub fn add(&self, title: String) -> adler::Result {
        self.change(|all| {
            let id = all.iter().map(|task| task.id + 1).max().unwrap_or(0);
            all.insert(0, Task { id, title, done: false });
        })
    }

    pub fn set_done(&self, id: u32, done: bool) -> adler::Result {
        self.change(|all| {
            for task in all.iter_mut().filter(|task| task.id == id) {
                task.done = done;
            }
        })
    }

    pub fn clear_done(&self) -> adler::Result {
        self.change(|all| all.retain(|task| !task.done))
    }

    fn change(&self, change: impl FnOnce(&mut Vec<Task>)) -> adler::Result {
        change(&mut self.all.borrow_mut());
        fs::write(&self.file, serde_json::to_vec(&*self.all())?)?;
        Ok(())
    }
}
