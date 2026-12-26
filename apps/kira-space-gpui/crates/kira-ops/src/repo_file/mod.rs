//! One repo's settings file as a form and as YAML over one draft. A save sends the source hash, so
//! a file changed elsewhere is refused.

mod form;
mod refs;

use kira_ui::controls::error_alert;
use kira_ui::controls::hint;
use kira_ui::layout::column;
use kira_ui::scale::FORM_MAX_W;
use kira_ui::scale::Space;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, AppContext as _, ClipboardItem, Context, Entity, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, Styled as _, Subscription, Window, div, px,
};
use kira_core::ade_pages::{RepoFileRef, RepoFileView};
use kira_core::behaviour::action::AsyncAction;
use kira_core::behaviour::config_draft::{self, ConfigForm, ConfigFormHost};
use kira_core::behaviour::draft::{GuardedDraft, Source};
use kira_core::commands::{Commands, Registration};
use kira_core::shortcuts::{Scope, ShortcutId, chord};
use kira_core::text::t;
use kira_editor::Editor;
use kira_i18n::messages::catalog::{common, space};
use kira_query::client::{self, Call};
use kira_query::key::Prefix;
use kira_query::query::Query;
use kira_studio::environments::config_form::{Leaf, diff, exclusive, optional};
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button};
use kira_ui::forms::save_bar;
use kira_ui::mark::mark;
use kira_ui::panel::{TabSpec, tabs};
use kira_ui::timer::Debounce;
use kira_wire::Json;
use kira_wire::bridge as b;
use kira_wire::configfs::{Edit, FormResult, Problem};
use kira_wire::repocfg::{FileArgs, FileView, FormArgs, SaveArgs};

use crate::automations::observe_scripts;
use kira_editor::config_pane::{self, ConfigPane};
use kira_ui::forms::Boxes;

const APPLY_DELAY: Duration = Duration::from_millis(150);

/// Every leaf the form writes; the rest of the file (graph, stash, review) is never sent.
const LEAVES: &[Leaf] = &[
    optional(&["nickname"]),
    exclusive(
        &["worktree", "prepare_script"],
        &[&["worktree", "prepare_run"]],
    ),
    exclusive(
        &["worktree", "prepare_run"],
        &[&["worktree", "prepare_script"]],
    ),
    optional(&["worktree", "prepare_timeout"]),
    optional(&["worktree", "base_path"]),
    optional(&["integration_branches"]),
    optional(&["environments"]),
    optional(&["services"]),
];

/// Pointers the form claims; a problem outside them shows on top.
const POINTERS: [&str; 5] = [
    "/nickname",
    "/worktree",
    "/integration_branches",
    "/environments",
    "/services",
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Form,
    Yaml,
}

/// The editor the Repositories page shows under a repo.
pub(crate) fn build(file: RepoFileRef, window: &mut Window, cx: &mut App) -> RepoFileView {
    let view = cx.new(|cx| RepoFile::new(file, window, cx));
    let (held, asked) = (view.clone(), view.clone());
    RepoFileView {
        view: view.into(),
        dirty: Rc::new(move |cx| held.read(cx).draft.dirty()),
        failed: Rc::new(move |cx| asked.read(cx).draft.save_error().is_some()),
    }
}

pub(crate) struct RepoFile {
    path: String,
    file: String,
    stored: Option<Query<FileView>>,
    draft: GuardedDraft<String>,
    editor: Entity<Editor>,
    form: ConfigForm,
    apply: Debounce<Self>,
    reread: Debounce<Self>,
    tab: Tab,
    error: Option<String>,
    copy: AsyncAction,
    boxes: Boxes<Self>,
    /// The integration branches as typed: "a, " keeps its separator while the list holds "a".
    targets: String,
    modes: HashMap<String, form::Mode>,
    /// The scripts a reference may name, read at each draw of the form.
    choices: Rc<refs::Choices>,
    pickers: HashMap<String, refs::Picker>,
    params: HashMap<String, refs::Params>,
    /// A service row with no script yet: the file never holds `script: ""`.
    blank_service: bool,
    /// The save chord and the submit one, which the web's pane answers alike.
    save_keys: Option<[Registration; 2]>,
    _subscriptions: Vec<Subscription>,
}

impl RepoFile {
    fn new(file: RepoFileRef, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let args = FileArgs {
            path: file.path.clone(),
            file: file.file.clone(),
        };
        let (editor, stored) = config_pane::sources(
            space::REPO_SETTINGS_FILE_FIELD_ARIA,
            b::REPO_CONFIG_SERVICE_FILE,
            args,
            window,
            cx,
        );
        let mut subscriptions: Vec<_> = observe_scripts(cx).into_iter().collect();
        let follow = config_pane::follow(stored.as_ref(), &editor, Self::load, window, cx);
        subscriptions.extend(follow);
        Self {
            path: file.path,
            file: file.file,
            stored,
            draft: GuardedDraft::new(String::new()),
            editor,
            form: ConfigForm::default(),
            apply: Debounce::new(APPLY_DELAY),
            reread: Debounce::new(APPLY_DELAY),
            tab: Tab::Form,
            error: None,
            copy: AsyncAction::default(),
            boxes: Boxes::default(),
            targets: String::new(),
            modes: HashMap::new(),
            choices: Rc::default(),
            pickers: HashMap::new(),
            params: HashMap::new(),
            blank_service: false,
            save_keys: None,
            _subscriptions: subscriptions,
        }
    }

