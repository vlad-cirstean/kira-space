//! The copy of the databases made before an upgrade, under `<home>/backups/`. `new` is a copy
//! being made, `open` one whose upgrade has not ended, `<version>-<UTC time>` a closed one.

use std::error::Error as StdError;
use std::io;
use std::path::{Path, PathBuf};

use kira_files::{FileError, Perm, RenameOptions, Service, WriteOptions};
use rusqlite::backup::{Backup, StepResult};
use rusqlite::{Connection, ffi};
use serde::{Deserialize, Serialize};

use crate::error::Error;
use crate::home::lock_data;
use crate::open::{open_plain, set_mode};
use crate::sql;

const NEW: &str = "new";
const OPEN: &str = "open";
const MANIFEST: &str = "backup.json";
const MANIFEST_MAX: u64 = 1 << 16;
/// Closed copies kept, the one just closed included.
const KEPT: usize = 2;

pub(crate) type Cause = Box<dyn StdError + Send + Sync>;

/// The stored versions, `None` for a database there is no file of or that cannot be read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Versions {
    pub(crate) kira: Option<i64>,
    pub(crate) review: Option<i64>,
    /// Absent in the manifest of a build before the move.
    #[serde(default)]
    pub(crate) data: Option<i64>,
}

impl Versions {
    /// A step ran on a database since `before` was taken.
    fn above(self, before: Self) -> bool {
        // A `data.db` made by the move is no step of one that was there.
        let data = matches!((self.data, before.data), (Some(now), Some(then)) if now > then);
        self.kira > before.kira || self.review > before.review || data
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    app_version: String,
    time: String,
    before: Versions,
    /// Set when `kira.db` reached its newest step.
    after: Option<Versions>,
    /// There was a `data.db` and the folder lacks it: a restore leaves the home's one alone.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    data_not_copied: bool,
}

/// How a copy ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Copied {
    Whole,
    /// `review.db` could not be copied, so no step of it may run. Without a step of `kira.db` to
    /// come, no copy was kept either.
    WithoutReview,
}

/// What a copy is made of: the connection that will upgrade `kira.db`, `review.db`, and `data.db`
/// once the block's rows are in it.
pub(crate) struct Sources<'a> {
    pub(crate) kira: &'a Connection,
    pub(crate) review: Option<&'a Path>,
    pub(crate) data: Option<&'a Path>,
    /// The data program has a step to run on `data.db`: it may not go without its copy.
    pub(crate) data_pending: bool,
    /// Without a step of `kira.db` or `data.db` to come, a copy is only worth making with
    /// `review.db` in it.
    pub(crate) kira_pending: bool,
}

pub(crate) struct Backups {
    files: Service,
    dir: PathBuf,
}

impl Backups {
    pub(crate) fn new(home: &Path) -> Self {
        Self {
            files: Service::host_private(),
            dir: home.join("backups"),
        }
    }

    /// Removes a copy that was killed while being made.
    pub(crate) fn discard_unfinished(&self) -> Result<(), FileError> {
        self.files.remove_all(&self.dir.join(NEW))
    }

    /// Whether the open copy must stay as the one of the state before the upgrade.
    /// `kira_pending` says a step of `kira.db` is still to run. An open copy that cannot be read
    /// is moved aside, named for `time`, so that a new one is made.
    pub(crate) fn keep_open(
        &self,
        now: Versions,
        kira_pending: bool,
        time: jiff::Timestamp,
    ) -> Result<bool, Cause> {
        if !self.files.exists(&self.dir.join(OPEN))? {
            return Ok(false);
        }
        let manifest = match self.manifest(OPEN) {
            Ok(manifest) => manifest,
            Err(error) => {
                tracing::warn!(scope = "storage", %error, "unreadable open backup moved aside");
                self.move_open(&format!("unreadable-{}", time.strftime(FOLDER_TIME)))?;
                return Ok(false);
            }
        };
        // Its upgrade ended and a newer build has another step: this copy is done.
        if manifest.after.is_some() && kira_pending {
            self.rename_closed(&manifest)?;
            return Ok(false);
        }
        // Equal versions after an upgrade that stayed open: a step fails each time, and a new
        // copy at each start would add nothing.
        Ok(now.above(manifest.before) || (manifest.after.is_some() && now == manifest.before))
    }

