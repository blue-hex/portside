use std::collections::HashMap;

use listeners::{Protocol, SocketState};
use sysinfo::{Pid, Process, ProcessRefreshKind, ProcessStatus, ProcessesToUpdate, Signal, System};

use crate::{ProcInfo, Socket};

#[derive(Debug)]
pub struct ScanError(String);

impl std::fmt::Display for ScanError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "could not list listening ports: {}", self.0)
    }
}

impl std::error::Error for ScanError {}

fn load(pids: &[Pid], kind: ProcessRefreshKind) -> Result<System, ScanError> {
    let mut system = System::new().map_err(|e| ScanError(e.to_string()))?;
    system.refresh_processes_specifics(ProcessesToUpdate::Some(pids), true, kind);
    Ok(system)
}

/// Every TCP listener we are allowed to see, with details of its process.
pub fn scan() -> Result<Vec<Socket>, ScanError> {
    let listening: Vec<_> = listeners::get_all()
        .map_err(|e| ScanError(e.to_string()))?
        .into_iter()
        .filter(|l| l.protocol == Protocol::TCP && l.state == SocketState::Listen)
        .collect();

    let me = Pid::from_u32(std::process::id());
    let mut pids: Vec<Pid> = listening
        .iter()
        .map(|l| Pid::from_u32(l.process.pid))
        .collect();
    pids.push(me);
    pids.sort_unstable();
    pids.dedup();

    let system = load(&pids, ProcessRefreshKind::everything().without_tasks())?;
    let my_user = system.process(me).and_then(Process::user_id);
    let infos: HashMap<u32, ProcInfo> = pids
        .iter()
        .filter_map(|pid| system.process(*pid))
        .map(|p| {
            let info = ProcInfo {
                pid: p.pid().as_u32(),
                name: p.name().to_string_lossy().into_owned(),
                cwd: p.cwd().map(Into::into),
                cmd: p.cmd().to_vec(),
                env: p.environ().to_vec(),
                start_time: p.start_time(),
                owned_by_me: my_user.is_some() && p.user_id() == my_user,
            };
            (info.pid, info)
        })
        .collect();

    Ok(listening
        .iter()
        .filter_map(|l| {
            Some(Socket {
                port: l.socket.port(),
                proc_info: infos.get(&l.process.pid)?.clone(),
            })
        })
        .collect())
}

/// When the process now holding `pid` started, or `None` if there is none.
pub fn process_start_time(pid: u32) -> Option<u64> {
    let pid = Pid::from_u32(pid);
    let system = load(&[pid], ProcessRefreshKind::nothing().without_tasks()).ok()?;
    system.process(pid).map(Process::start_time)
}

/// Whether the process that started at `start_time` still runs. A zombie does not.
pub(crate) fn is_running(pid: u32, start_time: u64) -> bool {
    let pid = Pid::from_u32(pid);
    load(&[pid], ProcessRefreshKind::nothing().without_tasks())
        .ok()
        .and_then(|system| {
            system
                .process(pid)
                .map(|p| p.start_time() == start_time && p.status() != ProcessStatus::Zombie)
        })
        .unwrap_or(false)
}

/// Asks the process to end: SIGTERM on Unix, terminate on Windows.
pub(crate) fn signal(pid: u32) -> bool {
    let pid = Pid::from_u32(pid);
    let Ok(system) = load(&[pid], ProcessRefreshKind::nothing().without_tasks()) else {
        return false;
    };
    system.process(pid).is_some_and(|p| {
        if cfg!(windows) {
            p.kill()
        } else {
            p.kill_with(Signal::Term) == Some(true)
        }
    })
}
