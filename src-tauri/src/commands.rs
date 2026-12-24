use std::path::Path;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use portside_core::{build_servers, scan, History, Server, Socket, Stopped};
use tauri::State;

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
}
