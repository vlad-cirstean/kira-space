//! Every LLM prompt the app sends, by area. Edits stay drafts until the dialog's Save.

use kira_ui::{ScrollThumbs as _, ThumbsOf as _};
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, ScrollHandle, SharedString, StatefulInteractiveElement as _,
    Styled as _, Subscription, Task, Window, div, px,
};
use gpui_component::input::{InputEvent, TextareaState};
use kira_core::prompts::llm_drafts::LlmPromptDrafts;
use kira_core::text::t;
use kira_editor::{
    Diagnostic, Diagnostics, DiffView, Editor, EditorEvent, EditorLanguage, EditorOptions, Severity,
};
use kira_i18n::Arg;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{self, common, llm_prompts as prompts};
use kira_query::{client, hub};
use kira_ui::controls::{AlertVariant, InlineKind};
use kira_ui::controls::{
    BadgeVariant, ButtonSize, ButtonVariant, action_button, alert, badge, disclosure, inline_state,
    tint,
};
use kira_ui::forms::{ToggleSize, ToggleSpec, ToggleVariant, form_textarea, toggle_button};
use kira_ui::mark::{mark, text};
use kira_ui::panel::{SplitPane, split_panes};
use kira_ui::timer::Debounce;
use kira_ui::tokens::{colours, lengths};
use kira_wire::agentsvc::Info;
use kira_wire::bridge::{
    AGENT_SERVICE_INFO, LLM_PROMPTS_SERVICE_LIST, LLM_PROMPTS_SERVICE_PREVIEW,
    LLM_PROMPTS_SERVICE_SAVE,
};
use kira_wire::channels::LLM_PROMPTS_CHANGED;
use kira_wire::llmprompts::{
    Applies, Kind, PreviewArgs, Problem, PromptList, PromptPreview, PromptView, SaveArgs,
};

pub(super) use prompts::NAV_LABEL;

use super::rows::agent_names;

/// Quiet time before a draft renders, so typing does not render per keystroke.
const PREVIEW_DELAY: Duration = Duration::from_millis(250);

const AREAS: [(&str, Message); 3] = [
    ("headless.", prompts::AREA_AGENT_RUNS_LABEL),
    ("ade.", prompts::AREA_REBASE_REVIEW_LABEL),
    ("dbmcp.", common::MODULE_STUDIO_MCP_LABEL),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Edit,
    Changes,
    Preview,
}

/// One entry's rendering of its saved or drafted text.
#[derive(Default)]
struct Preview {
    /// The draft last asked for; the outer `None` before the first ask.
    asked: Option<Option<String>>,
    answer: Option<Result<PromptPreview, String>>,
    pause: Option<Debounce<LlmPane>>,
    _call: Option<Task<()>>,
}

/// Template errors as marks on the editor's lines.
struct Marks(Vec<Problem>);

impl Diagnostics for Marks {
    fn diagnose(&self, text: &str) -> Vec<Diagnostic> {
        self.0
            .iter()
            .map(|problem| Diagnostic {
                range: line_range(text, problem.line, problem.col),
                message: problem.message.clone(),
                severity: Severity::Error,
            })
            .collect()
    }
}

/// From `col` of the 1-based `line` to its end, both clamped into the text.
fn line_range(text: &str, line: i64, col: i64) -> Range<usize> {
    let wanted = usize::try_from(line.max(1) - 1).unwrap_or(0);
    let mut start = 0;
    let mut found = "";
    let mut at = 0;
    for (index, each) in text.split('\n').enumerate() {
        (start, found) = (at, each);
        if index == wanted {
            break;
        }
        at += each.len() + 1;
    }
    let skip = usize::try_from(col.max(1) - 1).unwrap_or(0);
    let offset = found
        .char_indices()
        .nth(skip)
        .map_or(found.len(), |(offset, _)| offset);
    start + offset..start + found.len()
}

/// The editor of the selected entry.
struct Open {
    id: String,
    editor: Entity<Editor>,
    marked: Vec<Problem>,
    /// The draft the editor last held.
    synced: String,
    _subscription: Subscription,
}

struct Argument {
    state: Entity<TextareaState>,
    /// The draft the field last held.
    synced: String,
    _subscription: Subscription,
}

