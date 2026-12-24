use std::path::Path;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use portside_core::{
    build_servers, restart, scan, stop, ActionError, History, Launch, Server, Socket, Stopped,
};
use tauri::{AppHandle, Manager, State};

#[derive(serde::Serialize)]
pub struct Snapshot {
    pub running: Vec<Server>,
    pub stopped: Vec<Stopped>,
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

pub fn snapshot(
    history: &mut History,
    sockets: Vec<Socket>,
    now: u64,
    home: Option<&Path>,
    self_pid: u32,
) -> Snapshot {
    let running = build_servers(&sockets, now, home, self_pid);
    let stopped = history.visible(&running);
    Snapshot { running, stopped }
}

// Async, so that scanning stays off the UI thread.
#[tauri::command]
pub async fn list_servers(history: State<'_, Mutex<History>>) -> Result<Snapshot, String> {
    let sockets = scan().map_err(|e| e.to_string())?;
    let mut history = history.lock().map_err(|e| e.to_string())?;
    Ok(snapshot(
        &mut history,
        sockets,
        now(),
        std::env::home_dir().as_deref(),
        std::process::id(),
    ))
}

pub fn check_confirmed(server: &Server, confirmed: bool) -> Result<(), String> {
    if server.needs_confirm && !confirmed {
        return Err("Stopping this server needs confirmation.".into());
    }
    Ok(())
}

#[tauri::command]
pub fn open_server(port: u16) -> Result<(), String> {
    tauri_plugin_opener::open_url(format!("http://localhost:{port}"), None::<&str>)
        .map_err(|e| e.to_string())
}

/// Stopping waits for the process to exit, so it runs off the async runtime.
fn stop_blocking(
    port: u16,
    pid: u32,
    start_time: u64,
    confirmed: bool,
    history: &Mutex<History>,
) -> Result<(), String> {
    let sockets = scan().map_err(|e| e.to_string())?;
    let running = build_servers(
        &sockets,
        now(),
        std::env::home_dir().as_deref(),
        std::process::id(),
    );
    let server = running
        .iter()
        .find(|s| s.port == port && s.pid == pid && s.start_time == start_time)
        .ok_or("That server is no longer running.")?;
    check_confirmed(server, confirmed)?;

    // Captured before stopping: afterwards the process cannot be asked.
    let launch = sockets
        .iter()
        .find(|s| s.port == port && s.proc_info.pid == pid)
        .and_then(|s| {
            let info = &s.proc_info;
            Some(Launch {
                argv: info.cmd.clone(),
                cwd: info.cwd.clone()?,
                env: info.env.clone(),
            })
        });

    stop(pid, start_time).map_err(|e| e.to_string())?;
    // Some servers leave their workers holding the port; end those too.
    let workers = sockets
        .iter()
        .filter(|s| s.port == port && s.proc_info.pid == pid)
        .flat_map(|s| &s.workers);
    for &(worker, started) in workers {
        match stop(worker, started) {
            Ok(()) | Err(ActionError::Gone) => {}
            Err(e) => return Err(e.to_string()),
        }
    }

    let mut history = history.lock().map_err(|e| e.to_string())?;
    let stopped_at = now();
    // Its other ports went down with it; only this row carries the restart.
    for other in running.iter().filter(|s| s.pid == pid && s.port != port) {
        history.record(other, None, stopped_at);
    }
    history.record(server, launch, stopped_at);
    Ok(())
}

#[tauri::command]
pub async fn stop_server(
    app: AppHandle,
    port: u16,
    pid: u32,
    start_time: u64,
    confirmed: bool,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        stop_blocking(
            port,
            pid,
            start_time,
            confirmed,
            &app.state::<Mutex<History>>(),
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn restart_server(app: AppHandle, port: u16) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let history = app.state::<Mutex<History>>();
        // Not held while waiting for the server: the list keeps refreshing.
        let launch = history
            .lock()
            .map_err(|e| e.to_string())?
            .launch(port)
            .cloned()
            .ok_or("Nothing to restart.")?;
        let started = restart(port, &launch).map_err(|e| e.to_string())?;
        history
            .lock()
            .map_err(|e| e.to_string())?
            .mark_started(port, started);
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_snapshot_has_both_lists() {
        let snap = snapshot(&mut History::default(), vec![], 2_000, None, 1);
        assert!(snap.running.is_empty() && snap.stopped.is_empty());
        let json = serde_json::to_value(&snap).unwrap();
        assert!(json.get("running").is_some() && json.get("stopped").is_some());
    }

    #[test]
    fn stop_needs_confirmation_only_when_the_server_says_so() {
        let mut server = portside_core::Server {
            port: 3000,
            pid: 7,
            start_time: 0,
            kind: "node".into(),
            project: None,
            uptime_secs: 0,
            stale: false,
            is_database: false,
            is_dev: true,
            needs_confirm: true,
            also_on: vec![],
        };
        assert!(check_confirmed(&server, false).is_err());
        assert!(check_confirmed(&server, true).is_ok());
        server.needs_confirm = false;
        assert!(check_confirmed(&server, false).is_ok());
        assert!(check_confirmed(&server, true).is_ok());
    }
}