    /// Copies the databases into `open`, replacing one made from the same versions.
    /// `before_rename` is called once the copy is whole.
    pub(crate) fn copy(
        &self,
        sources: &Sources<'_>,
        versions: Versions,
        app_version: &str,
        time: jiff::Timestamp,
        before_rename: &dyn Fn(),
    ) -> Result<Copied, Cause> {
        let new = self.dir.join(NEW);
        let copied = match self.fill(&new, sources, versions, app_version, time) {
            Ok(Copied::WithoutReview) if !sources.kira_pending && !sources.data_pending => {
                self.drop_unfinished(&new);
                return Ok(Copied::WithoutReview);
            }
            Ok(copied) => copied,
            Err(error) => {
                self.drop_unfinished(&new);
                return Err(error);
            }
        };
        before_rename();
        let open = self.dir.join(OPEN);
        self.files.remove_all(&open)?;
        self.files.rename(&new, &open, RenameOptions::default())?;
        Ok(copied)
    }

    fn drop_unfinished(&self, new: &Path) {
        if let Err(left) = self.files.remove_all(new) {
            tracing::warn!(scope = "storage", error = %left, "unfinished backup left");
        }
    }

    fn fill(
        &self,
        new: &Path,
        sources: &Sources<'_>,
        versions: Versions,
        app_version: &str,
        time: jiff::Timestamp,
    ) -> Result<Copied, Cause> {
        self.files.mkdir_all(new)?;
        for dir in [self.dir.as_path(), new] {
            set_mode(dir, 0o700)?;
        }
        self.database(sources.kira, &new.join("kira.db"), versions.kira)?;
        let mut copied = Copied::Whole;
        if let Some(review) = sources.review {
            let to = new.join("review.db");
            let made = open_plain(review)
                .map_err(Cause::from)
                .and_then(|conn| self.database(&conn, &to, versions.review));
            // The app starts without reviews rather than not at all.
            if let Err(error) = made {
                tracing::warn!(scope = "storage", %error, "review.db left as it is");
                self.files.remove_all(&to)?;
                copied = Copied::WithoutReview;
            }
        }
        let mut data_not_copied = false;
        if let Some(data) = sources.data {
            let to = new.join("data.db");
            if let Err(error) = self.data(data, &to, versions.data) {
                // The program upgrades it itself, so only an uncopied pending one stops us.
                if sources.data_pending {
                    return Err(error);
                }
                tracing::warn!(scope = "storage", %error, "data.db not copied");
                self.files.remove_all(&to)?;
                data_not_copied = true;
            }
        }
        self.write_manifest(
            new,
            &Manifest {
                app_version: app_version.to_owned(),
                time: kira_base::time::iso(time),
                before: versions,
                after: None,
                data_not_copied,
            },
        )?;
        Ok(copied)
    }

    /// `data.db`, under the lock of the program that owns it.
    fn data(&self, from: &Path, to: &Path, version: Option<i64>) -> Result<(), Cause> {
        let home = from.parent().unwrap_or(from);
        let _lock = lock_data(home)?.ok_or("the data program still holds data.lock")?;
        self.database(&open_plain(from)?, to, version)
    }

    /// One database by SQLite's backup call, read back. SQLite syncs the copy at its commit.
    fn database(&self, source: &Connection, to: &Path, version: Option<i64>) -> Result<(), Cause> {
        // Made first, so that it never has another mode.
        self.files.write(to, b"", &private())?;
        let mut copy = open_plain(to)?;
        copy.pragma_update(None, "synchronous", "FULL")?;
        // All pages in one step, which waits out a locked database as long as any statement does.
        if Backup::new(source, &mut copy)?.step(-1)? != StepResult::Done {
            let busy = ffi::Error::new(ffi::SQLITE_BUSY);
            return Err(rusqlite::Error::SqliteFailure(busy, None).into());
        }
        copy.pragma_update(None, "journal_mode", "DELETE")?;
        let read: Option<i64> = copy.query_row(sql::READ_VERSION, [], |row| row.get(0)).ok();
        copy.close().map_err(|(_, error)| error)?;
        if read.unwrap_or(0) != version.unwrap_or(0) {
            let what = format!("the copy of {} reads another version", to.display());
            return Err(what.into());
        }
        Ok(())
    }

