use std::ffi::OsString;
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::Duration;

use portside_core::{process_start_time, restart, stop, ActionError, History, Launch, Server};

/// Not a real test: the other tests re-run this binary with the variable set
/// to get a server process that works on every platform.
#[test]
fn serve_helper() {
    if let Ok(port) = std::env::var("PORTSIDE_TEST_SERVE") {
        let _l = TcpListener::bind(("127.0.0.1", port.parse().unwrap())).unwrap();
        thread::sleep(Duration::from_secs(30));
    }
}

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

fn wait_until_listening(port: u16) {
    for _ in 0..100 {
        if TcpStream::connect(("127.0.0.1", port)).is_ok() {
            return;
        }
        thread::sleep(Duration::from_millis(50));
    }
    panic!("nothing listening on {port}");
}

fn child_server() -> (Child, u16) {
    let port = free_port();
    let child = Command::new(std::env::current_exe().unwrap())
        .args(["serve_helper", "--exact"])
        .env("PORTSIDE_TEST_SERVE", port.to_string())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    wait_until_listening(port);
    (child, port)
}

#[test]
fn leaves_a_reused_pid_alone_then_stops_the_right_one() {
    let (mut child, _) = child_server();
    let pid = child.id();
    let started = process_start_time(pid).unwrap();

    assert!(matches!(stop(pid, started + 1), Err(ActionError::Gone)));
    assert!(child.try_wait().unwrap().is_none(), "still alive");

    let reaper = thread::spawn(move || child.wait());
    assert!(stop(pid, started).is_ok());
    reaper.join().unwrap().unwrap();
    assert!(matches!(stop(pid, started), Err(ActionError::Gone)));
}

#[test]
fn refuses_to_stop_itself() {
    let me = std::process::id();
    let started = process_start_time(me).unwrap();
    assert!(matches!(stop(me, started), Err(ActionError::NotPermitted)));
}

fn launch(argv: &[&str], cwd: PathBuf) -> Launch {
    Launch {
        argv: argv.iter().map(OsString::from).collect(),
        cwd,
        env: vec![],
    }
}

#[test]
fn restart_reports_why_it_cannot() {
    let here = std::env::current_dir().unwrap();
    let exe = std::env::current_exe().unwrap();
    let exe = exe.to_str().unwrap();
    let held = TcpListener::bind("127.0.0.1:0").unwrap();
    let taken = held.local_addr().unwrap().port();
    let free = free_port();

    let gone = launch(&[exe], here.join("no/such/dir"));
    assert!(matches!(restart(free, &gone), Err(ActionError::FolderGone)));
    let ok = launch(&[exe], here.clone());
    assert!(matches!(restart(taken, &ok), Err(ActionError::PortInUse)));
    for argv in [&["no-such-program"][..], &[]] {
        let bad = launch(argv, here.clone());
        assert!(matches!(
            restart(free, &bad),
            Err(ActionError::NotRestartable(_))
        ));
    }
}

/// Our environment plus the variable that makes `serve_helper` listen. Windows
/// cannot open a socket without its system variables, so keep them all.
fn environment_serving(port: u16) -> Vec<OsString> {
    std::env::vars_os()
        .map(|(mut pair, value)| {
            pair.push("=");
            pair.push(value);
            pair
        })
        .chain([OsString::from(format!("PORTSIDE_TEST_SERVE={port}"))])
        .collect()
}

#[test]
fn restart_runs_the_command_again_with_its_environment() {
    let port = free_port();
    let exe = std::env::current_exe().unwrap();
    let mut again = launch(
        &[exe.to_str().unwrap(), "serve_helper", "--exact"],
        std::env::current_dir().unwrap(),
    );
    again.env = environment_serving(port);
    restart(port, &again).unwrap();
    wait_until_listening(port);

    // Stopping what we started must work too (no zombie left behind).
    let pid = portside_core::scan()
        .unwrap()
        .into_iter()
        .find(|s| s.port == port)
        .unwrap()
        .proc_info
        .pid;
    stop(pid, process_start_time(pid).unwrap()).unwrap();
}

fn server_on(port: u16) -> Server {
    Server {
        port,
        pid: 1,
        start_time: 0,
        kind: "node".into(),
        project: Some("api".into()),
        uptime_secs: 0,
        stale: false,
        is_database: false,
        is_dev: true,
        needs_confirm: false,
        also_on: vec![],
    }
}

#[test]
fn history_forgets_a_port_that_is_live_again() {
    let mut h = History::default();
    h.record(&server_on(3000), None, 10);
    let seen = h.visible(&[]);
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].stopped_at, 10);
    assert!(!seen[0].restartable);
    assert!(h.visible(&[server_on(3000)]).is_empty());
    assert!(h.visible(&[]).is_empty());
}

#[test]
fn restart_reports_a_command_that_exits_at_once() {
    let exe = std::env::current_exe().unwrap();
    let dies = launch(
        &[exe.to_str().unwrap(), "--no-such-flag"],
        std::env::current_dir().unwrap(),
    );
    assert!(matches!(
        restart(free_port(), &dies),
        Err(ActionError::Exited(_))
    ));
}

#[test]
fn a_server_still_booting_is_shown_as_starting() {
    let exe = std::env::current_exe().unwrap();
    // Runs, but never listens: PORTSIDE_TEST_SERVE is not set for the port we watch.
    let mut slow = launch(
        &[exe.to_str().unwrap(), "serve_helper", "--exact"],
        std::env::current_dir().unwrap(),
    );
    slow.env = environment_serving(free_port());
    let started = restart(free_port(), &slow).unwrap();
    let mut h = History::default();
    h.record(&server_on(3000), Some(slow), 10);
    h.mark_started(3000, started);
    assert!(h.visible(&[])[0].starting);
}
