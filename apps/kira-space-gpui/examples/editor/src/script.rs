//! Key script: keystrokes go through the real keymap and text input, one every 120 ms.

use std::{
    cell::Cell,
    rc::Rc,
    time::{Duration, Instant},
};

use gpui::{AnyWindowHandle, AsyncApp, Entity};
use gpui_component::input::EditorState;
use harness::keys::Steps;

const STEP: Duration = Duration::from_millis(120);
const POLL: Duration = Duration::from_millis(20);

/// Waits for the first frame, then dispatches each step and prints the editor state after it.
pub(crate) async fn run(
    steps: Steps,
    window: AnyWindowHandle,
    state: Entity<EditorState>,
    frame: Rc<Cell<bool>>,
    done: Rc<Cell<bool>>,
    cx: &mut AsyncApp,
) {
    while !frame.get() {
        cx.background_executor().timer(POLL).await;
    }
    for (label, keystroke) in steps {
        cx.background_executor().timer(STEP).await;
        let begun = Instant::now();
        let handled = cx
            .update(|app| window.update(app, |_, win, app| win.dispatch_keystroke(keystroke, app)));
        let took = begun.elapsed().as_secs_f64() * 1e3;
        let handled = match handled {
            Ok(handled) => handled,
            Err(e) => {
                eprintln!("key: {label} failed: {e:#}");
                continue;
            }
        };
        let (len, cursors, selected, matches, problems) = cx.update(|app| {
            let s = state.read(app);
            (
                s.value().len(),
                s.selections().len(),
                s.selected_range(),
                s.search_session().matcher.len(),
                s.diagnostics().map_or(0, |d| d.len()),
            )
        });
        eprintln!(
            "key: {label} handled={handled} dispatch={took:.1}ms len={len} cursors={cursors} selected={selected:?} matches={matches} problems={problems}"
        );
    }
    done.set(true);
}
