//! What an input highlighter reads off the whole text: scanned within the edit while the text is
//! small, else off the UI thread once typing rests, the old marks moved along until then.

use std::cell::{Ref, RefCell};
use std::ops::Range;
use std::rc::Rc;
use std::time::Duration;

use gpui::{Context, Task};
use gpui_component::input::{EditorState, InputEdit, Rope};
use kira_core::background;
use kira_ui::timer::Debounce;

/// Above this a scan is too slow for a keystroke, so it runs off the UI thread. The library's
/// highlighter stops parsing in place at the same size.
pub(crate) const SYNC_SCAN_MAX_BYTES: usize = 256 * 1024;
pub(crate) const SCAN_DEBOUNCE: Duration = Duration::from_millis(150);

/// Marks by byte range, ordered and apart.
pub(crate) trait Shift {
    /// Keeps each mark on its text until the next scan lands.
    fn shift(&mut self, edit: InputEdit);
}

/// Moves the marks from the text before `edit` to the text after it. A mark around the edit
/// stretches with it, and one whose text the edit replaced goes. They stay ordered, apart, and on
/// character boundaries.
impl<T> Shift for Vec<(Range<usize>, T)> {
    fn shift(&mut self, edit: InputEdit) {
        let (from, old, new) = (edit.start_byte, edit.old_end_byte, edit.new_end_byte);
        let untouched = self.partition_point(|(range, _)| range.end <= from);
        let moved = |at: usize| at - old + new;
        let mut index = 0;
        self.retain_mut(|(range, _)| {
            index += 1;
            if index <= untouched {
                return true;
            }
            // Text typed where a mark starts goes before it.
            range.start = match range.start {
                at if at >= old => moved(at),
                at if at <= from => at,
                _ => new,
            };
            range.end = match range.end {
                at if at >= old => moved(at),
                _ => from,
            };
            range.start < range.end
        });
    }
}

pub(crate) struct Deferred<M> {
    /// `None` until a scan lands.
    shown: Rc<RefCell<Option<M>>>,
    /// The next scan of a large text, and the one running. An edit drops both, so that neither
    /// lays an older text's marks over a newer one.
    rest: Debounce<EditorState>,
    running: Rc<RefCell<Option<Task<()>>>>,
}

impl<M> Default for Deferred<M> {
    fn default() -> Self {
        Self {
            shown: Rc::default(),
            rest: Debounce::new(SCAN_DEBOUNCE),
            running: Rc::default(),
        }
    }
}

impl<M: Shift + Send + 'static> Deferred<M> {
    pub(crate) fn marks(&self) -> Ref<'_, Option<M>> {
        self.shown.borrow()
    }

    /// Forgets the marks, for a text that no edit leads to.
    pub(crate) fn clear(&mut self) {
        *self.shown.borrow_mut() = None;
    }

    /// Takes the `edits` that made `text`, and scans it.
    pub(crate) fn update(
        &mut self,
        edits: impl Iterator<Item = InputEdit>,
        text: &Rope,
        scan: impl FnOnce(&Rope) -> M + Send + 'static,
        cx: &mut Context<EditorState>,
    ) {
        self.running.borrow_mut().take();
        if text.len() <= SYNC_SCAN_MAX_BYTES {
            self.rest.cancel();
            *self.shown.borrow_mut() = Some(scan(text));
            return;
        }
        // With no marks to show, there is nothing to wait for.
        let wait = match self.shown.borrow_mut().as_mut() {
            Some(marks) => {
                edits.for_each(|edit| marks.shift(edit));
                SCAN_DEBOUNCE
            }
            None => Duration::ZERO,
        };
        let (shown, running) = (self.shown.clone(), self.running.clone());
        let text = text.clone();
        self.rest.call_after(wait, cx, move |_, cx| {
            let work = background::spawn(cx, async move { scan(&text) });
            *running.borrow_mut() = Some(cx.spawn(async move |editor, cx| {
                let marks = work.await;
                *shown.borrow_mut() = Some(marks);
                editor.update(cx, |_, cx| cx.notify()).ok();
            }));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The offsets the marks keep while a large text's scan is still out.
    #[test]
    fn a_mark_follows_its_text_through_an_edit() {
        // `select` keyword, `1` number, `'ab'` string.
        let text = "select 1, 'ab'";
        let marked = [0..6, 7..8, 10..14];
        for (from, old, typed, want) in [
            (0, 0, "-- ", vec!["select", "1", "'ab'"]),
            (6, 6, "x", vec!["select", "1", "'ab'"]),
            (12, 12, "é", vec!["select", "1", "'aéb'"]),
            (10, 11, "", vec!["select", "1", "ab'"]),
            (4, 9, "é", vec!["sele", "'ab'"]),
            (5, 12, "", vec!["selec", "b'"]),
            (0, 14, "new", vec![]),
        ] {
            let mut marks: Vec<_> = marked.clone().into_iter().map(|at| (at, ())).collect();
            let after = format!("{}{typed}{}", &text[..from], &text[old..]);
            let point = gpui_component::input::Point::new(0, 0);
            let edit = InputEdit {
                start_byte: from,
                old_end_byte: old,
                new_end_byte: from + typed.len(),
                start_position: point,
                old_end_position: point,
                new_end_position: point,
            };
            marks.shift(edit);
            let got: Vec<_> = marks.iter().map(|(at, ())| &after[at.clone()]).collect();
            assert_eq!(got, want, "{from}..{old} {typed:?}");
        }
    }
}
