use std::time::{SystemTime, UNIX_EPOCH};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
    let home = std::env::home_dir();
    let sockets = portside_core::scan()?;
    for s in portside_core::build_servers(&sockets, now, home.as_deref(), std::process::id()) {
        println!(
            "{:>5}  {:<20} {:<24} {}h",
            s.port,
            s.kind,
            s.project.as_deref().unwrap_or("-"),
            s.uptime_secs / 3600
        );
    }
    Ok(())
}
