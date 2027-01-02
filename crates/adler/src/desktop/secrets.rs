use thermal_desktop::secrets;

use crate::{App, Result};

/// Passwords and keys the app keeps in the person's keyring, each under a name.
///
/// ```
/// # async fn sign_in(app: &adler::App) -> adler::Result {
/// app.secrets().set("token", "s3cret").await?;
/// let token = app.secrets().get("token").await?;
/// # Ok(()) }
/// ```
pub struct Secrets<'a> {
    app_id: &'a str,
}

impl Secrets<'_> {
    pub async fn get(&self, name: &str) -> Result<Option<String>> {
        Ok(secrets::get(self.app_id, name).await?)
    }

    pub async fn set(&self, name: &str, value: &str) -> Result {
        Ok(secrets::set(self.app_id, name, value).await?)
    }

    /// Forgets a secret. Answers whether there was one.
    pub async fn remove(&self, name: &str) -> Result<bool> {
        Ok(secrets::delete(self.app_id, name).await?)
    }
}

impl App {
    /// The app's own part of the person's keyring.
    pub fn secrets(&self) -> Secrets<'_> {
        Secrets { app_id: self.id() }
    }
}
