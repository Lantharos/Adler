use adler::{AppOptions, run_script};

fn main() -> Result<(), adler::Error> {
    run_script(
        AppOptions {
            title: "Counter".into(),
            app_id: "com.lantharos.AdlerCounter".into(),
            width: 420,
            height: 260,
        },
        include_str!(concat!(env!("OUT_DIR"), "/main.js")),
    )
}
