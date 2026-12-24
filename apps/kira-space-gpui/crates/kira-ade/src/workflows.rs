//! The Workflows page: the playbooks of the workflows folder, one markdown editor at a time.

use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, Window, div, px,
};
use gpui_component::input::{InputEvent, InputState};
use kira_core::announce::announce;
use kira_core::behaviour::action::AsyncAction;
use kira_core::behaviour::draft::{GuardedDraft, Source};
use kira_core::commands::{Commands, Registration};
use kira_core::shortcuts::{Scope as KeyScope, ShortcutId};
use kira_core::text::t;
use kira_editor::{
    Diagnostic, Diagnostics, Editor, EditorEvent, EditorLanguage, EditorOptions, Severity,
};
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, space};
use kira_query::client::{self, Keep};
use kira_query::key::{Key, Prefix};
use kira_query::query::Query;
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button, save_error};
use kira_ui::forms::{form_input, save_bar};
use kira_ui::overlay::tooltip;
use kira_ui::panel::panel;
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::tokens::{colours, lengths};
use kira_ui::{icon, mark, text};
use kira_wire::adewire::{
    FileNameArgs, ImportPlaybookArgs, NewPlaybookArgs, PlaybookEntry, PlaybookText,
    SavePlaybookArgs, WorkflowError, WorkflowsResult,
};
use kira_wire::bridge;

use crate::confirm::ask_discard;

fn reload_list(cx: &App) {
    client::invalidate(&Prefix::method(bridge::ADE_TASK_SERVICE_WORKFLOWS), cx);
}

/// The message the entry's parse error reads as, with its line when it has one.
fn problem_text(error: &WorkflowError, cx: &App) -> String {
    let body = error
        .message
        .trim_start_matches('✕')
        .trim_start()
        .to_owned();
    if error.line > 0 {
        let line = Arg::Text(error.line.to_string());
        let args = [("line", line), ("text", Arg::Text(body))];
        t(cx, space::ADE_WORKFLOWS_YAML_LINE_ERROR_ERROR, &args)
    } else {
        let args = [("text", Arg::Text(body))];
        t(cx, space::ADE_WORKFLOWS_YAML_FILE_ERROR_ERROR, &args)
    }
}

/// Underlines the whole line the backend named.
struct LineProblem {
    line: usize,
    message: String,
}

impl Diagnostics for LineProblem {
    fn diagnose(&self, text: &str) -> Vec<Diagnostic> {
        let mut start = 0;
        for (at, line) in text.split_inclusive('\n').enumerate() {
            if at + 1 == self.line {
                return vec![Diagnostic {
                    range: start..start + line.trim_end_matches('\n').len(),
                    message: self.message.clone(),
                    severity: Severity::Error,
                }];
            }
            start += line.len();
        }
        Vec::new()
    }
}

struct PlaybookPane {
    file_name: String,
    query: Option<(Query<PlaybookText>, Subscription)>,
    draft: GuardedDraft<String>,
    editor: Entity<Editor>,
    /// The text the editor holds, so that only a draft that moved is written into it.
    in_editor: String,
    error: Option<WorkflowError>,
    save_key: Option<Registration>,
    _edited: Subscription,
}

impl PlaybookPane {
    fn new(file_name: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let args = FileNameArgs {
            file_name: file_name.clone(),
        };
        let query = Key::new(bridge::ADE_TASK_SERVICE_PLAYBOOK_TEXT, &(args,))
            .map(|key| {
                let query = Query::new(&key, Keep::Idle, cx);
                let observed = query.observe(cx);
                (query, observed)
            })
            .map_err(|error| kira_core::log::warn("ade", "playbook read", Some(&error)))
            .ok();
        let options = EditorOptions {
            language: EditorLanguage::Markdown,
            label: t(cx, space::ADE_WORKFLOWS_PLAYBOOKS_FIELD_ARIA, &[]).into(),
            ..EditorOptions::default()
        };
        let editor = Editor::new(options, String::new(), window, cx);
        let _edited = cx.subscribe(
            &editor,
            |this: &mut Self, editor, event: &EditorEvent, cx| {
                if *event == EditorEvent::Changed {
                    let text = editor.read(cx).text(cx).to_string();
                    if text != this.in_editor {
                        this.in_editor.clone_from(&text);
                        this.draft.edit(text);
                        cx.notify();
                    }
                }
            },
        );
        Self {
            file_name,
            query,
            draft: GuardedDraft::new(String::new()),
            editor,
            in_editor: String::new(),
            error: None,
            save_key: None,
            _edited,
        }
    }

