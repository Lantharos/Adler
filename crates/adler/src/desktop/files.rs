use std::path::PathBuf;

use thermal_desktop::files::{FileChoice, choose};
pub use thermal_desktop::files::{FileDialog, FileFilter};
use thermal_desktop::shell::Requester;

use crate::{App, Result};

/// The desktop's dialogs for files, which open over the window. They give nothing when the person
/// cancels, and a sandboxed app can use what was chosen.
impl App {
    pub async fn choose_file(&self, dialog: FileDialog) -> Result<Option<PathBuf>> {
        self.choose_one(dialog, FileChoice::File).await
    }

    pub async fn choose_files(&self, dialog: FileDialog) -> Result<Option<Vec<PathBuf>>> {
        self.choose(dialog, FileChoice::Files).await
    }

    pub async fn choose_folder(&self, dialog: FileDialog) -> Result<Option<PathBuf>> {
        self.choose_one(dialog, FileChoice::Folder).await
    }

    /// Asks where to save a file. The desktop has asked already if there is one to replace.
    pub async fn choose_save_path(&self, dialog: FileDialog) -> Result<Option<PathBuf>> {
        self.choose_one(dialog, FileChoice::Save).await
    }

    async fn choose_one(&self, dialog: FileDialog, choice: FileChoice) -> Result<Option<PathBuf>> {
        let chosen = self.choose(dialog, choice).await?;
        Ok(chosen.and_then(|paths| paths.into_iter().next()))
    }

    pub(super) async fn choose(
        &self,
        dialog: FileDialog,
        choice: FileChoice,
    ) -> Result<Option<Vec<PathBuf>>> {
        Ok(choose(&dialog, choice, &self.requester()).await?)
    }

    pub(super) fn requester(&self) -> Requester {
        Requester {
            app_id: Some(self.id().to_owned()),
            parent: self.portal_parent(),
            activation_token: None,
        }
    }
}
