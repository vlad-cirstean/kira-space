mod common;

use std::collections::BTreeSet;
use std::panic::{AssertUnwindSafe, catch_unwind};

use common::{BASELINE, Home, Outcome, Rows, apply_step, dump, step, tables, upgrade};
use kira_svc_datamove::{BLOCK_VERSION, BlockMove, Error, Point};
use kira_svc_store::{Connection, connect};

const SPLIT: [&str; 3] = ["config_last_valid", "runner_grants", "secret_values"];

fn assert_moved(home: &Home, before: &Rows) -> Outcome {
    assert_eq!(home.version()?, BLOCK_VERSION);
    assert_eq!(&home.both()?, before);
    for left in ["data.db.new", "data.db.new-wal", "data.db.new-shm"] {
        assert!(!home.path(left).exists(), "{left}");
    }
    assert!(home.asides()?.is_empty());
    Ok(())
}

#[test]
fn every_row_is_in_one_file_and_unchanged() -> Outcome {
    let home = Home::filled()?;
    let before = home.dump("kira.db")?;
    upgrade(&home, &|_| {})?;
    assert_moved(&home, &before)?;

    let kira = home.dump("kira.db")?;
    let data = home.dump("data.db")?;
    for (table, rows) in &data {
        assert!(!rows.is_empty(), "the seed lacks {table}");
        assert_eq!(kira.contains_key(table), SPLIT.contains(&table.as_str()));
    }
    assert_eq!(data.len(), 19);
    assert_eq!(data["secret_values"].len(), 3);
    assert_eq!(kira["secret_values"].len(), 4);
    assert_eq!(data["config_last_valid"].len(), 2);
    assert_eq!(kira["config_last_valid"].len(), 3);
    assert_eq!(data["runner_grants"].len(), 1);
    assert_eq!(kira["runner_grants"].len(), 1);
    // A second start changes nothing.
    upgrade(&home, &|_| {})?;
    assert_moved(&home, &before)
}

#[test]
fn a_fresh_home_gets_an_empty_data_file() -> Outcome {
    let home = Home::empty()?;
    upgrade(&home, &|_| {})?;
    assert!(home.dump("data.db")?.values().all(Vec::is_empty));
    Ok(())
}

#[test]
fn a_run_killed_anywhere_ends_as_a_whole_one() -> Outcome {
    for at in [Point::Copied, Point::Compared] {
        let home = Home::filled()?;
        let before = home.dump("kira.db")?;
        let stop = |point: Point| assert_ne!(point, at, "killed");
        assert!(catch_unwind(AssertUnwindSafe(|| upgrade(&home, &stop))).is_err());
        upgrade(&home, &|_| {})?;
        assert_moved(&home, &before)?;
    }
    for commit in [false, true] {
        let home = Home::filled()?;
        let before = home.dump("kira.db")?;
        {
            let kira = connect(&home.path("kira.db"))?;
            let after = |_| {};
            let mut mover = BlockMove::new(home.dir(), jiff::Timestamp::now(), &after);
            mover.prepare(&kira)?;
            if commit {
                apply_step(&kira, Some(&mover))?;
            } else {
                kira.pragma_update(None, "foreign_keys", false)?;
                let tx = kira.unchecked_transaction()?;
                mover.remove(&tx)?;
            }
        }
        upgrade(&home, &|_| {})?;
        assert_moved(&home, &before)?;
    }
    Ok(())
}

#[test]
fn a_row_changed_after_the_copy_is_not_removed() -> Outcome {
    let home = Home::filled()?;
    let kira = connect(&home.path("kira.db"))?;
    let after = |_| {};
    let mut mover = BlockMove::new(home.dir(), jiff::Timestamp::now(), &after);
    mover.prepare(&kira)?;
    kira.execute_batch(
        "UPDATE config_last_valid SET recorded_at = 2 WHERE folder = 'environments'",
    )?;
    kira.pragma_update(None, "foreign_keys", false)?;
    let before = dump(&kira)?;
    let tx = kira.unchecked_transaction()?;
    // The step's transaction fails, so the row cannot be stranded where nothing reads it.
    assert!(matches!(
        mover.remove(&tx),
        Err(Error::Changed { table }) if table == "config_last_valid"
    ));
    drop(tx);
    assert_eq!(dump(&kira)?, before);
    drop(mover);
    drop(kira);
    // The next start finds another `data.db`, keeps it aside and copies again.
    let before = home.dump("kira.db")?;
    upgrade(&home, &|_| {})?;
    assert_eq!(home.both()?, before);
    assert_eq!(home.asides()?.len(), 1);
    Ok(())
}

