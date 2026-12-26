use std::sync::atomic::{AtomicUsize, Ordering};

use gpui::{Bounds, Empty, TestAppContext, point, px, size};
use kira_backend::Backend as _;
use kira_backend::fake::Fake;
use kira_core::layout::LayoutStore;
use kira_query::{client, hub};
use kira_wire::bridge::{
    PROOF_SERVICE_CLOSE_SHOT_FOLDER, PROOF_SERVICE_OPEN_SHOT_FOLDER, PROOF_SERVICE_SAVE_PNG_TO,
    ProofSavePngToResult, ProofShotFolderResult,
};
use kira_wire::proof::{Revision, StepMeta};

use super::*;

static ENCODED: AtomicUsize = AtomicUsize::new(0);

fn refuses(_: &str, _: (f32, f32), _: f32) -> anyhow::Result<Vec<u8>> {
    anyhow::bail!("no encoder")
}

fn refuses_the_second(_: &str, _: (f32, f32), _: f32) -> anyhow::Result<Vec<u8>> {
    match ENCODED.fetch_add(1, Ordering::SeqCst) {
        0 => Ok(Vec::new()),
        _ => anyhow::bail!("no encoder"),
    }
}

/// The words a run over two steps ends with when the pictures are drawn by `encode`.
fn failure(mode: Mode, encode: Encode, cx: &mut TestAppContext) -> String {
    let fake = Fake::new();
    fake.on(PROOF_SERVICE_OPEN_SHOT_FOLDER, |_| {
        Ok(ProofShotFolderResult {
            id: "f1".to_owned(),
            path: "/tmp/shots".to_owned(),
        })
    });
    fake.on(PROOF_SERVICE_SAVE_PNG_TO, |_| {
        Ok(ProofSavePngToResult::default())
    });
    fake.on(PROOF_SERVICE_CLOSE_SHOT_FOLDER, |_| Ok(()));
    cx.update(|cx| {
        gpui_component::init(cx);
        kira_ui::theme::apply(cx);
        Clock::install_system(cx);
        client::install(fake.clone(), cx);
        hub::install(fake.events(), cx);
    });
    let window = cx.add_window(|_, _| Empty);
    let run = window
        .update(cx, |_, window, cx| {
            let states = ViewStates::load("s1", 1, cx);
            let layout = cx.new(LayoutStore::new);
            let view =
                cx.new(|cx| StepView::new("s1", 1, 1, states.clone(), layout.clone(), window, cx));
            let step = |ordinal| StepMeta {
                ordinal,
                ..StepMeta::default()
            };
            let source = Source {
                detail: Detail {
                    current: Revision {
                        rev: 1,
                        steps: vec![step(1), step(2)],
                        ..Revision::default()
                    },
                    ..Detail::default()
                },
                pane: Bounds::new(point(px(0.0), px(0.0)), size(px(320.0), px(240.0))),
                active: 1,
                stale: None,
                states,
                view,
                layout,
            };
            let run = cx.new(ShotRun::new);
            run.update(cx, |run, cx| {
                run.encode = encode;
                run.start(mode, source, window, cx);
            });
            run
        })
        .unwrap();
    cx.run_until_parked();
    run.read_with(cx, |run, _| match &run.outcome {
        Some(Outcome::Failed(why)) => why.clone(),
        _ => panic!("the run did not fail"),
    })
}

// The words of a failure once wrapped themselves a second time.
#[gpui::test]
fn an_encoder_failure_is_worded_once(cx: &mut TestAppContext) {
    let why = failure(Mode::SaveAll, refuses, cx);
    assert_eq!(why, cx.update(|cx| failed("no encoder", cx)));
}

#[gpui::test]
fn a_partial_save_carries_the_encoder_s_own_words(cx: &mut TestAppContext) {
    let why = failure(Mode::SaveAll, refuses_the_second, cx);
    let expected = cx.update(|cx| {
        let args = [
            ("count", Arg::from(1_i64)),
            ("total", Arg::from(2_i64)),
            ("error", Arg::from("no encoder")),
        ];
        say_with(studio::PROOF_SHOT_SAVED_PARTIAL_ERROR, &args, cx)
    });
    assert_eq!(why, expected);
}
