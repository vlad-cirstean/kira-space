//! Restore reconciliation, dependency order, log framing and the stats arithmetic.

#[cfg(test)]
mod cases {
    use kira_svc_docker::frames::{Framer, Source};
    use kira_svc_docker::restore::{
        Entry, Observation, Observed, Snapshot, Timing, Tracking, item_statuses, order, reconcile,
    };
    use kira_svc_docker::stats::sample;
    use serde_json::{Value, json};

    const SEC: i64 = 1000;

    fn running(id: &str, name: &str) -> Observed {
        Observed {
            id: id.to_owned(),
            name: name.to_owned(),
            running: true,
            ..Observed::default()
        }
    }

    fn stopped(id: &str, name: &str) -> Observed {
        Observed {
            running: false,
            ..running(id, name)
        }
    }

    fn seen(boot: &str, containers: Vec<Observed>) -> Observation {
        Observation {
            engine_id: "e".to_owned(),
            boot_id: boot.to_owned(),
            boot_at: 1000 * SEC,
            containers,
            ..Observation::default()
        }
    }

    fn entry(id: &str, name: &str) -> Entry {
        Entry {
            id: id.to_owned(),
            name: name.to_owned(),
            ..Entry::default()
        }
    }

    fn tracking(boot: &str, entries: Vec<Entry>) -> Snapshot {
        Snapshot {
            engine_id: "e".to_owned(),
            boot_id: boot.to_owned(),
            boot_at: 1000 * SEC,
            entries,
            ..Snapshot::default()
        }
    }

    fn next(previous: &Snapshot, observed: &Observation, now: i64) -> (Snapshot, bool) {
        reconcile(Some(previous), observed, now, Timing::default())
    }

    fn stopped_at(mut entry: Entry, at: i64) -> Entry {
        entry.stopped_seen_at = at;
        entry
    }

    #[test]
    fn a_first_sight_keeps_what_runs_and_would_come_back_by_hand() {
        let excluded = Observed {
            excluded: true,
            ..running("c", "tc")
        };
        let removed = Observed {
            auto_remove: true,
            ..running("d", "tmp")
        };
        let observed = seen(
            "b1",
            vec![running("a", "a"), stopped("b", "b"), excluded, removed],
        );
        let (first, save) = reconcile(None, &observed, 5 * SEC, Timing::default());
        assert!(save);
        assert_eq!(first.entries.len(), 1);
        assert_eq!(first.entries[0].id, "a");
    }

    #[test]
    fn a_stop_under_one_boot_leaves_after_the_grace_and_offers_nothing() {
        let before = tracking("b1", vec![entry("a", "a")]);
        let (blip, _) = next(&before, &seen("b1", vec![stopped("a", "a")]), 2000 * SEC);
        assert_eq!(blip.state, Tracking::Tracking);
        assert_eq!(blip.entries[0].stopped_seen_at, 2000 * SEC);
        let (gone, save) = next(&blip, &seen("b1", vec![stopped("a", "a")]), 2031 * SEC);
        assert!(save && gone.entries.is_empty());
        let (later, _) = next(&gone, &seen("b2", vec![stopped("a", "a")]), 2040 * SEC);
        assert_eq!(
            (later.state, later.boot_id.as_str()),
            (Tracking::Tracking, "b2")
        );
    }

    #[test]
    fn a_boot_change_goes_pending_only_for_what_it_stopped() {
        let casualty = tracking("b1", vec![stopped_at(entry("a", "a"), 2000 * SEC)]);
        let mut observed = seen("b2", vec![stopped("a", "a")]);
        observed.boot_at = 2010 * SEC;
        let (pending, save) = next(&casualty, &observed, 2011 * SEC);
        assert!(save);
        assert_eq!(
            (pending.state, pending.detected_at),
            (Tracking::Pending, 2011 * SEC)
        );

        let before = tracking("b1", vec![entry("a", "a")]);
        let (same, save) = next(&before, &seen("b1", vec![running("a", "a")]), 2000 * SEC);
        assert!(!save && same.state == Tracking::Tracking);
        let (back, save) = next(&before, &seen("b2", vec![running("a", "a")]), 2000 * SEC);
        assert!(save);
        assert_eq!(
            (back.state, back.boot_id.as_str()),
            (Tracking::Tracking, "b2")
        );
        let (gone, _) = next(&before, &seen("b2", Vec::new()), 2000 * SEC);
        assert_eq!(gone.state, Tracking::Tracking);
    }

    #[test]
    fn a_policy_container_waits_and_a_name_match_counts_as_back() {
        let keeper = Entry {
            restart_policy: "always".to_owned(),
            ..entry("k", "keeper")
        };
        let before = tracking("b1", vec![keeper, entry("s", "solo"), entry("old", "web")]);
        let mut observed = seen("b2", vec![stopped("k", "keeper"), stopped("s", "solo")]);
        let (pending, _) = next(&before, &observed, 1010 * SEC);
        assert_eq!(pending.state, Tracking::Pending);
        observed.containers.push(running("new", "web"));
        let status = |id: &str, now: i64| {
            let items = item_statuses(&pending, &observed, now, Timing::default());
            items.into_iter().find(|item| item.id == id).unwrap().status
        };
        assert_eq!(status("k", 1010 * SEC), "waiting");
        assert_eq!(status("s", 1010 * SEC), "restorable");
        assert_eq!(status("old", 1010 * SEC), "back");
        assert_eq!(status("k", 1070 * SEC), "restorable");
    }