#[test]
fn commits_are_synced_from_the_copy_to_the_end() -> Outcome {
    let home = Home::filled()?;
    let kira = connect(&home.path("kira.db"))?;
    let pragmas = || -> Result<Vec<i64>, kira_svc_store::Error> {
        Ok(["synchronous", "fullfsync", "checkpoint_fullfsync"]
            .map(|name| {
                kira.pragma_query_value(None, name, |row| row.get(0))
                    .unwrap_or(-1)
            })
            .to_vec())
    };
    let before = pragmas()?;
    let after = |_| {};
    let mut mover = BlockMove::new(home.dir(), jiff::Timestamp::now(), &after);
    mover.prepare(&kira)?;
    assert_eq!(pragmas()?, [2, 1, 1]);
    apply_step(&kira, Some(&mover))?;
    let wal = home.path("kira.db-wal");
    assert!(std::fs::metadata(&wal)?.len() > 0);
    mover.finish(&kira)?;
    // With the connection still open, only the checkpoint empties the WAL.
    assert_eq!(std::fs::metadata(&wal)?.len(), 0);
    assert_eq!(pragmas()?, before);
    Ok(())
}

#[test]
fn remove_refuses_before_prepare_and_with_keys_on() -> Outcome {
    let home = Home::filled()?;
    let kira = connect(&home.path("kira.db"))?;
    let after = |_| {};
    let mut mover = BlockMove::new(home.dir(), jiff::Timestamp::now(), &after);
    let tx = kira.unchecked_transaction()?;
    assert!(matches!(mover.remove(&tx), Err(Error::NotPrepared)));
    drop(tx);
    mover.prepare(&kira)?;
    let before = dump(&kira)?;
    let tx = kira.unchecked_transaction()?;
    assert!(matches!(mover.remove(&tx), Err(Error::ForeignKeysOn)));
    drop(tx);
    assert_eq!(dump(&kira)?, before);
    Ok(())
}

#[test]
fn the_step_alone_drops_no_filled_table() -> Outcome {
    let home = Home::filled()?;
    let before = home.dump("kira.db")?;
    let kira = connect(&home.path("kira.db"))?;
    assert!(apply_step(&kira, None).is_err());
    drop(kira);
    assert_eq!(home.dump("kira.db")?, before);

    let empty = Home::empty()?;
    apply_step(&connect(&empty.path("kira.db"))?, None)?;
    assert_eq!(empty.version()?, BLOCK_VERSION);
    Ok(())
}

#[test]
fn the_step_drops_what_the_data_file_holds_whole() -> Outcome {
    let named = |prefix: &str| -> BTreeSet<String> {
        step()
            .lines()
            .filter_map(|line| line.strip_prefix(prefix)?.strip_suffix(';'))
            .filter(|name| *name != "block_left")
            .map(str::to_owned)
            .collect()
    };
    let dropped: BTreeSet<String> = named("DROP TABLE ")
        .into_iter()
        .filter(|name| !["tabs", "op_log"].contains(&name.as_str()))
        .collect();
    assert_eq!(
        named("INSERT INTO block_left SELECT count(*) FROM "),
        dropped
    );

    let data = Connection::open_in_memory()?;
    data.execute_batch(BASELINE)?;
    let held: BTreeSet<String> = tables(&data)?.into_iter().collect();
    let expected = dropped
        .into_iter()
        .chain(SPLIT.map(str::to_owned))
        .collect::<BTreeSet<_>>();
    assert_eq!(held, expected);
    Ok(())
}
