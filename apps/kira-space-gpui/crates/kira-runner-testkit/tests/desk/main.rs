//! The client against a live daemon, clean and under faults. One binary, so the support modules
//! are declared once.

#[cfg(test)]
#[path = "../common/mod.rs"]
mod common;
#[cfg(test)]
#[path = "../daemon/mod.rs"]
mod daemon;
#[cfg(test)]
#[path = "../harness/mod.rs"]
mod harness;
#[cfg(test)]
#[path = "../link/mod.rs"]
mod link;

#[cfg(test)]
mod bed;
#[cfg(test)]
mod chaos_journal;
#[cfg(test)]
mod chaos_link;
#[cfg(test)]
mod chaos_misc;
#[cfg(test)]
mod chaos_process;
#[cfg(test)]
mod client;
#[cfg(test)]
mod model;
#[cfg(test)]
mod sessions;
