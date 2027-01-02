use std::{
    os::unix::process::CommandExt,
    path::Path,
    process::{Command, ExitStatus, Stdio},
    sync::mpsc::{Receiver, Sender, channel},
    thread,
    time::Duration,
};

use rustix::process::{Pid, Signal, kill_process_group};

use thermal_apps::AppEnvironment;

use super::Event;
use crate::{build, process::with_us, project::Project};

/// How long a program has to put its things away before it's ended.
const GOODBYE: Duration = Duration::from_secs(2);

/// The app running, together with every process it starts. They end when this is dropped.
pub struct Program {
    group: Pid,
    ended: Receiver<ExitStatus>,
}

impl Program {
    pub fn start(
        project: &Project,
        program: &Path,
        arguments: &[String],
        which: u32,
        sender: Sender<Event>,
    ) -> Result<Self, String> {
        let mut command = Command::new(program);
        command
            .args(arguments)
            .env(build::INTERFACE, project.interface())
            .env(
                AppEnvironment::VARIABLE,
                AppEnvironment::Development.as_str(),
            )
            .stdin(Stdio::null())
            .process_group(0);
        let mut child = with_us(&mut command)
            .spawn()
            .map_err(|error| format!("couldn't start {}: {error}", program.display()))?;
        let group = Pid::from_child(&child);
        let (end, ended) = channel();
        thread::spawn(move || {
            let status = child.wait().expect("the program is a child of this one");
            let _ = end.send(status);
            let _ = sender.send(Event::Ended(which, status));
        });
        Ok(Self { group, ended })
    }
}

impl Drop for Program {
    fn drop(&mut self) {
        let _ = kill_process_group(self.group, Signal::TERM);
        let _ = self.ended.recv_timeout(GOODBYE);
        let _ = kill_process_group(self.group, Signal::KILL);
    }
}
