//! UI-free logic behind Portside.

mod project;
mod servers;

pub use project::project_name;
pub use servers::{build_servers, ProcInfo, Server, Socket};