    /// Records the versions the upgrade reached, and closes the copy when `done`. Removes older
    /// closed copies then.
    pub(crate) fn close(&self, after: Versions, done: bool) -> Result<bool, Cause> {
        let open = self.dir.join(OPEN);
        if !self.files.exists(&open)? {
            return Ok(false);
        }
        let mut manifest = self.manifest(OPEN)?;
        manifest.after = Some(after);
        self.write_manifest(&open, &manifest)?;
        if !done {
            return Ok(false);
        }
        let name = self.rename_closed(&manifest)?;
        self.drop_repeats(&name, &manifest)?;
        self.prune()?;
        Ok(true)
    }

    /// A copy from a run whose steps all belong to `data.db` records no change. While such a step
    /// fails, each start makes one: only the newest is kept, so that they do not push out the
    /// copies of other versions.
    fn drop_repeats(&self, newest: &str, manifest: &Manifest) -> Result<(), FileError> {
        let repeat =
            |other: &Manifest| other.before == manifest.before && other.after == Some(other.before);
        if !repeat(manifest) || manifest.data_not_copied {
            return Ok(());
        }
        for (_, name) in self.closed()? {
            // One that cannot be read is no repeat.
            if name != newest && self.manifest(&name).is_ok_and(|other| repeat(&other)) {
                self.files.remove_all(&self.dir.join(name))?;
            }
        }
        Ok(())
    }

    /// Closed copies, oldest first, as their time and name.
    fn closed(&self) -> Result<Vec<(String, String)>, FileError> {
        let mut closed: Vec<(String, String)> = self
            .files
            .read_dir(&self.dir)?
            .into_iter()
            .filter_map(|entry| {
                let name = entry.name.into_string().ok()?;
                let time = closed_time(&name)?.to_owned();
                Some((time, name))
            })
            .collect();
        closed.sort();
        Ok(closed)
    }

    fn manifest(&self, folder: &str) -> Result<Manifest, Cause> {
        let path = self.dir.join(folder).join(MANIFEST);
        let (bytes, _) = self.files.read(&path, MANIFEST_MAX)?;
        Ok(serde_json::from_slice(&bytes)?)
    }

    fn write_manifest(&self, dir: &Path, manifest: &Manifest) -> Result<(), Cause> {
        let text = serde_json::to_vec(manifest)?;
        self.files.write(&dir.join(MANIFEST), &text, &private())?;
        Ok(())
    }

    /// Gives the name the copy now has.
    fn rename_closed(&self, manifest: &Manifest) -> Result<String, Cause> {
        let time = kira_base::time::parse_iso(&manifest.time)?;
        let name = closed_name(manifest.before.kira.unwrap_or(0), time);
        self.move_open(&name)?;
        Ok(name)
    }

    fn move_open(&self, name: &str) -> Result<(), Cause> {
        self.files.rename(
            &self.dir.join(OPEN),
            &self.dir.join(name),
            RenameOptions::default(),
        )?;
        Ok(())
    }

    fn prune(&self) -> Result<(), FileError> {
        let closed = self.closed()?;
        let old = closed.len().saturating_sub(KEPT);
        for (_, name) in closed.into_iter().take(old) {
            self.files.remove_all(&self.dir.join(name))?;
        }
        Ok(())
    }
}

/// Mode 0600 whatever the umask.
fn private() -> WriteOptions {
    WriteOptions {
        mode: Some(0o600),
        perm: Perm::Static,
        ..WriteOptions::default()
    }
}

/// The time in the name of a folder under `backups/`, in UTC.
pub const FOLDER_TIME: &str = "%Y%m%dT%H%M%S%.3fZ";

fn closed_name(version: i64, time: jiff::Timestamp) -> String {
    format!("{version}-{}", time.strftime(FOLDER_TIME))
}

/// The time part of a closed copy's name; `None` for any other name.
fn closed_time(name: &str) -> Option<&str> {
    let (version, time) = name.split_once('-')?;
    let digits = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    let stamp = time.strip_suffix('Z')?;
    let (date, clock) = stamp.split_once('T')?;
    let (seconds, millis) = clock.split_once('.')?;
    let shaped = date.len() == 8 && seconds.len() == 6 && millis.len() == 3;
    let all = [version, date, seconds, millis].into_iter().all(digits);
    (shaped && all).then_some(time)
}

