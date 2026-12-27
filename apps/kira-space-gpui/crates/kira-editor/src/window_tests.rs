//! The wrapper in a window: keys, outside writes, lint, completion, find and the diff.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gpui::{AppContext as _, Entity, Focusable as _, Modifiers, TestAppContext, VisualTestContext};
use gpui_component::Root;
use kira_core::clock::Clock;

use crate::{
    Completion, CompletionSource, Completions, Diagnostic, Diagnostics, DiffView, Editor,
    EditorEvent, EditorLanguage, EditorOptions, FindQuery, Severity,
};

/// The library and the app's translator, which the find bar reads.
fn init(cx: &mut gpui::App) {
    gpui_component::init(cx);
    Clock::install_system(cx);
}

fn open<'a>(
    language: EditorLanguage,
    text: &'static str,
    cx: &'a mut TestAppContext,
) -> (Entity<Editor>, &'a mut VisualTestContext) {
    cx.update(init);
    let held = Rc::new(RefCell::new(None));
    let out = held.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let options = EditorOptions {
            language,
            ..EditorOptions::default()
        };
        let editor = Editor::new(options, text, window, cx);
        *out.borrow_mut() = Some(editor.clone());
        Root::new(editor, window, cx)
    });
    let editor = held.borrow_mut().take().expect("built");
    // Focus events reach an active window alone.
    cx.update(|window, _| window.activate_window());
    cx.update(|window, cx| editor.update(cx, |editor, cx| editor.focus(window, cx)));
    cx.run_until_parked();
    (editor, cx)
}

fn text(editor: &Entity<Editor>, cx: &mut VisualTestContext) -> String {
    cx.read(|cx| editor.read(cx).text(cx).to_string())
}

fn select(editor: &Entity<Editor>, range: std::ops::Range<usize>, cx: &mut VisualTestContext) {
    editor.update(cx, |editor, cx| editor.set_selection(range, cx));
    cx.run_until_parked();
}

#[gpui::test]
fn keys_the_library_lacks(cx: &mut TestAppContext) {
    let (editor, cx) = open(EditorLanguage::Sql, "ab\ncd", cx);
    select(&editor, 0..0, cx);
    cx.simulate_keystrokes("ctrl-/");
    assert_eq!(text(&editor, cx), "-- ab\ncd");
    cx.simulate_keystrokes("ctrl-z");
    assert_eq!(text(&editor, cx), "ab\ncd", "one undo step");
    cx.simulate_keystrokes("ctrl-shift-z");
    assert_eq!(text(&editor, cx), "-- ab\ncd");
    cx.simulate_keystrokes("ctrl-/");
    assert_eq!(text(&editor, cx), "ab\ncd");

    select(&editor, 0..2, cx);
    cx.simulate_input("(");
    assert_eq!(text(&editor, cx), "(ab)\ncd");
    assert_eq!(cx.read(|cx| editor.read(cx).selection(cx)), 1..3);
}

/// The marks are read while the change event of an edit, an undo or a redo is still queued.
#[gpui::test]
fn marks_follow_a_text_that_just_changed(cx: &mut TestAppContext) {
    let (editor, cx) = open(EditorLanguage::Text, "ab\nxé", cx);
    select(&editor, 0..2, cx);
    cx.simulate_keystrokes("ctrl-x");
    assert_eq!(text(&editor, cx), "\nxé");

    // After the typing, byte 1 of "é\né", where the old selection ended, is inside "é".
    cx.update(|window, cx| editor.update(cx, |editor, cx| editor.set_text("a\né", window, cx)));
    cx.run_until_parked();
    select(&editor, 0..1, cx);
    cx.simulate_input("é");
    assert_eq!(text(&editor, cx), "é\né");
    cx.simulate_keystrokes("ctrl-z");
    assert_eq!(text(&editor, cx), "a\né");
    cx.simulate_keystrokes("ctrl-shift-z");
    assert_eq!(text(&editor, cx), "é\né");
}

/// Cut with nothing selected takes every caret's line, in one undo step.
#[gpui::test]
fn cut_takes_every_carets_line(cx: &mut TestAppContext) {
    let (editor, cx) = open(EditorLanguage::Text, "id\nid\nidx\nz", cx);
    select(&editor, 0..0, cx);
    cx.simulate_keystrokes("shift-alt-down ctrl-x");
    assert_eq!(text(&editor, cx), "idx\nz");
    cx.simulate_keystrokes("ctrl-z");
    assert_eq!(text(&editor, cx), "id\nid\nidx\nz", "one undo step");
}

