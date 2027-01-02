use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashSet};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::{App, AppContext as _, Entity, SharedString, Task, TestAppContext};
use kira_backend::fake::Fake;
use kira_backend::message::WireError;
use kira_wire::Json;
use kira_wire::bridge::{self, TabsListArgs, TabsSaveArgs};
use kira_wire::model::TabRecord;
use serde_json::json;

use super::kinds::{SPACE_KINDS, SpaceKind, SpaceTabHooks};
use super::repo::{DiffOpen, OpenRepoFile, Revisions};
use super::store::{Discard, DiscardPrompt, TabsStore};
use super::{OpenTab, TabKind};
use crate::behaviour::view_state::{KeptState, tab_view_key};
use crate::testing::StubHooks;
use crate::windows::{Done, FlushBarriers, WindowIdentity, WindowRole};

const FIXTURE: &str = include_str!("../../testdata/tab-states.json");

/// Answers the discard question when the test finishes `gate`; counts the questions.
struct Prompt {
    asked: Rc<Cell<usize>>,
    counted: Rc<Cell<usize>>,
    gate: Done,
}

impl DiscardPrompt for Prompt {
    fn confirm(&self, count: usize, cx: &mut App) -> Task<bool> {
        self.asked.set(self.asked.get() + 1);
        self.counted.set(count);
        let gate = self.gate.clone();
        cx.spawn(async move |_| {
            gate.await;
            true
        })
    }
}

struct Rig {
    fake: Arc<Fake>,
    store: Entity<TabsStore>,
    dirty: Rc<RefCell<BTreeSet<String>>>,
    asked: Rc<Cell<usize>>,
    counted: Rc<Cell<usize>>,
    gate: Done,
    dropped: Rc<RefCell<Vec<String>>>,
}

fn rig(cx: &mut TestAppContext) -> Rig {
    rig_with(true, cx)
}

/// `answers` false leaves saves open until the test answers them.
fn rig_with(answers: bool, cx: &mut TestAppContext) -> Rig {
    let rig = rig_unhydrated(answers, cx);
    rig.store.update(cx, |s, cx| s.apply_listed(Vec::new(), cx));
    rig
}

/// A store whose saved tabs were not read yet.
fn rig_unhydrated(answers: bool, cx: &mut TestAppContext) -> Rig {
    let fake = Fake::new();
    if answers {
        fake.on(bridge::TABS_SERVICE_SAVE, |_: (TabsSaveArgs,)| Ok(()));
    } else {
        fake.answer_later();
    }
    let dirty = Rc::new(RefCell::new(BTreeSet::new()));
    let dropped = Rc::new(RefCell::new(Vec::new()));
    let asked = Rc::new(Cell::new(0));
    let counted = Rc::new(Cell::new(0));
    let gate = Done::new();
    let hooks: Rc<dyn SpaceTabHooks> = Rc::new(StubHooks {
        dirty: dirty.clone(),
        dropped: dropped.clone(),
        ..StubHooks::default()
    });
    let store = cx.update(|cx| {
        crate::testing::install_tabs_env(&fake, cx);
        cx.set_global(Discard(Rc::new(Prompt {
            asked: asked.clone(),
            counted: counted.clone(),
            gate: gate.clone(),
        })));
        cx.new(|cx| {
            TabsStore::new(
                WindowIdentity::new("w1", WindowRole::Main),
                SpaceKind::all(hooks),
                cx,
            )
        })
    });
    Rig {
        fake,
        store,
        dirty,
        asked,
        counted,
        gate,
        dropped,
    }
}

impl Rig {
    fn file(
        &self,
        repo: &str,
        path: &str,
        preview: bool,
        cohort: bool,
        cx: &mut TestAppContext,
    ) -> String {
        self.store
            .update(cx, |store, cx| {
                store.open(
                    OpenTab {
                        kind: "repo-file".into(),
                        path: path.into(),
                        state: json!({"revealLine": null, "markdownReading": false, "rev": null}),
                        workspace_id: Some(repo.into()),
                        reuse: true,
                        preview,
                        preview_cohort: cohort,
                        ..OpenTab::default()
                    },
                    cx,
                )
            })
            .id
    }

