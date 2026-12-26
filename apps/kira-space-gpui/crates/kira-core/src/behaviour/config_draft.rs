//! The form of a config file dialog. The draft text is the only saved state: model changes become
//! node edits the server writes into it, typed text decodes back into the model. A form answer
//! made for text the person has since replaced is dropped.

use gpui::{
    AnyEntity, App, AsyncApp, Context, Entity, EventEmitter, SharedString, Subscription,
    WeakEntity, Window,
};
use kira_backend::{Call, CallError};
use kira_query::client;
use kira_query::error::error_text;
use kira_query::query::Query;
use kira_wire::configfs::{Edit, FormResult, Problem};
use kira_wire::{Json, Method};
use serde::Serialize;
use serde::de::DeserializeOwned;

use super::draft::{ApplyQueue, GuardedDraft, Source};

#[derive(Default)]
pub struct ConfigForm {
    pub model: Json,
    /// What the draft text holds of the model; edits are the difference.
    baseline: Json,
    /// The problem of the draft text.
    pub problem: Option<Problem>,
    /// Draft text that does not decode: the form has nothing to show.
    pub undecodable: bool,
    /// Moves with every model read from the text or changed by the person.
    pub revision: u64,
    /// The inputs lag the model.
    pub stale: bool,
    /// A model is there to show.
    pub loaded: bool,
    /// The text the model was last read from.
    decoded: Option<String>,
    queue: ApplyQueue,
    /// The host, held while a save waits: closing its view must not lose the save.
    keep: Option<AnyEntity>,
    decodes: u64,
    /// Moves when the draft is dropped, so that edits sent before it never come back.
    epoch: u64,
}

impl ConfigForm {
    pub fn decoded(&self) -> Option<&str> {
        self.decoded.as_deref()
    }

    /// Whether a save waits for the form's edits.
    pub fn saving(&self) -> bool {
        self.queue.saving()
    }

    pub fn fail(&mut self, message: String) {
        self.problem = Some(Problem {
            message,
            ..Problem::default()
        });
    }

    /// The draft was discarded or reloaded: a call still out answers for text that is gone.
    pub fn supersede(&mut self) {
        self.epoch += 1;
        self.queue.drop_save();
        self.queue.take_again();
        self.keep = None;
    }
}

/// Whether the problem at JSON pointer `path` is `pointer` or sits under it.
pub fn covers(path: &str, pointer: &str) -> bool {
    path.strip_prefix(pointer)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// [`ConfigFormHost::form_parts`] over `form` and `draft` fields.
#[macro_export]
macro_rules! form_parts {
    () => {
        fn form_parts(
            &mut self,
        ) -> (
            &mut $crate::behaviour::config_draft::ConfigForm,
            &mut $crate::behaviour::draft::GuardedDraft<String>,
        ) {
            (&mut self.form, &mut self.draft)
        }
    };
}

pub trait ConfigFormHost: Sized + 'static {
    fn form_parts(&mut self) -> (&mut ConfigForm, &mut GuardedDraft<String>);

    /// Writes `edits` into `text` and decodes the result; no edits: decode only.
    fn form_call(&self, text: String, edits: Vec<Edit>, cx: &App) -> Call<FormResult>;

    fn form_edits(baseline: &Json, model: &Json) -> Vec<Edit>;

    /// A save that waited for the form's edits: they are in the text now, or failed to get there.
    fn form_applied(&mut self, cx: &mut Context<Self>);
}

/// Reads the model from the draft text.
pub fn decode<H: ConfigFormHost>(host: &mut H, cx: &mut Context<H>) {
    let (form, draft) = host.form_parts();
    form.decodes += 1;
    let mine = form.decodes;
    let text = draft.draft().clone();
    form.decoded = Some(text.clone());
    let call = host.form_call(text.clone(), Vec::new(), cx);
    answer(call, cx, move |host: &mut H, result, cx| {
        let (form, draft) = host.form_parts();
        if form.decodes != mine || *draft.draft() != text {
            return;
        }
        match result {
            Ok(result) => {
                form.undecodable = result.problem.is_some();
                form.problem = result.problem;
                if !result.value.is_null() {
                    form.baseline = result.value.clone();
                    form.model = result.value;
                    form.revision += 1;
                    form.stale = true;
                    form.loaded = true;
                }
            }
            Err(error) => {
                form.undecodable = true;
                form.fail(error_text(&error));
            }
        }
        cx.notify();
    });
}