#[gpui::test]
fn an_outside_write_is_no_user_change(cx: &mut TestAppContext) {
    let (editor, cx) = open(EditorLanguage::Text, "a", cx);
    let changes = Rc::new(Cell::new(0));
    let count = changes.clone();
    cx.update(|_, cx| {
        cx.subscribe(&editor, move |_, event: &EditorEvent, _| {
            if *event == EditorEvent::Changed {
                count.set(count.get() + 1);
            }
        })
        .detach();
    });
    cx.update(|window, cx| editor.update(cx, |editor, cx| editor.set_text("b", window, cx)));
    cx.run_until_parked();
    assert_eq!((text(&editor, cx).as_str(), changes.get()), ("b", 0));
    cx.simulate_keystrokes("ctrl-z");
    assert_eq!(text(&editor, cx), "a", "the write was one undo step");
    assert_eq!(changes.get(), 1);
}

struct Lint(Rc<Cell<usize>>);

impl Diagnostics for Lint {
    fn diagnose(&self, text: &str) -> Vec<Diagnostic> {
        self.0.set(self.0.get() + 1);
        vec![Diagnostic {
            range: 0..text.len(),
            message: "bad".to_owned(),
            severity: Severity::Error,
        }]
    }
}

#[gpui::test]
fn lint_waits_for_typing_to_rest(cx: &mut TestAppContext) {
    let (editor, cx) = open(EditorLanguage::Sql, "a", cx);
    let runs = Rc::new(Cell::new(0));
    editor.update(cx, |editor, cx| {
        editor.set_diagnostics(Rc::new(Lint(runs.clone())), cx);
    });
    assert_eq!(runs.get(), 1, "at once");
    cx.simulate_input("bc");
    assert_eq!(runs.get(), 1);
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();
    assert_eq!(runs.get(), 2, "once for the burst");
}

struct Functions;

impl CompletionSource for Functions {
    fn complete(&self, text: &str, offset: usize, _: bool) -> Option<Completions> {
        let word = text[..offset]
            .rfind(|c: char| !c.is_alphanumeric())
            .map_or(0, |at| at + 1);
        Some(Completions {
            from: word,
            options: vec![Completion {
                label: "count".to_owned(),
                insert: Some("count($0)".to_owned()),
                detail: None,
                kind: None,
                boost: 0,
                snippet: true,
            }],
            incomplete: false,
        })
    }
}

#[gpui::test]
fn an_accepted_snippet_leaves_the_caret_inside(cx: &mut TestAppContext) {
    let (editor, cx) = open(EditorLanguage::Sql, "", cx);
    editor.update(cx, |editor, cx| {
        editor.set_completions(Rc::new(Functions), cx);
    });
    cx.simulate_input("co");
    cx.run_until_parked();
    cx.simulate_keystrokes("tab");
    assert_eq!(text(&editor, cx), "count()");
    assert_eq!(cx.read(|cx| editor.read(cx).cursor(cx)), 6);
}

#[gpui::test]
fn find_selects_and_steps(cx: &mut TestAppContext) {
    let (editor, cx) = open(EditorLanguage::Text, "a1 b a22", cx);
    let query = FindQuery {
        text: r"a\d+".to_owned(),
        regex: true,
        ..FindQuery::default()
    };
    editor.update(cx, |editor, cx| editor.find(query, cx));
    let at = |cx: &mut VisualTestContext| {
        cx.read(|cx| {
            let editor = editor.read(cx);
            (editor.selection(cx), editor.find_counter())
        })
    };
    assert_eq!(at(cx), (0..2, "1/2".to_owned()));
    editor.update(cx, |editor, cx| editor.find_step(true, cx));
    assert_eq!(at(cx), (5..8, "2/2".to_owned()));
    cx.run_until_parked();
}

#[gpui::test]
fn the_find_bar_opens_searches_and_closes(cx: &mut TestAppContext) {
    let (editor, cx) = open(EditorLanguage::Sql, "ab AB ab", cx);
    select(&editor, 0..0, cx);
    let found = |cx: &mut VisualTestContext| cx.read(|cx| editor.read(cx).find_counter());
    cx.simulate_keystrokes("ctrl-f");
    cx.run_until_parked();
    cx.simulate_input("ab");
    cx.run_until_parked();
    assert_eq!(found(cx), "1/3");
    cx.simulate_keystrokes("enter");
    assert_eq!(found(cx), "2/3");
    cx.simulate_keystrokes("shift-enter");
    assert_eq!(found(cx), "1/3");
    cx.simulate_keystrokes("ctrl-/");
    assert_eq!(
        text(&editor, cx),
        "ab AB ab",
        "the find input edits no document"
    );
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!(found(cx), "0/0");
    cx.simulate_keystrokes("ctrl-/");
    assert_eq!(
        text(&editor, cx),
        "-- ab AB ab",
        "the document has focus again"
    );
}

