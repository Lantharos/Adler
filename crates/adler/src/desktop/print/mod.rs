mod pdf;

use std::fs::File;
use std::io::{Seek, Write};
use std::path::PathBuf;

use rustix::fs::{MemfdFlags, memfd_create};
use thermal_desktop::printing::PrintSession;

use crate::{App, Result};

/// Something to print.
pub struct Print {
    title: Option<String>,
    what: What,
}

enum What {
    Pdf(PathBuf),
    Pictures(Vec<PathBuf>),
}

impl Print {
    /// A PDF file as it is.
    pub fn pdf(file: impl Into<PathBuf>) -> Self {
        Self::of(What::Pdf(file.into()))
    }

    /// PNG, JPEG or WebP pictures, each on a page of its own and as large as fits.
    pub fn pictures(files: impl IntoIterator<Item = impl Into<PathBuf>>) -> Self {
        Self::of(What::Pictures(files.into_iter().map(Into::into).collect()))
    }

    /// What the printer's queue calls it, which is the first file's name otherwise.
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    fn of(what: What) -> Self {
        Self { title: None, what }
    }
}

impl App {
    /// Shows the desktop's print dialog, and prints. Answers whether the person did.
    pub async fn print(&self, print: Print) -> Result<bool> {
        let files = match &print.what {
            What::Pdf(file) => std::slice::from_ref(file),
            What::Pictures(files) => files,
        };
        let first = files.first().ok_or("there is nothing to print")?;
        let title = print.title.clone().unwrap_or_else(|| {
            let name = first.file_name().unwrap_or_default();
            name.to_string_lossy().into_owned()
        });
        let session = PrintSession::open(&self.requester()).await?;
        match print.what {
            What::Pdf(file) => Ok(session.print(&title, &File::open(file)?, None).await?),
            What::Pictures(files) => {
                let Some(prepared) = session.prepare(&title, false).await? else {
                    return Ok(false);
                };
                let token = prepared.token;
                let document = crate::blocking(move || {
                    let document = pdf::pages(&files, &prepared)?;
                    let mut file = File::from(memfd_create("print", MemfdFlags::CLOEXEC)?);
                    file.write_all(&document)?;
                    file.rewind()?;
                    Ok::<_, crate::Error>(file)
                })
                .await?;
                Ok(session.print(&title, &document, Some(token)).await?)
            }
        }
    }
}