    fn ids(&self, repo: &str, cx: &TestAppContext) -> Vec<String> {
        self.store.read_with(cx, |store, _| {
            store
                .tabs_for_workspace(repo)
                .iter()
                .map(|t| t.id.clone())
                .collect()
        })
    }

    fn saves(&self) -> Vec<Json> {
        self.fake
            .calls()
            .into_iter()
            .filter(|c| c.method == "TabsService.Save")
            .map(|c| c.args)
            .collect()
    }
}

#[test]
fn state_fixtures_match_the_web_shape() {
    let fixture: Json = serde_json::from_str(FIXTURE).unwrap();
    let hooks: Rc<dyn SpaceTabHooks> = Rc::new(StubHooks {
        dirty: Rc::default(),
        dropped: Rc::default(),
        ..StubHooks::default()
    });
    let kinds = SpaceKind::all(hooks);
    let kind =
        |name: &str| -> &Rc<dyn TabKind> { kinds.iter().find(|k| k.kind() == name).unwrap() };
    assert_eq!(kinds.len(), SPACE_KINDS.len());
    for (name, expected) in fixture["defaults"].as_object().unwrap() {
        assert_eq!(&kind(name).default_state(), expected, "default of {name}");
    }
    for case in fixture["parses"].as_array().unwrap() {
        let name = case["kind"].as_str().unwrap();
        assert_eq!(
            kind(name).parse(case["stored"].clone()),
            Some(case["parsed"].clone()),
            "{name}: {}",
            case["stored"]
        );
    }
    for case in fixture["unreadable"].as_array().unwrap() {
        let name = case["kind"].as_str().unwrap();
        assert_eq!(
            kind(name).parse(case["stored"].clone()),
            None,
            "{name}: {}",
            case["stored"]
        );
    }
}

#[gpui::test]
fn a_preview_open_replaces_the_slot_tab_in_its_place(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let a = rig.file("r1", "a.ts", false, false, cx);
    let b = rig.file("r1", "b.ts", true, false, cx);
    let c = rig.file("r1", "c.ts", false, false, cx);
    assert_eq!(rig.ids("r1", cx), [a.clone(), b.clone(), c.clone()]);
    let d = rig.file("r1", "d.ts", true, false, cx);
    assert_eq!(rig.ids("r1", cx), [a, d.clone(), c]);
    assert!(rig.store.read_with(cx, |s, _| s.is_preview(&d)));
    assert!(rig.store.read_with(cx, |s, _| s.tab(&b).is_none()));
}

#[gpui::test]
fn a_cohort_joins_and_one_plain_preview_evicts_all_of_it(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let a = rig.file("r1", "a.ts", true, false, cx);
    let b = rig.file("r1", "b.ts", true, true, cx);
    let c = rig.file("r1", "c.ts", true, true, cx);
    let keep = rig.file("r1", "keep.ts", false, false, cx);
    assert_eq!(
        rig.ids("r1", cx),
        [a.clone(), b.clone(), c.clone(), keep.clone()]
    );
    rig.store.update(cx, |s, cx| s.promote(&b, cx));
    let d = rig.file("r1", "d.ts", true, false, cx);
    // The promoted tab and the permanent one stay; the rest of the cohort goes, and the new
    // preview takes the place of the first member.
    assert_eq!(rig.ids("r1", cx), [d.clone(), b, keep]);
    assert_eq!(
        rig.store.read_with(cx, |s, _| s.preview_ids("r1").to_vec()),
        [d]
    );
}

#[gpui::test]
fn a_permanent_open_of_the_preview_tab_promotes_it(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let tab = rig.file("r1", "p.ts", true, false, cx);
    assert!(rig.store.read_with(cx, |s, _| s.is_preview(&tab)));
    let again = rig.file("r1", "p.ts", false, false, cx);
    assert_eq!(again, tab);
    assert!(!rig.store.read_with(cx, |s, _| s.is_preview(&tab)));
}

fn diff(repo: &str, pinned: bool, cohort: bool) -> DiffOpen {
    DiffOpen {
        repo_id: repo.into(),
        path: "a.ts".into(),
        revisions: Revisions {
            left: "base".into(),
            right: "sha1".into(),
            left_label: "base".into(),
            right_label: "sha1".into(),
        },
        pinned,
        preview_cohort: cohort,
        ..DiffOpen::default()
    }
}

