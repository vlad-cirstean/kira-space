//! What the run file dialog and the repo settings pane share: a stored file as a form and its
//! YAML over one draft.

use gpui::{
    AnyElement, App, Context, Entity, IntoElement, ParentElement as _, Styled as _, Subscription,
    Window, div, px,
};
use kira_core::behaviour::config_draft::{self, ConfigForm, ConfigFormHost};
use kira_core::behaviour::draft::Source;
use kira_core::text::t;
use kira_editor::{Editor, EditorEvent, EditorLanguage, EditorOptions};
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::common;
use kira_query::client::{Call, Keep};
use kira_query::key::Key;
use kira_query::query::Query;
use kira_studio::environments::config_form::covers;
use kira_ui::controls::{ButtonVariant, action_button, error_alert_around, save_error};
use kira_ui::layout::row;
use kira_ui::mark::{mark, text};
use kira_ui::scale::{Space, config_yaml_height};
use kira_ui::timer::Debounce;
use kira_wire::Method;
use kira_wire::configfs::{Problem, ViewProblem};
use serde::Serialize;
use serde::de::DeserializeOwned;

pub(crate) trait ConfigPane: ConfigFormHost {
    fn editor(&self) -> &Entity<Editor>;
    /// The waiting apply and re-read of typed text.
    fn timers(&mut self) -> [&mut Debounce<Self>; 2];
    /// Turns to the YAML view.
    fn show_yaml(&mut self, cx: &mut Context<Self>);
    /// Reads the file afresh, then drops the edits (`keep` false) or writes them over it.
    fn refetch(&mut self, keep: bool, window: &mut Window, cx: &mut Context<Self>);
    fn source(&self, cx: &App) -> Option<Source<String>>;
    /// What failed beside the draft's own save.
    fn own_error(&mut self) -> &mut Option<String>;
    /// The stored file's own problem.
    fn file_problem(&self, cx: &App) -> Option<ViewProblem>;
    /// The problem of the draft that no field shows.
    fn unclaimed_problem(&self) -> Option<&Problem>;
}

/// [`ConfigPane`]'s accessors over `editor`, `apply`, `reread`, `stored` and `error` fields.
macro_rules! pane_parts {
    () => {
        fn own_error(&mut self) -> &mut Option<String> {
            &mut self.error
        }

        fn editor(&self) -> &gpui::Entity<kira_editor::Editor> {
            &self.editor
        }

        fn timers(&mut self) -> [&mut kira_ui::timer::Debounce<Self>; 2] {
            [&mut self.apply, &mut self.reread]
        }

        /// The stored file as a draft source.
        fn source(&self, cx: &gpui::App) -> Option<kira_core::behaviour::draft::Source<String>> {
            self.view(cx)
                .map(|v| kira_core::behaviour::draft::Source::text(&v.text, &v.hash))
        }

        fn file_problem(&self, cx: &gpui::App) -> Option<kira_wire::configfs::ViewProblem> {
            self.view(cx).and_then(|v| v.problem.clone())
        }

        fn unclaimed_problem(&self) -> Option<&kira_wire::configfs::Problem> {
            self.unclaimed()
        }

        fn refetch(&mut self, keep: bool, window: &mut gpui::Window, cx: &mut gpui::Context<Self>) {
            self.read_again(keep, window, cx);
        }
    };
}
pub(crate) use pane_parts;

/// The stored file as last read, for a view holding it in `stored`.
macro_rules! stored_view {
    ($visibility:vis $view:ty) => {
        $visibility fn view<'a>(&'a self, cx: &'a gpui::App) -> Option<&'a $view> {
            self.stored.as_ref().and_then(|q| q.state(cx).data)
        }
    };
}
pub(crate) use stored_view;