    fn source(&self, cx: &App) -> Option<Source<String>> {
        let (query, _) = self.query.as_ref()?;
        query.state(cx).data.map(|d| Source {
            value: d.text.clone(),
            hash: d.hash.clone(),
        })
    }

    fn set_entry_error(&mut self, error: Option<WorkflowError>, cx: &mut Context<Self>) {
        if self.error == error {
            return;
        }
        let problem = error.as_ref().filter(|e| e.line > 0).map(|e| LineProblem {
            line: usize::try_from(e.line).unwrap_or(0),
            message: problem_text(e, cx),
        });
        self.error = error;
        let source = Rc::new(problem.unwrap_or(LineProblem {
            line: 0,
            message: String::new(),
        }));
        self.editor
            .update(cx, |editor, cx| editor.set_diagnostics(source, cx));
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        let file_name = self.file_name.clone();
        self.draft.save_call(
            cx,
            |this: &mut Self| &mut this.draft,
            move |text, base_hash, cx| {
                let args = SavePlaybookArgs {
                    file_name,
                    text,
                    base_hash,
                };
                client::call(bridge::ADE_TASK_SERVICE_SAVE_PLAYBOOK, (args,), cx)
            },
            |entry: PlaybookEntry, cx| {
                reload_list(cx);
                entry.hash
            },
            |_, cx| {
                client::invalidate(&Prefix::method(bridge::ADE_TASK_SERVICE_PLAYBOOK_TEXT), cx);
                cx.notify();
            },
        );
        cx.notify();
    }