#[gpui::test]
fn reusing_a_permanent_diff_as_a_preview_keeps_it_permanent(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let permanent = rig
        .store
        .update(cx, |s, cx| s.open_diff(diff("r1", true, false), cx));
    let stale = rig.store.update(cx, |s, cx| {
        s.open_repo_file(
            "r1",
            "unrelated.ts",
            OpenRepoFile {
                preview: true,
                ..OpenRepoFile::default()
            },
            cx,
        )
    });
    let reused = rig
        .store
        .update(cx, |s, cx| s.open_diff(diff("r1", false, false), cx));
    assert!(reused.reused);
    assert_eq!(reused.id, permanent.id);
    rig.store.read_with(cx, |s, _| {
        assert!(!s.is_preview(&permanent.id));
        assert_eq!(s.preview_ids("r1"), std::slice::from_ref(&stale.id));
    });
}

#[gpui::test]
fn the_pinned_graph_tab_stays_first_and_never_moves_or_closes(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let graph = rig
        .store
        .update(cx, |s, cx| s.create_pinned_graph_tab("r1", cx));
    let f1 = rig.file("r1", "f1.ts", false, false, cx);
    let f2 = rig.file("r1", "f2.ts", false, false, cx);
    rig.store.update(cx, |s, cx| s.move_tab(&f2, &graph.id, cx));
    rig.store.update(cx, |s, cx| s.move_tab(&graph.id, &f1, cx));
    assert_eq!(
        rig.ids("r1", cx),
        [graph.id.clone(), f1.clone(), f2.clone()]
    );
    rig.store
        .update(cx, |s, cx| s.close_tab(&graph.id, cx))
        .detach();
    rig.store
        .update(cx, |s, cx| s.close_others(&f1, cx))
        .detach();
    cx.run_until_parked();
    assert_eq!(rig.ids("r1", cx), [graph.id.clone(), f1]);
    rig.store.update(cx, |s, cx| s.close_all("r1", cx)).detach();
    cx.run_until_parked();
    assert_eq!(rig.ids("r1", cx), std::slice::from_ref(&graph.id));
    let copy = rig.store.update(cx, |s, cx| s.duplicate(&graph.id, cx));
    assert_eq!(copy, graph.id);
}

#[gpui::test]
fn closing_several_dirty_tabs_asks_once_and_a_tab_dirty_since_stays(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let a = rig.file("r1", "a.ts", false, false, cx);
    let b = rig.file("r1", "b.ts", false, false, cx);
    let c = rig.file("r1", "c.ts", false, false, cx);
    let keep = rig.file("r1", "keep.ts", false, false, cx);
    rig.dirty.borrow_mut().extend([a.clone(), b.clone()]);
    rig.store
        .update(cx, |s, cx| s.close_others(&keep, cx))
        .detach();
    cx.run_until_parked();
    assert_eq!((rig.asked.get(), rig.counted.get()), (1, 2));
    assert_eq!(
        rig.ids("r1", cx).len(),
        4,
        "nothing closes before the answer"
    );
    // c is edited while the question is open.
    rig.dirty.borrow_mut().insert(c.clone());
    rig.gate.finish();
    cx.run_until_parked();
    assert_eq!(rig.ids("r1", cx), [c, keep]);
    assert_eq!(rig.asked.get(), 1);
    assert!(rig.dropped.borrow().contains(&a) && rig.dropped.borrow().contains(&b));
}

#[gpui::test]
fn a_clean_close_asks_nothing_and_drops_kept_view_state(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let a = rig.file("r1", "a.ts", false, false, cx);
    let other = rig.file("r1", "b.ts", false, false, cx);
    cx.update(|cx| {
        let kept = cx.global_mut::<KeptState>();
        kept.write(&tab_view_key(&a, "filter"), &"x");
        kept.write(&tab_view_key(&other, "filter"), &"y");
    });
    rig.store.update(cx, |s, cx| s.close_tab(&a, cx)).detach();
    cx.run_until_parked();
    assert_eq!(rig.asked.get(), 0);
    cx.update(|cx| {
        let kept = cx.global::<KeptState>();
        assert_eq!(kept.read::<String>(&tab_view_key(&a, "filter")), None);
        assert_eq!(
            kept.read::<String>(&tab_view_key(&other, "filter"))
                .as_deref(),
            Some("y")
        );
    });
    // The closed tab was active: the other one is now.
    assert_eq!(
        rig.store
            .read_with(cx, |s, _| s.active_id("r1").map(str::to_owned)),
        Some(other)
    );
}

