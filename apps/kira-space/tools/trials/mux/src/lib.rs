//! smux version 2 over tokio, wire compatible with `github.com/xtaci/smux` as the runner uses it.

mod frame;
mod session;
mod state;
mod stream;

pub use frame::{Command, HEADER, Header, Refused, UPD_LEN, VERSION, put, put_update};
pub use session::{Config, Session};
pub use stream::Stream;