    /// Reads the file again: `keep` writes the typed draft over it, else the fresh text
    /// replaces it.
    fn reload(&mut self, keep: bool, cx: &mut Context<Self>) {
        let args = FileNameArgs {
            file_name: self.file_name.clone(),
        };
        let call = client::call(bridge::ADE_TASK_SERVICE_PLAYBOOK_TEXT, (args.clone(),), cx);
        cx.spawn(async move |this, cx| {
            let result = call.wait().await;
            this.update(cx, |this, cx| {
                match result {
                    Ok(fresh) => {
                        let source = Source {
                            value: fresh.text.clone(),
                            hash: fresh.hash.clone(),
                        };
                        client::set_answer(
                            bridge::ADE_TASK_SERVICE_PLAYBOOK_TEXT,
                            (args,),
                            fresh,
                            cx,
                        );
                        if keep {
                            this.draft.clear_error();
                            this.draft.overwrite(&source);
                            this.save(cx);
                        } else {
                            this.draft.reset_to(Some(&source));
                        }
                    }
                    Err(error) => kira_core::log::warn("ade", "playbook reload", Some(&error)),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn discard(&mut self, cx: &mut Context<Self>) {
        let source = self.source(cx);
        self.draft.reset_to(source.as_ref());
        cx.notify();
    }

    fn copy_button(&self, source: Option<Source<String>>, cx: &App) -> AnyElement {
        let label = t(cx, common::ACTION_COPY_LABEL, &[]);
        action_button("ade-wf-copy")
            .label(label)
            .icon("copy")
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::Kira)
            .disabled(source.is_none())
            .on_press(move |_, cx| {
                if let Some(source) = &source {
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(source.value.clone()));
                    announce(t(cx, common::COPY_COPIED_ANNOUNCE, &[]), cx);
                }
            })
            .into_any_element()
    }
}

impl Render for PlaybookPane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let source = self.source(cx);
        if source.is_some() {
            self.draft.follow(source.as_ref());
            if *self.draft.draft() != self.in_editor {
                self.in_editor.clone_from(self.draft.draft());
                let draft = self.in_editor.clone();
                self.editor
                    .update(cx, |editor, cx| editor.set_text(draft, window, cx));
            }
        }
        let save = cx.entity().downgrade();
        self.save_key = Some(Commands::register(
            window,
            ShortcutId::FormSave,
            move |_, cx| {
                save.update(cx, |this, cx| this.save(cx)).ok();
            },
            cx,
        ));
        let this = cx.entity();
        let other = this.clone();
        let bar = save_bar(
            "ade-wf",
            t(cx, common::ACTION_DISCARD_LABEL, &[]),
            t(cx, common::ACTION_SAVE_LABEL, &[]),
        )
        .dirty(self.draft.dirty())
        .saving(self.draft.saving())
        .on_save(move |_, cx| this.update(cx, |this, cx| this.save(cx)))
        .on_discard(move |_, cx| other.update(cx, |this, cx| this.discard(cx)))
        .child(text(t(cx, space::ADE_WORKFLOWS_SAVE_BAR_APPLIES_HINT, &[])));
        let editor = mark("ade-wf-md", div().h(px(288.)).child(self.editor.clone()));
        let problem = self.error.as_ref().map(|e| {
            let body = div()
                .font_family("JetBrains Mono")
                .text_color(colours::ERROR.hsla())
                .child(text(problem_text(e, cx)));
            mark("ade-wf-md-msg", body)
        });
        let failed = self.draft.save_error().map(|error| {
            let mut alert = save_error("ade-wf", error.to_owned());
            if self.draft.conflict() {
                let this = cx.entity();
                let other = this.clone();
                alert = alert.conflict(
                    t(cx, common::ACTION_REFRESH_LABEL, &[]),
                    move |_, cx| this.update(cx, |this, cx| this.reload(false, cx)),
                    t(cx, common::ACTION_OVERWRITE_LABEL, &[]),
                    move |_, cx| other.update(cx, |this, cx| this.reload(true, cx)),
                );
            }
            alert
        });
        let pane = div()
            .flex()
            .flex_col()
            .gap_2()
            .child(bar)
            .child(editor)
            .children(problem)
            .children(failed);
        let column = div()
            .flex()
            .flex_col()
            .gap_3()
            .max_w(px(896.))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .child(self.copy_button(source, cx)),
            )
            .child(mark("ade-wf-md-pane", pane));
        let context = [KeyScope::View, KeyScope::Form]
            .iter()
            .filter_map(|scope| scope.key_context())
            .collect::<Vec<_>>()
            .join(" ");
        div()
            .key_context(context.as_str())
            .child(mark("ade-wf-editor", column))
    }
}

pub(crate) struct WorkflowsPage {
    list: Option<(Query<WorkflowsResult>, Subscription)>,
    /// The picked file; empty takes the first.
    selected: String,
    import_open: bool,
    import: Entity<InputState>,
    action: AsyncAction,
    pane: Option<Entity<PlaybookPane>>,
    _import_keys: Subscription,
}

impl WorkflowsPage {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let list = Key::new(bridge::ADE_TASK_SERVICE_WORKFLOWS, &[])
            .map(|key| {
                let query = Query::new(&key, Keep::Idle, cx);
                let observed = query.observe(cx);
                (query, observed)
            })
            .map_err(|error| kira_core::log::warn("ade", "workflows read", Some(&error)))
            .ok();
        let example = t(cx, space::ADE_WORKFLOWS_PAGE_IMPORT_PATH_EXAMPLE, &[]);
        let import = cx.new(|cx| InputState::new(window, cx).placeholder(example));
        let _import_keys = cx.subscribe_in(&import, window, |this, _, event, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.run_import(window, cx);
            }
        });
        Self {
            list,
            selected: String::new(),
            import_open: false,
            import,
            action: AsyncAction::default(),
            pane: None,
            _import_keys,
        }
    }

    fn entries(&self, cx: &App) -> Vec<PlaybookEntry> {
        self.list
            .as_ref()
            .and_then(|(q, _)| q.state(cx).data)
            .map(|r| r.playbooks.clone())
            .unwrap_or_default()
    }

    fn current(&self, entries: &[PlaybookEntry]) -> Option<PlaybookEntry> {
        entries
            .iter()
            .find(|e| e.file_name == self.selected)
            .or_else(|| entries.first())
            .cloned()
    }

    /// Runs `then` now, or once the user discards the unsaved text.
    pub(crate) fn leave(
        &mut self,
        then: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let dirty = self.pane.as_ref().is_some_and(|p| p.read(cx).draft.dirty());
        if !dirty {
            then(self, cx);
            return;
        }
        let page = cx.weak_entity();
        ask_discard(
            window.window_handle().window_id(),
            space::ADE_WORKFLOW_DISCARD_CONFIRM_BODY,
            cx,
            move |cx| {
                page.update(cx, |this, cx| {
                    this.pane = None;
                    then(this, cx);
                    cx.notify();
                })
                .ok();
            },
        );
    }

    fn pick(&mut self, file_name: String, window: &mut Window, cx: &mut Context<Self>) {
        let entries = self.entries(cx);
        if self
            .current(&entries)
            .is_some_and(|e| e.file_name == file_name)
        {
            return;
        }
        self.leave(
            move |this, cx| {
                this.selected = file_name;
                cx.notify();
            },
            window,
            cx,
        );
    }

    fn take(&mut self, entry: PlaybookEntry, cx: &mut Context<Self>) {
        self.selected = entry.file_name;
        reload_list(cx);
        cx.notify();
    }

    fn run_import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let path = self.import.read(cx).value().trim().to_owned();
        if path.is_empty() {
            return;
        }
        self.leave(
            move |this, cx| {
                let args = ImportPlaybookArgs { path };
                let call = client::call(bridge::ADE_TASK_SERVICE_IMPORT_PLAYBOOK, (args,), cx);
                this.action.run(
                    cx,
                    |this: &mut Self| &mut this.action,
                    move |_| call.wait(),
                    |entry, this, cx| {
                        this.import_open = false;
                        this.take(entry, cx);
                    },
                );
            },
            window,
            cx,
        );
    }

    fn create(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.leave(
            |this, cx| {
                let args = NewPlaybookArgs {
                    name: t(cx, space::ADE_WORKFLOWS_PAGE_NEW_LABEL, &[]),
                };
                let call = client::call(bridge::ADE_TASK_SERVICE_NEW_PLAYBOOK, (args,), cx);
                this.action.run(
                    cx,
                    |this: &mut Self| &mut this.action,
                    move |_| call.wait(),
                    |entry, this, cx| this.take(entry, cx),
                );
            },
            window,
            cx,
        );
    }

    fn row(
        &self,
        at: usize,
        entry: &PlaybookEntry,
        chosen: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let name = entry.playbook.as_ref().map_or_else(
            || {
                entry
                    .file_name
                    .rsplit_once('.')
                    .map_or(entry.file_name.as_str(), |(stem, _)| stem)
                    .to_owned()
            },
            |p| p.name.clone(),
        );
        let steps = entry
            .playbook
            .as_ref()
            .map_or_else(String::new, |p| p.phases.join(" › "));
        let failed = entry.error.as_ref().map(|e| {
            div()
                .id(("ade-wf-row-error", at))
                .flex_none()
                .text_color(colours::ERROR.hsla())
                .tooltip(tooltip(e.message.clone(), None))
                .child(mark("ade-wf-row-error", div().child(icon("error"))))
        });
        let head = div()
            .flex()
            .w_full()
            .items_center()
            .gap_1p5()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(mark("ade-wf-row-name", div().truncate().child(text(name)))),
            )
            .children(failed);
        let body = div()
            .flex()
            .flex_col()
            .gap_0p5()
            .w_full()
            .p_2()
            .cursor_pointer()
            .child(head)
            .child(mark(
                "ade-wf-row-steps",
                div()
                    .truncate()
                    .text_scale(TextSize::Sm)
                    .text_color(colours::FG_MUTED.hsla())
                    .child(text(steps)),
            ));
        let body = if chosen {
            body.bg(colours::SELECT.hsla())
        } else {
            body
        };
        let file = entry.file_name.clone();
        div()
            .id(("ade-wf-row", at))
            .on_click(cx.listener(move |this, _, window, cx| this.pick(file.clone(), window, cx)))
            .child(
                mark("ade-wf-row", body)
                    .data("file", entry.file_name.clone())
                    .selected(chosen),
            )
            .into_any_element()
    }

    fn list_pane(&self, current: Option<&str>, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let entries = self.entries(cx);
        let page = cx.weak_entity();
        let other = page.clone();
        let import = action_button("ade-wf-import")
            .label(t(cx, space::ADE_WORKFLOWS_PAGE_IMPORT_LABEL, &[]))
            .icon("cloud-download")
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::Kira)
            .on_press(move |_, cx| {
                page.update(cx, |this, cx| {
                    this.import_open = !this.import_open;
                    cx.notify();
                })
                .ok();
            });
        let new = action_button("ade-wf-new")
            .label(t(cx, space::ADE_WORKFLOWS_PAGE_NEW_LABEL, &[]))
            .icon("add")
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::Kira)
            .on_press(move |window, cx| {
                other.update(cx, |this, cx| this.create(window, cx)).ok();
            });
        let import_row = self.import_open.then(|| {
            let page = cx.weak_entity();
            let go = action_button("ade-wf-import-go")
                .label(t(cx, common::IMPORT_LABEL, &[]))
                .variant(ButtonVariant::Dialog)
                .size(ButtonSize::KiraLg)
                .pending(self.action.pending())
                .on_press(move |window, cx| {
                    page.update(cx, |this, cx| this.run_import(window, cx)).ok();
                });
            let row = div()
                .flex()
                .gap_1p5()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(form_input("ade-wf-import-path", &self.import)),
                )
                .child(go);
            mark("ade-wf-import-row", row)
        });
        let failure = self.action.error().map(ToString::to_string).or_else(|| {
            let (query, _) = self.list.as_ref()?;
            query.state(cx).error.map(ToString::to_string)
        });
        let failure = failure.map(|error| {
            mark(
                "ade-wf-error",
                div().text_color(colours::ERROR.hsla()).child(text(error)),
            )
        });
        let listed = self
            .list
            .as_ref()
            .is_some_and(|(q, _)| q.state(cx).data.is_some());
        let empty = (listed && entries.is_empty()).then(|| {
            mark(
                "ade-wf-empty",
                div().text_color(colours::FG_MUTED.hsla()).child(text(t(
                    cx,
                    space::ADE_WORKFLOWS_PAGE_EMPTY_EMPTY_HINT,
                    &[],
                ))),
            )
        });
        let rows: Vec<AnyElement> = entries
            .iter()
            .enumerate()
            .map(|(at, e)| self.row(at, e, current == Some(e.file_name.as_str()), cx))
            .collect();
        let section = div()
            .px_1()
            .text_scale(TextSize::Sm)
            .text_color(colours::FG_MUTED.hsla())
            .child(text(t(
                cx,
                space::ADE_WORKFLOWS_PLAYBOOKS_SECTION_LABEL,
                &[],
            )));
        let intro = div()
            .px_1()
            .pt_3()
            .text_scale(TextSize::Sm)
            .text_color(colours::FG_SUBTLE.hsla())
            .child(text(t(cx, space::ADE_WORKFLOWS_PAGE_INTRO_BODY, &[])));
        let body = div()
            .id("ade-wf-scroll")
            .size_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_1()
            .p_2()
            .children(import_row)
            .children(failure)
            .children(empty)
            .child(mark("ade-wf-playbooks", section))
            .children(rows)
            .child(intro);
        let pane = panel("ade-wf-nav", t(cx, space::COMMON_WORKFLOWS_LABEL, &[]))
            .action(import)
            .action(new)
            .body(body);
        mark("ade-wf-list", div().w(px(300.)).flex_none().child(pane))
    }
}