#[gpui::test]
fn saves_wait_a_quiet_moment_but_an_open_saves_at_once(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let id = rig.file("r1", "a.ts", false, false, cx);
    cx.run_until_parked();
    assert_eq!(rig.saves().len(), 1);
    rig.store.update(cx, |s, cx| {
        s.patch_tab_state(&id, "repo-file", &json!({"revealLine": 3}), true, cx);
        s.patch_tab_state(&id, "repo-file", &json!({"revealLine": 4}), true, cx);
    });
    cx.executor().advance_clock(Duration::from_millis(900));
    cx.run_until_parked();
    assert_eq!(rig.saves().len(), 1);
    cx.executor().advance_clock(Duration::from_millis(200));
    cx.run_until_parked();
    let saves = rig.saves();
    assert_eq!(saves.len(), 2);
    assert_eq!(saves[1][0]["tabs"][0]["state"]["revealLine"], 4);
    assert_eq!(saves[1][0]["windowKey"], "w1");
    // An unchanged patch saves nothing.
    rig.store.update(cx, |s, cx| {
        s.patch_tab_state(&id, "repo-file", &json!({"revealLine": 4}), true, cx);
    });
    cx.executor().advance_clock(Duration::from_millis(1500));
    cx.run_until_parked();
    assert_eq!(rig.saves().len(), 2);
}

#[gpui::test]
fn a_save_in_flight_blocks_the_next_and_only_the_newest_follows(cx: &mut TestAppContext) {
    let rig = rig_with(false, cx);
    let id = rig.file("r1", "a.ts", false, false, cx);
    cx.run_until_parked();
    assert_eq!(rig.fake.take_calls().len(), 1);
    rig.store.update(cx, |s, cx| s.activate(&id, cx));
    rig.file("r1", "b.ts", false, false, cx);
    rig.file("r1", "c.ts", false, false, cx);
    cx.run_until_parked();
    assert!(rig.fake.take_calls().is_empty(), "one save in flight");
    let waiting = rig.fake.open_calls();
    assert!(rig.fake.answer(waiting[0], Ok(json!(null))));
    cx.run_until_parked();
    let next = rig.fake.take_calls();
    assert_eq!(next.len(), 1, "the changes joined into one save");
    assert_eq!(next[0].args[0]["tabs"].as_array().unwrap().len(), 3);
}

#[gpui::test]
fn a_failed_save_is_tried_again_by_the_next_one_only(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let fail = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let flag = fail.clone();
    rig.fake
        .on(bridge::TABS_SERVICE_SAVE, move |_: (TabsSaveArgs,)| {
            if flag.load(std::sync::atomic::Ordering::SeqCst) {
                Err(WireError {
                    code: "E_FAIL".into(),
                    message: "disk".into(),
                    details: None,
                })
            } else {
                Ok(())
            }
        });
    let id = rig.file("r1", "a.ts", false, false, cx);
    cx.run_until_parked();
    assert_eq!(rig.saves().len(), 1);
    cx.executor().advance_clock(Duration::from_secs(5));
    cx.run_until_parked();
    assert_eq!(rig.saves().len(), 1, "no retry loop");
    fail.store(false, std::sync::atomic::Ordering::SeqCst);
    rig.store.update(cx, |s, cx| s.activate(&id, cx));
    cx.run_until_parked();
    assert_eq!(rig.saves().len(), 2);
}

