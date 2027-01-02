//! A `data.db` that is already there, and what stops a move.

mod common;

use std::os::unix::fs::MetadataExt as _;
use std::os::unix::net::UnixListener;
use std::panic::{AssertUnwindSafe, catch_unwind};

use common::{BASELINE, Home, Outcome, apply_step, upgrade};
use kira_files::lock;
use kira_svc_datamove::{BlockMove, Error, Point};
use kira_svc_store::{connect, migrate, steps::Step};

const DATA: &[Step] = &[Step {
    version: 1,
    name: "data_baseline",
    sql: BASELINE,
}];

/// A home whose run was killed with our finished copy in place.
fn copied() -> Result<Home, Box<dyn std::error::Error>> {
    let home = Home::filled()?;
    let stop = |point: Point| assert_ne!(point, Point::Compared, "killed");
    assert!(catch_unwind(AssertUnwindSafe(|| upgrade(&home, &stop))).is_err());
    Ok(home)
}

/// `data.db` went aside whole, and the new one holds the rows of `kira.db`.
fn assert_set_aside(home: &Home) -> Outcome {
    let before = home.dump("kira.db")?;
    upgrade(home, &|_| {})?;
    assert_eq!(home.both()?, before);
    let asides = home.asides()?;
    assert_eq!(asides.len(), 1);
    assert!(asides[0].join("data.db").exists() || asides[0].join("data.db-wal").exists());
    Ok(())
}

#[test]
fn our_copy_is_kept() -> Outcome {
    let home = copied()?;
    let file = std::fs::metadata(home.path("data.db"))?.ino();
    upgrade(&home, &|_| {})?;
    assert_eq!(std::fs::metadata(home.path("data.db"))?.ino(), file);
    assert!(home.asides()?.is_empty());
    Ok(())
}

#[test]
fn a_file_without_rows_is_replaced() -> Outcome {
    for version in [0, 1] {
        let home = Home::filled()?;
        let mut data = connect(&home.path("data.db"))?;
        if version == 1 {
            migrate(&mut data, DATA, &|_| {})?;
        }
        drop(data);
        let before = home.dump("kira.db")?;
        upgrade(&home, &|_| {})?;
        assert_eq!(home.both()?, before);
        assert!(home.asides()?.is_empty());
    }
    Ok(())
}

#[test]
fn a_file_with_other_rows_is_set_aside() -> Outcome {
    // A value changed, a row gone, a row added: each since the copy was made.
    for sql in [
        "UPDATE config_last_valid SET value_json = '[1]' WHERE folder = 'environments'",
        "DELETE FROM config_last_valid WHERE folder = 'environments'",
        "INSERT INTO runner_grants VALUES ('s9', 'db', x'09', x'09', '{}')",
    ] {
        let home = copied()?;
        home.run(sql)?;
        assert_set_aside(&home)?;
    }
    Ok(())
}

#[test]
fn an_unreadable_or_newer_file_is_set_aside() -> Outcome {
    let unreadable = Home::filled()?;
    std::fs::write(
        unreadable.path("data.db"),
        b"not a database, not a database",
    )?;
    assert_set_aside(&unreadable)?;

    let newer = copied()?;
    connect(&newer.path("data.db"))?.execute_batch("UPDATE schema_version SET version = 2")?;
    assert_set_aside(&newer)
}

#[test]
fn a_wal_without_its_database_is_set_aside() -> Outcome {
    let home = Home::filled()?;
    std::fs::write(home.path("data.db-wal"), b"stray")?;
    assert_set_aside(&home)
}

#[test]
fn from_the_step_on_the_data_file_is_left_alone() -> Outcome {
    let home = Home::filled()?;
    upgrade(&home, &|_| {})?;
    std::fs::remove_file(home.path("data.db"))?;
    upgrade(&home, &|_| {})?;
    assert!(!home.path("data.db").exists());

    std::fs::write(home.path("data.db"), b"the program's business")?;
    upgrade(&home, &|_| {})?;
    assert_eq!(
        std::fs::read(home.path("data.db"))?,
        b"the program's business"
    );
    assert!(home.asides()?.is_empty());
    Ok(())
}

/// A run killed after its commit left the checkpoint to the next start.
#[test]
fn the_next_start_puts_a_moved_commit_on_disk() -> Outcome {
    let home = Home::filled()?;
    let killed = connect(&home.path("kira.db"))?;
    let after = |_| {};
    let mut mover = BlockMove::new(home.dir(), jiff::Timestamp::now(), &after);
    mover.prepare(&killed)?;
    apply_step(&killed, Some(&mover))?;
    killed.execute_batch("DETACH DATABASE moved")?;
    let wal = home.path("kira.db-wal");
    assert!(std::fs::metadata(&wal)?.len() > 0);

    upgrade(&home, &|_| {})?;

    assert_eq!(std::fs::metadata(&wal)?.len(), 0);
    Ok(())
}

