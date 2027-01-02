//! The commands behind what the interface itself can ask of the desktop.

use std::future::Future;
use std::path::PathBuf;

use adler_shell::Call;
use serde::Deserialize;
use thermal_desktop::files::FileChoice;

use super::{FileDialog, FileFilter, Notification, Print, Urgency};
use crate::app::json;
use crate::commands::{Answer, Arguments, Working};
use crate::{App, Channel, Result};

/// The number of the button that was pressed, if it was one, and what was written.
type Pressed = (Option<u32>, Option<String>);

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Wanted {
    File,
    Files,
    Folder,
    Save,
}

#[derive(Deserialize)]
struct Dialog {
    #[serde(default)]
    title: String,
    accept: Option<String>,
    filters: Vec<(String, Vec<String>)>,
    folder: Option<PathBuf>,
    name: Option<String>,
}

#[derive(Deserialize)]
struct Shown {
    title: String,
    body: Option<String>,
    id: Option<String>,
    icon: Option<PathBuf>,
    image: Option<PathBuf>,
    urgency: Option<String>,
    #[serde(default)]
    silent: bool,
    buttons: Vec<String>,
    reply: Option<(String, String)>,
}

/// Does what one of Adler's own commands asks for, or gives the name of an unknown one back.
pub(crate) fn answer(app: &App, call: Call) -> Result<Working, String> {
    let name = call.name.clone();
    let mut arguments = Arguments::new(call);
    let working = match name.as_str() {
        "adler.choose" => choose(app, &mut arguments),
        "adler.print" => print(app, &mut arguments),
        "adler.notify" => notify(app, &mut arguments),
        "adler.close-notification" => arguments
            .value::<String>("id")
            .map(|id| app.close_notification(&id))
            .map(done),
        "adler.present" => {
            app.present();
            Ok(done(()))
        }
        _ => return Err(name),
    };
    Ok(working.unwrap_or_else(|error| Working::Done(Err(error))))
}

fn done((): ()) -> Working {
    Working::Done(Ok(adler_shell::Payload::Json("null".into())))
}

fn waiting<T: serde::Serialize>(work: impl Future<Output = Result<T>> + 'static) -> Working {
    Working::Waiting(Box::pin(async move {
        let answer: Answer = match work.await {
            Ok(value) => Ok(adler_shell::Payload::Json(json(&value))),
            Err(error) => Err(error.to_string()),
        };
        answer
    }))
}

fn choose(app: &App, arguments: &mut Arguments) -> Result<Working, String> {
    let choice = match arguments.value("what")? {
        Wanted::File => FileChoice::File,
        Wanted::Files => FileChoice::Files,
        Wanted::Folder => FileChoice::Folder,
        Wanted::Save => FileChoice::Save,
    };
    let asked: Dialog = arguments.value("dialog")?;
    let dialog = FileDialog {
        title: asked.title,
        accept: asked.accept,
        filters: asked
            .filters
            .into_iter()
            .map(|(name, extensions)| FileFilter { name, extensions })
            .collect(),
        folder: asked.folder,
        name: asked.name,
    };
    let app = app.clone();
    Ok(waiting(async move { app.choose(dialog, choice).await }))
}

fn print(app: &App, arguments: &mut Arguments) -> Result<Working, String> {
    let title: Option<String> = arguments.value("title")?;
    let mut print = match arguments.value::<Option<PathBuf>>("pdf")? {
        Some(file) => Print::pdf(file),
        None => Print::pictures(arguments.value::<Vec<PathBuf>>("pictures")?),
    };
    if let Some(title) = title {
        print = print.title(title);
    }
    let app = app.clone();
    Ok(waiting(async move { app.print(print).await }))
}

fn notify(app: &App, arguments: &mut Arguments) -> Result<Working, String> {
    let shown: Shown = arguments.value("shown")?;
    let hear = arguments
        .value::<Option<u32>>("hear")?
        .map(|id| Channel::<Pressed>::open(app.clone(), id));
    let mut notification = Notification::new(shown.title);
    if let Some(id) = shown.id {
        notification = notification.id(id);
    }
    if let Some(body) = shown.body {
        notification = notification.body(body);
    }
    if let Some(file) = shown.icon {
        notification = notification.icon(file);
    }
    if let Some(file) = shown.image {
        notification = notification.image(file);
    }
    if let Some(urgency) = shown.urgency.as_deref().and_then(Urgency::parse) {
        notification = notification.urgency(urgency);
    }
    if shown.silent {
        notification = notification.silent();
    }
    if let Some(hear) = hear {
        let count = shown.buttons.len() as u32;
        for (button, label) in (0..).zip(shown.buttons) {
            let hear = hear.clone();
            notification = notification.button(label, move |_| hear.send((Some(button), None)));
        }
        if let Some((label, placeholder)) = shown.reply {
            let hear = hear.clone();
            notification = notification.reply(label, placeholder, move |_, text| {
                hear.send((Some(count), Some(text)));
            });
        }
        notification = notification.on_click(move |_| hear.send((None, None)));
    }
    app.notify(notification);
    Ok(done(()))
}
