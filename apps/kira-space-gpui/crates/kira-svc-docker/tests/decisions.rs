//! Restore reconciliation, dependency order, log framing and endpoint order.

use kira_svc_docker::engine::{CliContext, resolve};
use kira_svc_docker::frames::{Framer, Source};
use kira_svc_docker::restore::{Entry, Observation, Observed, Timing, Tracking, order, reconcile};

mod fake;

fn running(id: &str, name: &str) -> Observed {
    Observed {
        id: id.to_owned(),
        name: name.to_owned(),
        running: true,
        ..Observed::default()
    }
}

fn seen(boot: &str, containers: Vec<Observed>) -> Observation {
    Observation {
        engine_id: "e".to_owned(),
        boot_id: boot.to_owned(),
        containers,
        ..Observation::default()
    }
}

#[test]
fn a_moved_boot_marker_freezes_the_running_set_until_nothing_is_open() {
    let t = Timing::default();
    let (first, save) = reconcile(None, &seen("b1", vec![running("a", "web")]), 1_000, t);
    assert!(save);
    let stopped = Observed {
        running: false,
        ..running("a", "web")
    };
    let (pending, _) = reconcile(Some(&first), &seen("b2", vec![stopped.clone()]), 2_000, t);
    assert_eq!(pending.state, Tracking::Pending);
    let (same, save) = reconcile(Some(&pending), &seen("b2", vec![stopped]), 100_000, t);
    assert!(!save && same.entries == pending.entries);
    let (back, _) = reconcile(
        Some(&same),
        &seen("b2", vec![running("a", "web")]),
        101_000,
        t,
    );
    assert_eq!(back.state, Tracking::Tracking);
}

#[test]
fn a_stopped_container_leaves_after_the_grace() {
    let t = Timing::default();
    let (first, _) = reconcile(None, &seen("b", vec![running("a", "web")]), 0, t);
    let (stopped, _) = reconcile(Some(&first), &seen("b", Vec::new()), 10_000, t);
    assert_eq!(stopped.entries.len(), 1);
    let (gone, _) = reconcile(Some(&stopped), &seen("b", Vec::new()), 40_000, t);
    assert!(gone.entries.is_empty());
}

#[test]
fn a_project_starts_after_its_dependencies() {
    let entry = |name: &str, project: &str, depends_on: &str| Entry {
        name: name.to_owned(),
        compose_project: project.to_owned(),
        compose_service: name.to_owned(),
        depends_on: depends_on.to_owned(),
        ..Entry::default()
    };
    let ordered = order(vec![
        entry("api", "p", "db:service_healthy:true"),
        entry("db", "p", ""),
        entry("z", "", ""),
        entry("x", "q", "y:service_started"),
        entry("y", "q", "x:service_started"),
    ]);
    let names: Vec<&str> = ordered.iter().map(|e| e.name.as_str()).collect();
    // A cycle keeps the name order.
    assert_eq!(names, ["z", "db", "api", "x", "y"]);
}

#[test]
fn lines_are_split_per_stream_with_their_time_stamp() {
    let mut framer = Framer::new(true);
    let mut out = Vec::new();
    framer.write(
        Source::Stdout,
        b"2026-01-02T03:04:05.000000006Z one\r\ntw",
        &mut out,
    );
    framer.write(Source::Stderr, b"oops\n", &mut out);
    framer.write(Source::Stdout, b"o\n", &mut out);
    let long = vec![b'a'; 70_000];
    framer.write(Source::Stderr, &long, &mut out);
    framer.write(Source::Stderr, b"dropped\nafter", &mut out);
    framer.flush(&mut out);
    let texts: Vec<&str> = out.iter().map(|line| line.text.as_str()).collect();
    assert_eq!(texts[..3], ["one", "oops", "two"]);
    assert_eq!(out[0].ts, "2026-01-02T03:04:05.000000006Z");
    assert_eq!(texts[3].chars().count(), 65_537);
    assert_eq!(texts[4], "after");
}

#[test]
fn a_chosen_context_beats_the_variables_and_an_unknown_one_fails() {
    let env = fake::env(&[("DOCKER_HOST", "tcp://127.0.0.1:1".to_owned())]);
    let (_backend, ctx) = kira_service::testkit::start(Vec::new()).unwrap();
    let (host, missing) = kira_service::testkit::wait(&ctx, async move {
        let cli = CliContext::default();
        let host = resolve(&env, "", &cli).await.unwrap().endpoint;
        let missing = resolve(&env, "gone", &cli).await.is_err();
        (host, missing)
    })
    .unwrap();
    assert_eq!(
        (host.source.as_str(), host.secure, host.remote),
        ("env", false, true)
    );
    assert!(missing);
}
