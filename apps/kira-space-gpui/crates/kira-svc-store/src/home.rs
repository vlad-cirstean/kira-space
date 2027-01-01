//! The home at start: folders, the lock that keeps it to one program, the backup and the upgrade.

use std::error::Error as StdError;
use std::fmt;
use std::io;
use std::path::Path;

use kira_files::{FileError, Service, lock};
use rusqlite::Connection;

use crate::backup::{self, Backups, Cause, Copied, Sources, Versions};
use crate::db::Db;
use crate::error::Error;
use crate::migrate::{check_version, migrate};
use crate::open::{connect, set_mode, stored_version};
use crate::steps::{KIRA, REVIEW, Step};

/// What an upgrade of a home needs from its caller.
pub struct Request<'a> {
    pub home: &'a Path,
    pub app_version: &'a str,
    pub now: jiff::Timestamp,
    /// Called after each point of an upgrade: a step's number, `backup-copied`, `backup` and
    /// `closed`.
    pub upgraded: &'a dyn Fn(&str),
}

/// Every point [`Request::upgraded`] can be called with.
pub fn points() -> Vec<String> {
    let steps = KIRA.iter().chain(REVIEW);
    let mut points: Vec<String> = steps.map(|step| step.version.to_string()).collect();
    points.extend(["backup-copied", "backup", "closed"].map(str::to_owned));
    points
}

/// Why the home cannot be used. The texts are the Go app's.
#[derive(Debug)]
pub enum OpenError {
    Layout(Cause),
    Lock(io::Error),
    /// Another program owns the home.
    Held,
    TooNew {
        found: i64,
        known: i64,
    },
    TooOld {
        found: i64,
        baseline: i64,
    },
    Backup(Cause),
    Upgrade {
        step: &'static str,
        source: Error,
    },
    Open(Error),
    Settings(Cause),
}

impl OpenError {
    pub fn disk_full(&self) -> bool {
        match self {
            Self::Layout(cause) | Self::Backup(cause) | Self::Settings(cause) => {
                backup::disk_full(cause.as_ref())
            }
            Self::Lock(error) => error.kind() == io::ErrorKind::StorageFull,
            Self::Upgrade { source, .. } | Self::Open(source) => source.disk_full(),
            Self::Held | Self::TooNew { .. } | Self::TooOld { .. } => false,
        }
    }
}

impl fmt::Display for OpenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Layout(cause) => write!(f, "storage: ensure layout: {cause}"),
            Self::Lock(error) => write!(f, "{error}"),
            Self::Held => {
                f.write_str("kira-space: another instance already owns this home; exiting")
            }
            &Self::TooNew { found, known } => Error::TooNew { found, known }.fmt(f),
            &Self::TooOld { found, baseline } => Error::TooOld { found, baseline }.fmt(f),
            Self::Backup(cause) => write!(f, "storage: back up before the upgrade: {cause}"),
            Self::Upgrade { source, .. } => source.fmt(f),
            Self::Open(source) => write!(f, "appstorage: {source}"),
            Self::Settings(cause) => cause.fmt(f),
        }
    }
}

impl StdError for OpenError {}

impl From<Error> for OpenError {
    fn from(error: Error) -> Self {
        match error {
            Error::TooNew { found, known } => Self::TooNew { found, known },
            Error::TooOld { found, baseline } => Self::TooOld { found, baseline },
            other => Self::Open(other),
        }
    }
}

/// Makes the home and its folders, mode 0700.
pub fn ensure_layout(home: &Path) -> Result<(), OpenError> {
    let files = Service::host_private();
    let layout = |cause: Cause| OpenError::Layout(cause);
    for dir in [home.to_owned(), home.join("logs"), home.join("config")] {
        files
            .mkdir_all(&dir)
            .map_err(|e: FileError| layout(e.into()))?;
        set_mode(&dir, 0o700).map_err(|e| layout(e.into()))?;
    }
    Ok(())
}