#[gpui::test]
fn the_diff_draws_and_finds(cx: &mut TestAppContext) {
    cx.update(init);
    let (view, cx) = cx.add_window_view(|_, cx| {
        DiffView::new("select 1\n", "select 2\n", EditorLanguage::Sql, cx)
    });
    let query = FindQuery {
        text: "select".to_owned(),
        ..FindQuery::default()
    };
    view.update(cx, |view, cx| view.find(&query, cx));
    cx.run_until_parked();
    view.update(cx, |view, cx| {
        assert_eq!(view.find_counter(), "1/2");
        view.find_step(false, cx);
        assert_eq!(view.find_counter(), "2/2");
    });
    cx.update(|window, cx| window.focus(&view.focus_handle(cx), cx));
    cx.run_until_parked();
    cx.simulate_keystrokes("ctrl-f");
    cx.run_until_parked();
    cx.simulate_input("from");
    cx.run_until_parked();
    cx.read(|cx| assert_eq!(view.read(cx).find_counter(), "0/0"));
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();

    view.update(cx, |view, cx| view.find(&query, cx));
    cx.simulate_keystrokes("f3");
    cx.run_until_parked();
    cx.simulate_input("select");
    cx.run_until_parked();
    cx.simulate_keystrokes("f3");
    cx.read(|cx| assert_eq!(view.read(cx).find_counter(), "2/2"));
    cx.simulate_keystrokes("shift-f3");
    cx.read(|cx| assert_eq!(view.read(cx).find_counter(), "1/2"));
}

#[gpui::test]
fn a_long_diff_keeps_what_was_asked_while_comparing(cx: &mut TestAppContext) {
    cx.update(init);
    // Long enough in both sides together to be compared off the UI thread.
    let original = "select 1;\n".repeat(20_000);
    let modified = format!("{original}select needle;\n");
    let query = FindQuery {
        text: "needle".to_owned(),
        ..FindQuery::default()
    };
    // No window: opening one would run the comparison to its end.
    let view = cx.update(|cx| {
        let view = cx.new(|cx| DiffView::new(original, modified, EditorLanguage::Sql, cx));
        view.update(cx, |view, cx| {
            assert!(view.can_step_change(true), "the changes are not known yet");
            view.land(false, cx);
            view.find(&query, cx);
            assert_eq!(view.find_counter(), "0/0");
        });
        view
    });
    cx.run_until_parked();
    cx.update(|cx| {
        let view = view.read(cx);
        assert_eq!(view.find_counter(), "1/1");
        assert!(!view.can_step_change(true), "the one change is shown");
    });
}

/// A fresh editor's caret sits on the first word: nothing is marked until the user acts in it.
#[gpui::test]
fn marks_wait_for_the_user(cx: &mut TestAppContext) {
    let marks = |editor: &Entity<Editor>, cx: &mut VisualTestContext| {
        cx.read(|cx| editor.read(cx).around_ranges(cx))
    };
    let (editor, cx) = open(EditorLanguage::Text, "ab (ab)", cx);
    assert!(marks(&editor, cx).is_empty(), "opened and focused");
    select(&editor, 3..3, cx);
    assert!(marks(&editor, cx).is_empty(), "a selection the app set");

    select(&editor, 0..0, cx);
    let caret = cx
        .read(|cx| editor.read(cx).caret_bounds(cx))
        .expect("drawn");
    cx.simulate_click(caret.center(), Modifiers::default());
    assert!(
        !marks(&editor, cx).is_empty(),
        "a click that moves no caret"
    );
    cx.update(|window, cx| window.blur(cx));
    cx.run_until_parked();
    assert!(marks(&editor, cx).is_empty(), "blurred");

    cx.update(|window, cx| editor.update(cx, |editor, cx| editor.focus(window, cx)));
    cx.run_until_parked();
    assert!(!marks(&editor, cx).is_empty(), "back in the same text");
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.new_document(cx);
            editor.set_text("cd (cd)", window, cx);
        });
    });
    cx.run_until_parked();
    assert!(marks(&editor, cx).is_empty(), "another document");

    let (editor, cx) = open(EditorLanguage::Text, "", cx);
    cx.update(|window, cx| editor.update(cx, |editor, cx| editor.set_text("ab ab", window, cx)));
    cx.run_until_parked();
    assert!(marks(&editor, cx).is_empty(), "text that arrived");
    cx.simulate_keystrokes("right");
    assert!(!marks(&editor, cx).is_empty(), "a caret the user moved");
}