pub(super) struct LlmPane {
    /// Names the agent in the texts.
    info: super::Followed<Info>,
    list: Option<Result<Rc<PromptList>, String>>,
    pub(super) drafts: LlmPromptDrafts,
    selected: Option<String>,
    /// The detail column's scroll, marked so a field below the fold can be reached.
    detail_scroll: ScrollHandle,
    tab: Tab,
    open: Option<Open>,
    arguments: HashMap<String, Argument>,
    previews: HashMap<String, Preview>,
    diff: Option<(String, String, Entity<DiffView>)>,
    schema_open: bool,
    _subscription: Subscription,
}

impl LlmPane {
    pub(super) fn new(cx: &mut Context<Self>) -> Self {
        let pane = cx.weak_entity();
        let changed = hub::subscribe(LLM_PROMPTS_CHANGED, cx, move |_, cx| {
            pane.update(cx, Self::load).ok();
        });
        let mut this = Self {
            info: super::Followed::new(AGENT_SERVICE_INFO, cx),
            list: None,
            drafts: LlmPromptDrafts::default(),
            selected: None,
            detail_scroll: ScrollHandle::new(),
            tab: Tab::Edit,
            open: None,
            arguments: HashMap::new(),
            previews: HashMap::new(),
            diff: None,
            schema_open: false,
            _subscription: changed,
        };
        this.load(cx);
        this
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let call = client::call(LLM_PROMPTS_SERVICE_LIST, [(); 0], cx);
        cx.spawn(async move |this, cx| {
            let answer = call.wait().await;
            this.update(cx, |this, cx| {
                this.list = Some(answer.map(Rc::new).map_err(|error| error.to_string()));
                // A saved prompt renders anew.
                this.previews.clear();
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Sends every draft as one batch; the server takes all or none.
    pub(super) fn save(
        &self,
        cx: &mut App,
    ) -> Option<Task<Result<(), kira_query::client::CallError>>> {
        let changes = self.drafts.changes();
        if changes.is_empty() {
            return None;
        }
        let call = client::call(LLM_PROMPTS_SERVICE_SAVE, (SaveArgs { changes },), cx);
        Some(cx.spawn(async move |_| call.wait().await.map(|_| ())))
    }

    fn set_text(&mut self, view: &PromptView, value: String, cx: &mut Context<Self>) {
        self.drafts.set_text(view, value);
        cx.notify();
    }

    /// Renders `view`'s current draft when it differs from the last render asked for.
    fn follow(&mut self, view: &PromptView, cx: &mut Context<Self>) {
        let draft = self.drafts.draft_for(&view.id).map(str::to_owned);
        let preview = self.previews.entry(view.id.clone()).or_default();
        if preview.asked.as_ref() == Some(&draft) {
            return;
        }
        let wait = draft.as_ref().map_or(Duration::ZERO, |_| PREVIEW_DELAY);
        preview.asked = Some(draft.clone());
        preview._call = None;
        let id = view.id.clone();
        preview
            .pause
            .get_or_insert_with(|| Debounce::new(PREVIEW_DELAY))
            .call_after(wait, cx, move |this, cx| this.preview(id, draft, cx));
    }

    fn preview(&mut self, id: String, draft: Option<String>, cx: &mut Context<Self>) {
        let args = PreviewArgs {
            id: id.clone(),
            text: draft.clone(),
            ..PreviewArgs::default()
        };
        let call = client::call(LLM_PROMPTS_SERVICE_PREVIEW, (args,), cx);
        let id_kept = id.clone();
        let task = cx.spawn(async move |this, cx| {
            let answer = call.wait().await.map_err(|error| error.to_string());
            this.update(cx, |this, cx| {
                // Only a drafted entry blocks Save: a stored override gone invalid falls back to
                // the default.
                let problems = match (&answer, &draft) {
                    (Ok(preview), Some(_)) => preview.errors.clone(),
                    _ => Vec::new(),
                };
                this.drafts.set_problems(&id, problems);
                if let Some(entry) = this.previews.get_mut(&id) {
                    entry.answer = Some(answer);
                }
                cx.notify();
            })
            .ok();
        });
        if let Some(entry) = self.previews.get_mut(&id_kept) {
            entry._call = Some(task);
        }
    }

    fn problems(&self, id: &str) -> Vec<Problem> {
        match self.previews.get(id).and_then(|p| p.answer.as_ref()) {
            Some(Ok(preview)) => preview.errors.clone(),
            _ => Vec::new(),
        }
    }

    /// The selected entry's editor, holding its draft or saved text and its error marks.
    fn editor(
        &mut self,
        view: &PromptView,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<Editor> {
        let wanted = self.drafts.text_of(view).to_owned();
        if self.open.as_ref().is_none_or(|open| open.id != view.id) {
            let options = EditorOptions {
                language: EditorLanguage::Text,
                label: title(view, cx),
                ..EditorOptions::default()
            };
            let editor = Editor::new(options, wanted.clone(), window, cx);
            let edited = view.clone();
            let subscription = cx.subscribe(&editor, move |this, editor, event, cx| {
                if *event == EditorEvent::Changed {
                    let value = editor.read(cx).text(cx).to_string();
                    if let Some(open) = &mut this.open {
                        open.synced.clone_from(&value);
                    }
                    this.set_text(&edited, value, cx);
                }
            });
            self.open = Some(Open {
                id: view.id.clone(),
                editor,
                marked: Vec::new(),
                synced: wanted.clone(),
                _subscription: subscription,
            });
        }
        let problems = self.problems(&view.id);
        let Some(open) = &mut self.open else {
            unreachable!("the editor was just opened");
        };
        let editor = open.editor.clone();
        // Written back only when the draft moved on its own: a render can run between a keystroke
        // and its change event, with the draft still a character behind.
        let replace = (open.synced != wanted).then(|| open.synced.clone_from(&wanted));
        let marks = (open.marked != problems).then(|| {
            open.marked = problems.clone();
            Rc::new(Marks(problems))
        });
        editor.update(cx, |editor, cx| {
            if replace.is_some() {
                editor.set_text(wanted, window, cx);
            }
            if let Some(marks) = marks {
                editor.set_diagnostics(marks, cx);
            }
        });
        editor
    }

    /// Puts `snippet` in place of the selection.
    fn insert(
        &mut self,
        view: &PromptView,
        snippet: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(editor) = self.open.as_ref().map(|open| open.editor.clone()) else {
            return;
        };
        let (mut value, selection) = {
            let editor = editor.read(cx);
            (editor.text(cx).to_string(), editor.selection(cx))
        };
        let caret = selection.start + snippet.len();
        value.replace_range(selection, snippet);
        editor.update(cx, |editor, cx| {
            editor.set_text(value.clone(), window, cx);
            editor.set_selection(caret..caret, cx);
            editor.focus(window, cx);
        });
        self.set_text(view, value, cx);
    }

    fn argument(
        &mut self,
        view: &PromptView,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<TextareaState> {
        let wanted = self.drafts.text_of(view).to_owned();
        let argument = self.arguments.entry(view.id.clone()).or_insert_with(|| {
            let state = cx.new(|cx| TextareaState::new(window, cx).default_value(wanted.clone()));
            let edited = view.clone();
            let subscription = cx.subscribe(&state, move |this, state, event, cx| {
                if matches!(event, InputEvent::Change) {
                    let value = state.read(cx).value().to_string();
                    if let Some(argument) = this.arguments.get_mut(&edited.id) {
                        argument.synced.clone_from(&value);
                    }
                    this.set_text(&edited, value, cx);
                }
            });
            Argument {
                state,
                synced: wanted.clone(),
                _subscription: subscription,
            }
        });
        let state = argument.state.clone();
        if argument.synced != wanted {
            argument.synced.clone_from(&wanted);
            state.update(cx, |state, cx| state.set_value(wanted, window, cx));
        }
        state
    }

    fn edited(&self, view: &PromptView) -> bool {
        match self.drafts.draft_for(&view.id) {
            Some(draft) => draft != view.default_text,
            None => view.overridden,
        }
    }
}

/// A tool or argument is named by identifier, the rest by a catalog title.
fn title(view: &PromptView, cx: &App) -> SharedString {
    if view.kind == Kind::TOOL || view.kind == Kind::ARGUMENT {
        return view.name.clone().into();
    }
    by_key(&view.title_key, &[], cx)
}

/// A catalog text the server names by key.
fn by_key(key: &str, names: &[(&str, Arg)], cx: &App) -> SharedString {
    catalog::ALL
        .iter()
        .find(|message| message.key() == key)
        .map_or_else(|| key.to_owned(), |message| t(cx, *message, names))
        .into()
}

fn muted(value: impl Into<SharedString>) -> AnyElement {
    div()
        .text_color(colours::FG_MUTED.hsla())
        .child(text(value.into()))
        .into_any_element()
}

fn error_line(testid: &'static str, message: String) -> AnyElement {
    let line = div().text_color(colours::ERROR.hsla()).child(text(message));
    mark(testid, line).into_any_element()
}

/// The preview's text with each resolved variable as a chip, line by line.
fn resolved(preview: &PromptPreview) -> AnyElement {
    let mut lines: Vec<Vec<AnyElement>> = vec![Vec::new()];
    let mut put = |element: Option<AnyElement>, fresh: bool| {
        if fresh {
            lines.push(Vec::new());
        }
        if let (Some(element), Some(line)) = (element, lines.last_mut()) {
            line.push(element);
        }
    };
    for part in &preview.parts {
        if part.var.is_empty() {
            for (index, piece) in part.text.split('\n').enumerate() {
                let piece = (!piece.is_empty())
                    .then(|| div().child(text(piece.to_owned())).into_any_element());
                put(piece, index > 0);
            }
        } else {
            let chip = badge("var-chip")
                .variant(BadgeVariant::Info)
                .icon("symbol-variable")
                .attr("var", part.var.clone())
                .data_font(true)
                .label(part.value.clone());
            put(Some(chip.into_any_element()), false);
        }
    }
    div()
        .flex()
        .flex_col()
        .children(
            lines
                .into_iter()
                .map(|line| div().flex().flex_wrap().min_h(px(18.0)).children(line)),
        )
        .into_any_element()
}

impl LlmPane {
    fn row(
        &self,
        view: &PromptView,
        arguments: &[&PromptView],
        selected: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut badges = div().flex().flex_none().gap(px(lengths::S_1));
        let mut add = |variant, message| {
            let label = t(cx, message, &[]);
            badges = std::mem::replace(&mut badges, div())
                .child(badge("llm-prompt-badge").variant(variant).label(label));
        };
        if self.edited(view) || arguments.iter().any(|a| self.edited(a)) {
            add(BadgeVariant::Info, common::STATE_EDITED_STATUS);
        }
        if view.default_changed {
            add(BadgeVariant::Warn, prompts::BADGE_DEFAULT_CHANGED_LABEL);
        }
        if !view.invalid.is_empty() {
            add(BadgeVariant::Error, prompts::BADGE_INVALID_LABEL);
        }
        let id = view.id.clone();
        let row = div()
            .id(SharedString::from(format!("llm-prompt-{}", view.id)))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(lengths::S_2))
            .px(px(lengths::S_3))
            .py(px(lengths::S_1))
            .rounded(px(lengths::S_1))
            .bg(if selected {
                colours::SELECT.hsla()
            } else {
                tint(colours::SELECT, 0.0)
            })
            .child(div().min_w_0().truncate().child(text(title(view, cx))))
            .child(badges)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.selected = Some(id.clone());
                this.tab = Tab::Edit;
                cx.notify();
            }));
        mark("llm-prompt-row", row)
            .data("id", view.id.clone())
            .selected(selected)
            .into_any_element()
    }

    fn navigation(
        &self,
        entries: &[&PromptView],
        all: &[PromptView],
        selected: &str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut nav = div()
            .id("llm-prompts-nav")
            .size_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(lengths::S_2))
            .pr(px(lengths::S_1));
        for (prefix, label) in AREAS {
            let rows: Vec<&&PromptView> = entries
                .iter()
                .filter(|p| p.id.starts_with(prefix))
                .collect();
            if rows.is_empty() {
                continue;
            }
            let mut section = div().flex().flex_col().child(muted(t(cx, label, &[])));
            for view in rows {
                let arguments = arguments_of(all, &view.id);
                section = section.child(self.row(view, &arguments, view.id == selected, cx));
            }
            nav = nav.child(section);
        }
        nav.thumbs().into_any_element()
    }

    fn tabs(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let mut row = div().flex().gap(px(lengths::S_1));
        for (tab, testid, label) in [
            (Tab::Edit, "llm-prompt-tab-edit", common::ACTION_EDIT_LABEL),
            (
                Tab::Changes,
                "llm-prompt-tab-changes",
                common::CHANGES_LABEL,
            ),
            (
                Tab::Preview,
                "llm-prompt-tab-preview",
                common::TAB_PREVIEW_LABEL,
            ),
        ] {
            let pane = cx.weak_entity();
            let spec = ToggleSpec {
                testid: testid.into(),
                label: t(cx, label, &[]).into(),
                glyph: None,
                pressed: self.tab == tab,
                variant: ToggleVariant::Default,
                size: ToggleSize::Sm,
                on_press: Some(Rc::new(move |_, cx| {
                    pane.update(cx, |this, cx| {
                        this.tab = tab;
                        cx.notify();
                    })
                    .ok();
                })),
            };
            row = row.child(toggle_button(spec, window, cx));
        }
        row.into_any_element()
    }

    fn edit_tab(
        &mut self,
        view: &PromptView,
        arguments: &[&PromptView],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let editor = self.editor(view, window, cx);
        let framed = div()
            .h(px(256.0))
            .border_1()
            .border_color(colours::BORDER.hsla())
            .rounded(px(lengths::S_1))
            .child(editor);
        let mut column = div()
            .flex()
            .flex_col()
            .gap(px(lengths::S_3))
            .child(mark("llm-prompt-editor", framed));
        for problem in self.problems(&view.id) {
            column = column.child(error_line("llm-prompt-error", problem.message));
        }
        if let Some(Err(error)) = self.previews.get(&view.id).and_then(|p| p.answer.as_ref()) {
            column = column.child(error_line("llm-prompt-preview-error", error.clone()));
        }
        if !view.vars.is_empty() {
            let mut list = div().flex().flex_col().gap(px(lengths::S_1)).child(muted(t(
                cx,
                prompts::VARS_HINT,
                &[],
            )));
            for var in &view.vars {
                let mut chars = var.name.chars();
                let key: String = chars
                    .next()
                    .map(|first| first.to_lowercase().chain(chars).collect())
                    .unwrap_or_default();
                let mut row =
                    div()
                        .flex()
                        .items_center()
                        .gap(px(lengths::S_2))
                        .child(self.snippet(
                            "llm-prompt-var",
                            var.name.clone(),
                            format!("{{{{.{}}}}}", var.name),
                            view,
                            cx,
                        ));
                if var.required {
                    let required = t(cx, common::REQUIRED_LABEL, &[]);
                    row = row.child(badge("llm-prompt-var-required").label(required));
                }
                let about = by_key(&format!("llmPrompts.var.{key}.description"), &[], cx);
                list = list.child(row.child(muted(about)));
            }
            column = column.child(list);
        }
        if !view.fragments.is_empty() {
            let chips: Vec<AnyElement> = view
                .fragments
                .iter()
                .map(|id| {
                    let snippet = format!("{{{{template \"{id}\"}}}}");
                    self.snippet("llm-prompt-fragment", id.clone(), snippet, view, cx)
                })
                .collect();
            column = column
                .child(muted(t(cx, prompts::FRAGMENTS_HINT, &[])))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(lengths::S_1))
                        .children(chips),
                );
        }
        if !view.schema.is_empty() {
            let pane = cx.weak_entity();
            let schema = div()
                .font_family("JetBrains Mono")
                .child(text(view.schema.clone()));
            column = column.child(
                disclosure("llm-prompt-schema-toggle")
                    .label(t(cx, prompts::SCHEMA_LABEL, &[]))
                    .open(self.schema_open)
                    .on_toggle(move |open, _, cx| {
                        pane.update(cx, |this, cx| {
                            this.schema_open = open;
                            cx.notify();
                        })
                        .ok();
                    })
                    .child(muted(t(cx, prompts::SCHEMA_HINT, &[])))
                    .child(mark("llm-prompt-schema", schema)),
            );
        }
        if !arguments.is_empty() {
            column = column.child(muted(t(cx, prompts::ARGS_HINT, &[])));
            for argument in arguments {
                column = column.child(self.argument_field(argument, window, cx));
            }
        }
        column.into_any_element()
    }

