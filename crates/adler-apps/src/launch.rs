use std::env;
use std::ffi::CStr;
use std::fmt::Write as _;
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, BorrowedFd, RawFd};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::RwLock;
use std::thread;

use adler_scopes::Scopes;
use rustix::fs::{Mode, OFlags};
use rustix::io::retry_on_intr;
use rustix::process::{Pid, PidfdFlags, getpid, pidfd_open, setsid};
use zbus::Connection;

use crate::defaults::handler;
use crate::{Apps, programs};

const UNKNOWN: &str = "org.freedesktop.Unknown";
const OOM_SCORE_FILE: &CStr = c"/proc/self/oom_score_adj";
const OOM_SCORE: &[u8] = b"200";
const DISPLAY: &str = "WAYLAND_DISPLAY";
const RESTORE_WINDOWS: &str = "SABINE_RESTORE_WINDOWS";
const OWN_IDS: &str = "com.lantharos.";
const OWN_PROGRAMS: [&str; 2] = [
    "/usr/lib/luft/apps/com.lantharos.",
    "/usr/lib/sabine/com.lantharos.",
];
const OWN_PATH: &str = "/usr/local/bin:/usr/bin";
const OWN_LAUNCHER: &str = "/usr/libexec/luft-launch";

static LAUNCH_ENVIRONMENT: RwLock<Vec<(String, String)>> = RwLock::new(Vec::new());

#[derive(Clone, Default)]
pub(crate) struct Handed {
    pub(crate) token: Option<String>,
    pub(crate) windows: Option<String>,
}

impl Handed {
    pub(crate) fn token(token: Option<&str>) -> Self {
        Self {
            token: token.map(str::to_owned),
            windows: None,
        }
    }
}

pub(crate) fn is_own(app_id: &str) -> bool {
    app_id.starts_with(OWN_IDS)
}

fn own_program(app_id: &str, program: &str) -> Option<PathBuf> {
    let named = is_own(app_id);
    let found = named
        .then(|| programs::find(program, &programs::folders(OWN_PATH)))
        .flatten()
        .or_else(|| programs::find(program, &programs::path_folders()))?;
    let own = named
        || found.canonicalize().is_ok_and(|program| {
            OWN_PROGRAMS
                .iter()
                .any(|own| program.to_string_lossy().starts_with(own))
        });
    own.then_some(found)
}

pub fn set_launch_environment(variables: Vec<(String, String)>) {
    *LAUNCH_ENVIRONMENT.write().expect("never poisoned") = variables;
}

pub fn spawn(command: &[String]) {
    let Some((program, arguments)) = command.split_first() else {
        return;
    };
    let beside = env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.join(program)))
        .filter(|path| !program.contains('/') && path.is_file());
    let mut command = Command::new(beside.unwrap_or_else(|| PathBuf::from(program)));
    command.args(arguments).stdin(Stdio::null());
    share_environment(&mut command, &Handed::default());
    let started = start_detached(&mut command);
    report(&command, started);
}

pub fn run(command: &[String], token: Option<&str>) {
    start(UNKNOWN, None, command, None, Handed::token(token));
}

pub fn open(uri: &str, token: Option<&str>) {
    match handler(uri) {
        Some(app) => Apps::default().launch(&app, None, &[uri.to_owned()], token),
        None => run(&["gio", "open", "--", uri].map(str::to_owned), token),
    }
}

pub(crate) fn start(
    app_id: &str,
    name: Option<&str>,
    command: &[String],
    folder: Option<&Path>,
    handed: Handed,
) {
    let Some((program, arguments)) = command.split_first() else {
        return;
    };
    let own_program = own_program(app_id, program);
    let own = own_program.is_some();
    let mut command = Command::new(program);
    if let Some(program) = own_program {
        command = Command::new(OWN_LAUNCHER);
        command.arg(program);
    }
    command.args(arguments).stdin(Stdio::null());
    if let Some(folder) = folder {
        command.current_dir(folder);
    }
    let app = escaped(app_id);
    let description = name.unwrap_or(program).to_owned();
    thread::spawn(move || {
        let scopes = zbus::block_on(async {
            let scopes = Scopes::on(Connection::session().await?).await?;
            let environment = scopes.environment().await?;
            zbus::Result::Ok((scopes, environment))
        });
        let started = match scopes {
            Ok((scopes, environment)) => {
                use_environment(&mut command, &environment, own);
                share_environment(&mut command, &handed);
                start_in_scope(&mut command, &scopes, &app, &description)
            }
            Err(error) => {
                eprintln!("adler: {description} runs without a scope: {error}");
                share_environment(&mut command, &handed);
                start_detached(&mut command)
            }
        };
        report(&command, started);
    });
}

