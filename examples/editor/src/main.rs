mod code;

use std::path::PathBuf;

use adler::edit::{Document, Indent, Manners};
use adler::{App, FileDialog, State, Topic, command};

/// What is open.
static PAGE: Topic<Page> = Topic::new("page").from_setup();

#[adler::data]
#[derive(Clone)]
struct Page {
    document: Document,
    /// The file it is from, once there is one.
    file: Option<PathBuf>,
}

/// Opens a file, or lets the person choose one.
#[command]
async fn open(app: App, document: State<Document>, file: Option<PathBuf>) -> adler::Result {
    let file = match file {
        Some(file) => Some(file),
        None => app.choose_file(FileDialog::new()).await?,
    };
    let Some(file) = file else {
        return Ok(());
    };
    let (path, document) = (file.clone(), Document::clone(&document));
    let opened = document.clone();
    adler::blocking(move || std::fs::read_to_string(path).map(|text| opened.open(&text))).await?;
    let file = Some(file);
    app.send(&PAGE, &Page { document, file });
    Ok(())
}

/// Writes the document to its file, or to one the person chooses if it has none yet.
#[command]
async fn save(app: App, document: State<Document>, file: Option<PathBuf>) -> adler::Result {
    let file = match file {
        Some(file) => Some(file),
        None => app.choose_save_path(FileDialog::new()).await?,
    };
    if let Some(file) = file {
        let (path, document) = (file.clone(), Document::clone(&document));
        let saved = document.clone();
        adler::blocking(move || saved.save(|text| std::fs::write(path, text))).await?;
        let file = Some(file);
        app.send(&PAGE, &Page { document, file });
    }
    Ok(())
}

fn main() -> adler::Result {
    adler::app!()
        .commands(adler::commands![open, save])
        .topics(adler::topics![PAGE])
        .setup(|app| {
            let document = Document::new("");
            document.set_manners(Manners {
                indent: Some(Indent::Spaces(4)),
                close_brackets: true,
                comment: Some("//".into()),
                ..Manners::default()
            });
            document.highlight_with(code::Code);
            app.send(
                &PAGE,
                &Page {
                    document: document.clone(),
                    file: None,
                },
            );
            app.manage(document);
            Ok(())
        })
        .run()
}