    /// A button that writes `snippet` into the editor.
    fn snippet(
        &self,
        testid: &'static str,
        label: String,
        snippet: String,
        view: &PromptView,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (pane, view) = (cx.weak_entity(), view.clone());
        action_button(testid)
            .label(label)
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::Status)
            .on_press(move |window, cx| {
                pane.update(cx, |this, cx| this.insert(&view, &snippet, window, cx))
                    .ok();
            })
            .into_any_element()
    }

    fn argument_field(
        &mut self,
        view: &PromptView,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let state = self.argument(view, window, cx);
        // The text area measures with this run; nothing of it is drawn.
        kira_ui::mark::painted(&"0".repeat(4096));
        let problems = self.problems(&view.id);
        let head = div()
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .font_family("JetBrains Mono")
                    .child(text(view.name.clone())),
            )
            .child(self.reset(view, cx));
        let mut field = div()
            .flex()
            .flex_col()
            .gap(px(lengths::S_1))
            .child(head)
            .child(
                form_textarea("llm-prompt-arg-text", &state)
                    .label(view.name.clone())
                    .invalid(!problems.is_empty()),
            );
        for problem in problems {
            field = field.child(error_line("llm-prompt-error", problem.message));
        }
        if let Some(Err(error)) = self.previews.get(&view.id).and_then(|p| p.answer.as_ref()) {
            field = field.child(error_line("llm-prompt-preview-error", error.clone()));
        }
        mark("llm-prompt-arg", field)
            .data("id", view.id.clone())
            .into_any_element()
    }

    /// Drafts the default text.
    fn reset(&self, view: &PromptView, cx: &mut Context<Self>) -> AnyElement {
        let edited = self.drafts.text_of(view) != view.default_text;
        let (pane, view) = (cx.weak_entity(), view.clone());
        action_button("llm-prompt-reset")
            .icon("discard")
            .label(t(cx, common::ACTION_RESET_TO_DEFAULT_LABEL, &[]))
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::Kira)
            .disabled(!edited)
            .on_press(move |_, cx| {
                pane.update(cx, |this, cx| {
                    this.set_text(&view, view.default_text.clone(), cx);
                })
                .ok();
            })
            .into_any_element()
    }

    fn detail(
        &mut self,
        view: &PromptView,
        arguments: &[&PromptView],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.follow(view, cx);
        for argument in arguments {
            self.follow(argument, cx);
        }
        let names = agent_names(self.info.as_ref().and_then(|q| q.state(cx).data), cx);
        let description = if view.purpose_key.is_empty() {
            let key = format!("llmPrompts.kind.{}.description", view.kind.0);
            by_key(&key, &names, cx)
        } else {
            by_key(&view.purpose_key, &names, cx)
        };
        let applies = if view.applies == Applies::NEW_SESSION {
            prompts::APPLIES_NEW_SESSION_HINT
        } else {
            prompts::APPLIES_NEXT_CALL_HINT
        };
        let head = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(lengths::S_2))
            .child(div().min_w_0().truncate().child(text(title(view, cx))))
            .child(self.reset(view, cx));
        let mut column = div()
            .flex()
            .flex_col()
            .gap(px(lengths::S_3))
            .child(head)
            .child(muted(description));
        if !view.used_by_key.is_empty() {
            column = column.child(muted(by_key(&view.used_by_key, &names, cx)));
        }
        column = column.child(muted(t(cx, applies, &names)));
        if !view.invalid.is_empty() {
            let cause = view.invalid.clone();
            let words = t(cx, prompts::INVALID_BODY, &[("cause", cause.into())]);
            column = column.child(mark(
                "llm-prompt-invalid",
                alert(AlertVariant::Warn).child(text(words)),
            ));
        }
        if view.default_changed {
            let words = t(cx, prompts::DEFAULT_CHANGED_BODY, &[]);
            column = column.child(mark(
                "llm-prompt-default-changed",
                alert(AlertVariant::Info).child(text(words)),
            ));
        }
        column = column.child(self.tabs(window, cx));
        column = column.child(match self.tab {
            Tab::Edit => self.edit_tab(view, arguments, window, cx),
            Tab::Changes => self.changes_tab(view, cx),
            Tab::Preview => self.preview_tab(view),
        });
        let marked = mark("llm-prompt-detail", column).data("id", view.id.clone());
        let scroller = div()
            .id("llm-prompt-scroll")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.detail_scroll)
            .pl(px(lengths::S_3))
            .child(marked)
            .thumbs_of(&self.detail_scroll);
        mark("llm-prompt-scroll", scroller)
            .scroll(&self.detail_scroll)
            .into_any_element()
    }

    fn changes_tab(&mut self, view: &PromptView, cx: &mut Context<Self>) -> AnyElement {
        let modified = self.drafts.text_of(view).to_owned();
        let stale = self
            .diff
            .as_ref()
            .is_none_or(|(id, text, _)| *id != view.id || *text != modified);
        if stale {
            let original = view.default_text.clone();
            let shown = modified.clone();
            let diff = cx.new(|cx| DiffView::new(original, shown, EditorLanguage::Text, cx));
            self.diff = Some((view.id.clone(), modified, diff));
        }
        let mut frame = div().h(px(320.0));
        if let Some((_, _, diff)) = &self.diff {
            frame = frame.child(diff.clone());
        }
        mark("llm-prompt-diff", frame).into_any_element()
    }

    fn preview_tab(&self, view: &PromptView) -> AnyElement {
        let mut body = div().font_family("JetBrains Mono");
        match self.previews.get(&view.id).and_then(|p| p.answer.as_ref()) {
            Some(Ok(preview)) => {
                body = match preview.errors.first() {
                    Some(problem) => body.child(error_line(
                        "llm-prompt-preview-problem",
                        problem.message.clone(),
                    )),
                    None => body.child(resolved(preview)),
                };
            }
            Some(Err(error)) => {
                body = body.child(error_line("llm-prompt-preview-error", error.clone()));
            }
            None => {}
        }
        mark("llm-prompt-preview", body).into_any_element()
    }
}

