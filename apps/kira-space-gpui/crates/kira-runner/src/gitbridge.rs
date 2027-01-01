//! `gitbridge`, the command of the desktop's `ext::` URL for a repository on a host: git cannot
//! reach a host link, so this asks the running app for the pack stream and relays it.

use std::io;
use std::path::PathBuf;
use std::time::Duration;

use kira_runner_proto::gitbridge::{Reply, Request, SOCKET_ENV, TOKEN_ENV, read_line, write_line};
use kira_runner_proto::relay;
use tokio::io::BufReader;
use tokio::net::UnixStream;
use tokio_util::sync::CancellationToken;

use crate::signals::interruptible;
use crate::{FAILED, complain, home};

pub(crate) async fn run(host: String, service: String, repo: String) -> u8 {
    let socket = home::variable(SOCKET_ENV);
    let token = std::env::var(TOKEN_ENV)
        .ok()
        .filter(|token| !token.is_empty());
    let (Some(socket), Some(token)) = (socket, token) else {
        complain("gitbridge: not started by Kira");
        return FAILED;
    };
    let request = Request {
        token,
        host,
        service,
        repo,
        protocol: std::env::var("GIT_PROTOCOL").unwrap_or_default(),
    };
    let bridged = interruptible(async |cancel| through(&cancel, socket, &request).await).await;
    match bridged.and_then(|done| done) {
        Ok(()) => 0,
        Err(error) => {
            complain(format_args!("gitbridge: {error}"));
            FAILED
        }
    }
}

async fn through(cancel: &CancellationToken, socket: PathBuf, request: &Request) -> io::Result<()> {
    let stream = UnixStream::connect(socket)
        .await
        .map_err(|error| io::Error::other(format!("Kira is not running: {error}")))?;
    let mut stream = BufReader::new(stream);
    write_line(&mut stream, request).await?;
    let reply: Reply = read_line(&mut stream).await?;
    if !reply.ok {
        return Err(io::Error::other(reply.error));
    }
    let mut stdio = tokio::io::join(tokio::io::stdin(), tokio::io::stdout());
    relay(&mut stdio, &mut stream, Duration::ZERO, cancel).await
}