#[gpui::test]
fn the_close_flush_ends_only_after_the_save(cx: &mut TestAppContext) {
    let rig = rig_with(false, cx);
    rig.file("r1", "a.ts", false, false, cx);
    cx.run_until_parked();
    let first = rig.fake.take_calls();
    rig.fake.answer(first[0].id, Ok(json!(null)));
    cx.run_until_parked();
    let id = rig.store.read_with(cx, |s, _| s.tabs()[0].id.clone());
    rig.store.update(cx, |s, cx| {
        s.patch_tab_state(
            &id,
            "repo-file",
            &json!({"markdownReading": true}),
            true,
            cx,
        );
    });
    let ended = flush_ended(cx);
    cx.run_until_parked();
    assert!(!ended.get(), "the save has not answered");
    let call = rig.fake.take_calls();
    assert_eq!(call.len(), 1);
    rig.fake.answer(call[0].id, Ok(json!(null)));
    cx.run_until_parked();
    assert!(ended.get());
}

#[gpui::test]
fn a_row_that_does_not_parse_resets_and_the_rest_restores(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let row = |id: &str, kind: &str, state: Json, active: bool| TabRecord {
        id: id.into(),
        connection_id: None,
        path: "p".into(),
        kind: kind.into(),
        state,
        order: 0,
        active,
        workspace_id: Some("r1".into()),
    };
    rig.store.update(cx, |s, cx| {
        s.apply_listed(
            vec![
                row("t1", "terminal", json!({}), false),
                row("f1", "repo-file", json!({"revealLine": 9}), false),
                row("x1", "unknown-kind", json!({"a": 1}), false),
            ],
            cx,
        );
    });
    rig.store.read_with(cx, |s, _| {
        assert_eq!(s.tab("t1").unwrap().state["cwd"], "");
        assert_eq!(s.tab("f1").unwrap().state["revealLine"], 9);
        assert_eq!(s.tab("x1").unwrap().state, json!({"a": 1}));
        // No saved tab was active: the first of the slot is.
        assert_eq!(s.active_id("r1"), Some("t1"));
        assert!(s.tab("t1").unwrap().active && !s.tab("f1").unwrap().active);
        assert_eq!(s.active_id("studio"), None);
    });
    // A terminal is never saved.
    rig.store.update(cx, |s, cx| s.save_now(cx));
    cx.run_until_parked();
    let saves = rig.saves();
    let saved = saves.last().unwrap()[0]["tabs"].as_array().unwrap().clone();
    assert!(saved.iter().all(|t| t["kind"] != "terminal"));
}

fn refuse<A: serde::de::DeserializeOwned + 'static>(_: A) -> Result<Vec<TabRecord>, WireError> {
    Err(WireError {
        code: "E_FAIL".into(),
        message: "denied".into(),
        details: None,
    })
}

#[gpui::test]
fn a_failed_restore_saves_nothing_and_a_flush_answers_at_once(cx: &mut TestAppContext) {
    let rig = rig_unhydrated(true, cx);
    rig.fake
        .on(bridge::TABS_SERVICE_LIST, refuse::<(TabsListArgs,)>);
    let restored = rig.store.update(cx, |s, cx| s.hydrate(cx));
    cx.run_until_parked();
    let failed = Rc::new(Cell::new(false));
    let flag = failed.clone();
    cx.update(|cx| {
        cx.spawn(async move |_| flag.set(restored.await.is_err()))
            .detach();
    });
    cx.run_until_parked();
    assert!(failed.get(), "the boot step gets the error");
    rig.file("r1", "a.ts", false, false, cx);
    cx.run_until_parked();
    assert!(
        rig.saves().is_empty(),
        "a save would replace the stored tabs"
    );
    let ended = flush_ended(cx);
    cx.run_until_parked();
    assert!(ended.get());
    assert!(rig.saves().is_empty());
}

/// Set once the window's flush barrier ends.
fn flush_ended(cx: &mut TestAppContext) -> Rc<Cell<bool>> {
    let flushed = cx.update(|cx| FlushBarriers::run("w1", cx));
    let ended = Rc::new(Cell::new(false));
    let flag = ended.clone();
    cx.update(|cx| {
        cx.spawn(async move |_| {
            flushed.await;
            flag.set(true);
        })
        .detach();
    });
    ended
}

/// Keeps the tabs whose state says `incognito`, or that arrived as private, out of storage.
#[derive(Default)]
struct Private {
    arrived: RefCell<HashSet<String>>,
}

