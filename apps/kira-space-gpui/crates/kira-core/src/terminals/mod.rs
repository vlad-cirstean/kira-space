//! Terminal sessions, output routing and tab moves.

pub mod file_links;
pub mod mobile;
pub mod registry;

pub use registry::{
    AdoptedOutput, Adoption, DRAIN_LIMIT_BYTES, Output, Status, TerminalSession, Terminals,
    canonical_path,
};