fn arguments_of<'a>(all: &'a [PromptView], parent: &str) -> Vec<&'a PromptView> {
    all.iter()
        .filter(|p| p.kind == Kind::ARGUMENT && p.parent == parent)
        .collect()
}

impl Render for LlmPane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let list = match &self.list {
            None => return inline_state(InlineKind::Loading).into_any_element(),
            Some(Err(error)) => {
                return error_line("llm-prompts-error", error.clone());
            }
            Some(Ok(list)) => list.clone(),
        };
        let entries: Vec<&PromptView> = list
            .prompts
            .iter()
            .filter(|p| p.kind != Kind::ARGUMENT)
            .collect();
        let selected = entries
            .iter()
            .find(|p| Some(&p.id) == self.selected.as_ref())
            .or_else(|| entries.first())
            .copied();
        let Some(selected) = selected else {
            return inline_state(InlineKind::Empty)
                .child(text(t(cx, prompts::LIST_EMPTY, &[])))
                .into_any_element();
        };
        let arguments = arguments_of(&list.prompts, &selected.id);
        let nav = self.navigation(&entries, &list.prompts, &selected.id, cx);
        let detail = self.detail(selected, &arguments, window, cx);
        let panes = vec![
            SplitPane::new(nav)
                .size(260.0)
                .range(180.0, 480.0)
                .fixed()
                .divider_label(t(cx, prompts::RESIZE_LABEL, &[])),
            SplitPane::new(detail),
        ];
        let mut column = div().size_full().flex().flex_col().p(px(lengths::S_3));
        if !list.store_error.is_empty() {
            column = column.child(mark(
                "llm-prompts-store-error",
                alert(AlertVariant::Error).child(text(list.store_error.clone())),
            ));
        }
        let split = div().flex_1().min_h_0().child(split_panes(
            "llm-prompts-split",
            gpui::Axis::Horizontal,
            panes,
        ));
        column
            .child(mark("llm-prompts-pane", split))
            .into_any_element()
    }
}