/// Sends the model's edits to the draft text, one call at a time.
pub fn apply<H: ConfigFormHost>(host: &mut H, cx: &mut Context<H>) {
    cx.notify();
    let (form, draft) = host.form_parts();
    if form.queue.queue() {
        return;
    }
    let edits = H::form_edits(&form.baseline, &form.model);
    if edits.is_empty() {
        applied(host, cx);
        return;
    }
    form.queue.sent();
    let sent = form.model.clone();
    let epoch = form.epoch;
    let text = draft.draft().clone();
    let call = host.form_call(text.clone(), edits, cx);
    answer(call, cx, move |host: &mut H, result, cx| {
        let (form, draft) = host.form_parts();
        form.queue.answered();
        cx.notify();
        if form.epoch != epoch {
            if form.queue.take_again() {
                apply(host, cx);
            }
            return;
        }
        // Typed over while out: the edits go again, on top of the new text.
        if *draft.draft() != text {
            form.queue.take_again();
            apply(host, cx);
            return;
        }
        match result {
            Ok(result) => {
                form.decoded = Some(result.text.clone());
                draft.edit(result.text);
                form.problem = result.problem;
                form.baseline = if result.value.is_null() {
                    sent
                } else {
                    result.value
                };
            }
            Err(error) => form.fail(error_text(&error)),
        }
        // Text typed during a failed call still has to be sent.
        if form.queue.take_again() {
            apply(host, cx);
        } else {
            applied(host, cx);
        }
    });
}

/// Saves once the form's last edits are in the text, even if the view closes meanwhile.
pub fn save<H: ConfigFormHost>(host: &mut H, cx: &mut Context<H>) {
    let keep = cx.entity().into_any();
    let form = host.form_parts().0;
    form.queue.save_after();
    form.keep = Some(keep);
    apply(host, cx);
}

/// An editor, the event it reports typed text with, and how that text is read.
pub type TextSource<'a, E, Ev> = (&'a Entity<E>, Ev, fn(&E, &App) -> SharedString);

/// Reads the stored file into the host whenever it or the host changes. Text the editor reports
/// as `changed` goes into the draft, then `typed` decodes it.
pub fn follow_file<H, R, E, Ev>(
    stored: Option<&Query<R>>,
    load: fn(&mut H, &mut Window, &mut Context<H>),
    (editor, changed, text_of): TextSource<'_, E, Ev>,
    typed: fn(&mut H, &mut Context<H>),
    window: &mut Window,
    cx: &mut Context<H>,
) -> Vec<Subscription>
where
    H: ConfigFormHost,
    R: DeserializeOwned + PartialEq + Send + Sync + 'static,
    E: EventEmitter<Ev> + 'static,
    Ev: PartialEq + 'static,
{
    let mut subscriptions: Vec<_> = stored.map(|q| q.observe(cx)).into_iter().collect();
    subscriptions.push(
        cx.observe_in(&cx.entity(), window, move |host, _, window, cx| {
            load(host, window, cx);
        }),
    );
    subscriptions.push(cx.subscribe(editor, move |host, editor, event, cx| {
        if *event != changed {
            return;
        }
        let text = text_of(editor.read(cx), cx).to_string();
        let draft = host.form_parts().1;
        // Showing the draft raises this too; only an edit of it is decoded again.
        if *draft.draft() != text {
            draft.edit(text);
            typed(host, cx);
            cx.notify();
        }
    }));
    // A cached answer sends no notify, so it is read here.
    cx.defer_in(window, load);
    subscriptions
}

/// Writes the draft over its file with one bridge call. `args` gets the text and the hash it was
/// read from, `landed` gives the new hash.
pub fn write<H, A, R>(
    host: &mut H,
    method: Method<(A,), R>,
    args: impl FnOnce(String, String) -> A + 'static,
    landed: impl FnOnce(R, &mut App) -> String + 'static,
    done: impl FnOnce(&mut H, &mut Context<H>) + 'static,
    cx: &mut Context<H>,
) where
    H: ConfigFormHost,
    A: Serialize + 'static,
    R: DeserializeOwned + 'static,
{
    host.form_parts().1.save_call(
        cx,
        |host: &mut H| host.form_parts().1,
        move |text, base_hash, cx| client::call(method, (args(text, base_hash),), cx),
        landed,
        done,
    );
    cx.notify();
}

/// The draft goes back to `source`; an edit or an answer still out belongs to text that is gone.
pub fn discard<H: ConfigFormHost>(
    host: &mut H,
    source: Option<&Source<String>>,
    cx: &mut Context<H>,
) {
    let (form, draft) = host.form_parts();
    form.supersede();
    draft.reset_to(source);
    decode(host, cx);
    cx.notify();
}

/// The typed draft goes over `source`, which the next write saves again.
pub fn keep<H: ConfigFormHost>(host: &mut H, source: &Source<String>) {
    let (form, draft) = host.form_parts();
    form.supersede();
    draft.overwrite(source);
    draft.clear_error();
}

