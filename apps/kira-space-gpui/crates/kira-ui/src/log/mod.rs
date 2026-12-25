//! Log lines with ANSI colour and follow tail, and operation log parts.

mod ansi;
mod follow;
mod lines;
mod oplog;

pub use ansi::{AnsiColour, AnsiSegment, LogLevel, log_level_of, parse_ansi};
pub use follow::FollowTail;
pub use lines::{LogLine, LogLines, log_lines};
// The op log's name for the code block.
pub use crate::controls::{CodeBlock as OpLogCodeBlock, code_block as op_log_code_block};
pub use oplog::{OpLogStep, StepState, op_log_step};