    #[test]
    fn a_pending_snapshot_is_frozen_until_nothing_is_open() {
        let mut before = tracking("b1", vec![entry("a", "a")]);
        (before.state, before.detected_at) = (Tracking::Pending, 1500 * SEC);
        let mut observed = seen("b3", vec![stopped("a", "a"), running("n", "n")]);
        observed.boot_at = 3000 * SEC;
        let (held, save) = next(&before, &observed, 3001 * SEC);
        assert!(save);
        assert_eq!(
            (held.state, held.boot_id.as_str()),
            (Tracking::Pending, "b3")
        );
        assert_eq!((held.entries.len(), held.detected_at), (1, 1500 * SEC));
        let (cleared, _) = next(&held, &seen("b3", vec![running("a", "a")]), 3002 * SEC);
        assert_eq!(cleared.state, Tracking::Tracking);
    }

    #[test]
    fn an_unchanged_snapshot_is_saved_once_a_day() {
        let mut before = tracking("b1", vec![entry("a", "a")]);
        before.updated_at = 1000 * SEC;
        let observed = seen("b1", vec![running("a", "a")]);
        assert!(!next(&before, &observed, 4600 * SEC).1);
        let day = 1000 * SEC + 25 * 3600 * SEC;
        let (touched, save) = next(&before, &observed, day);
        assert!(save && touched.updated_at == day);
    }

    #[test]
    fn without_a_bridge_an_outage_offers_what_stopped_inside_it() {
        let before = tracking("", vec![entry("a", "a"), entry("b", "b")]);
        let finished = |id: &str, at: i64| Observed {
            finished_at: at,
            ..stopped(id, id)
        };
        let mut observed = seen(
            "",
            vec![finished("a", 2001 * SEC), finished("b", 100 * SEC)],
        );
        observed.unreachable_since = 2000 * SEC;
        let (pending, _) = next(&before, &observed, 2010 * SEC);
        assert_eq!(pending.state, Tracking::Pending);
        assert_eq!(pending.entries.len(), 1);
        assert_eq!(pending.entries[0].id, "a");
        observed.unreachable_since = 0;
        assert_eq!(
            next(&before, &observed, 2010 * SEC).0.state,
            Tracking::Tracking
        );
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
        let mut again = Vec::new();
        framer.flush(&mut again);
        assert!(again.is_empty());
    }

    #[test]
    fn a_line_loses_one_carriage_return_and_is_cut_when_complete_too() {
        let mut framer = Framer::new(false);
        let mut out = Vec::new();
        framer.write(Source::Stdout, b"a\r\n\nb\r\r\n", &mut out);
        let mut long = vec![b'y'; (64 << 10) + 1];
        long.push(b'\n');
        framer.write(Source::Stdout, &long, &mut out);
        let texts: Vec<&str> = out.iter().map(|line| line.text.as_str()).collect();
        assert_eq!(texts[..3], ["a", "", "b\r"]);
        assert_eq!(texts[3].chars().count(), 65_537);
    }

    fn cpu(total: u64, system: u64, online: u64, per_cpu: usize) -> Value {
        json!({
            "cpu_usage": {"total_usage": total, "percpu_usage": vec![0; per_cpu]},
            "system_cpu_usage": system,
            "online_cpus": online,
        })
    }

    #[test]
    fn cpu_use_is_counted_as_the_cli_counts_it() {
        let cases = [
            (cpu(200, 2000, 2, 0), cpu(100, 1000, 0, 0), 20.0),
            (cpu(200, 2000, 0, 4), cpu(100, 1000, 0, 0), 40.0),
            (cpu(200, 2000, 0, 0), cpu(100, 1000, 0, 0), 0.0),
            (cpu(200, 2000, 2, 0), cpu(0, 0, 0, 0), 0.0),
            (cpu(200, 1000, 2, 0), cpu(100, 1000, 0, 0), 0.0),
            (cpu(50, 2000, 2, 0), cpu(100, 1000, 0, 0), 0.0),
            (cpu(100, 2000, 2, 0), cpu(100, 1000, 0, 0), 0.0),
        ];
        for (current, previous, want) in cases {
            let message = json!({"cpu_stats": current, "precpu_stats": previous});
            let got = sample("c", message.clone()).unwrap().cpu_percent;
            assert!((got - want).abs() < 1e-9, "{got} for {message}");
        }
    }

    #[test]
    fn memory_use_leaves_the_inactive_file_cache_out() {
        let cases = [
            (1000, json!({"total_inactive_file": 300}), 700),
            (1000, json!({"inactive_file": 400}), 600),
            (
                1000,
                json!({"total_inactive_file": 100, "inactive_file": 400}),
                900,
            ),
            (100, json!({"inactive_file": 400}), 0),
            (1000, Value::Null, 1000),
        ];
        for (usage, stats, want) in cases {
            let message = json!({"memory_stats": {"usage": usage, "limit": 4000, "stats": stats}});
            let got = sample("c", message).unwrap();
            assert_eq!((got.mem_usage, got.mem_limit), (want, 4000), "{stats}");
        }
    }
}