/// Hands `read` the answer of `call`, a fresh read of the host's file.
pub fn reread<H: 'static, R: DeserializeOwned + 'static>(
    call: Call<R>,
    window: &mut Window,
    cx: &mut Context<H>,
    read: impl FnOnce(&mut H, R, &mut Window, &mut Context<H>) + 'static,
    failed: fn(&mut H, String),
) {
    cx.spawn_in(window, async move |host, cx| {
        let result = call.wait().await;
        host.update_in(cx, |host, window, cx| {
            match result {
                Ok(fresh) => read(host, fresh, window, cx),
                Err(error) => failed(host, error_text(&error)),
            }
            cx.notify();
        })
        .ok();
    })
    .detach();
}

fn applied<H: ConfigFormHost>(host: &mut H, cx: &mut Context<H>) {
    let form = host.form_parts().0;
    if form.queue.take_save() {
        form.keep = None;
        host.form_applied(cx);
    }
}

fn answer<H: 'static>(
    call: Call<FormResult>,
    cx: &mut Context<H>,
    done: impl FnOnce(&mut H, Result<FormResult, CallError>, &mut Context<H>) + 'static,
) {
    cx.spawn(async move |host: WeakEntity<H>, cx: &mut AsyncApp| {
        let result = call.wait().await;
        host.update(cx, |host, cx| done(host, result, cx)).ok();
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use gpui::{AppContext as _, Context, Entity, TestAppContext};
    use kira_backend::Call;
    use kira_backend::fake::Fake;
    use kira_query::client;
    use kira_wire::Json;
    use kira_wire::bridge::{API_CONFIG_SERVICE_FORM, ApiFormArgs};
    use kira_wire::configfs::{Edit, FormResult};
    use serde_json::json;

    use super::{ConfigForm, ConfigFormHost, apply, save};
    use crate::behaviour::draft::GuardedDraft;

    struct Host {
        form: ConfigForm,
        draft: GuardedDraft<String>,
        applied: Rc<Cell<bool>>,
    }

    impl ConfigFormHost for Host {
        fn form_parts(&mut self) -> (&mut ConfigForm, &mut GuardedDraft<String>) {
            (&mut self.form, &mut self.draft)
        }

        fn form_call(&self, text: String, edits: Vec<Edit>, cx: &gpui::App) -> Call<FormResult> {
            let args = ApiFormArgs {
                file: String::new(),
                text,
                edits,
            };
            client::call(API_CONFIG_SERVICE_FORM, (args,), cx)
        }

        fn form_edits(baseline: &Json, model: &Json) -> Vec<Edit> {
            if baseline == model {
                Vec::new()
            } else {
                vec![Edit::default()]
            }
        }

        fn form_applied(&mut self, _: &mut Context<Self>) {
            self.applied.set(true);
        }
    }

    fn answer(fake: &Fake, text: &str, cx: &mut TestAppContext) {
        let call = fake.take_calls().pop().expect("an open form call");
        let result = json!({ "text": text, "value": null, "problem": null });
        assert!(fake.answer(call.id, Ok(result)));
        cx.run_until_parked();
    }

    fn typed_form_edit(cx: &mut TestAppContext) -> (std::sync::Arc<Fake>, Entity<Host>) {
        let fake = Fake::new();
        fake.answer_later();
        cx.update(|cx| crate::testing::install_backend(&fake, cx));
        let host = cx.new(|_| Host {
            form: ConfigForm::default(),
            draft: GuardedDraft::new(String::new()),
            applied: Rc::default(),
        });
        host.update(cx, |host, cx| {
            host.form.model = json!({ "name": "a" });
            apply(host, cx);
        });
        cx.run_until_parked();
        (fake, host)
    }

    #[gpui::test]
    fn an_answer_after_discard_is_dropped(cx: &mut TestAppContext) {
        let (fake, host) = typed_form_edit(cx);
        host.update(cx, |host, _| {
            host.form.supersede();
            host.draft.reset_to(None);
        });
        answer(&fake, "name: a", cx);
        host.read_with(cx, |host, _| {
            assert_eq!(host.draft.draft(), "");
            assert!(!host.draft.dirty());
        });
    }

    #[gpui::test]
    fn text_typed_during_a_call_is_kept_and_the_edits_go_again(cx: &mut TestAppContext) {
        let (fake, host) = typed_form_edit(cx);
        host.update(cx, |host, _| host.draft.edit("typed".into()));
        answer(&fake, "name: a", cx);
        host.read_with(cx, |host, _| assert_eq!(host.draft.draft(), "typed"));
        answer(&fake, "typed, name: a", cx);
        host.read_with(cx, |host, _| {
            assert_eq!(host.draft.draft(), "typed, name: a");
        });
    }

    #[gpui::test]
    fn a_save_outlives_its_view(cx: &mut TestAppContext) {
        let (fake, host) = typed_form_edit(cx);
        let applied = host.update(cx, |host, cx| {
            save(host, cx);
            host.applied.clone()
        });
        let weak = host.downgrade();
        drop(host);
        answer(&fake, "name: a", cx);
        assert!(applied.get());
        cx.run_until_parked();
        assert!(weak.upgrade().is_none());
    }
}
