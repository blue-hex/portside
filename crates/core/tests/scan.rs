#[test]
fn finds_our_own_listener() {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let found = portside_core::scan().unwrap();
    let s = found.iter().find(|s| s.port == port).expect("own listener");
    assert_eq!(s.proc_info.pid, std::process::id());
    assert!(s.proc_info.owned_by_me && s.proc_info.cwd.is_some());
    assert_eq!(
        portside_core::process_start_time(std::process::id()),
        Some(s.proc_info.start_time)
    );
}
