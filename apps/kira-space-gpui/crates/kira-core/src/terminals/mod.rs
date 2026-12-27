//! Terminal sessions, output routing and tab moves.

pub mod file_links;
pub mod mobile;
pub mod registry;
pub mod store;
pub mod transport;

pub use store::{Launch, START_SIZE, TerminalStore, hand_over};
pub use transport::Transport;

pub use registry::{
    AdoptedOutput, Adoption, DRAIN_LIMIT_BYTES, Output, Status, TerminalSession, Terminals,
    canonical_path,
};
