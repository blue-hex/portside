use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use crate::project_name;

const STALE_AFTER_SECS: u64 = 86_400;
const DATABASES: [&str; 6] = [
    "postgres",
    "mysqld",
    "mariadbd",
    "redis-server",
    "mongod",
    "memcached",
];

const RUNTIMES: [&str; 9] = [
    "node", "bun", "deno", "php", "python", "python3", "ruby", "java", "dotnet",
];

#[derive(Clone)]
pub struct ProcInfo {
    pub pid: u32,
    pub name: String,
    pub cwd: Option<PathBuf>,
    pub cmd: Vec<OsString>,
    pub env: Vec<OsString>,
    pub start_time: u64,
    pub owned_by_me: bool,
}

#[derive(Clone)]
pub struct Socket {
    pub port: u16,
    pub proc_info: ProcInfo,
    /// (pid, start time) of its workers holding the same port.
    pub workers: Vec<(u32, u64)>,
}

#[derive(Clone, serde::Serialize)]
pub struct Server {
    pub port: u16,
    pub pid: u32,
    pub start_time: u64,
    pub kind: String,
    pub project: Option<String>,
    pub uptime_secs: u64,
    pub stale: bool,
    pub is_database: bool,
    /// Belongs to a project, or is a database or language runtime.
    pub is_dev: bool,
    pub needs_confirm: bool,
    pub also_on: Vec<u16>,
}

fn kind(info: &ProcInfo) -> String {
    for tool in ["vite", "next"] {
        let runs_tool = info.cmd.iter().any(|arg| {
            Path::new(arg)
                .file_name()
                .is_some_and(|f| f.to_string_lossy().contains(tool))
        });
        if runs_tool {
            return tool.into();
        }
    }
    info.name.trim_end_matches(".exe").to_string()
}

/// One row per (port, pid), sorted by port, without our own process.
pub fn build_servers(
    sockets: &[Socket],
    now: u64,
    home: Option<&Path>,
    self_pid: u32,
) -> Vec<Server> {
    let mut rows = BTreeMap::new();
    for socket in sockets.iter().filter(|s| s.proc_info.pid != self_pid) {
        rows.insert((socket.port, socket.proc_info.pid), &socket.proc_info);
    }
    rows.iter()
        .map(|(&(port, pid), info)| {
            let project = info.cwd.as_deref().and_then(|c| project_name(c, home));
            let name = info.name.trim_end_matches(".exe").to_lowercase();
            let is_database = DATABASES.contains(&name.as_str());
            let kind = kind(info);
            // "python3.12" is still Python.
            let family = name.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
            let is_server_tool = ["vite", "next"].contains(&kind.as_str())
                || RUNTIMES.contains(&name.as_str())
                || RUNTIMES.contains(&family);
            let is_dev = project.is_some() || is_database || is_server_tool;
            let uptime_secs = now.saturating_sub(info.start_time);
            Server {
                port,
                pid,
                start_time: info.start_time,
                kind,
                uptime_secs,
                stale: is_dev && uptime_secs >= STALE_AFTER_SECS,
                is_database,
                is_dev,
                needs_confirm: is_database
                    || !info.owned_by_me
                    || project.is_none()
                    || !is_server_tool,
                also_on: rows
                    .keys()
                    .filter(|&&(p, other)| other == pid && p != port)
                    .map(|&(p, _)| p)
                    .collect(),
                project,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    fn sock(port: u16, pid: u32, name: &str, cwd: &Path) -> Socket {
        Socket {
            port,
            workers: vec![],
            proc_info: ProcInfo {
                pid,
                name: name.into(),
                cwd: Some(cwd.to_path_buf()),
                cmd: vec![name.into()],
                env: vec![],
                start_time: 1_000,
                owned_by_me: true,
            },
        }
    }

    fn shop() -> (tempfile::TempDir, PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let shop = tmp.path().join("shop");
        std::fs::create_dir_all(&shop).unwrap();
        std::fs::write(shop.join("Cargo.toml"), "").unwrap();
        (tmp, shop)
    }

    #[test]
    fn ipv4_and_ipv6_show_once() {
        let (_t, shop) = shop();
        let a = sock(3000, 7, "node", &shop);
        let v = build_servers(&[a.clone(), a], 2_000, None, 1);
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].project.as_deref(), Some("shop"));
        assert_eq!(v[0].uptime_secs, 1_000);
        assert!(!v[0].needs_confirm && !v[0].stale);
    }

    #[test]
    fn one_process_on_several_ports_lists_the_others() {
        let (_t, shop) = shop();
        let v = build_servers(
            &[sock(3001, 7, "node", &shop), sock(3000, 7, "node", &shop)],
            2_000,
            None,
            1,
        );
        assert_eq!(v[0].port, 3000);
        assert_eq!(v[0].also_on, vec![3001]);
        assert_eq!(v[1].also_on, vec![3000]);
    }

    #[test]
    fn databases_need_confirmation() {
        let (_t, shop) = shop();
        let v = build_servers(&[sock(5432, 8, "postgres", &shop)], 2_000, None, 1);
        assert!(v[0].is_database && v[0].needs_confirm);
    }

    #[test]
    fn no_project_needs_confirmation_and_old_is_stale() {
        let v = build_servers(&[sock(8000, 9, "python", Path::new("/"))], 87_400, None, 1);
        assert!(v[0].project.is_none() && v[0].needs_confirm && v[0].stale);
    }

    #[test]
    fn kind_recognises_vite() {
        let (_t, shop) = shop();
        let mut s = sock(5173, 10, "node", &shop);
        s.proc_info.cmd = vec!["node".into(), "/x/node_modules/.bin/vite".into()];
        assert_eq!(build_servers(&[s], 2_000, None, 1)[0].kind, "vite");
    }

    #[test]
    fn leaves_itself_out() {
        let (_t, shop) = shop();
        assert!(build_servers(&[sock(1420, 1, "portside", &shop)], 2_000, None, 1).is_empty());
    }

    #[test]
    fn desktop_apps_are_not_dev_servers_and_never_stale() {
        let v = build_servers(
            &[sock(7000, 11, "ControlCenter", Path::new("/"))],
            900_000,
            None,
            1,
        );
        assert!(!v[0].is_dev && !v[0].stale);
    }

    #[test]
    fn projects_runtimes_and_databases_are_dev_servers() {
        let (_t, shop) = shop();
        for s in [
            sock(1, 2, "anything", &shop),
            sock(2, 3, "Python", Path::new("/")),
            sock(3, 4, "redis-server", Path::new("/")),
        ] {
            assert!(build_servers(&[s], 2_000, None, 1)[0].is_dev);
        }
    }

    #[test]
    fn unfamiliar_programs_ask_even_inside_a_project() {
        let (_t, shop) = shop();
        let v = build_servers(&[sock(3000, 2, "claude", &shop)], 2_000, None, 1);
        assert!(v[0].is_dev && v[0].needs_confirm);
        let v = build_servers(&[sock(3000, 2, "python3.12", &shop)], 2_000, None, 1);
        assert!(!v[0].needs_confirm);
    }
}
