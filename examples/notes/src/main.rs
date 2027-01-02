mod notes;

use std::path::PathBuf;

use adler::{App, State, Topic, command};

use notes::{Note, Notes};

/// Every note, newest first.
static NOTES: Topic<[Note]> = Topic::new("notes").from_setup();

/// Puts a note at the top.
#[command]
fn add(app: App, notes: State<Notes>, text: String) -> adler::Result<Note> {
    let note = notes.add(text)?;
    app.send(&NOTES, &notes.all());
    Ok(note)
}

#[command]
fn remove(app: App, notes: State<Notes>, id: u32) -> adler::Result {
    notes.remove(id)?;
    app.send(&NOTES, &notes.all());
    Ok(())
}

/// Makes a note of each file, and says how many there are so far.
#[command]
async fn take_in(
    app: App,
    notes: State<Notes>,
    files: Vec<PathBuf>,
    progress: adler::Channel<u32>,
) -> adler::Result {
    for (done, file) in (1..).zip(files) {
        let text = adler::blocking(move || {
            std::fs::read_to_string(&file).map_err(|error| format!("{}: {error}", file.display()))
        })
        .await?;
        notes.add(text)?;
        app.send(&NOTES, &notes.all());
        progress.send(done);
    }
    Ok(())
}

fn main() -> adler::Result {
    adler::app!()
        .commands(adler::commands![add, remove, take_in])
        .topics(adler::topics![NOTES])
        .setup(|app| {
            let notes = Notes::open(app.data_folder()?)?;
            app.send(&NOTES, &notes.all());
            app.manage(notes);
            Ok(())
        })
        .run()
}