fn use_environment(command: &mut Command, environment: &[String], only_shared: bool) {
    let variables = environment
        .iter()
        .filter_map(|entry| entry.split_once('='))
        .filter(|(name, _)| !only_shared || env::var_os(name).is_some());
    command.env_clear().envs(variables);
    if let Some(display) = env::var_os(DISPLAY) {
        command.env(DISPLAY, display);
    }
}

fn share_environment(command: &mut Command, handed: &Handed) {
    let shared = LAUNCH_ENVIRONMENT.read().expect("never poisoned");
    command.envs(shared.iter().map(|(name, value)| (name, value)));
    if let Some(token) = &handed.token {
        command
            .env("XDG_ACTIVATION_TOKEN", token)
            .env("DESKTOP_STARTUP_ID", token);
    }
    if let Some(windows) = &handed.windows {
        command.env(RESTORE_WINDOWS, windows);
    } else {
        command.env_remove(RESTORE_WINDOWS);
    }
}

fn report(command: &Command, started: io::Result<()>) {
    if let Err(error) = started {
        eprintln!(
            "adler: couldn't start {}: {error}",
            command.get_program().display()
        );
    }
}

fn start_detached(command: &mut Command) -> io::Result<()> {
    unsafe {
        command.pre_exec(detach);
    }
    command.spawn()?.wait()?;
    Ok(())
}

fn detach() -> io::Result<()> {
    match unsafe { libc::fork() } {
        -1 => Err(io::Error::last_os_error()),
        0 => {
            setsid()?;
            Ok(())
        }
        _ => unsafe { libc::_exit(0) },
    }
}

fn start_in_scope(
    command: &mut Command,
    scopes: &Scopes,
    app: &str,
    description: &str,
) -> io::Result<()> {
    let (mut told, tell) = io::pipe()?;
    let (gate, mut opener) = io::pipe()?;
    let (telling, waiting, opening) = (tell.as_raw_fd(), gate.as_raw_fd(), opener.as_raw_fd());
    unsafe {
        command.pre_exec(move || {
            detach()?;
            libc::close(opening);
            wait_for_scope(telling, waiting)
        });
    }
    thread::scope(|scope| {
        scope.spawn(move || {
            let mut pid = [0; size_of::<i32>()];
            if told.read_exact(&mut pid).is_ok() {
                let pid = i32::from_ne_bytes(pid);
                if let Err(error) = move_to_scope(scopes, pid, app, description) {
                    eprintln!("adler: {description} runs without a scope: {error}");
                }
                let _ = opener.write_all(&[0]);
            }
        });
        let started = command.spawn();
        drop(tell);
        started?.wait()?;
        Ok(())
    })
}

fn wait_for_scope(tell: RawFd, gate: RawFd) -> io::Result<()> {
    let score = rustix::fs::open(OOM_SCORE_FILE, OFlags::WRONLY, Mode::empty())?;
    rustix::io::write(score, OOM_SCORE)?;
    let (tell, gate) = unsafe { (BorrowedFd::borrow_raw(tell), BorrowedFd::borrow_raw(gate)) };
    rustix::io::write(tell, &getpid().as_raw_pid().to_ne_bytes())?;
    retry_on_intr(|| rustix::io::read(gate, &mut [0; 1]))?;
    Ok(())
}

fn move_to_scope(scopes: &Scopes, pid: i32, app: &str, description: &str) -> zbus::Result<()> {
    let process = pidfd_open(
        Pid::from_raw(pid).expect("a running process"),
        PidfdFlags::empty(),
    )
    .map_err(io::Error::from)?;
    let name = format!("app-luft-{app}-{pid}.scope");
    match zbus::block_on(scopes.start(&name, description, &process))? {
        true => Ok(()),
        false => Err(zbus::Error::Failure(format!("{name} didn't start"))),
    }
}

fn escaped(app_id: &str) -> String {
    app_id
        .bytes()
        .enumerate()
        .fold(String::new(), |mut escaped, (index, byte)| {
            if byte.is_ascii_alphanumeric()
                || matches!(byte, b':' | b'_')
                || (byte == b'.' && index > 0)
            {
                escaped.push(char::from(byte));
            } else {
                let _ = write!(escaped, "\\x{byte:02x}");
            }
            escaped
        })
}

#[cfg(test)]
mod tests {
    use super::escaped;

    #[test]
    fn names_a_scope_the_way_systemd_escapes() {
        assert_eq!(escaped("com.lantharos.settings"), "com.lantharos.settings");
        assert_eq!(
            escaped("org.example.Some-App 2"),
            "org.example.Some\\x2dApp\\x202"
        );
    }
}
