//! `kira-editor`: open, type, find and undo in an `Editor`; open a `DiffView`.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use anyhow::{Context as _, Result};
use gpui::{AppContext as _, Entity};
use kira_editor::{DiffCaret, DiffView, Editor, EditorLanguage, EditorOptions};

use crate::env::{self, Args};
use crate::sample::{self, Heartbeat, emit, ms};

pub(super) const ORDERS: &str = include_str!("../../testdata/orders.sql");
pub(super) const ORDERS_NEXT: &str = include_str!("../../testdata/orders-next.sql");
pub(super) const SMALL: usize = 13 * 1024;
const LARGE: usize = 5 * 1024 * 1024;
const TYPED: usize = 20;
/// Roughly one drawn row.
const ROW: f32 = 20.0;

pub(super) fn repeated(unit: &str, to: usize) -> String {
    unit.repeat(to.div_ceil(unit.len()))
}

fn median(mut spans: Vec<Duration>) -> Duration {
    spans.sort();
    spans[spans.len() / 2]
}

/// Builds the editor and waits for the highlighted text to stop changing.
async fn open(
    subject: &'static str,
    text: String,
    cx: &mut gpui::AsyncApp,
) -> Result<(gpui::AnyWindowHandle, Entity<Editor>)> {
    let (tx, rx) = async_channel::bounded(1);
    let beat = Heartbeat::start(cx);
    let begun = sample::now(cx);
    let window = env::open_window(cx, move |window, cx| {
        let options = EditorOptions {
            language: EditorLanguage::Sql,
            label: "bench".into(),
            ..EditorOptions::default()
        };
        let editor = Editor::new(options, text, window, cx);
        tx.try_send(editor.clone()).ok();
        editor.into()
    })
    .await?;
    let editor = rx.recv().await.context("the editor")?;
    let settled = sample::settle(cx).await?;
    emit(subject, "open", "settled_ms", ms(settled - begun));
    emit(subject, "open", "block_ms", ms(beat.worst()));
    sample::footprint(subject, "open");
    Ok((window, editor))
}

pub(super) fn small(args: Args) {
    env::run(async move |mut cx| {
        let (window, _editor) = open("editor-small", repeated(ORDERS, SMALL), &mut cx).await?;
        if args.idle {
            sample::idle("editor-small", window, &mut cx).await?;
        }
        Ok(())
    });
}

pub(super) fn large() {
    env::run(async move |mut cx| {
        let cx = &mut cx;
        let subject = "editor-large";
        let (window, editor) = open(subject, repeated(ORDERS, LARGE), cx).await?;
        window.update(cx, |_, window, cx| {
            editor.update(cx, |editor, cx| editor.focus(window, cx));
        })?;
        sample::drawn(window, cx).await?;
        sample::key(window, cx, "ctrl-end")?;
        sample::drawn(window, cx).await?;

        let length = |cx: &mut gpui::AsyncApp| cx.update(|cx| editor.read(cx).text(cx).len());
        let before = length(cx);
        let mut typed = Vec::new();
        for _ in 0..TYPED {
            typed.push(sample::key(window, cx, "x")?);
            sample::drawn(window, cx).await?;
        }
        assert_eq!(
            length(cx),
            before + TYPED,
            "typing did not reach the editor"
        );
        emit(
            subject,
            "type one character",
            "dispatch_ms",
            ms(median(typed)),
        );

        let undo = sample::key(window, cx, "ctrl-z")?;
        emit(subject, "undo", "dispatch_ms", ms(undo));
        sample::drawn(window, cx).await?;

        sample::key(window, cx, "ctrl-f")?;
        sample::drawn(window, cx).await?;
        assert!(
            cx.update(|cx| editor.read(cx).is_find_open()),
            "no find bar"
        );
        let mut worst = Duration::ZERO;
        for letter in ["o", "r", "d", "e", "r"] {
            worst = worst.max(sample::key(window, cx, letter)?);
            sample::drawn(window, cx).await?;
        }
        assert!(
            !cx.update(|cx| editor.read(cx).selection(cx)).is_empty(),
            "nothing was found"
        );
        emit(subject, "find key", "dispatch_ms", ms(worst));
        Ok(())
    });
}