/// Something else reads `kira.db` inside a transaction: a shell, a backup tool.
fn reading(home: &Home) -> Result<kira_svc_store::Connection, Box<dyn std::error::Error>> {
    let reader = connect(&home.path("kira.db"))?;
    reader.execute_batch("BEGIN; SELECT count(*) FROM tabs")?;
    Ok(reader)
}

#[test]
fn a_reader_stops_neither_the_move_nor_a_later_start() -> Outcome {
    let home = Home::filled()?;
    let kira = connect(&home.path("kira.db"))?;
    let after = |_| {};
    let mut mover = BlockMove::new(home.dir(), jiff::Timestamp::now(), &after);
    mover.prepare(&kira)?;
    apply_step(&kira, Some(&mover))?;
    let reader = reading(&home)?;
    // A commit the reader's snapshot lacks: no checkpoint can empty the WAL now.
    kira.execute_batch("UPDATE windows SET sort_order = sort_order + 1")?;
    mover.finish(&kira)?;
    assert!(std::fs::metadata(home.path("kira.db-wal"))?.len() > 0);
    upgrade(&home, &|_| {})?;
    drop(reader);
    Ok(())
}

#[test]
fn a_copy_that_differs_never_becomes_the_data_file() -> Outcome {
    let home = Home::filled()?;
    let before = home.dump("kira.db")?;
    let new = home.path("data.db.new");
    let change = |point: Point| {
        if point == Point::Copied {
            let copy = connect(&new).unwrap();
            copy.execute_batch("UPDATE config_last_valid SET recorded_at = recorded_at + 1")
                .unwrap();
        }
    };
    let kira = connect(&home.path("kira.db"))?;
    let mut mover = BlockMove::new(home.dir(), jiff::Timestamp::now(), &change);
    assert!(matches!(mover.prepare(&kira), Err(Error::Differs { .. })));
    assert_eq!(home.dump("kira.db")?, before);
    assert!(!home.path("data.db").exists());
    Ok(())
}

#[test]
fn a_failed_move_aside_leaves_no_partial_folder() -> Outcome {
    let home = copied()?;
    home.run("UPDATE config_last_valid SET value_json = '[1]' WHERE folder = 'environments'")?;
    // What cannot be copied, after `data.db` itself was.
    let _socket = UnixListener::bind(home.path("data.db-wal"))?;
    let file = std::fs::read(home.path("data.db"))?;
    let kira = connect(&home.path("kira.db"))?;
    let after = |_| {};
    let mut mover = BlockMove::new(home.dir(), jiff::Timestamp::now(), &after);
    assert!(mover.prepare(&kira).is_err());
    assert!(home.asides()?.is_empty());
    assert_eq!(std::fs::read(home.path("data.db"))?, file);
    Ok(())
}

/// The move is refused, no row of `kira.db` changes and no data file is left.
fn assert_refused(home: &Home, why: impl Fn(&Error) -> bool) -> Outcome {
    let before = home.dump("kira.db")?;
    let kira = connect(&home.path("kira.db"))?;
    let after = |_| {};
    let mut mover = BlockMove::new(home.dir(), jiff::Timestamp::now(), &after);
    match mover.prepare(&kira) {
        Err(error) => assert!(why(&error), "{error}"),
        Ok(()) => panic!("the move was not refused"),
    }
    let keys: bool = kira.query_row("PRAGMA foreign_keys", [], |row| row.get(0))?;
    assert!(keys);
    assert_eq!(home.dump("kira.db")?, before);
    for left in [
        "data.db",
        "data.db.new",
        "data.db.new-wal",
        "data.db.new-shm",
    ] {
        assert!(!home.path(left).exists(), "{left}");
    }
    Ok(())
}

#[test]
fn a_missing_or_extra_column_refuses_the_move() -> Outcome {
    for (sql, odd) in [
        ("ALTER TABLE runner_grants DROP COLUMN salt", "salt"),
        (
            "ALTER TABLE config_last_valid ADD COLUMN extra TEXT",
            "extra",
        ),
    ] {
        let home = Home::filled()?;
        home.run(sql)?;
        assert_refused(
            &home,
            |error| matches!(error, Error::Columns { column, .. } if column == odd),
        )?;
    }
    Ok(())
}

#[test]
fn a_child_without_parent_refuses_the_move() -> Outcome {
    let home = Home::filled()?;
    home.run(include_str!("testdata/orphan.sql"))?;
    assert_refused(&home, |error| {
        matches!(error, Error::Violation { rowid: Some(_), .. })
    })
}

#[test]
fn a_held_data_lock_refuses_the_move() -> Outcome {
    let home = Home::filled()?;
    let held = lock::try_lock(&home.path("data.lock"))?;
    assert!(held.is_some());
    assert_refused(&home, |error| matches!(error, Error::Held))
}
