//! A new plan can land between a frame and the next pointer press. The press still selects the
//! commit that frame shows.

mod support;

use std::cmp::Ordering;

use flatbuffers::FlatBufferBuilder;
use gpui::{
    Bounds, Entity, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, PlatformInput,
    Point, ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext, point, px, size,
};
use kira_backend::fake::{Fake, FakeStream};
use kira_git_state::session::GitSession;
use kira_ui::mark::record::{self, Child, Node};
use kira_wire::{
    Empty, bridge, gitclient, gitrpc, gitsession, gitwire_generated::gitwire, porcelain,
};
use serde_json::{Value, json};
use support::REPO;

/// Rows 0..8 are the branch `side`, rows 8..20 the head branch; each is one line of history.
const ROWS: u32 = 20;
const FORK: u32 = 8;

fn sha(row: u32) -> [u8; 20] {
    let mut out = [0; 20];
    out[16..].copy_from_slice(&(row + 1).to_be_bytes());
    out
}

fn hex(row: u32) -> String {
    format!("{:040x}", row + 1)
}

fn page() -> Vec<u8> {
    let (mut shas, mut parents, mut offsets) = (Vec::new(), Vec::new(), vec![0u32]);
    let (mut ids, mut times) = (Vec::new(), Vec::new());
    let (mut subjects, mut subject_offsets) = (Vec::new(), vec![0u32]);
    for row in 0..ROWS {
        shas.extend(sha(row));
        if row + 1 != FORK && row + 1 != ROWS {
            parents.extend(sha(row + 1));
        }
        offsets.push((parents.len() / 20) as u32);
        ids.extend([0u32, 1, 0, 1]);
        times.extend([1_800_000_000 - row, 1_800_000_000 - row]);
        subjects.extend(format!("c{row}").bytes());
        subject_offsets.push(subjects.len() as u32);
    }
    let le = |words: &[u32]| {
        words
            .iter()
            .flat_map(|w| w.to_le_bytes())
            .collect::<Vec<u8>>()
    };
    let mut fbb = FlatBufferBuilder::new();
    let dictionary = [
        fbb.create_string("Ada"),
        fbb.create_string("ada@example.com"),
    ];
    let decorations: [flatbuffers::WIPOffset<gitwire::RowDecorations>; 0] = [];
    let args = gitwire::PackedCommitChunkArgs {
        from: 0,
        to: ROWS,
        sha_width_bytes: 20,
        shas: Some(fbb.create_vector(&shas)),
        parent_offsets: Some(fbb.create_vector(&le(&offsets))),
        parent_shas: Some(fbb.create_vector(&parents)),
        identity_ids: Some(fbb.create_vector(&le(&ids))),
        times: Some(fbb.create_vector(&le(&times))),
        subject_bytes: Some(fbb.create_vector(&subjects)),
        subject_offsets: Some(fbb.create_vector(&le(&subject_offsets))),
        dictionary_base: 0,
        dictionary: Some(fbb.create_vector(&dictionary)),
        decorations: Some(fbb.create_vector(&decorations)),
    };
    let chunk = gitwire::PackedCommitChunk::create(&mut fbb, &args);
    let root = gitwire::Frame::create(
        &mut fbb,
        &gitwire::FrameArgs {
            payload_type: gitwire::Payload::PackedCommitChunk,
            payload: Some(chunk.as_union_value()),
        },
    );
    gitwire::finish_frame_buffer(&mut fbb, root);
    fbb.finished_data().to_vec()
}

/// Answers the walk the app opened with the whole history.
fn serve(stream: &FakeStream) {
    let Ok(opened) = stream.received.try_recv() else {
        panic!("no open message");
    };
    let opened: Value = serde_json::from_slice(&opened).unwrap_or_default();
    let id = &opened["id"];
    let header = json!({
        "t": "chunk",
        "id": id,
        "chunk": {
            "repoId": REPO, "seq": 0, "from": 0, "to": ROWS, "source": "git",
            "remaining": 0, "exhausted": true,
            "commits": { "$fb": "gitwire/1", "d": { "$blob": true } },
        },
    })
    .to_string();
    let mut message = vec![0];
    message.extend((header.len() as u32).to_be_bytes());
    message.extend(header.bytes());
    message.extend(page());
    let end = json!({ "t": "end", "id": id }).to_string().into_bytes();
    for message in [message, end] {
        assert!(stream.send(message).is_ok(), "the stream is closed");
    }
}

fn refs() -> gitsession::RefsResult {
    let branch = |name: &str, row: u32| porcelain::RefRow {
        refname: format!("refs/heads/{name}"),
        kind: "branch".into(),
        short_name: name.into(),
        object_id: hex(row),
        is_head: row == FORK,
        ..Default::default()
    };
    gitsession::RefsResult {
        branches: vec![branch("main", FORK), branch("side", 0)],
        remote_branches: Vec::new(),
        tags: Vec::new(),
        head: gitclient::HeadState {
            kind: "branch".into(),
            name: "main".into(),
            sha: hex(FORK),
        },
    }
}

