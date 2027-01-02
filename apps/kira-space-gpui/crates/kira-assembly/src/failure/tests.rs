use std::ffi::OsStr;
use std::io;
use std::path::Path;

use kira_service::SystemClock;
use kira_svc_store::{Error as StoreError, OpenError, StageError};

use super::*;

fn install() -> Install<'static> {
    Install {
        version: "9.9.9-test",
        home: Path::new("/tmp/kira-space-test-home"),
    }
}

const NEEDLE: &str = "sentinel-raw-error-9f3c2";

fn violation() -> StoreError {
    StoreError::Violation {
        name: "windows",
        table: NEEDLE.to_owned(),
        rowid: 1,
        parent: "p".to_owned(),
    }
}

/// Every cause the start can fail with.
fn failures() -> Vec<Failure> {
    let cause = || Box::new(io::Error::other(NEEDLE));
    let opens = [
        OpenError::Layout(cause()),
        OpenError::Lock(io::Error::other(NEEDLE)),
        OpenError::TooNew {
            found: 19,
            known: 17,
        },
        OpenError::TooOld {
            found: 130,
            baseline: 140,
        },
        OpenError::Backup(cause()),
        OpenError::Upgrade {
            step: "windows",
            source: violation(),
        },
        OpenError::Open(violation()),
        OpenError::Settings(cause()),
    ];
    let error = io::Error::other(NEEDLE);
    let other = [
        Cause::Logging(&error),
        Cause::WindowList(&error),
        Cause::WindowCreate(&error),
        Cause::Run(&error),
    ];
    opens
        .iter()
        .map(Cause::Open)
        .chain(other)
        .map(|cause| classify(&cause, &install()).expect("a failure"))
        .collect()
}

#[test]
fn every_cause_has_words_and_an_honest_column() {
    let found: Vec<(&str, bool)> = failures().iter().map(|f| (f.step, f.expected)).collect();
    assert_eq!(
        found,
        [
            ("ensureLayout", true),
            ("instanceLock", true),
            ("storage", true),
            ("storage", true),
            ("backup", true),
            ("upgrade", true),
            ("storage", true),
            ("settings", false),
            ("logging", true),
            ("windowList", false),
            ("windowCreate", true),
            ("run", false),
        ]
    );
    for failure in failures() {
        assert!(!failure.headline.is_empty() && !failure.advice.is_empty());
        assert!(!failure.headline.contains(NEEDLE), "{}", failure.headline);
        if !failure.expected {
            assert_eq!(failure.advice, BUG);
        }
    }
    assert!(classify(&Cause::Open(&OpenError::Held), &install()).is_none());
}

#[test]
fn a_database_of_another_age_names_both_versions() {
    let of = |error: OpenError| classify(&Cause::Open(&error), &install()).expect("a failure");
    let newer = of(OpenError::TooNew {
        found: 19,
        known: 17,
    });
    assert!(newer.advice.contains("19") && newer.advice.contains("17"));
    assert!(!newer.headline.contains("19"));
    let older = of(OpenError::TooOld {
        found: 130,
        baseline: 140,
    });
    assert!(older.headline.contains("predates v0.3.40"));
    assert!(older.advice.contains("130") && older.advice.contains("140"));
    assert!(older.advice.contains("v0.3.40 first"));
    let generic = of(OpenError::Open(violation()));
    assert!(!generic.headline.contains("older than your data"));
}

#[test]
fn a_full_disk_is_said_so() {
    let error = OpenError::Upgrade {
        step: "windows",
        source: StoreError::Chmod {
            path: "/tmp/db".into(),
            source: io::ErrorKind::StorageFull.into(),
        },
    };
    let failure = classify(&Cause::Open(&error), &install()).expect("a failure");
    assert!(failure.advice.starts_with("The disk is full."));
    assert!(failure.error.starts_with("upgrade step windows: "));
}

#[test]
fn the_detail_is_one_bounded_line_cut_at_a_character() {
    let long = "a line of a very long multi-line error\n".repeat(300);
    assert_eq!(one_line("one\r\ntwo\rthree\n", 500), "one two three");
    let cut = one_line(&long, DETAIL_BYTES);
    assert!(cut.len() <= DETAIL_BYTES && !cut.contains('\n'));
    let straddling = format!("{}é tail", "a".repeat(499));
    assert_eq!(one_line(&straddling, DETAIL_BYTES), "a".repeat(499));
}

#[test]
fn the_report_and_the_copied_text_hold_what_a_report_needs() {
    let failure = failures().remove(7);
    let report = failure.report(&install(), &SystemClock);
    assert!(report.contains("] Kira Space: settings: "));
    assert!(report.contains("9.9.9-test"));
    let copied = failure.copy_text(&install());
    for part in [
        "Step: settings",
        "Log folder: /tmp/kira-space-test-home/logs",
        "Database: /tmp/kira-space-test-home/kira.db",
        NEEDLE,
    ] {
        assert!(copied.contains(part), "{part}: {copied}");
    }
}

#[test]
fn the_environment_turns_the_window_off() {
    for (value, allowed) in [("", true), ("0", true), ("false", true), ("1", false)] {
        assert_eq!(alert_allowed(Some(OsStr::new(value))), allowed, "{value}");
    }
    assert!(alert_allowed(None));
}

#[test]
fn a_move_that_failed_does_not_send_the_person_to_the_disk() {
    let error = OpenError::Upgrade {
        step: "p1023_block_data",
        source: StoreError::Stage {
            name: "p1023_block_data",
            source: StageError {
                source: Box::new(io::Error::other(NEEDLE)),
                disk_full: false,
            },
        },
    };
    let failure = classify(&Cause::Open(&error), &install()).expect("a failure");
    assert!(failure.advice.contains("Quit any other copy"));
    assert!(failure.advice.contains("/tmp/kira-space-test-home/backups"));
    assert!(!failure.advice.contains("disk"));
}