/// An HTTP response's body editor taking the pretty text of a 200,000-row JSON body, which is
/// what is left on the UI thread once the format pass has run off it.
pub(super) fn response() {
    env::run(async move |mut cx| {
        let cx = &mut cx;
        let subject = "response-large";
        let rows: Vec<String> = (0..200_000)
            .map(|i| format!("    {{\n      \"id\": {i},\n      \"v\": \"x\"\n    }}"))
            .collect();
        let pretty = format!("{{\n  \"rows\": [\n{}\n  ]\n}}", rows.join(",\n"));
        let (tx, rx) = async_channel::bounded(1);
        let window = env::open_window(cx, move |window, cx| {
            let options = EditorOptions {
                label: "bench".into(),
                readonly: true,
                wrap: kira_editor::Wrap::On,
                ..EditorOptions::default()
            };
            let editor = Editor::new(options, "", window, cx);
            tx.try_send(editor.clone()).ok();
            editor.into()
        })
        .await?;
        let editor = rx.recv().await.context("the editor")?;
        sample::settle(cx).await?;

        let beat = Heartbeat::start(cx);
        let begun = sample::now(cx);
        window.update(cx, |_, window, cx| {
            editor.update(cx, |editor, cx| {
                editor.set_language(EditorLanguage::Json, cx);
                editor.set_text(pretty, window, cx);
            });
        })?;
        let settled = sample::settle(cx).await?;
        emit(subject, "show 9 MB", "settled_ms", ms(settled - begun));
        emit(subject, "show 9 MB", "block_ms", ms(beat.worst()));
        emit(subject, "show 9 MB", "rss_mib", sample::rss_mib());
        Ok(())
    });
}

/// The frame figures mean nothing over a view the wheel does not move.
async fn assert_scrolls(
    window: gpui::AnyWindowHandle,
    view: &Entity<DiffView>,
    cx: &mut gpui::AsyncApp,
) -> Result<()> {
    let clicked = Rc::new(Cell::new(0));
    let seen = clicked.clone();
    let _caret = cx.update(|cx| {
        cx.subscribe(view, move |_, caret: &DiffCaret, _| {
            seen.set(match *caret {
                DiffCaret::Original(line) | DiffCaret::Modified(line) => line,
            });
        })
    });
    let far = 1000.0 * ROW;
    sample::wheel(window, cx, 0.0, far)?;
    sample::drawn(window, cx).await?;
    // Some rows are folds, which take no caret.
    for row in 0..10_u8 {
        if clicked.get() > 0 {
            break;
        }
        let y = env::HEIGHT / 2.0 + f32::from(row) * ROW;
        sample::click(window, cx, env::WIDTH * 0.75, y)?;
        sample::drawn(window, cx).await?;
    }
    assert!(
        clicked.get() > 500,
        "the diff did not scroll: line {}",
        clicked.get()
    );
    sample::wheel(window, cx, 0.0, -far)
}

pub(super) fn diff(inline: bool, args: Args) {
    let subject = if inline { "diff-unified" } else { "diff-split" };
    env::run(async move |mut cx| {
        let cx = &mut cx;
        let (original, modified) = (repeated(ORDERS, LARGE), repeated(ORDERS_NEXT, LARGE));
        let lines = original.lines().count() + modified.lines().count();
        let (tx, rx) = async_channel::bounded(1);
        let beat = Heartbeat::start(cx);
        let begun = sample::now(cx);
        let window = env::open_window(cx, move |_, cx| {
            let view = cx.new(|cx| {
                let mut view = DiffView::new(original, modified, EditorLanguage::Sql, cx);
                view.set_inline(inline, cx);
                view
            });
            tx.try_send(view.clone()).ok();
            view.into()
        })
        .await?;
        let view = rx.recv().await.context("the diff")?;
        let settled = sample::settle(cx).await?;
        emit(subject, "open 5 MB", "settled_ms", ms(settled - begun));
        emit(subject, "open 5 MB", "block_ms", ms(beat.worst()));
        sample::footprint(subject, "open 5 MB");
        if args.idle {
            return sample::idle(subject, window, cx).await;
        }
        assert_scrolls(window, &view, cx).await?;
        // About the folded height; scrolling stops at the end.
        let content = lines as f32 / 4.0 * ROW;
        sample::scroll_motions(subject, "scroll ", window, cx, content).await?;
        sample::settle(cx).await?;
        sample::footprint(subject, "after scroll");
        // The bench's own trim, not the app's: what it still returns here the app left behind.
        kira_core::heap::release_now();
        sample::footprint(subject, "after bench trim");
        Ok(())
    });
}
