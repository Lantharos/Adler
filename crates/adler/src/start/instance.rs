use std::ffi::OsString;
use std::time::Duration;

use tokio::sync::mpsc;
use zbus::fdo::{RequestNameFlags, RequestNameReply};

use super::Launch;

const PATH: &str = "/com/lantharos/Adler";
const PATIENCE: Duration = Duration::from_secs(10);

/// The one running copy of a program. Starting it again hands the new launch to this one.
///
/// [`app!`](crate::app!) takes care of it for programs with one window. A program that opens a window
/// for every launch claims its name itself, and turns this off with
/// [`Builder::many_instances`](crate::Builder::many_instances).
pub struct Instance {
    launches: mpsc::UnboundedReceiver<Launch>,
    _connection: zbus::Connection,
}

struct Receiver(mpsc::UnboundedSender<Launch>);

#[zbus::interface(name = "com.lantharos.Adler")]
impl Receiver {
    fn launch(&self, arguments: Vec<String>, folder: String, token: String) {
        let _ = self.0.send(Launch::new(
            arguments.into_iter().map(OsString::from),
            folder.into(),
            Some(token).filter(|token| !token.is_empty()),
        ));
    }
}

#[zbus::proxy(
    interface = "com.lantharos.Adler",
    default_path = "/com/lantharos/Adler"
)]
trait Running {
    fn launch(&self, arguments: &[String], folder: &str, token: &str) -> zbus::Result<()>;
}

impl Instance {
    /// Claims `id` on the session bus. Gives nothing when another copy already runs, which has
    /// received `launch` by then.
    pub async fn claim(id: &str, launch: &Launch) -> zbus::Result<Option<Self>> {
        let connection = zbus::connection::Builder::session()
            .method_timeout(PATIENCE)
            .build()
            .await?;
        Self::claim_on(&connection, id, launch).await
    }

    pub(crate) async fn claim_on(
        connection: &zbus::Connection,
        id: &str,
        launch: &Launch,
    ) -> zbus::Result<Option<Self>> {
        let (send, launches) = mpsc::unbounded_channel();
        connection.object_server().at(PATH, Receiver(send)).await?;
        loop {
            let reply = match connection
                .request_name_with_flags(id, RequestNameFlags::DO_NOT_QUEUE)
                .await
            {
                Ok(reply) => reply,
                Err(zbus::Error::NameTaken) => RequestNameReply::Exists,
                Err(error) => return Err(error),
            };
            if matches!(
                reply,
                RequestNameReply::PrimaryOwner | RequestNameReply::AlreadyOwner
            ) {
                return Ok(Some(Self {
                    launches,
                    _connection: connection.clone(),
                }));
            }
            let running = RunningProxy::new(connection, id.to_owned()).await?;
            let handed = running
                .launch(
                    &launch.arguments,
                    &launch.folder.to_string_lossy(),
                    launch.token.as_deref().unwrap_or_default(),
                )
                .await;
            match handed {
                Ok(()) => return Ok(None),
                Err(error) if left(&error) => continue,
                Err(error) => return Err(error),
            }
        }
    }

    /// Waits for the program to be started again.
    pub async fn next(&mut self) -> Launch {
        match self.launches.recv().await {
            Some(launch) => launch,
            None => std::future::pending().await,
        }
    }
}

/// Whether the copy that had the name quit before it could answer.
fn left(error: &zbus::Error) -> bool {
    matches!(
        error,
        zbus::Error::MethodError(name, ..)
            if matches!(
                name.as_str(),
                "org.freedesktop.DBus.Error.ServiceUnknown"
                    | "org.freedesktop.DBus.Error.NameHasNoOwner"
                    | "org.freedesktop.DBus.Error.NoReply"
            )
    )
}