impl TabKind for Private {
    fn kind(&self) -> &'static str {
        "private"
    }
    fn parse(&self, stored: Json) -> Option<Json> {
        Some(stored)
    }
    fn default_state(&self) -> Json {
        json!({})
    }
    fn duplicate(&self, tab: &TabRecord) -> Json {
        tab.state.clone()
    }
    fn title(&self, _: &TabRecord, _: &App) -> SharedString {
        "private".into()
    }
    fn icon(&self, _: &TabRecord, _: &App) -> super::TabIcon {
        super::TabIcon::Named("lock".into())
    }
    fn drop_resources(&self, _: &str, _: &mut App) {}
    fn persisted(&self, tab: &TabRecord) -> bool {
        tab.state["incognito"] != true && !self.arrived.borrow().contains(&tab.id)
    }
    fn received(&self, tab_id: &str, incognito: bool) {
        if incognito {
            self.arrived.borrow_mut().insert(tab_id.to_owned());
        }
    }
}

/// Window `w2` with the kind that can keep a tab private.
fn private_store(cx: &mut TestAppContext) -> Entity<TabsStore> {
    cx.update(|cx| {
        cx.new(|cx| {
            let identity = WindowIdentity::new("w2", WindowRole::Main);
            let kinds = vec![Rc::new(Private::default()) as Rc<dyn TabKind>];
            let mut store = TabsStore::new(identity, kinds, cx);
            store.apply_listed(Vec::new(), cx);
            store
        })
    })
}

#[gpui::test]
fn a_kind_keeps_one_tab_out_of_storage_by_its_state(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let store = private_store(cx);
    store.update(cx, |s, cx| {
        for incognito in [false, true] {
            s.open(
                OpenTab {
                    kind: "private".into(),
                    path: format!("p{incognito}"),
                    state: json!({ "incognito": incognito }),
                    ..OpenTab::default()
                },
                cx,
            );
        }
    });
    cx.run_until_parked();
    let saved = rig
        .saves()
        .into_iter()
        .rfind(|args| args[0]["windowKey"] == "w2")
        .unwrap();
    let paths: Vec<_> = saved[0]["tabs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["path"].clone())
        .collect();
    assert_eq!(paths, [json!("pfalse")]);
    // The other is named, so that the backend does not take it for closed.
    assert_eq!(saved[0]["privateIds"].as_array().unwrap().len(), 1);
}

#[gpui::test]
fn a_private_tab_from_another_window_is_never_saved(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let store = private_store(cx);
    store.update(cx, |s, cx| {
        for (id, incognito) in [("secret", true), ("plain", false)] {
            let tab = TabRecord {
                id: id.into(),
                kind: "private".into(),
                path: id.into(),
                state: json!({}),
                ..TabRecord::default()
            };
            s.receive_tab(tab, incognito, true, cx);
        }
    });
    cx.run_until_parked();
    let saves = rig.saves();
    let ids: Vec<_> = saves
        .iter()
        .filter(|args| args[0]["windowKey"] == "w2")
        .flat_map(|args| args[0]["tabs"].as_array().unwrap().iter())
        .map(|t| t["id"].clone())
        .collect();
    assert!(
        ids.contains(&json!("plain")) && !ids.contains(&json!("secret")),
        "{ids:?}"
    );
}

// A move's source drops its tab after the receiver may have taken it.
#[gpui::test]
fn a_tab_another_window_took_keeps_its_kept_view_state(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let moved = rig.file("r1", "a.ts", false, false, cx);
    let other = cx.update(|cx| {
        cx.new(|cx| TabsStore::new(WindowIdentity::new("w2", WindowRole::Main), Vec::new(), cx))
    });
    let record = rig
        .store
        .read_with(cx, |s, _| s.serialize_tab(&moved))
        .expect("record");
    other.update(cx, |s, cx| {
        s.receive_tab(record, false, false, cx);
    });
    cx.update(|cx| {
        cx.global_mut::<KeptState>()
            .write(&tab_view_key(&moved, "filter"), &"x");
    });
    rig.store
        .update(cx, |s, cx| s.drop_tabs(std::slice::from_ref(&moved), cx));
    cx.run_until_parked();
    cx.update(|cx| {
        let kept = cx.global::<KeptState>();
        assert_eq!(
            kept.read::<String>(&tab_view_key(&moved, "filter"))
                .as_deref(),
            Some("x")
        );
    });
}
