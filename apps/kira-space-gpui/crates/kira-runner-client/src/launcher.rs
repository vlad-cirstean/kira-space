//! Installs and starts the local daemon of one runner version. Versions live side by side as
//! `<home>/<version>/`, so a newer desktop starts its own daemon and never touches one that holds
//! sessions.

use std::io::{self, Read as _};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use futures_util::FutureExt as _;
use futures_util::future::{BoxFuture, Shared};
use kira_files::lock::try_lock;
use kira_files::{FileError, Kind, Perm, Policy, Service, Symlinks, WriteOptions};
use kira_runner_proto::message::HelloAck;
use kira_runner_proto::transport::{Dial, Dialed, Transport, UnixSocket};
use tokio::time::timeout;
use tokio_util::sync::CancellationToken;

use crate::conn::{Conn, Options, drive};
use crate::daemon::{LOCK_FILE, dial_daemon, lock_free, sock_path, start_process};
use crate::error::{BoxError, Error};

/// The runner program's file name inside a version folder.
pub const BIN_NAME: &str = "kira-runner";
/// Bounds the handshake of a version scan.
const PROBE_TIMEOUT: Duration = Duration::from_secs(2);
const MAX_VERSION_NAME: usize = 64;

/// A version folder whose daemon holds its lock.
#[derive(Debug)]
pub struct Daemon {
    pub version: String,
    pub dir: PathBuf,
}

/// Calls the daemon of `dir` once: dials within `dial`, runs `work` on the link within `limit`,
/// closes the link and drives it to its end. Never starts a daemon.
pub async fn visit<T>(
    cancel: &CancellationToken,
    dir: &Path,
    options: Options,
    dial: Duration,
    limit: Duration,
    work: impl AsyncFnOnce(Conn) -> Result<T, Error>,
) -> Result<T, Error> {
    let socket = UnixSocket {
        path: sock_path(dir),
    };
    let late = |what: &str| Error::io(io::Error::new(io::ErrorKind::TimedOut, what.to_owned()));
    let (conn, driver) = timeout(dial, Conn::dial(cancel, &socket, options))
        .await
        .map_err(|_| late("the daemon did not answer the dial"))?
        .map_err(|error| Error::Refused(Arc::new(error)))?;
    drive(driver, async move {
        let answer = tokio::select! {
            () = cancel.cancelled() => {
                Err(Error::io(io::Error::from(io::ErrorKind::Interrupted)))
            }
            answer = timeout(limit, work(conn.clone())) => {
                answer.unwrap_or_else(|_| Err(late("the daemon did not answer")))
            }
        };
        conn.close();
        answer
    })
    .await
}

/// One version folder on disk.
#[derive(Debug)]
pub struct Version {
    pub version: String,
    pub dir: PathBuf,
    /// A daemon holds the folder's lock.
    pub running: bool,
    /// The handshake answer of a running daemon, when it answered.
    pub info: Option<HelloAck>,
}

pub struct Launcher {
    /// `<KiraSpaceHome>/runner`.
    pub home: PathBuf,
    /// This desktop's runner version.
    pub version: String,
    /// The bundled program.
    pub source: PathBuf,
    pub options: Options,
}

/// A folder name a version may have, so it is a path of one part.
fn is_version(name: &str) -> bool {
    let plain = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'+' | b'-');
    name.len() <= MAX_VERSION_NAME
        && name
            .bytes()
            .next()
            .is_some_and(|b| b.is_ascii_alphanumeric())
        && name.bytes().all(plain)
}

fn file_error(error: FileError) -> Error {
    Error::io(io::Error::other(error))
}

impl Launcher {
    /// The state folder of `version`.
    pub fn dir(&self, version: &str) -> PathBuf {
        self.home.join(version)
    }

