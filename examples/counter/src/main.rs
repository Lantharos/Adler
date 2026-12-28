use adler::{AppOptions, Role, run_script};

fn main() -> Result<(), adler::Error> {
    run_script(
        AppOptions {
            role: Role::Toplevel {
                tag: None,
                title: "Counter".into(),
                app_id: "com.lantharos.AdlerCounter".into(),
            },
            width: 420,
            height: 260,
            list_toplevels: false,
            reopen_lost: false,
        },
        adler::interface!("main"),
        Vec::new(),
    )
}
