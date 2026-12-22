//! Key script: keystrokes go through the real keymap and text input, one every 120 ms.

use std::{
    cell::Cell,
    rc::Rc,
    time::{Duration, Instant},
};

use anyhow::{Result, anyhow};
use gpui::{AnyWindowHandle, AsyncApp, Entity, Keystroke};
use gpui_component::input::EditorState;

const STEP: Duration = Duration::from_millis(120);
const POLL: Duration = Duration::from_millis(20);

pub type Steps = Vec<(String, Keystroke)>;

/// Space-separated keystrokes; `text:<word>` types one character at a time.
pub fn parse(list: &str) -> Result<Steps> {
    let mut steps = Vec::new();
    for entry in list.split_whitespace() {
        if let Some(word) = entry.strip_prefix("text:") {
            for c in word.chars() {
                let key = match c {
                    ' ' => "space".to_owned(),
                    c if c.is_ascii_uppercase() => format!("shift-{}", c.to_ascii_lowercase()),
                    c => c.to_string(),
                };
                steps.push((format!("text:{c}"), keystroke(&key)?));
            }
        } else {
            steps.push((entry.to_owned(), keystroke(entry)?));
        }
    }
    Ok(steps)
}

fn keystroke(source: &str) -> Result<Keystroke> {
    // `parse` wants `'static`; a script holds a few dozen short strings.
    Keystroke::parse(Box::leak(source.to_owned().into_boxed_str()))
        .map_err(|e| anyhow!("keystroke {source:?}: {e}"))
}

/// Waits for the first frame, then dispatches each step and prints the editor state after it.
pub async fn run(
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