/// Whether an error says the disk is full.
pub(crate) fn disk_full(error: &(dyn StdError + 'static)) -> bool {
    if let Some(error) = error.downcast_ref::<Error>() {
        return error.disk_full();
    }
    if let Some(error) = error.downcast_ref::<rusqlite::Error>() {
        return error.sqlite_error_code() == Some(rusqlite::ErrorCode::DiskFull);
    }
    let code = error
        .downcast_ref::<FileError>()
        .and_then(FileError::raw_os_error)
        .or_else(|| error.downcast_ref::<io::Error>()?.raw_os_error());
    code.is_some_and(|code| io::Error::from_raw_os_error(code).kind() == io::ErrorKind::StorageFull)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::open::connect;

    fn at(second: u32) -> jiff::Timestamp {
        kira_base::time::parse_iso(&format!("2026-01-02T03:04:{second:02}.000Z")).unwrap()
    }

    /// A database at version 1 in `home`.
    fn database(home: &Path, name: &str) -> Connection {
        let conn = connect(&home.join(name)).unwrap();
        conn.execute_batch(
            "CREATE TABLE schema_version (version INTEGER NOT NULL); \
             INSERT INTO schema_version VALUES (1)",
        )
        .unwrap();
        conn
    }

    /// One start that copies and closes, as when only `data.db` has a step and it never runs.
    fn copy_and_close(home: &Path, kira: &Connection, versions: Versions, second: u32) {
        let backups = Backups::new(home);
        let data = home.join("data.db");
        let sources = Sources {
            kira,
            review: None,
            data: versions.data.map(|_| data.as_path()),
            data_pending: versions.data.is_some(),
            kira_pending: versions.data.is_none(),
        };
        backups
            .copy(&sources, versions, "0.0.0", at(second), &|| {})
            .unwrap();
        assert!(backups.close(versions, true).unwrap());
    }

    #[test]
    fn repeats_of_a_pending_data_step_push_out_no_older_copy() {
        let home = tempfile::tempdir().unwrap();
        let kira = database(home.path(), "kira.db");
        drop(database(home.path(), "data.db"));
        let older = Versions {
            kira: Some(1),
            ..Versions::default()
        };
        copy_and_close(home.path(), &kira, older, 1);
        let repeated = Versions {
            data: Some(1),
            ..older
        };
        for second in 2..5 {
            copy_and_close(home.path(), &kira, repeated, second);
        }
        let closed = Backups::new(home.path()).closed().unwrap();
        let times: Vec<_> = closed.iter().map(|(time, _)| time.as_str()).collect();
        assert_eq!(times, ["20260102T030401.000Z", "20260102T030404.000Z"]);
    }

    #[test]
    fn a_data_file_that_could_not_be_copied_is_said_in_the_manifest() {
        let home = tempfile::tempdir().unwrap();
        let kira = database(home.path(), "kira.db");
        drop(database(home.path(), "data.db"));
        let data = home.path().join("data.db");
        let sources = Sources {
            kira: &kira,
            review: None,
            data: Some(&data),
            data_pending: false,
            kira_pending: true,
        };
        let versions = Versions {
            kira: Some(1),
            data: Some(1),
            review: None,
        };
        let backups = Backups::new(home.path());
        let _running = lock_data(home.path()).unwrap().unwrap();
        backups
            .copy(&sources, versions, "0.0.0", at(1), &|| {})
            .unwrap();
        assert!(backups.manifest(OPEN).unwrap().data_not_copied);
        assert!(!home.path().join("backups/open/data.db").exists());
    }

    /// The data program may take its whole stop bound to let go.
    #[test]
    fn the_data_lock_is_waited_for_past_a_slow_stop() {
        let home = tempfile::tempdir().unwrap();
        let held = lock_data(home.path()).unwrap().unwrap();
        let stopping = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(8));
            drop(held);
        });
        assert!(lock_data(home.path()).unwrap().is_some());
        stopping.join().unwrap();
    }

    #[test]
    fn only_a_closed_copy_is_named_for_removal() {
        let time = kira_base::time::parse_iso("2026-01-02T03:04:05.006Z").unwrap();
        let name = closed_name(140, time);
        assert_eq!(name, "140-20260102T030405.006Z");
        assert_eq!(closed_time(&name), Some("20260102T030405.006Z"));
        for other in ["new", "open", "140-mine", "x-20260102T030405.006Z", "140"] {
            assert_eq!(closed_time(other), None, "{other}");
        }
    }
}
