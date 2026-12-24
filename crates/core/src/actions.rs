use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use crate::scan::{is_running, signal};
use crate::Server;

const STOP_TIMEOUT: Duration = Duration::from_secs(5);

/// What is needed to run a stopped server again. Holds its environment, so it
/// is deliberately neither serializable nor printable.
pub struct Launch {
    pub argv: Vec<OsString>,
    pub cwd: PathBuf,
    pub env: Vec<OsString>,
}

#[derive(Debug)]
pub enum ActionError {
    Gone,
    NotPermitted,
    StillRunning,
    FolderGone,
    PortInUse,
    NotRestartable(String),
}

impl std::fmt::Display for ActionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Gone => f.write_str("That process is no longer running."),
            Self::NotPermitted => f.write_str("Not allowed to stop that process."),
            Self::StillRunning => f.write_str("Asked it to stop, but it is still running."),
            Self::FolderGone => f.write_str("Its folder no longer exists."),
            Self::PortInUse => f.write_str("Something else is using that port."),
            Self::NotRestartable(why) => write!(f, "Cannot restart it: {why}"),
        }
    }
}

pub fn stop(pid: u32, start_time: u64) -> Result<(), ActionError> {
    if pid <= 1 || pid == std::process::id() {
        return Err(ActionError::NotPermitted);
    }
    // The PID may have been reused since it was listed.
    if !is_running(pid, start_time) {
        return Err(ActionError::Gone);
    }
    if !signal(pid) {
        return Err(ActionError::NotPermitted);
    }
    let deadline = Instant::now() + STOP_TIMEOUT;
    while is_running(pid, start_time) {
        if Instant::now() >= deadline {
            return Err(ActionError::StillRunning);
        }
        thread::sleep(Duration::from_millis(100));
    }
    Ok(())
}

fn port_in_use(port: u16) -> bool {
    let answers = [
        SocketAddr::from((Ipv4Addr::LOCALHOST, port)),
        SocketAddr::from((Ipv6Addr::LOCALHOST, port)),
    ]
    .iter()
    .any(|addr| TcpStream::connect_timeout(addr, Duration::from_millis(200)).is_ok());
    answers || TcpListener::bind((Ipv4Addr::UNSPECIFIED, port)).is_err()
}

fn variable<'a>(env: &'a [OsString], name: &str) -> Option<&'a str> {
    env.iter().find_map(|pair| {
        let (key, value) = pair.to_str()?.split_once('=')?;
        key.eq_ignore_ascii_case(name).then_some(value)
    })
}

/// The program file `argv0` names, looked up the way a shell would.
fn resolve(argv0: &OsStr, cwd: &Path, env: &[OsString]) -> Option<PathBuf> {
    let program = Path::new(argv0);
    let candidates: Vec<PathBuf> = if program.components().count() > 1 {
        vec![cwd.join(program)]
    } else {
        let path = variable(env, "PATH")
            .map(OsString::from)
            .or_else(|| std::env::var_os("PATH"))?;
        std::env::split_paths(&path)
            .map(|dir| dir.join(program))
            .collect()
    };
    candidates.into_iter().find_map(|candidate| {
        if candidate.is_file() {
            return Some(candidate);
        }
        let exe = candidate.with_extension("exe");
        (cfg!(windows) && exe.is_file()).then_some(exe)
    })
}

pub fn restart(port: u16, launch: &Launch) -> Result<(), ActionError> {
    if !launch.cwd.is_dir() {
        return Err(ActionError::FolderGone);
    }
    if port_in_use(port) {
        return Err(ActionError::PortInUse);
    }
    let (argv0, args) = launch
        .argv
        .split_first()
        .ok_or_else(|| ActionError::NotRestartable("its command is unknown.".into()))?;
    let program = resolve(argv0, &launch.cwd, &launch.env).ok_or_else(|| {
        ActionError::NotRestartable(format!("{} was not found.", argv0.to_string_lossy()))
    })?;

    let mut command = Command::new(program);
    command
        .args(args)
        .current_dir(&launch.cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if !launch.env.is_empty() {
        command
            .env_clear()
            .envs(launch.env.iter().filter_map(|pair| {
                let (key, value) = pair.to_str()?.split_once('=')?;
                (!key.is_empty()).then_some((key, value))
            }));
    }
    // Detach, so quitting Portside does not take the server with it.
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        std::os::windows::process::CommandExt::creation_flags(
            &mut command,
            CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP,
        );
    }

    let mut child = command
        .spawn()
        .map_err(|e| ActionError::NotRestartable(e.to_string()))?;
    // Reap it when it exits, so it never lingers as a zombie.
    thread::spawn(move || child.wait());
    Ok(())
}

#[derive(Clone, serde::Serialize)]
pub struct Stopped {
    pub port: u16,
    pub project: Option<String>,
    pub stopped_at: u64,
    pub restartable: bool,
}

/// Servers stopped from Portside. In memory only.
#[derive(Default)]
pub struct History {
    entries: BTreeMap<u16, (Stopped, Option<Launch>)>,
}

impl History {
    pub fn record(&mut self, server: &Server, launch: Option<Launch>, now: u64) {
        let stopped = Stopped {
            port: server.port,
            project: server.project.clone(),
            stopped_at: now,
            restartable: launch.as_ref().is_some_and(|l| !l.argv.is_empty()),
        };
        self.entries.insert(server.port, (stopped, launch));
    }

    pub fn visible(&mut self, live: &[Server]) -> Vec<Stopped> {
        self.entries
            .retain(|port, _| !live.iter().any(|s| s.port == *port));
        self.entries.values().map(|(s, _)| s.clone()).collect()
    }

    pub fn launch(&self, port: u16) -> Option<&Launch> {
        self.entries.get(&port)?.1.as_ref()
    }
}
