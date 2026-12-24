//! Loads against repo switches, cancel, and the one retry after a page that does not fit.

use std::sync::Arc;

use gpui::TestAppContext;
use kira_backend::fake::{Fake, FakeStream};
use kira_wire::Empty;
use serde_json::{Value, json};

use super::*;
use crate::store::PackedChunk;
use crate::testing;

struct Harness {
    fake: Arc<Fake>,
    view: Entity<GraphView>,
}

fn start(cx: &mut TestAppContext) -> Harness {
    let fake = Fake::new();
    fake.on(bridge::GIT_SERVICE_GRAPH_STATUS, |_| {
        Ok(gitrpc::GraphStatusResult::default())
    });
    fake.hold(bridge::GIT_SERVICE_GRAPH_LOAD_MORE);
    let view = cx.update(|cx| {
        let window = testing::window(&fake, cx);
        cx.new(|cx| GraphView::new(window, cx))
    });
    Harness { fake, view }
}

/// What the app sent on the stream since the last read, as `(type, id, repo)`.
fn sent(stream: &FakeStream) -> Vec<(String, u64, String)> {
    std::iter::from_fn(|| stream.received.try_recv().ok())
        .map(|message| {
            let v: Value = serde_json::from_slice(&message).expect("json");
            (
                v["t"].as_str().unwrap_or_default().to_owned(),
                v["id"].as_u64().unwrap_or_default(),
                v["params"]["repoId"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned(),
            )
        })
        .collect()
}

fn end(stream: &FakeStream, id: u64) {
    let frame = json!({ "t": "end", "id": id });
    stream.send(frame.to_string().into_bytes()).expect("open");
}

/// Opens `a`, takes its stream and ends the first walk; the frames sent so far are read.
fn opened(fake: &Fake, view: &Entity<GraphView>, cx: &mut TestAppContext) -> FakeStream {
    view.update(cx, |v, cx| v.open("a", cx));
    cx.run_until_parked();
    let stream = fake.streams().try_recv().expect("the graph stream");
    assert_eq!(sent(&stream), [msg("open", 1, "a")]);
    end(&stream, 1);
    cx.run_until_parked();
    stream
}

fn msg(kind: &str, id: u64, repo: &str) -> (String, u64, String) {
    (kind.into(), id, repo.into())
}

#[gpui::test]
async fn a_repo_switch_during_a_load_never_walks_the_old_one(cx: &mut TestAppContext) {
    let Harness { fake, view } = start(cx);
    let stream = opened(&fake, &view, cx);
    assert_eq!(view.read_with(cx, |v, _| v.loading()), Loading::Idle);

    view.update(cx, |v, cx| v.load_more(1, cx));
    cx.run_until_parked();
    view.update(cx, |v, cx| {
        v.reset(cx);
        v.open("b", cx);
    });
    cx.run_until_parked();
    assert_eq!(view.read_with(cx, |v, _| v.loading()), Loading::Streaming);
    assert_eq!(sent(&stream), [msg("open", 2, "b")]);
    assert_eq!(fake.cancelled(), ["GitService.GraphLoadMore"]);
    end(&stream, 2);
    cx.run_until_parked();
    assert_eq!(view.read_with(cx, |v, _| v.loading()), Loading::Idle);
    assert!(sent(&stream).is_empty());
}

#[gpui::test]
async fn a_cancelled_load_still_reads_what_it_got(cx: &mut TestAppContext) {
    let Harness { fake, view } = start(cx);
    let stream = opened(&fake, &view, cx);

    view.update(cx, |v, cx| v.load_all(cx));
    cx.run_until_parked();
    view.update(cx, |v, _| v.cancel_load());
    cx.run_until_parked();
    assert_eq!(fake.cancelled(), ["GitService.GraphLoadMore"]);
    assert_eq!(sent(&stream), [msg("open", 2, "a")]);
    end(&stream, 2);
    cx.run_until_parked();
    assert_eq!(view.read_with(cx, |v, _| v.loading()), Loading::Idle);
    assert!(view.read_with(cx, |v, _| v.failure().is_none()));
}

#[gpui::test]
async fn a_bad_page_walks_again_once(cx: &mut TestAppContext) {
    let Harness { fake, view } = start(cx);
    fake.on(bridge::GIT_SERVICE_GRAPH_REPORT_FAILURE, |_| {
        Ok(Empty::default())
    });
    view.update(cx, |v, cx| v.open("a", cx));
    cx.run_until_parked();
    let stream = fake.streams().try_recv().expect("the graph stream");
    sent(&stream);
    // A page that starts past the loaded rows does not fit.
    let bad = PackedChunk {
        from: 5,
        to: 6,
        ..PackedChunk::default()
    };
    let apply =
        |cx: &mut TestAppContext| view.update(cx, |v, cx| v.apply(Walk::default(), Some(&bad), cx));
    assert!(!apply(cx));
    cx.run_until_parked();
    assert_eq!(
        sent(&stream),
        [msg("open", 2, "a"), msg("cancel", 1, "")],
        "one walk from row 0"
    );
    assert!(!apply(cx));
    cx.run_until_parked();
    assert!(view.read_with(cx, |v, _| v.failure().is_some_and(|f| f.logged)));
    assert!(
        fake.calls()
            .iter()
            .any(|c| c.method == "GitService.GraphReportFailure")
    );
}

/// Commit rows `from..to`, with no parents.
fn page(from: u32, to: u32) -> PackedChunk {
    let count = (to - from) as usize;
    PackedChunk {
        from,
        to,
        sha_width: 20,
        shas: (from..to).flat_map(|n| [n as u8 + 1; 20]).collect(),
        parent_offsets: vec![0; count + 1],
        identity_ids: vec![0; count * 4],
        times: vec![0; count * 2],
        subject_offsets: vec![0; count + 1],
        dictionary_base: u32::from(from > 0),
        dictionary: if from == 0 { vec!["a".into()] } else { vec![] },
        ..PackedChunk::default()
    }
}

#[gpui::test]
async fn a_large_store_shows_the_old_rows_until_its_plan_is_built(cx: &mut TestAppContext) {
    let Harness { view, .. } = start(cx);
    let seen = |v: &GraphView| (v.store().len(), v.order().plan().len());
    view.update(cx, |v, cx| {
        v.off_thread_rows = 4;
        v.apply(Walk::default(), Some(&page(0, 3)), cx);
        assert_eq!(seen(v), (3, 3), "a small store is laid out at once");
        v.apply(Walk::default(), Some(&page(3, 6)), cx);
        v.apply(Walk::default(), Some(&page(6, 8)), cx);
        v.set_idle(cx);
        assert_eq!(seen(v), (3, 3), "rows and plan stay a pair");
        assert!(v.idle_wanted);
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(seen(v), (8, 8), "the pages that arrived meanwhile too");
        assert_eq!(v.layout().row_count(), 8);
        assert!(v.job.is_none() && v.shown.is_none() && !v.idle_wanted);
    });
}
