//! `kira-git`'s repository graph tab over a synthetic history: draw, one more page, one branch
//! collapsed.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use anyhow::{Context as _, Result, ensure};
use flatbuffers::FlatBufferBuilder;
use gpui::{App, AppContext as _, AsyncApp, Entity};
use kira_backend::fake::{Fake, FakeStream};
use kira_core::behaviour::view_state::KeptState;
use kira_core::commands::Commands;
use kira_core::layout::LayoutStore;
use kira_core::mode::ModeStore;
use kira_core::repos::CodeRepos;
use kira_core::slices::{Slice, SliceWindow};
use kira_core::stores::Shared;
use kira_core::tabs::access::TabStores;
use kira_core::tabs::kinds::REPO_GRAPH;
use kira_core::tabs::store::TabsStore;
use kira_core::view::overlays::OverlayRegistry;
use kira_core::view::window_boot::WindowStores;
use kira_core::windows::{FlushWiring, WindowIdentity, WindowRole};
use kira_core::workspace::WorkspaceStore;
use kira_git::GitSlice;
use kira_git_state::graph_view::{GraphView, Loading};
use kira_git_state::session::{GitSessions, SessionRelease};
use kira_ui::Density;
use kira_wire::model::{CodeRepo, TabRecord};
use kira_wire::{
    Empty, bridge, gitclient, gitrpc, gitsession, gitwire_generated::gitwire, porcelain,
};
use serde_json::{Value, json};

use crate::env::{self, Args};
use crate::sample::{self, Heartbeat, emit, ms};

/// The backend's rows per message.
const CHUNK: u32 = 500;
const PAGE: u32 = 500;
const WINDOW: &str = "w1";
const REPO: &str = "bench";
const WAIT: Duration = Duration::from_secs(120);

/// A synthetic history, newest first. Branches commit in bursts of [`BURST`] rows, taking turns,
/// so every branch's line passes through the rows between its bursts.
#[derive(Clone, Copy)]
enum Shape {
    /// Twelve branches that never meet: every lane is occupied on every row.
    Busy,
    /// A main line, short branches merged into it and three long open ones.
    Repo,
}

/// Commits a branch makes in a row; the graph folds runs of more than three.
const BURST: u32 = 5;
const BUSY_LANES: u32 = 12;
const REPO_LANES: u32 = 9;
/// Repo lanes `1..=MERGED` hold short branches, two bursts each, that a main commit merges.
const MERGED: u32 = 5;

impl Shape {
    fn lanes(self) -> u32 {
        match self {
            Self::Busy => BUSY_LANES,
            Self::Repo => REPO_LANES,
        }
    }

    /// The parents of `row` in a history of `total` rows.
    fn parents(self, row: u32, total: u32) -> Vec<u32> {
        let turn = self.lanes() * BURST;
        let (round, lane) = (row / turn, (row % turn) / BURST);
        let merged = matches!(self, Self::Repo) && (1..=MERGED).contains(&lane);
        let last_of_burst = row % BURST == BURST - 1;
        let mut parents = vec![if !last_of_burst {
            row + 1
        } else if merged && round % 2 == 1 {
            // Back to the main line.
            (round + 1) * turn
        } else {
            row + 1 + turn - BURST
        }];
        // The main burst of an even round merges the branches that start in it.
        if matches!(self, Self::Repo) && lane == 0 && round.is_multiple_of(2) {
            let branch = 1 + row % BURST;
            if branch <= MERGED {
                parents.push(round * turn + branch * BURST);
            }
        }
        parents.retain(|&parent| parent < total);
        parents
    }

    /// The branch heads: each lane nothing merges, by its newest commit.
    fn tips(self) -> Vec<(u32, String)> {
        let lanes: Vec<u32> = match self {
            Self::Busy => (0..BUSY_LANES).collect(),
            Self::Repo => std::iter::once(0).chain(MERGED + 1..REPO_LANES).collect(),
        };
        lanes
            .into_iter()
            .map(|lane| (lane * BURST, format!("lane-{lane}")))
            .collect()
    }
}

fn sha(row: u32) -> [u8; 20] {
    let mut out = [0; 20];
    out[16..].copy_from_slice(&(row + 1).to_be_bytes());
    out
}

fn hex(row: u32) -> String {
    format!("{:040x}", row + 1)
}