/// Locks the home, backs the databases up when a step is pending, and upgrades them. Nothing is
/// written to a home that is held or whose `kira.db` is refused. Blocks.
pub fn open_home(request: &Request<'_>) -> Result<Db, OpenError> {
    let home = request.home;
    ensure_layout(home)?;
    let held = lock::try_lock(&home.join("app.lock"))
        .map_err(OpenError::Lock)?
        .ok_or(OpenError::Held)?;

    let kira_path = home.join("kira.db");
    let review_path = home.join("review.db");
    let kira_found = stored_version(&kira_path)?;
    if let Some(found) = kira_found {
        check_version(found, KIRA)?;
    }
    let mut review = Review::read(&review_path);

    let backups = Backups::new(home);
    let backing = |cause: Cause| OpenError::Backup(cause);
    backups
        .discard_unfinished()
        .map_err(|e| backing(e.into()))?;

    let mut kira = connect(&kira_path)?;
    let versions = Versions {
        kira: kira_found,
        review: review.found,
    };
    let kira_pending = kira_found.is_some_and(|found| found > 0 && found < newest(KIRA));
    if (kira_pending || review.pending)
        && !backups
            .keep_open(versions, kira_pending, request.now)
            .map_err(backing)?
    {
        let sources = Sources {
            kira: &kira,
            review: review.found.map(|_| review_path.as_path()),
            kira_pending,
        };
        let copied = || (request.upgraded)("backup-copied");
        let made = backups
            .copy(
                &sources,
                versions,
                request.app_version,
                request.now,
                &copied,
            )
            .map_err(backing)?;
        if made == Copied::WithoutReview {
            review.pending = false;
        }
        if made == Copied::Whole || kira_pending {
            (request.upgraded)("backup");
        }
    }

    upgrade(&mut kira, KIRA, request.upgraded)?;
    let (review_version, done) = review.upgrade(&review_path, request.upgraded);
    let after = Versions {
        kira: Some(newest(KIRA)),
        review: review_version,
    };
    // The upgrade is done: a copy that cannot be closed is closed by a later start.
    match backups.close(after, done) {
        Ok(true) => (request.upgraded)("closed"),
        Ok(false) => {}
        Err(error) => tracing::warn!(scope = "storage", %error, "backup left open"),
    }
    Ok(Db::guarded(kira, held))
}

fn newest(steps: &[Step]) -> i64 {
    steps.iter().map(|step| step.version).max().unwrap_or(0)
}

/// [`migrate`], naming the step that failed.
fn upgrade(
    conn: &mut Connection,
    steps: &'static [Step],
    upgraded: &dyn Fn(&str),
) -> Result<(), OpenError> {
    let after = |step: &Step| upgraded(&step.version.to_string());
    migrate(conn, steps, &after).map_err(|error| match error {
        Error::Step { name, .. } | Error::Violation { name, .. } => OpenError::Upgrade {
            step: name,
            source: error,
        },
        other => OpenError::from(other),
    })
}

/// `review.db`, whose failures leave the file and let the app start.
struct Review {
    found: Option<i64>,
    pending: bool,
}

impl Review {
    fn read(path: &Path) -> Self {
        let found = match stored_version(path) {
            Ok(found) => found,
            Err(error) => {
                tracing::warn!(scope = "storage", %error, "review.db left as it is");
                None
            }
        };
        let refused = found.and_then(|found| check_version(found, REVIEW).err());
        if let Some(error) = &refused {
            tracing::warn!(scope = "storage", %error, "review.db left as it is");
        }
        Self {
            found,
            pending: refused.is_none()
                && found.is_some_and(|found| found > 0 && found < newest(REVIEW)),
        }
    }

    /// The version reached, and whether nothing is left to run that could.
    fn upgrade(&self, path: &Path, upgraded: &dyn Fn(&str)) -> (Option<i64>, bool) {
        if !self.pending {
            return (self.found, true);
        }
        let ran = connect(path)
            .map_err(OpenError::from)
            .and_then(|mut conn| upgrade(&mut conn, REVIEW, upgraded));
        match ran {
            Ok(()) => (Some(newest(REVIEW)), true),
            Err(error) => {
                tracing::warn!(scope = "storage", %error, "review.db left as it is");
                (self.found, false)
            }
        }
    }
}
