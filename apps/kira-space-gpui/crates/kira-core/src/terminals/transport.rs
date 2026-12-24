//! A terminal tab whose process is not the terminal service's, such as a container's shell. The
//! store routes its open, writes, resizes and close here; the screen is the same.

use std::future::Future;
use std::pin::Pin;

use gpui::App;
use kira_backend::CallError;
use kira_wire::Channel;
use kira_wire::terminal::Event;

use crate::terminals::Launch;

pub type Sent = Pin<Box<dyn Future<Output = Result<(), CallError>>>>;
/// Answers the shell's name.
pub type Opened = Pin<Box<dyn Future<Output = Result<String, CallError>>>>;

pub trait Transport {
    /// Where the process's output and exit come in, by terminal id.
    fn feed(&self) -> Channel<Event>;
    fn open(&self, launch: &Launch, cx: &mut App) -> Opened;
    fn write(&self, terminal_id: &str, bytes: Vec<u8>, cx: &mut App) -> Sent;
    fn resize(&self, terminal_id: &str, cols: i64, rows: i64, cx: &mut App);
    fn close(&self, terminal_id: &str, cx: &mut App);
}