fn answer(fake: &Fake) {
    fake.on(bridge::GIT_SERVICE_REFS_LIST, |_| Ok(refs()));
    fake.on(bridge::GIT_SERVICE_RESET_WINDOW, |_| Ok(Empty::default()));
    fake.on(bridge::GIT_SERVICE_APP_INIT, |_| {
        Ok(gitrpc::AppInitResult {
            git: gitclient::GitStatus {
                kind: "ok".into(),
                ..Default::default()
            },
            ..Default::default()
        })
    });
    fake.on(bridge::GIT_SERVICE_REPO_OPEN, |_| {
        Ok(gitrpc::RepoOpenResult {
            kind: "ok".into(),
            repo: Some(gitclient::RepoSummary {
                repo_id: REPO.into(),
                root: "/r".into(),
                ..Default::default()
            }),
            ..Default::default()
        })
    });
    fake.on(bridge::GIT_SERVICE_GRAPH_STATUS, |_| {
        Ok(gitrpc::GraphStatusResult {
            loaded: i64::from(ROWS),
            remaining: 0,
            exhausted: true,
        })
    });
}

struct Opened<'a> {
    session: Entity<GitSession>,
    cx: &'a mut VisualTestContext,
}

fn open(cx: &mut TestAppContext) -> Opened<'_> {
    let fake = Fake::new();
    answer(&fake);
    let (session, cx) = support::mount(&fake, cx);
    let Ok(stream) = fake.streams().try_recv() else {
        panic!("no graph stream");
    };
    serve(&stream);
    cx.run_until_parked();
    // Every branch open, with collapsing on: closing and opening one then moves the rows below.
    let graph = session.read_with(cx, |s, _| s.graph.clone());
    graph.update(cx, |graph, cx| {
        let keys: Vec<String> = graph.order().tips().iter().map(|t| t.key.clone()).collect();
        assert_eq!(keys.len(), 2, "{keys:?}");
        graph.reorder(
            |order| {
                order.toggle_group(&keys[0]);
                order.toggle_group(&keys[1]);
                order.set_collapse(true);
            },
            cx,
        );
    });
    cx.run_until_parked();
    Opened { session, cx }
}

fn rows(children: &[Child], out: &mut Vec<(String, Bounds<Pixels>)>) {
    for child in children {
        if let Child::Node(node) = child {
            if node.testid == "grid-row" {
                out.push((data(node, "sha"), node.bounds));
            }
            rows(&node.children, out);
        }
    }
}

fn data(node: &Node, key: &str) -> String {
    node.data
        .iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.to_string())
        .unwrap_or_default()
}

fn painted() -> Vec<(String, Bounds<Pixels>)> {
    let mut out = Vec::new();
    rows(&record::tree(), &mut out);
    out
}

/// Where `commit` was painted last.
fn row_of(commit: u32) -> usize {
    let sha = hex(commit);
    let found = painted().iter().position(|(s, _)| *s == sha);
    found.unwrap_or_else(|| panic!("c{commit} is not painted: {:?}", painted()))
}

/// The key of the branch whose head is `commit`.
fn key_of(opened: &mut Opened<'_>, commit: u32) -> String {
    let graph = opened.session.read_with(opened.cx, |s, _| s.graph.clone());
    graph.read_with(opened.cx, |g, _| {
        let Some(tip) = g.order().tips().iter().find(|t| t.sha == hex(commit)) else {
            panic!("no branch at c{commit}");
        };
        tip.key.clone()
    })
}

/// Scrolls the list by `by`, as a wheel over `position` would.
fn wheel(position: Point<Pixels>, by: Pixels) -> PlatformInput {
    PlatformInput::Scroll(ScrollEvent {
        position,
        delta: ScrollDelta::Pixels(point(px(0.), by)),
        ..Default::default()
    })
}

fn node(children: &[Child], testid: &str) -> Option<Node> {
    children.iter().find_map(|child| match child {
        Child::Node(n) if n.testid == testid => Some(Node::clone(n)),
        Child::Node(n) => node(&n.children, testid),
        Child::Text(_) => None,
    })
}

/// Every row slot inside the list's viewport holds a painted commit row with its subject and graph.
fn assert_no_blank_rows() {
    let tree = record::tree();
    let Some(host) = node(&tree, "grid-host") else {
        panic!("no grid host");
    };
    let mut drawn = Vec::new();
    rows(&tree, &mut drawn);
    let view = host.bounds;
    drawn.retain(|(_, b)| b.bottom() > view.top() && b.top() < view.bottom());
    drawn.sort_by(|a, b| a.1.top().partial_cmp(&b.1.top()).unwrap_or(Ordering::Equal));
    let (Some(first), Some(last)) = (drawn.first(), drawn.last()) else {
        panic!("no row painted");
    };
    assert!(
        first.1.top() <= view.top() + px(1.),
        "blank above: {drawn:?}"
    );
    assert!(
        last.1.bottom() >= view.bottom() - px(1.),
        "blank below: {drawn:?}"
    );
    for pair in drawn.windows(2) {
        assert!(
            pair[1].1.top() - pair[0].1.bottom() < px(1.),
            "gap: {pair:?}"
        );
    }
    let mut incomplete = Vec::new();
    check_rows(&tree, &mut incomplete);
    assert!(
        incomplete.is_empty(),
        "rows without text or graph: {incomplete:?}"
    );
}

