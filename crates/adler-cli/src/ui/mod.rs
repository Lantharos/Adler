mod cargo;
mod step;

use std::{io::IsTerminal, path::Path, sync::LazyLock, time::Duration};

use console::style;

pub use cargo::build;
pub use step::{Step, tool};

/// Whether steps are drawn in place. Pipes, CI logs and dumb terminals get plain lines.
static LIVE: LazyLock<bool> = LazyLock::new(|| {
    std::io::stderr().is_terminal()
        && std::env::var_os("CI").is_none()
        && std::env::var("TERM").map_or(true, |term| term != "dumb")
});

pub fn duration(elapsed: Duration) -> String {
    let seconds = elapsed.as_secs_f64();
    if seconds < 1.0 {
        format!("{} ms", elapsed.as_millis())
    } else if seconds < 10.0 {
        format!("{seconds:.1} s")
    } else if seconds < 60.0 {
        format!("{seconds:.0} s")
    } else {
        format!("{}m {:02}s", elapsed.as_secs() / 60, elapsed.as_secs() % 60)
    }
}

pub fn size(bytes: u64) -> String {
    match bytes {
        0..1_000 => format!("{bytes} B"),
        1_000..1_000_000 => format!("{} KB", bytes / 1_000),
        _ => format!("{:.1} MB", bytes as f64 / 1e6),
    }
}

/// `path` from the working directory when it's inside it, as people type it.
pub fn shown(path: &Path) -> String {
    std::env::current_dir()
        .ok()
        .and_then(|here| path.strip_prefix(here).ok())
        .map_or_else(
            || path.display().to_string(),
            |path| path.display().to_string(),
        )
}

pub fn error(message: &str) {
    let (first, rest) = message.split_once('\n').unwrap_or((message, ""));
    eprintln!("{} {first}", style("error:").for_stderr().red().bold());
    if !rest.is_empty() {
        eprintln!("{rest}");
    }
}

pub fn done(message: &str) {
    eprintln!("{} {message}", style("✓").for_stderr().green());
}

/// What was done, and how long it took.
pub fn took(did: &str, elapsed: Duration) {
    let time = style(format!("in {}", duration(elapsed)))
        .for_stderr()
        .dim();
    done(&format!("{did} {time}"));
}

/// Something worth knowing below what it's about.
pub fn hint(message: &str) {
    eprintln!("  {}", style(message).for_stderr().dim());
}