/// The rows `from..to` as the graph stream's binary frame body.
fn frame(shape: Shape, from: u32, to: u32, total: u32) -> Vec<u8> {
    let mut shas = Vec::new();
    let mut parent_shas = Vec::new();
    let mut parent_offsets = vec![0u32];
    let mut identity_ids = Vec::new();
    let mut times = Vec::new();
    let mut subjects = Vec::new();
    let mut subject_offsets = vec![0u32];
    for row in from..to {
        shas.extend(sha(row));
        for parent in shape.parents(row, total) {
            parent_shas.extend(sha(parent));
        }
        parent_offsets.push((parent_shas.len() / 20) as u32);
        identity_ids.extend([0u32, 1, 0, 1]);
        let at = 1_800_000_000u32.saturating_sub(row * 60);
        times.extend([at, at]);
        subjects.extend(format!("feat: change number {row} of the synthetic history").bytes());
        subject_offsets.push(subjects.len() as u32);
    }
    let le = |words: &[u32]| {
        words
            .iter()
            .flat_map(|w| w.to_le_bytes())
            .collect::<Vec<u8>>()
    };

    let mut fbb = FlatBufferBuilder::new();
    let decorations: Vec<_> = shape
        .tips()
        .into_iter()
        .filter(|(row, _)| (from..to).contains(row))
        .map(|(row, name)| {
            let kind = fbb.create_string("branch");
            let name = fbb.create_string(&name);
            let decoration = gitwire::DecorationRef::create(
                &mut fbb,
                &gitwire::DecorationRefArgs {
                    kind: Some(kind),
                    name: Some(name),
                    is_head: row == 0,
                },
            );
            let refs = fbb.create_vector(&[decoration]);
            gitwire::RowDecorations::create(
                &mut fbb,
                &gitwire::RowDecorationsArgs {
                    row: row - from,
                    refs: Some(refs),
                },
            )
        })
        .collect();
    let names: &[&str] = if from == 0 {
        &["Ada Lovelace", "ada@example.com"]
    } else {
        &[]
    };
    let dictionary: Vec<_> = names.iter().map(|name| fbb.create_string(name)).collect();
    let args = gitwire::PackedCommitChunkArgs {
        from,
        to,
        sha_width_bytes: 20,
        shas: Some(fbb.create_vector(&shas)),
        parent_offsets: Some(fbb.create_vector(&le(&parent_offsets))),
        parent_shas: Some(fbb.create_vector(&parent_shas)),
        identity_ids: Some(fbb.create_vector(&le(&identity_ids))),
        times: Some(fbb.create_vector(&le(&times))),
        subject_bytes: Some(fbb.create_vector(&subjects)),
        subject_offsets: Some(fbb.create_vector(&le(&subject_offsets))),
        dictionary_base: if from == 0 { 0 } else { 2 },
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

fn page_message(shape: Shape, id: u64, from: u32, to: u32, total: u32) -> Vec<u8> {
    let header = json!({
        "t": "chunk",
        "id": id,
        "chunk": {
            "repoId": REPO,
            "seq": from / CHUNK,
            "from": from,
            "to": to,
            "source": "git",
            "remaining": total - to,
            "exhausted": to == total,
            "commits": { "$fb": "gitwire/1", "d": { "$blob": true } },
        },
    })
    .to_string();
    let mut out = vec![0];
    out.extend((header.len() as u32).to_be_bytes());
    out.extend(header.bytes());
    out.extend(frame(shape, from, to, total));
    out
}

/// The backend's side of the walk: the rows up to `limit`, as fast as the app takes them.
async fn serve(stream: FakeStream, shape: Shape, limit: Arc<AtomicU32>) -> Result<()> {
    let mut walk: Option<(u64, u32)> = None;
    while let Ok(message) = stream.received.recv().await {
        let message: Value = serde_json::from_slice(&message).context("a JSON message")?;
        let credit = match message["t"].as_str() {
            Some("open") => {
                let id = message["id"].as_u64().context("an id")?;
                let from = message["params"]["resumeThroughRow"].as_u64().unwrap_or(0);
                walk = Some((id, from as u32));
                message["credit"].as_u64().unwrap_or(1)
            }
            Some("credit") => message["n"].as_u64().unwrap_or(1),
            _ => 0,
        };
        for _ in 0..credit {
            let Some((id, from)) = walk else {
                break;
            };
            let total = limit.load(Ordering::Relaxed);
            if from >= total {
                let end = json!({ "t": "end", "id": id }).to_string();
                stream.send(end.into_bytes()).context("an open stream")?;
                walk = None;
                break;
            }
            let to = (from + CHUNK).min(total);
            stream
                .send(page_message(shape, id, from, to, total))
                .context("an open stream")?;
            walk = Some((id, to));
        }
    }
    Ok(())
}

/// The branch list of the history, which the view turns into the graph's tips.
fn refs(shape: Shape) -> gitsession::RefsResult {
    let branches = shape
        .tips()
        .into_iter()
        .map(|(row, name)| porcelain::RefRow {
            refname: format!("refs/heads/{name}"),
            kind: "branch".into(),
            short_name: name,
            object_id: hex(row),
            committer_date: i64::from(1_800_000_000 - row * 60),
            is_head: row == 0,
            ..Default::default()
        })
        .collect();
    gitsession::RefsResult {
        branches,
        remote_branches: Vec::new(),
        tags: Vec::new(),
        head: gitclient::HeadState {
            kind: "branch".into(),
            name: "lane-0".into(),
            sha: hex(0),
        },
    }
}

fn answer(fake: &Fake, shape: Shape, limit: &Arc<AtomicU32>) {
    fake.on(bridge::GIT_SERVICE_REFS_LIST, move |_| Ok(refs(shape)));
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
                root: "/bench".into(),
                ..Default::default()
            }),
            ..Default::default()
        })
    });
    fake.on(bridge::GIT_SERVICE_GRAPH_LOAD_MORE, |_| {
        Ok(gitrpc::GraphLoadMoreResult { started: true })
    });
    let limit = limit.clone();
    fake.on(bridge::GIT_SERVICE_GRAPH_STATUS, move |_| {
        let loaded = i64::from(limit.load(Ordering::Relaxed));
        Ok(gitrpc::GraphStatusResult {
            loaded,
            remaining: 0,
            exhausted: true,
        })
    });
}

