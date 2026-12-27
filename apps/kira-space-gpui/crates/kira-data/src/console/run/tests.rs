use super::*;

fn seqs(results: &Results<char>) -> Vec<u64> {
    results.items().iter().map(|r| r.seq).collect()
}

fn shown(results: &Results<char>) -> Option<u64> {
    results.active().map(|r| r.seq)
}

#[test]
fn closing_keeps_a_neighbour_shown() {
    let mut results = Results::default();
    results.push(vec!['a', 'b', 'c'], true);
    assert_eq!(shown(&results), Some(0));
    results.select(1);
    results.close(1);
    assert_eq!(shown(&results), Some(2));
    results.close(2);
    assert_eq!(shown(&results), Some(0));
    results.push(vec!['d'], true);
    results.close_to_the_right(0);
    assert_eq!((seqs(&results), shown(&results)), (vec![0], Some(0)));
    results.push(vec!['e'], false);
    assert_eq!((seqs(&results), shown(&results)), (vec![4], Some(4)));
}

#[test]
fn eviction_spares_the_run_just_landed() {
    let mut results = Results::default();
    results.push(vec!['a'; 40], true);
    results.push(vec!['b'; 30], true);
    assert_eq!(results.items().len(), MAX_RESULTS);
    assert_eq!(results.items()[0].seq, 20);
    results.push(vec!['c'; 60], true);
    assert_eq!(results.items().len(), 60);
    assert_eq!(shown(&results), Some(70));
}

#[test]
fn a_stopped_or_superseded_run_changes_nothing() {
    let failed = |code: &str| {
        Err(EngineError {
            code: code.into(),
            message: "no".into(),
            details: None,
        })
    };
    let mut run = ConsoleRun::default();
    let first = run.begin();
    let second = run.begin();
    assert_eq!(
        run.landed(&first, failed("E_QUERY"), true),
        Failed::Superseded
    );
    assert_eq!(run.stop(), Some(second.clone()));
    assert_eq!(
        run.landed(&second, failed("E_QUERY"), true),
        Failed::Superseded
    );
    assert_eq!((run.status(), run.error()), (Status::Cancelled, None));
    let third = run.begin();
    assert_eq!(
        run.landed(&third, failed("E_CONNECT"), true),
        Failed::Disconnected
    );
    assert_eq!(run.status(), Status::Idle);
}

#[test]
fn run_takes_the_statement_at_the_caret() {
    let text = "select 1; // not a comment\nselect 2";
    assert_eq!(
        run_statement(text, 3, "postgres").as_deref(),
        Some("select 1")
    );
    assert_eq!(
        run_all("db.a.find() // c;\ndb.b.find()", "mongodb").len(),
        1
    );
}
