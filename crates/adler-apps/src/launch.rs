use std::env;
use std::ffi::CStr;
use std::fmt::Write as _;
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, BorrowedFd, RawFd};
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::RwLock;
use std::thread;

use adler_scopes::Scopes;
use rustix::fs::{Mode, OFlags};
use rustix::io::retry_on_intr;
use rustix::process::{Pid, PidfdFlags, getpid, pidfd_open, setsid};
use zbus::Connection;

const UNKNOWN: &str = "org.freedesktop.Unknown";
const OOM_SCORE_FILE: &CStr = c"/proc/self/oom_score_adj";
const OOM_SCORE: &[u8] = b"200";

static LAUNCH_ENVIRONMENT: RwLock<Vec<(String, String)>> = RwLock::new(Vec::new());

pub fn set_launch_environment(variables: Vec<(String, String)>) {
    *LAUNCH_ENVIRONMENT.write().expect("never poisoned") = variables;
}

pub fn spawn(command: &[String]) {
    let Some(mut command) = prepare(command, None) else {
        return;
    };
    unsafe {
        command.pre_exec(detach);
    }
    let started = command.spawn().and_then(|mut child| child.wait());
    report(&command, started);
}

pub fn run(command: &[String], token: Option<&str>) {
    start(UNKNOWN, None, command, token);
}

pub fn open(uri: &str, token: Option<&str>) {
    let command = ["gio", "open", "--", uri].map(str::to_owned);
    run(&command, token);
}

pub(crate) fn start(app_id: &str, name: Option<&str>, command: &[String], token: Option<&str>) {
    let Some(mut prepared) = prepare(command, token) else {
        return;
    };
    let app = escaped(app_id);
    let description = name.unwrap_or(&command[0]).to_owned();
    thread::spawn(move || {
        let started = start_in_scope(&mut prepared, &app, &description);
        report(&prepared, started);
    });
}

fn prepare(command: &[String], token: Option<&str>) -> Option<Command> {
    let (program, arguments) = command.split_first()?;
    let beside = env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.join(program)))
        .filter(|path| !program.contains('/') && path.is_file());
    let mut command = Command::new(beside.unwrap_or_else(|| PathBuf::from(program)));
    command
        .args(arguments)
        .envs(
            LAUNCH_ENVIRONMENT
                .read()
                .expect("never poisoned")
                .iter()
                .map(|(name, value)| (name, value)),
        )
        .stdin(Stdio::null());
    if let Some(token) = token {
        command
            .env("XDG_ACTIVATION_TOKEN", token)
            .env("DESKTOP_STARTUP_ID", token);
    }
    Some(command)
}

fn report<T>(command: &Command, started: io::Result<T>) {
    if let Err(error) = started {
        eprintln!(
            "adler: couldn't start {}: {error}",
            command.get_program().display()
        );
    }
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

fn start_in_scope(command: &mut Command, app: &str, description: &str) -> io::Result<()> {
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
                if let Err(error) = move_to_scope(i32::from_ne_bytes(pid), app, description) {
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

fn move_to_scope(pid: i32, app: &str, description: &str) -> zbus::Result<()> {
    let process = pidfd_open(
        Pid::from_raw(pid).expect("a running process"),
        PidfdFlags::empty(),
    )
    .map_err(io::Error::from)?;
    zbus::block_on(async {
        let scopes = Scopes::on(Connection::session().await?).await?;
        let name = format!("app-luft-{app}-{pid}.scope");
        match scopes.start(&name, description, &process).await? {
            true => Ok(()),
            false => Err(zbus::Error::Failure(format!("{name} didn't start"))),
        }
    })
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
