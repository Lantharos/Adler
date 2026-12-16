use adler::{AppOptions, Role, run_script};

fn main() -> Result<(), adler::Error> {
    run_script(
        AppOptions {
            role: Role::Toplevel {
                title: "Counter".into(),
                app_id: "com.lantharos.AdlerCounter".into(),
            },
            width: 420,
            height: 260,
            list_toplevels: false,
            reopen_lost: false,
        },
        include_str!(concat!(env!("OUT_DIR"), "/main.js")),
        Vec::new(),
    )
}
