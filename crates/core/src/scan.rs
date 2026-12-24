use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::path::PathBuf;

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

/// The parts of a process that tell whether a child is its worker.
struct Node {
    parent: Option<u32>,
    name: String,
    cwd: Option<PathBuf>,
    cmd: Vec<OsString>,
}

/// Climbs from `pid` to the process that runs the whole server: a parent that
/// holds the same port, or that the child is an identical fork of.
fn server_root(mut pid: u32, holders: &HashSet<u32>, tree: &HashMap<u32, Node>) -> u32 {
    for _ in 0..32 {
        let Some(node) = tree.get(&pid) else { break };
        let Some(parent_pid) = node.parent.filter(|&p| p > 1) else {
            break;
        };
        let Some(parent) = tree.get(&parent_pid) else {
            break;
        };
        let identical = !node.cmd.is_empty()
            && parent.cmd == node.cmd
            && parent.name == node.name
            && parent.cwd == node.cwd;
        if !(identical || holders.contains(&parent_pid)) {
            break;
        }
        pid = parent_pid;
    }
    pid
}

/// Every TCP listener we are allowed to see, attributed to the process that
/// runs the server.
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

    // Parents are needed too, so load level by level until none are new.
    let kind = ProcessRefreshKind::everything().without_tasks();
    let mut system = load(&pids, kind)?;
    for _ in 0..8 {
        let parents: Vec<Pid> = pids
            .iter()
            .filter_map(|pid| system.process(*pid)?.parent())
            .filter(|parent| !pids.contains(parent))
            .collect();
        if parents.is_empty() {
            break;
        }
        pids.extend(parents);
        pids.sort_unstable();
        pids.dedup();
        system = load(&pids, kind)?;
    }

    let my_user = system.process(me).and_then(Process::user_id);
    let mut tree = HashMap::new();
    let mut infos = HashMap::new();
    for p in pids.iter().filter_map(|pid| system.process(*pid)) {
        let info = ProcInfo {
            pid: p.pid().as_u32(),
            name: p.name().to_string_lossy().into_owned(),
            cwd: p.cwd().map(Into::into),
            cmd: p.cmd().to_vec(),
            env: p.environ().to_vec(),
            start_time: p.start_time(),
            owned_by_me: my_user.is_some() && p.user_id() == my_user,
        };
        let node = Node {
            parent: p.parent().map(Pid::as_u32),
            name: info.name.clone(),
            cwd: info.cwd.clone(),
            cmd: info.cmd.clone(),
        };
        tree.insert(info.pid, node);
        infos.insert(info.pid, info);
    }

    let mut holders: HashMap<u16, HashSet<u32>> = HashMap::new();
    for l in &listening {
        holders
            .entry(l.socket.port())
            .or_default()
            .insert(l.process.pid);
    }

    let mut sockets = Vec::new();
    for (port, pids) in holders {
        let mut servers: HashMap<u32, Vec<(u32, u64)>> = HashMap::new();
        for &pid in &pids {
            let root = server_root(pid, &pids, &tree);
            let workers = servers.entry(root).or_default();
            if let Some(worker) = infos.get(&pid).filter(|_| pid != root) {
                workers.push((pid, worker.start_time));
            }
        }
        for (root, workers) in servers {
            if let Some(info) = infos.get(&root) {
                sockets.push(Socket {
                    port,
                    proc_info: info.clone(),
                    workers,
                });
            }
        }
    }
    Ok(sockets)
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

#[cfg(test)]
mod tests {
    use super::*;

    fn node(parent: u32, cmd: &str) -> Node {
        Node {
            parent: Some(parent),
            name: "php".into(),
            cwd: Some("/shop".into()),
            cmd: vec![cmd.into()],
        }
    }

    #[test]
    fn workers_belong_to_the_parent_that_shares_their_socket_or_command() {
        let tree = HashMap::from([
            (10, node(1, "serve")),
            (11, node(10, "serve")),
            (12, node(11, "serve")),
            (20, node(1, "tool")),
            (21, node(20, "serve")),
        ]);
        let none = HashSet::new();
        assert_eq!(server_root(12, &none, &tree), 10, "identical forks");
        assert_eq!(server_root(21, &none, &tree), 21, "unrelated parent");
        assert_eq!(
            server_root(21, &HashSet::from([20, 21]), &tree),
            20,
            "shared socket"
        );
    }
}