/// Takes the stored file in as it changes, and typed text into the draft.
pub(crate) fn follow<H: ConfigPane, R>(
    stored: Option<&Query<R>>,
    editor: &Entity<Editor>,
    load: fn(&mut H, &mut Window, &mut Context<H>),
    window: &mut Window,
    cx: &mut Context<H>,
) -> Vec<Subscription>
where
    R: DeserializeOwned + PartialEq + Send + Sync + 'static,
{
    config_draft::follow_file(
        stored,
        load,
        (editor, EditorEvent::Changed, Editor::text),
        |this: &mut H, cx| {
            let [_, reread] = this.timers();
            reread.call(cx, config_draft::decode::<H>);
        },
        window,
        cx,
    )
}

/// Saves the draft: the YAML view's text as it is, the form's after its last edit lands.
pub(crate) fn save<H: ConfigPane>(
    host: &mut H,
    yaml: bool,
    write: fn(&mut H, &mut Context<H>),
    cx: &mut Context<H>,
) {
    if yaml {
        write(host, cx);
    } else {
        let [apply, _] = host.timers();
        apply.cancel();
        config_draft::save(host, cx);
    }
}

/// The YAML editor of a file and the stored file it follows.
pub(crate) fn sources<H: 'static, A: Serialize + 'static, R>(
    label: Message,
    method: Method<(A,), R>,
    args: A,
    window: &mut Window,
    cx: &mut Context<H>,
) -> (Entity<Editor>, Option<Query<R>>)
where
    R: DeserializeOwned + PartialEq + Send + Sync + 'static,
{
    let options = EditorOptions {
        language: EditorLanguage::Yaml,
        label: t(cx, label, &[]).into(),
        ..EditorOptions::code_text()
    };
    let editor = Editor::new(options, "", window, cx);
    let stored = Key::new(method, &(args,))
        .map_err(|error| kira_core::log::warn("ops", "config file", Some(&error)))
        .ok()
        .map(|key| Query::new(&key, Keep::WhileOpen, cx));
    (editor, stored)
}

pub(crate) fn show_draft<H: ConfigPane>(host: &mut H, window: &mut Window, cx: &mut Context<H>) {
    let text = host.form_parts().1.draft().clone();
    let editor = host.editor().clone();
    if editor.read(cx).text(cx).as_ref() != text {
        editor.update(cx, |editor, cx| editor.set_text(text, window, cx));
    }
}

/// The draft is about to be replaced: neither a waiting edit nor an answer on its way belongs to
/// the new text.
pub(crate) fn drop_form_calls<H: ConfigPane>(host: &mut H) {
    for timer in host.timers() {
        timer.cancel();
    }
    host.form_parts().0.supersede();
}

/// Back to the stored file.
pub(crate) fn discard<H: ConfigPane>(
    host: &mut H,
    source: Option<Source<String>>,
    window: &mut Window,
    cx: &mut Context<H>,
) {
    host.form_parts().1.reset_to(source.as_ref());
    drop_form_calls(host);
    show_draft(host, window, cx);
    config_draft::decode(host, cx);
    cx.notify();
}

/// Hands `read` a fresh read of the pane's file.
pub(crate) fn reread<H: ConfigPane, R: DeserializeOwned + 'static>(
    call: Call<R>,
    window: &mut Window,
    cx: &mut Context<H>,
    read: impl FnOnce(&mut H, R, &mut Window, &mut Context<H>) + 'static,
) {
    config_draft::reread(call, window, cx, read, |host: &mut H, error| {
        *host.own_error() = Some(error);
    });
}

/// Takes a freshly read file: over the edits, or under them for `write` to save again.
pub(crate) fn adopt<H: ConfigPane>(
    host: &mut H,
    source: &Source<String>,
    keep: bool,
    write: fn(&mut H, &mut Context<H>),
    window: &mut Window,
    cx: &mut Context<H>,
) {
    if keep {
        drop_form_calls(host);
        let draft = host.form_parts().1;
        draft.overwrite(source);
        draft.clear_error();
        write(host, cx);
    } else {
        discard(host, Some(source.clone()), window, cx);
    }
}