    kira_editor::stored_view!(FileView);

    /// Takes a read file in while the draft is untouched.
    fn load(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(view), Some(source)) = (self.view(cx), self.source(cx)) else {
            return;
        };
        let template = !view.exists;
        self.draft.follow(Some(&source));
        // The template of a repo with no file is unsaved by nature: Save creates it.
        if template && !self.draft.dirty() {
            self.draft.edit(source.value);
        }
        config_pane::show_draft(self, window, cx);
        let fresh = template || !self.draft.dirty();
        if fresh && self.form.decoded() != Some(self.draft.draft().as_str()) {
            config_draft::decode(self, cx);
        }
    }

    /// The model changed by the form; the text follows once the typing pauses.
    fn changed(&mut self, cx: &mut Context<Self>) {
        self.apply.call(cx, config_draft::apply::<Self>);
        cx.notify();
    }

    /// Text that does not decode leaves the form nothing safe to write.
    fn disabled(&self) -> bool {
        self.form.undecodable
    }

    fn can_save(&self) -> bool {
        let blocked = self.tab == Tab::Form && self.form.problem.is_some();
        self.draft.dirty() && !self.draft.saving() && !blocked
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        if !self.can_save() {
            return;
        }
        config_pane::save(self, self.tab == Tab::Yaml, Self::write, cx);
    }

    fn write(&mut self, cx: &mut Context<Self>) {
        let path = self
            .view(cx)
            .map_or_else(|| self.path.clone(), |v| v.path.clone());
        let file = self.view(cx).map_or_else(String::new, |v| v.file.clone());
        config_draft::write(
            self,
            b::REPO_CONFIG_SERVICE_SAVE_FILE,
            move |text, base_hash| SaveArgs {
                path,
                file,
                text,
                base_hash,
            },
            |saved, cx| {
                client::invalidate(&Prefix::method(b::REPO_CONFIG_SERVICE_FILE), cx);
                client::invalidate(&Prefix::method(b::REPO_CONFIG_SERVICE_LIST), cx);
                saved.hash
            },
            |_, _| {},
            cx,
        );
    }

    fn discard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let source = self.source(cx);
        self.blank_service = false;
        config_pane::discard(self, source, window, cx);
    }

    fn read_again(&mut self, keep: bool, window: &mut Window, cx: &mut Context<Self>) {
        let args = FileArgs {
            path: self.path.clone(),
            file: self.file.clone(),
        };
        let call = client::call(b::REPO_CONFIG_SERVICE_FILE, (args,), cx);
        config_pane::reread(
            call,
            window,
            cx,
            move |this: &mut Self, fresh, window, cx| {
                let source = Source::text(&fresh.text, &fresh.hash);
                config_pane::adopt(this, &source, keep, Self::write, window, cx);
            },
        );
    }

    fn show_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        self.tab = tab;
        if tab == Tab::Form {
            if self.form.decoded() != Some(self.draft.draft().as_str()) {
                self.reread.cancel();
                config_draft::decode(self, cx);
            }
        } else {
            self.apply.cancel();
            config_draft::apply(self, cx);
        }
        cx.notify();
    }

    fn copy_shared(&mut self, cx: &mut Context<Self>) {
        let args = b::ConfigSyncRepoArgs {
            path: self.path.clone(),
        };
        let call = client::call(b::CONFIG_SYNC_SERVICE_REPO_SHARED_TEXT, (args,), cx);
        self.copy.run(
            cx,
            |this: &mut Self| &mut this.copy,
            move |_| call.wait(),
            |shared, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(shared)),
        );
        cx.notify();
    }

    fn error_for(&self, pointer: &str) -> Option<String> {
        config_pane::error_for(&self.form, pointer)
    }

    fn unclaimed(&self) -> Option<&Problem> {
        config_pane::unclaimed(&self.form, POINTERS)
    }

    fn note_line(testid: &'static str, words: String) -> AnyElement {
        mark(testid, hint(words)).into_any_element()
    }

    fn form_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out: Vec<AnyElement> = config_pane::unreadable(self, true, cx)
            .into_iter()
            .collect();
        if let Some(problem) = self.unclaimed().cloned() {
            out.push(config_pane::form_problem(
                "repo-form-problem",
                "repo-form-problem-show-yaml",
                &problem,
                cx,
            ));
        }
        if self.form.loaded && self.form.model.is_object() {
            out.push(self.fields(window, cx));
        }
        out
    }

    fn footer(&self, creating: bool, cx: &mut Context<Self>) -> AnyElement {
        let (save, discard) = (cx.entity(), cx.entity());
        let weak = cx.weak_entity();
        let save_label = if creating {
            space::REPO_SETTINGS_FILE_CREATE_LABEL
        } else {
            common::ACTION_SAVE_LABEL
        };
        save_bar(
            "repo-file",
            t(cx, common::ACTION_DISCARD_LABEL, &[]),
            t(cx, save_label, &[]),
        )
        .dirty(self.draft.dirty())
        .saving(self.draft.saving())
        .can_save(self.can_save())
        .shortcut(chord(ShortcutId::FormSave, cx))
        .on_save(move |_, cx| save.update(cx, |this, cx| this.save(cx)))
        .on_discard(move |window, cx| discard.update(cx, |this, cx| this.discard(window, cx)))
        .child(
            action_button("repo-file-copy-shared")
                .label(t(cx, space::REPO_SETTINGS_FILE_COPY_SHARED_LABEL, &[]))
                .variant(ButtonVariant::Dialog)
                .size(ButtonSize::KiraLg)
                .pending(self.copy.pending())
                .on_press(move |_, cx| {
                    weak.update(cx, |this, cx| this.copy_shared(cx)).ok();
                }),
        )
        .into_any_element()
    }
}

