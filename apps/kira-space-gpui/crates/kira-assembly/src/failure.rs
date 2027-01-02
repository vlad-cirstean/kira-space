//! Why the app could not start, worded for the person: a headline, what to do, and the error.

#[cfg(test)]
mod tests;

use std::error::Error;
use std::path::Path;

use kira_service::Clock;
use kira_svc_store::{Error as StoreError, OpenError};

const APP: &str = "Kira Space";

/// The longest detail, in bytes.
const DETAIL_BYTES: usize = 500;

const BUG: &str = "This is a bug. Please report it with the details below.";

/// What failed, at which point of the start.
pub enum Cause<'a> {
    Open(&'a OpenError),
    Logging(&'a dyn Error),
    WindowList(&'a dyn Error),
    WindowCreate(&'a dyn Error),
    Run(&'a dyn Error),
}

/// This copy of the app and its home.
pub struct Install<'a> {
    pub version: &'a str,
    pub home: &'a Path,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Failure {
    pub step: &'static str,
    /// Whether the person can act on it; otherwise the advice says it is a bug.
    pub expected: bool,
    /// One short sentence, never holding the error's text.
    pub headline: String,
    pub advice: String,
    /// The error on one line, at most [`DETAIL_BYTES`].
    pub detail: String,
    /// The whole error.
    pub error: String,
}

/// `None` for a home another copy owns: that is logged, and the program ends well.
pub fn classify(cause: &Cause<'_>, install: &Install<'_>) -> Option<Failure> {
    let Install { version, home } = *install;
    let writable = |folder: &Path| {
        format!(
            "Check that {} exists, is a folder you can write to, and that the disk isn't full.",
            folder.display()
        )
    };
    let database = home.join("kira.db");
    let bug = |step, what: &str| {
        (
            step,
            false,
            format!("{APP} couldn't {what}."),
            BUG.to_owned(),
        )
    };
    let told = |step, headline: String, advice: String| (step, true, headline, advice);
    let cannot =
        |step, what: &str, advice: String| told(step, format!("{APP} couldn't {what}."), advice);

    let (error, (step, expected, headline, advice)) = match cause {
        Cause::Logging(error) => (
            error.to_string(),
            cannot(
                "logging",
                "open its log folder",
                writable(&home.join("logs")),
            ),
        ),
        Cause::WindowList(error) => (
            error.to_string(),
            bug("windowList", "read its saved windows"),
        ),
        Cause::WindowCreate(error) => (
            error.to_string(),
            cannot(
                "windowCreate",
                "save its window layout",
                format!(
                    "The disk may be full, or the database at {} may be read-only.",
                    database.display()
                ),
            ),
        ),
        Cause::Run(error) => (error.to_string(), bug("run", "open its main window")),
        Cause::Open(error) => {
            let full = error
                .disk_full()
                .then(|| format!("The disk is full. Free some space, then open {APP} again."));
            let words = match error {
                OpenError::Held => return None,
                OpenError::Layout(_) => {
                    cannot("ensureLayout", "create its data folder", writable(home))
                }
                OpenError::Lock(_) => cannot(
                    "instanceLock",
                    "check for another running copy",
                    writable(home),
                ),
                &OpenError::TooNew { found, known } => told(
                    "storage",
                    format!("This copy of {APP} is older than your data."),
                    format!(
                        "Your {APP} data is at format version {found}; this copy ({version}) \
                         understands up to {known}. Open the newer version of {APP}, or update \
                         this one. Your data has not been changed."
                    ),
                ),
                &OpenError::TooOld { found, baseline } => told(
                    "storage",
                    format!("Your {APP} data predates v0.3.40."),
                    format!(
                        "Your data is at format version {found}; this copy ({version}) starts at \
                         {baseline}. Open it with v0.3.40 first, then update. Your data has not \
                         been changed."
                    ),
                ),
                OpenError::Backup(_) => cannot(
                    "backup",
                    "back up your data before updating it",
                    format!(
                        "{} Your data has not been changed.",
                        full.unwrap_or_else(|| writable(home))
                    ),
                ),
                OpenError::Upgrade { source, .. } => cannot(
                    "upgrade",
                    "update its database",
                    full.unwrap_or_else(|| match source {
                        // The move of the block's rows: a held lock or a row that does not
                        // compare, which no look at the folder explains.
                        StoreError::Stage { .. } => format!(
                            "Your data has not been lost, and a copy made before the update is in \
                             {}. Quit any other copy of {APP}, then try again.",
                            home.join("backups").display()
                        ),
                        _ => writable(home),
                    }),
                ),
                OpenError::Open(_) => cannot(
                    "storage",
                    "open its database",
                    format!(
                        "The database at {} may be damaged, unreadable, or in use by another copy \
                         of {APP}. Quit any other copy and try again.",
                        database.display()
                    ),
                ),
                OpenError::Settings(_) => bug("settings", "read its settings"),
            };
            let text = match error {
                OpenError::Upgrade { step, .. } => format!("upgrade step {step}: {error}"),
                _ => error.to_string(),
            };
            (text, words)
        }
    };
    Some(Failure {
        step,
        expected,
        headline,
        advice,
        detail: one_line(&error, DETAIL_BYTES),
        error,
    })
}

/// Child output never reaches the screen unbounded.
fn one_line(text: &str, bytes: usize) -> String {
    let joined = text.replace("\r\n", " ").replace(['\r', '\n'], " ");
    let line = joined.trim();
    line[..line.floor_char_boundary(bytes)].to_owned()
}

impl Failure {
    /// What the window says under the headline.
    pub fn body(&self, install: &Install<'_>) -> String {
        format!(
            "{}\n\nDetails: {}\n\n{APP} {}\nLog folder: {}",
            self.advice,
            self.detail,
            install.version,
            install.home.join("logs").display()
        )
    }

    /// What goes to stderr: from a terminal it may be all there is.
    pub fn report(&self, install: &Install<'_>, clock: &dyn Clock) -> String {
        format!(
            "[{}] {APP}: {}: {}\n\n{}\n",
            kira_base::time::iso(clock.now().timestamp()),
            self.step,
            self.headline,
            self.body(install)
        )
    }

    /// What "Copy Details" puts on the clipboard.
    pub fn copy_text(&self, install: &Install<'_>) -> String {
        format!(
            "{APP} {}\nStep: {}\nLog folder: {}\nDatabase: {}\n\n{}\n{}\n\nFull error:\n{}",
            install.version,
            self.step,
            install.home.join("logs").display(),
            install.home.join("kira.db").display(),
            self.headline,
            self.advice,
            self.error
        )
    }
}

/// Whether a failed start may open a window: `KIRA_NO_STARTUP_ALERT` turns it off for a program
/// nobody watches.
pub fn alert_enabled() -> bool {
    alert_allowed(std::env::var_os("KIRA_NO_STARTUP_ALERT").as_deref())
}

fn alert_allowed(value: Option<&std::ffi::OsStr>) -> bool {
    value.is_none_or(|value| value.is_empty() || value == "0" || value == "false")
}