/// The problem message naming `pointer` or a key under it.
pub(crate) fn error_for(form: &ConfigForm, pointer: &str) -> Option<String> {
    form.problem
        .as_ref()
        .filter(|p| !p.path.is_empty() && covers(&p.path, pointer))
        .map(|p| p.message.clone())
}

/// The problem no field under `claimed` shows.
pub(crate) fn unclaimed<'a, 'p>(
    form: &'a ConfigForm,
    claimed: impl IntoIterator<Item = &'p str>,
) -> Option<&'a Problem> {
    let problem = form.problem.as_ref()?;
    let taken = !problem.path.is_empty()
        && claimed
            .into_iter()
            .any(|pointer| covers(&problem.path, pointer));
    (!taken).then_some(problem)
}

fn yaml_button<H: ConfigPane>(testid: &'static str, cx: &mut Context<H>) -> AnyElement {
    let weak = cx.weak_entity();
    action_button(testid)
        .label(t(cx, common::CONFIG_FORM_SHOW_YAML_LABEL, &[]))
        .variant(ButtonVariant::Link)
        .on_press(move |_, cx| {
            weak.update(cx, |this, cx| this.show_yaml(cx)).ok();
        })
        .into_any_element()
}

/// "Can't be read", for the file's own problem unless the form already shows it.
pub(crate) fn unreadable<H: ConfigPane>(
    host: &H,
    on_form: bool,
    cx: &mut Context<H>,
) -> Option<AnyElement> {
    let found = host.file_problem(cx)?;
    let shown = host
        .unclaimed_problem()
        .is_some_and(|p| p.line == found.line && p.message == found.message);
    if on_form && shown {
        return None;
    }
    let mut body = row(Space::S2).child(text(t(cx, common::CONFIG_FORM_UNREADABLE_STATUS, &[])));
    if on_form {
        body = body.child(yaml_button("config-file-problem-show-yaml", cx));
    }
    Some(error_alert_around("config-file-problem", body).into_any_element())
}

/// The problem shown on top of the form, with the way to the YAML view.
pub(crate) fn form_problem<H: ConfigPane>(
    testid: &'static str,
    button: &'static str,
    problem: &Problem,
    cx: &mut Context<H>,
) -> AnyElement {
    let words = t(
        cx,
        common::CONFIG_FORM_PROBLEM_STATUS,
        &[
            ("line", problem.line.into()),
            ("message", problem.message.clone().into()),
        ],
    );
    let body = row(Space::S2)
        .child(text(words))
        .child(yaml_button(button, cx));
    error_alert_around(testid, body).into_any_element()
}

pub(crate) fn text_editor<H: ConfigPane>(testid: &'static str, host: &H, cx: &App) -> AnyElement {
    let height = host
        .source(cx)
        .map_or_else(|| config_yaml_height(""), |s| config_yaml_height(&s.value));
    mark(
        testid,
        div().w_full().h(px(height)).child(host.editor().clone()),
    )
    .into_any_element()
}

/// The refused save, offering to read the file again or write over it.
pub(crate) fn save_failure<H: ConfigPane>(
    prefix: &'static str,
    error: Option<String>,
    conflict: bool,
    cx: &mut Context<H>,
) -> Option<AnyElement> {
    let mut bar = save_error(prefix, error?);
    if conflict {
        let (reload, overwrite) = (cx.weak_entity(), cx.weak_entity());
        let act = |weak: gpui::WeakEntity<H>, keep: bool| {
            move |window: &mut Window, cx: &mut App| {
                weak.update(cx, |this, cx| this.refetch(keep, window, cx))
                    .ok();
            }
        };
        bar = bar.conflict(
            t(cx, common::ACTION_REFRESH_LABEL, &[]),
            act(reload, false),
            t(cx, common::ACTION_OVERWRITE_LABEL, &[]),
            act(overwrite, true),
        );
    }
    Some(bar.into_any_element())
}
