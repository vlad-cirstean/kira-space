//! A draft guarded by the hash of what it was read from. A write against a moved base fails with
//! `E_CONFLICT`: the view offers Reload and Overwrite, and a dirty draft keeps what the user typed.

use std::future::Future;

use gpui::{App, Context};
use kira_backend::{Call, CallError};
use serde::de::DeserializeOwned;

use super::action::{AsyncAction, held, is_conflict};

/// A saved value and its hash.
#[derive(Clone, Debug, PartialEq)]
pub struct Source<T> {
    pub value: T,
    pub hash: String,
}

impl Source<String> {
    /// A file's text as read.
    pub fn text(value: &str, hash: &str) -> Self {
        Self {
            value: value.to_owned(),
            hash: hash.to_owned(),
        }
    }
}

/// Orders the calls that write a form's edits into its file text: one at a time, and a save asked
/// meanwhile waits for the last of them.
#[derive(Default)]
pub struct ApplyQueue {
    out: bool,
    again: bool,
    save: bool,
}

impl ApplyQueue {
    /// Whether a call is out; the caller's edits then go after it.
    pub fn queue(&mut self) -> bool {
        self.again |= self.out;
        self.out
    }

    pub fn sent(&mut self) {
        self.out = true;
    }

    pub fn answered(&mut self) {
        self.out = false;
    }

    /// Whether edits arrived while the last call was out.
    pub fn take_again(&mut self) -> bool {
        std::mem::take(&mut self.again)
    }

    pub fn save_after(&mut self) {
        self.save = true;
    }

    pub fn drop_save(&mut self) {
        self.save = false;
    }

    pub fn take_save(&mut self) -> bool {
        std::mem::take(&mut self.save)
    }

    pub fn saving(&self) -> bool {
        self.save
    }
}

pub struct GuardedDraft<T> {
    draft: T,
    initial: T,
    base_hash: String,
    dirty: bool,
    save: AsyncAction,
}

