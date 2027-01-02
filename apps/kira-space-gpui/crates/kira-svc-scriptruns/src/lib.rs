//! Running, scheduling, logging, offering and resuming a script. What the modules need from the
//! rest of the program is a trait of [`seams`].
#![forbid(unsafe_code)]

pub mod adopt;
pub mod decide;
pub mod environment;
pub mod error;
pub mod hash;
pub mod headless;
pub mod launches;
pub mod live;
pub mod log_sink;
pub mod model;
pub mod offer;
pub mod plan;
pub mod resume;
pub mod run_files;
pub mod scheduler;
pub mod seams;
pub mod smart;
pub mod smart_plan;
pub mod start;
pub mod task_vars;