impl ConfigPane for RepoFile {
    kira_editor::pane_parts!();

    fn show_yaml(&mut self, cx: &mut Context<Self>) {
        self.show_tab(Tab::Yaml, cx);
    }
}

impl ConfigFormHost for RepoFile {
    kira_core::form_parts!();

    fn form_edits(baseline: &Json, model: &Json) -> Vec<Edit> {
        diff(LEAVES, baseline, model)
    }

    fn form_call(&self, text: String, edits: Vec<Edit>, cx: &App) -> Call<FormResult> {
        let file = self
            .view(cx)
            .map_or_else(|| self.file.clone(), |v| v.file.clone());
        let args = FormArgs { file, text, edits };
        client::call(b::REPO_CONFIG_SERVICE_FORM, (args,), cx)
    }

    fn form_applied(&mut self, cx: &mut Context<Self>) {
        self.write(cx);
    }
}

impl Render for RepoFile {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let submit = cx.weak_entity();
        self.save_keys = Some([
            Commands::on_save(window, cx, Self::save),
            Commands::register(
                window,
                ShortcutId::FormSubmit,
                move |_, cx| {
                    submit.update(cx, Self::save).ok();
                },
                cx,
            ),
        ]);
        let Some(view) = self.view(cx) else {
            return div().into_any_element();
        };
        let (exists, editable, last_good) = (view.exists, view.editable, view.last_good);
        let mut out: Vec<AnyElement> = Vec::new();
        if exists && (!editable || self.tab == Tab::Yaml) {
            out.extend(config_pane::unreadable(self, false, cx));
        }
        if !exists {
            let words = t(cx, space::REPO_SETTINGS_FILE_NONE_HINT, &[]);
            out.push(Self::note_line("repo-file-none", words));
        }
        if last_good {
            let words = t(cx, space::REPO_SETTINGS_FILE_LAST_GOOD_HINT, &[]);
            out.push(Self::note_line("repo-file-last-good", words));
        }
        if !editable {
            let words = t(cx, common::CONTENT_READ_ONLY_HINT, &[]);
            out.push(Self::note_line("repo-file-read-only", words));
        } else {
            let specs = vec![
                TabSpec::new("form", t(cx, common::FORM_LABEL, &[])).testid("repo-file-tab-form"),
                TabSpec::new("yaml", t(cx, common::YAML_LABEL, &[])).testid("repo-file-tab-yaml"),
            ];
            let weak = cx.weak_entity();
            let selected = if self.tab == Tab::Form {
                "form"
            } else {
                "yaml"
            };
            out.push(
                tabs("repo-file-tabs", specs, selected)
                    .on_select(move |id, _, cx| {
                        let tab = if id == "yaml" { Tab::Yaml } else { Tab::Form };
                        weak.update(cx, |this, cx| this.show_tab(tab, cx)).ok();
                    })
                    .into_any_element(),
            );
            if self.tab == Tab::Form {
                out.extend(self.form_tab(window, cx));
            } else {
                out.push(config_pane::text_editor("repo-file-text", self, cx));
            }
            out.push(self.footer(!exists, cx));
        }
        let copy = error_alert("repo-file-copy-shared-error", self.copy.error());
        out.extend(copy.into_iter().map(gpui::IntoElement::into_any_element));
        out.extend(config_pane::failure(self, "repo-file", cx));
        mark(
            "repo-file",
            column(Space::S5)
                .max_w(px(FORM_MAX_W))
                .key_context(Scope::Form.key_context().unwrap_or_default())
                .children(out),
        )
        .into_any_element()
    }
}