impl<T: Clone + PartialEq + 'static> GuardedDraft<T> {
    pub fn new(initial: T) -> Self {
        Self {
            draft: initial.clone(),
            initial,
            base_hash: String::new(),
            dirty: false,
            save: AsyncAction::default(),
        }
    }

    pub fn draft(&self) -> &T {
        &self.draft
    }

    /// The hash of what the draft was read from, sent with a write.
    pub fn base_hash(&self) -> &str {
        &self.base_hash
    }

    pub fn dirty(&self) -> bool {
        self.dirty
    }

    pub fn saving(&self) -> bool {
        self.save.pending()
    }

    pub fn save_error(&self) -> Option<&str> {
        self.save.error()
    }

    pub fn conflict(&self) -> bool {
        self.save.cause().is_some_and(is_conflict)
    }

    pub fn can_save(&self) -> bool {
        self.dirty && !self.saving()
    }

    pub fn clear_error(&mut self) {
        self.save.reset();
    }

    /// Takes the saved value in, unless the user has edits.
    pub fn follow(&mut self, source: Option<&Source<T>>) {
        if let (Some(source), false) = (source, self.dirty) {
            self.draft = source.value.clone();
            self.base_hash = source.hash.clone();
        }
    }

    pub fn edit(&mut self, next: T) {
        self.draft = next;
        self.dirty = true;
    }

    /// Drops the edits and the error, and takes `source`, or the initial value without one.
    pub fn reset_to(&mut self, source: Option<&Source<T>>) {
        self.save.reset();
        self.draft = source.map_or_else(|| self.initial.clone(), |s| s.value.clone());
        self.base_hash = source.map(|s| s.hash.clone()).unwrap_or_default();
        self.dirty = false;
    }

    /// Keeps the edits on top of a fresh base, for a save that wins over the conflict.
    pub fn overwrite(&mut self, fresh: &Source<T>) {
        self.base_hash.clone_from(&fresh.hash);
        self.dirty = true;
    }

    /// [`Self::save`] over one bridge call; `landed` takes its answer in and gives the new hash.
    pub fn save_call<V: 'static, R>(
        &mut self,
        cx: &mut Context<V>,
        select: fn(&mut V) -> &mut Self,
        send: impl FnOnce(T, String, &mut App) -> Call<R> + 'static,
        landed: impl FnOnce(R, &mut App) -> String + 'static,
        done: impl FnOnce(&mut V, &mut Context<V>) + 'static,
    ) -> bool
    where
        R: DeserializeOwned + 'static,
    {
        let app = cx.to_async();
        let write = move |text, base_hash| async move {
            let call = app.update(|cx| send(text, base_hash, cx));
            let answer = call.wait().await?;
            Ok(app.update(|cx| landed(answer, cx)))
        };
        self.save(cx, select, write, done)
    }

    /// Writes the draft with the hash it was read from; `write` answers the new hash and runs to
    /// its end even when the view goes. The draft stays dirty when it changed while the write ran.
    /// `false` when refused: clean, or saving.
    pub fn save<V: 'static, W>(
        &mut self,
        cx: &mut Context<V>,
        select: fn(&mut V) -> &mut Self,
        write: impl FnOnce(T, String) -> W,
        done: impl FnOnce(&mut V, &mut Context<V>) + 'static,
    ) -> bool
    where
        W: Future<Output = Result<String, CallError>> + 'static,
    {
        if !self.can_save() {
            return false;
        }
        let sent = self.draft.clone();
        let (value, base) = (sent.clone(), self.base_hash.clone());
        self.save.run(
            cx,
            move |owner| &mut select(owner).save,
            move |cx| held(cx, write(value, base), |_, _| {}),
            move |hash, owner, cx| {
                let draft = select(owner);
                draft.base_hash = hash;
                if draft.draft == sent {
                    draft.dirty = false;
                }
                done(owner, cx);
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use gpui::{AppContext as _, Entity, TestAppContext};
    use kira_backend::CallError;
    use kira_backend::message::WireError;

    use super::{GuardedDraft, Source};

    struct Owner {
        draft: GuardedDraft<String>,
    }

    fn source(value: &str, hash: &str) -> Source<String> {
        Source {
            value: value.into(),
            hash: hash.into(),
        }
    }

    fn save(
        cx: &mut TestAppContext,
        owner: &Entity<Owner>,
        result: Result<&'static str, &'static str>,
    ) -> bool {
        let executor = cx.executor();
        owner.update(cx, |owner, cx| {
            owner.draft.save(
                cx,
                |owner| &mut owner.draft,
                move |_value, _hash| async move {
                    executor.timer(Duration::from_millis(10)).await;
                    result.map(str::to_owned).map_err(|code| {
                        CallError::Remote(WireError {
                            code: code.into(),
                            message: "changed".into(),
                            details: None,
                        })
                    })
                },
                |_, _| {},
            )
        })
    }

    fn settle(cx: &mut TestAppContext) {
        cx.executor().advance_clock(Duration::from_millis(10));
        cx.run_until_parked();
    }

    #[gpui::test]
    fn a_dirty_draft_keeps_typed_work_and_a_conflict_is_named(cx: &mut TestAppContext) {
        let owner = cx.new(|_| Owner {
            draft: GuardedDraft::new(String::new()),
        });
        owner.update(cx, |o, _| o.draft.follow(Some(&source("a", "h1"))));
        owner.update(cx, |o, _| o.draft.edit("b".into()));
        owner.update(cx, |o, _| o.draft.follow(Some(&source("c", "h2"))));
        assert_eq!(owner.read_with(cx, |o, _| o.draft.draft().clone()), "b");

        assert!(save(cx, &owner, Err("E_CONFLICT")));
        settle(cx);
        owner.read_with(cx, |o, _| {
            assert!(o.draft.conflict());
            assert!(o.draft.dirty());
        });

        owner.update(cx, |o, _| o.draft.overwrite(&source("c", "h2")));
        assert!(save(cx, &owner, Ok("h3")));
        settle(cx);
        owner.read_with(cx, |o, _| {
            assert!(!o.draft.dirty());
            assert!(!o.draft.conflict());
        });
    }

    #[gpui::test]
    fn an_edit_during_the_write_stays_dirty(cx: &mut TestAppContext) {
        let owner = cx.new(|_| Owner {
            draft: GuardedDraft::new(String::new()),
        });
        owner.update(cx, |o, _| o.draft.edit("a".into()));
        assert!(save(cx, &owner, Ok("h1")));
        owner.update(cx, |o, _| o.draft.edit("ab".into()));
        assert!(!save(cx, &owner, Ok("h2")));
        settle(cx);
        owner.read_with(cx, |o, _| assert!(o.draft.dirty()));
    }
}