/// What the app installs before a tab can draw.
pub(super) fn app_stores(cx: &mut App) {
    FlushWiring::install(cx);
    TabStores::install(cx);
    Commands::install(cx);
    OverlayRegistry::install(cx);
    cx.set_global(KeptState::default());
}

async fn until(
    graph: &Entity<GraphView>,
    cx: &mut AsyncApp,
    what: &str,
    done: impl Fn(&GraphView) -> bool,
) {
    let begun = sample::now(cx);
    while !cx.update(|cx| done(graph.read(cx))) {
        assert!(begun.elapsed() < WAIT, "the graph never {what}");
        cx.background_executor()
            .timer(Duration::from_millis(1))
            .await;
    }
}

fn loaded(rows: u32) -> impl Fn(&GraphView) -> bool {
    move |graph| {
        graph.loading() == Loading::Idle
            && graph.store().len() == rows
            && !graph.order().plan().is_empty()
    }
}

pub(super) fn run(args: Args) {
    let rows = args.rows.unwrap_or(50_000) as u32;
    let shape = match args.lanes.as_str() {
        "busy" => Shape::Busy,
        _ => Shape::Repo,
    };
    let subject = format!("graph-{}", args.lanes);
    env::run(async move |mut cx| {
        let cx = &mut cx;
        let total = rows + PAGE;
        let limit = Arc::new(AtomicU32::new(rows));
        let fake = cx.update(env::fake_backend);
        answer(&fake, shape, &limit);
        cx.update(app_stores);
        let streams = fake.streams();
        let served = limit.clone();
        let server = cx.update(|cx| {
            cx.spawn(async move |cx| {
                let mut walks = Vec::new();
                while let Ok(stream) = streams.recv().await {
                    let limit = served.clone();
                    walks.push(cx.background_spawn(async move {
                        if let Err(error) = serve(stream, shape, limit).await {
                            env::abort(&error);
                        }
                    }));
                }
            })
        });

        cx.update(|cx| {
            let repos = cx.new(|_| {
                let mut repos = CodeRepos::default();
                repos.records = vec![CodeRepo {
                    id: REPO.into(),
                    name: REPO.into(),
                    root: "/bench".into(),
                    ..Default::default()
                }];
                repos
            });
            Shared::install(repos, cx);
        });

        let case = format!("{rows} rows");
        let begun = sample::now(cx);
        let (tx, rx) = async_channel::bounded(1);
        let window = env::open_window(cx, move |window, cx| {
            let identity = WindowIdentity::new(WINDOW, WindowRole::Main);
            let mode = cx.new(|cx| ModeStore::new(WINDOW, cx));
            let layout = cx.new(LayoutStore::new);
            let tabs = cx.new(|cx| TabsStore::new(identity.clone(), GitSlice.tab_kinds(), cx));
            let workspace = cx.new(|cx| {
                WorkspaceStore::new(
                    identity,
                    tabs.clone(),
                    mode.clone(),
                    std::rc::Rc::new(SessionRelease),
                    cx,
                )
            });
            let win = SliceWindow {
                key: WINDOW.into(),
                stores: WindowStores {
                    mode,
                    layout,
                    tabs,
                    workspace,
                },
            };
            let tab = TabRecord {
                id: "graph".into(),
                connection_id: None,
                path: "/bench".into(),
                kind: REPO_GRAPH.to_owned(),
                state: json!({}),
                order: 0,
                active: true,
                workspace_id: Some(REPO.into()),
            };
            let view = GitSlice.tab_view(&tab, &win, window, cx);
            tx.try_send(view.is_some()).ok();
            view.unwrap_or_else(|| cx.new(|_| gpui::Empty).into())
        })
        .await?;
        ensure!(rx.recv().await?, "no graph tab");
        let session = cx.update(|cx| GitSessions::of(WINDOW, REPO, "/bench", cx));
        let graph = cx.update(|cx| session.read(cx).graph.clone());
        until(&graph, cx, "loaded", loaded(rows)).await;
        sample::next_frame(window, cx).await?;
        emit(&subject, &case, "load_ms", ms(begun.elapsed()));
        if args.idle {
            return sample::idle(&subject, window, cx).await;
        }
        sample::settle(cx).await?;

        let content = rows as f32 * f32::from(Density::Comfortable.row_height());
        sample::scroll_motions(&subject, &format!("{case}, "), window, cx, content).await?;
        sample::settle(cx).await?;

        limit.store(total, Ordering::Relaxed);
        let beat = Heartbeat::start(cx);
        let begun = sample::now(cx);
        cx.update(|cx| graph.update(cx, |graph, cx| graph.load_more(1, cx)));
        until(&graph, cx, "appended", loaded(total)).await;
        sample::next_frame(window, cx).await?;
        emit(&subject, &case, "append_page_ms", ms(begun.elapsed()));
        emit(&subject, &case, "append_page_block_ms", ms(beat.worst()));
        drop(beat);
        sample::settle(cx).await?;

        // Every branch open with collapsing on, then one of them collapsed.
        until(&graph, cx, "got its tips", |graph| {
            !graph.order().tips().is_empty()
        })
        .await;
        let keys: Vec<String> = cx.update(|cx| {
            let tips = graph.read(cx).order().tips();
            tips.iter().map(|tip| tip.key.clone()).collect()
        });
        let one = keys.last().context("a tip")?.clone();
        cx.update(|cx| {
            graph.update(cx, |graph, cx| {
                graph.reorder(
                    |order| {
                        for key in &keys {
                            order.toggle_group(key);
                        }
                        order.set_collapse(true);
                    },
                    cx,
                );
            });
        });
        sample::settle(cx).await?;
        let plan = |cx: &mut AsyncApp| {
            cx.update(|cx| {
                let order = graph.read(cx).order();
                (order.revision(), order.plan().len())
            })
        };
        let (revision, open) = plan(cx);
        let beat = Heartbeat::start(cx);
        let begun = sample::now(cx);
        cx.update(|cx| {
            graph.update(cx, |graph, cx| {
                graph.reorder(|order| order.toggle_group(&one), cx);
            });
        });
        until(&graph, cx, "collapsed", move |graph| {
            graph.order().revision() > revision && graph.order().plan().len() < open
        })
        .await;
        sample::next_frame(window, cx).await?;
        emit(&subject, &case, "collapse_branch_ms", ms(begun.elapsed()));
        emit(
            &subject,
            &case,
            "collapse_branch_block_ms",
            ms(beat.worst()),
        );
        emit(&subject, &case, "rss_mib", sample::rss_mib());
        drop(server);
        Ok(())
    });
}
