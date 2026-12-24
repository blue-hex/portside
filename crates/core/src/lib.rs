//! UI-free logic behind Portside.

mod project;
mod scan;
mod servers;

pub use project::project_name;
pub use scan::{process_start_time, scan, ScanError};
pub use servers::{build_servers, ProcInfo, Server, Socket};