/// The painted commit rows that lack their subject or their graph.
fn check_rows(children: &[Child], out: &mut Vec<String>) {
    for child in children {
        if let Child::Node(n) = child {
            if n.testid == "grid-row" {
                let sha = data(n, "sha");
                let whole = node(&n.children, "message-subject").is_some()
                    && node(&n.children, "graph-svg").is_some();
                if !sha.is_empty() && !whole {
                    out.push(sha);
                }
            }
            check_rows(&n.children, out);
        }
    }
}

/// Publishes a plan that moves the rows, and presses `commit` where the old frame shows it. With
/// `release_at_once` the click completes before the next frame, as under a busy main thread.
fn press_across_a_publish(cx: &mut TestAppContext, release_at_once: bool) {
    let mut opened = open(cx);
    let side = key_of(&mut opened, 0);
    let graph = opened.session.read_with(opened.cx, |s, _| s.graph.clone());
    let commit = FORK + 2;
    let at = row_of(commit);
    let position = painted()[at].1.center();
    opened.cx.update(|window, cx| {
        graph.update(cx, |g, cx| g.reorder(|order| order.toggle_group(&side), cx));
        let down = MouseDownEvent {
            button: MouseButton::Left,
            position,
            modifiers: Modifiers::none(),
            click_count: 1,
            first_mouse: false,
        };
        window.dispatch_event(PlatformInput::MouseDown(down), cx);
        if release_at_once {
            let up = MouseUpEvent {
                button: MouseButton::Left,
                position,
                modifiers: Modifiers::none(),
                click_count: 1,
            };
            window.dispatch_event(PlatformInput::MouseUp(up), cx);
        }
    });
    opened.cx.run_until_parked();
    if !release_at_once {
        opened
            .cx
            .simulate_mouse_up(position, MouseButton::Left, Modifiers::none());
        opened.cx.run_until_parked();
    }
    assert_ne!(row_of(commit), at, "the publish moved the row");
    let selected = opened.session.read_with(opened.cx, |s, cx| {
        s.detail.read(cx).sha().map(str::to_owned)
    });
    assert_eq!(selected, Some(hex(commit)));
}

#[gpui::test]
async fn a_click_before_the_next_frame_selects_the_painted_commit(cx: &mut TestAppContext) {
    press_across_a_publish(cx, true);
}

#[gpui::test]
async fn a_press_then_a_new_frame_selects_the_pressed_commit(cx: &mut TestAppContext) {
    press_across_a_publish(cx, false);
}

/// A list short enough to scroll: a scroll, a publish and a click all land before the next frame.
#[gpui::test]
async fn a_publish_racing_a_scroll_and_a_click_leaves_rows_painted(cx: &mut TestAppContext) {
    let mut opened = open(cx);
    opened.cx.simulate_resize(size(px(1000.), px(460.)));
    opened.cx.run_until_parked();
    let side = key_of(&mut opened, 0);
    let graph = opened.session.read_with(opened.cx, |s, _| s.graph.clone());
    let commit = FORK + 2;
    let over = painted()[0].1.center();
    let before = painted()[row_of(commit)].1.center().y;
    opened
        .cx
        .update(|window, cx| window.dispatch_event(wheel(over, px(-60.)), cx));
    opened.cx.run_until_parked();
    let position = painted()[row_of(commit)].1.center();
    assert!(position.y < before, "the list did not scroll");
    assert_no_blank_rows();
    opened.cx.update(|window, cx| {
        graph.update(cx, |g, cx| g.reorder(|order| order.toggle_group(&side), cx));
        window.dispatch_event(wheel(position, px(20.)), cx);
        let down = MouseDownEvent {
            button: MouseButton::Left,
            position,
            modifiers: Modifiers::none(),
            click_count: 1,
            first_mouse: false,
        };
        window.dispatch_event(PlatformInput::MouseDown(down), cx);
        let up = MouseUpEvent {
            button: MouseButton::Left,
            position,
            modifiers: Modifiers::none(),
            click_count: 1,
        };
        window.dispatch_event(PlatformInput::MouseUp(up), cx);
    });
    opened.cx.run_until_parked();
    assert_no_blank_rows();
    let moved = painted()[row_of(commit)].1.center().y;
    assert_ne!(moved, position.y, "the publish moved the row");
    let selected = opened.session.read_with(opened.cx, |s, cx| {
        s.detail.read(cx).sha().map(str::to_owned)
    });
    assert_eq!(selected, Some(hex(commit)));
}