impl Render for WorkflowsPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let entries = self.entries(cx);
        let current = self.current(&entries);
        let file = current.as_ref().map(|e| e.file_name.clone());
        if self.pane.as_ref().map(|p| p.read(cx).file_name.clone()) != file {
            self.pane = file
                .clone()
                .map(|file| cx.new(|cx| PlaybookPane::new(file, window, cx)));
        }
        if let (Some(pane), Some(entry)) = (&self.pane, &current) {
            let error = entry.error.clone();
            pane.update(cx, |pane, cx| pane.set_entry_error(error, cx));
        }
        let title: SharedString = current.as_ref().map_or_else(
            || t(cx, space::COMMON_WORKFLOW_LABEL, &[]).into(),
            |e| {
                e.playbook
                    .as_ref()
                    .map_or_else(|| e.file_name.clone(), |p| p.name.clone())
                    .into()
            },
        );
        let detail = div()
            .id("ade-wf-detail")
            .size_full()
            .overflow_y_scroll()
            .p(px(lengths::S_3))
            .children(self.pane.clone());
        let section = div()
            .flex_1()
            .min_w_0()
            .child(panel("ade-wf-section", title).body(detail));
        let list = self.list_pane(file.as_deref(), cx);
        mark(
            "ade-workflows",
            div()
                .flex()
                .size_full()
                .gap(px(2.))
                .child(list)
                .child(section),
        )
    }
}