    /// Copies the bundled program to `<home>/<version>/kira-runner`, folder and file 0700, through
    /// an atomic rename. A copy that already matches is left alone, and a link in the way is
    /// refused. Blocking.
    pub fn install(&self) -> Result<PathBuf, Error> {
        if !is_version(&self.version) {
            let why = format!("runner version {:?} is not a valid dir name", self.version);
            return Err(Error::io(io::Error::new(io::ErrorKind::InvalidInput, why)));
        }
        let dir = self.dir(&self.version);
        let installed = dir.join(BIN_NAME);
        let name = Path::new(BIN_NAME);
        let own = Service::new(Policy {
            root: Some(dir),
            symlinks: Symlinks::Refuse,
            plain_only: true,
            private: true,
            ..Policy::default()
        })
        .map_err(file_error)?;
        let source = Service::host_private();
        let (mut bundled, _) = source
            .open(&self.source)
            .map_err(|error| bundled_error(&error))?;
        match own.hash(name) {
            Ok(held) if held == source.hash(&self.source).map_err(|e| bundled_error(&e))? => {
                return Ok(installed);
            }
            Ok(_) => {}
            Err(error) if error.kind() == Kind::NotFound => {}
            Err(error) => return Err(file_error(error)),
        }
        let options = WriteOptions {
            mode: Some(0o700),
            perm: Perm::Static,
            ..WriteOptions::default()
        };
        let mut pending = own.create(name, &options).map_err(file_error)?;
        let mut buffer = vec![0; 64 << 10];
        loop {
            match bundled.read(&mut buffer) {
                Ok(0) => break,
                Ok(read) => pending.write_all(&buffer[..read]).map_err(file_error)?,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) => return Err(error.into()),
            }
        }
        pending.commit().map_err(file_error)?;
        Ok(installed)
    }

    /// A transport to this version's daemon, which it starts when none runs. `installed` is
    /// [`Launcher::install`] as the caller runs it off the runtime's threads; the first dial
    /// awaits it and keeps the answer. A daemon that died is started again by the next dial.
    pub fn transport<F>(&self, installed: F) -> LocalTransport
    where
        F: Future<Output = Result<PathBuf, BoxError>> + Send + 'static,
    {
        let installed = async { installed.await.map_err(Arc::<BoxError>::from) };
        LocalTransport {
            state: self.dir(&self.version),
            installed: installed.boxed().shared(),
        }
    }

    /// The version folders under home. A running daemon is asked who it is.
    pub async fn versions(&self, cancel: &CancellationToken) -> Result<Vec<Version>, Error> {
        let mut versions = Vec::new();
        for name in self.version_names()? {
            let dir = self.dir(&name);
            let running = !lock_free(&dir);
            let info = match running {
                true => self.probe(cancel, &dir).await,
                false => None,
            };
            versions.push(Version {
                version: name,
                dir,
                running,
                info,
            });
        }
        Ok(versions)
    }

    /// The versions whose daemon runs, by name. Nothing is asked of a daemon.
    pub fn running(&self) -> Result<Vec<Daemon>, Error> {
        let mut names = self.version_names()?;
        names.sort_unstable();
        Ok(names
            .into_iter()
            .map(|version| Daemon {
                dir: self.dir(&version),
                version,
            })
            .filter(|daemon| !lock_free(&daemon.dir))
            .collect())
    }

    fn version_names(&self) -> Result<Vec<String>, Error> {
        let entries = match Service::host_private().read_dir(&self.home) {
            Ok(entries) => entries,
            Err(error) if error.kind() == Kind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(file_error(error)),
        };
        Ok(entries
            .into_iter()
            .filter(|entry| entry.info.is_dir())
            .filter_map(|entry| entry.name.into_string().ok())
            .filter(|name| is_version(name))
            .collect())
    }

    async fn probe(&self, cancel: &CancellationToken, dir: &Path) -> Option<HelloAck> {
        let info = async |conn: Conn| Ok(conn.info().clone());
        let options = self.options.clone();
        visit(cancel, dir, options, PROBE_TIMEOUT, PROBE_TIMEOUT, info)
            .await
            .ok()
    }

    /// Deletes the folders of versions with no running daemon, except those in `keep`: the
    /// caller's own, the supported previous one and every version a stored session names, since a
    /// stopped daemon's journals may hold exits nobody applied. Each folder's lock is held while
    /// it is deleted. Gives the versions removed. Blocking.
    pub fn gc(&self, keep: &[&str]) -> Result<Vec<String>, Error> {
        let files = Service::host_private();
        let mut removed = Vec::new();
        for name in self.version_names()? {
            if keep.contains(&name.as_str()) {
                continue;
            }
            let dir = self.dir(&name);
            let Some(lock) = try_lock(&dir.join(LOCK_FILE))? else {
                continue; // a daemon runs there
            };
            files.remove_all(&dir).map_err(file_error)?;
            drop(lock);
            removed.push(name);
        }
        Ok(removed)
    }
}

fn bundled_error(error: &FileError) -> Error {
    Error::io(io::Error::other(format!("bundled runner: {error}")))
}

type Installed = Shared<BoxFuture<'static, Result<PathBuf, Arc<BoxError>>>>;

/// The local daemon of one version.
pub struct LocalTransport {
    state: PathBuf,
    installed: Installed,
}

impl Transport for LocalTransport {
    fn dial<'a>(&'a self, cancel: &'a CancellationToken) -> Dial<'a> {
        Box::pin(async move {
            let installed = tokio::select! {
                () = cancel.cancelled() => {
                    return Err(io::Error::new(io::ErrorKind::Interrupted, "context canceled"));
                }
                installed = self.installed.clone() => installed,
            };
            let exe = installed.map_err(|error| io::Error::other(error.to_string()))?;
            let start = || start_process(&exe, &self.state);
            let stream = dial_daemon(cancel, &self.state, Some(&start)).await?;
            Ok(Dialed {
                link: Box::new(stream),
                driver: Box::pin(std::future::ready(())),
            })
        })
    }

    fn name(&self) -> &str {
        "local"
    }
}
