use std::cell::{Ref, RefCell};
use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;

/// Something worth keeping.
#[adler::data]
#[derive(Clone)]
pub struct Note {
    pub id: u32,
    pub text: String,
}

pub struct Notes {
    path: PathBuf,
    all: RefCell<Vec<Note>>,
}

impl Notes {
    pub fn open(folder: PathBuf) -> adler::Result<Self> {
        let path = folder.join("notes.json");
        let all = match fs::read(&path) {
            Ok(json) => serde_json::from_slice(&json)?,
            Err(error) if error.kind() == ErrorKind::NotFound => Vec::new(),
            Err(error) => return Err(error.into()),
        };
        Ok(Self {
            path,
            all: RefCell::new(all),
        })
    }

    pub fn all(&self) -> Ref<'_, [Note]> {
        Ref::map(self.all.borrow(), Vec::as_slice)
    }

    pub fn as_text(&self) -> String {
        self.all()
            .iter()
            .map(|note| format!("{}\n", note.text))
            .collect()
    }

    pub fn add(&self, text: String) -> adler::Result<Note> {
        let text = text.trim().to_owned();
        if text.is_empty() {
            return Err("There is nothing to note down".into());
        }
        let id = self.all().iter().map(|note| note.id).max().unwrap_or(0) + 1;
        let note = Note { id, text };
        self.all.borrow_mut().insert(0, note.clone());
        self.save()?;
        Ok(note)
    }

    pub fn remove(&self, id: u32) -> adler::Result {
        self.all.borrow_mut().retain(|note| note.id != id);
        self.save()
    }

    fn save(&self) -> adler::Result {
        let new = self.path.with_extension("new");
        fs::write(&new, serde_json::to_vec_pretty(&*self.all())?)?;
        Ok(fs::rename(new, &self.path)?)
    }
}
