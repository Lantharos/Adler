mod tasks;

use adler::{App, State, Topic, command};
use tasks::{Task, Tasks};

/// Every task, the newest first.
static TASKS: Topic<[Task]> = Topic::new("tasks").from_setup();

#[command]
fn add(app: App, tasks: State<Tasks>, title: String) -> adler::Result {
    tasks.add(title)?;
    app.send(&TASKS, &tasks.all());
    Ok(())
}

#[command]
fn set_done(app: App, tasks: State<Tasks>, id: u32, done: bool) -> adler::Result {
    tasks.set_done(id, done)?;
    app.send(&TASKS, &tasks.all());
    Ok(())
}

#[command]
fn clear_done(app: App, tasks: State<Tasks>) -> adler::Result {
    tasks.clear_done()?;
    app.send(&TASKS, &tasks.all());
    Ok(())
}

fn main() -> adler::Result {
    adler::app!()
        .plugin(kontur::plugin)
        .commands(adler::commands![add, set_done, clear_done])
        .topics(adler::topics![TASKS])
        .setup(|app| {
            let tasks = app.manage(Tasks::open(app.data_folder()?)?);
            app.send(&TASKS, &tasks.all());
            Ok(())
        })
        .run()
}
