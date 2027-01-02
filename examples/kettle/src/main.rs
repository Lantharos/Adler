//! Times the tea, also while its window is closed.

use std::cell::RefCell;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use adler::{App, Notification, Saved, Topic, Tray, TrayItem, command};
use tokio::task::AbortHandle;

/// When the tea is ready, in milliseconds since 1970, while there is some.
static READY: Topic<Option<f64>> = Topic::new("ready").from_setup();

/// How the person likes it.
static TASTE: Saved<Taste> = Saved::new("taste");

#[adler::data]
#[derive(Clone)]
struct Taste {
    minutes: u32,
}

impl Default for Taste {
    fn default() -> Self {
        Self { minutes: 4 }
    }
}

/// The tea that is in, if there is some.
#[derive(Default)]
struct Kettle(RefCell<Option<AbortHandle>>);

/// Puts the tea in, for as long as the person likes it.
#[command]
fn start(app: App) {
    brew(&app, app.saved(&TASTE).minutes);
}

/// Takes it out early.
#[command]
fn stop(app: App) {
    take_out(&app);
}

#[command]
fn like_it(app: App, minutes: u32) {
    app.change(&TASTE, |taste| taste.minutes = minutes.clamp(1, 15));
    show_tray(&app);
}

fn brew(app: &App, minutes: u32) {
    take_out(app);
    let wait = Duration::from_secs(60) * minutes;
    let here = app.clone();
    let brewing = adler::spawn(async move {
        tokio::time::sleep(wait).await;
        take_out(&here);
        here.notify(
            Notification::new("The tea is ready").button("One more minute", |app| brew(app, 1)),
        );
    });
    *app.state::<Kettle>().0.borrow_mut() = Some(brewing.abort_handle());
    let ready = SystemTime::now() + wait;
    let ready = ready.duration_since(UNIX_EPOCH).unwrap_or_default();
    app.send(&READY, &Some(ready.as_millis() as f64));
    show_tray(app);
}

fn take_out(app: &App) {
    if let Some(brewing) = app.state::<Kettle>().0.take() {
        brewing.abort();
    }
    app.send(&READY, &None);
    show_tray(app);
}

fn show_tray(app: &App) {
    let minutes = app.saved(&TASTE).minutes;
    let brewing = app.state::<Kettle>().0.borrow().is_some();
    let tea = match brewing {
        true => TrayItem::new("Take it out", take_out),
        false => TrayItem::new(format!("Start, {minutes} min"), move |app| {
            brew(app, minutes)
        }),
    };
    app.show_tray(Tray::new().tooltip("Kettle").menu([
        tea,
        TrayItem::separator(),
        TrayItem::check(
            "Start when I sign in",
            app.starts_at_sign_in(),
            |app, start| {
                let app = app.clone();
                adler::spawn(async move {
                    if let Err(error) = app.start_at_sign_in(start).await {
                        app.notify(
                            Notification::new("Kettle can't start by itself")
                                .body(error.to_string()),
                        );
                    }
                    show_tray(&app);
                });
            },
        ),
        TrayItem::new("Quit", App::quit),
    ]));
}

fn main() -> adler::Result {
    adler::app!()
        .commands(adler::commands![start, stop, like_it])
        .topics(adler::topics![READY, TASTE])
        .setup(|app| {
            app.manage(Kettle::default());
            take_out(&app);
            if app
                .launch()
                .arguments
                .iter()
                .any(|argument| argument == "--background")
            {
                app.hide();
            }
            Ok(())
        })
        .run()
}
