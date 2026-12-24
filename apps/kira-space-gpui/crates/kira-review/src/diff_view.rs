//! One file's diff: its read, the states a diff cannot be drawn in, and the header actions.

use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, Window, div,
};
use kira_core::text::t;
use kira_editor::{DiffView, Editor, EditorOptions};
use kira_i18n::messages::catalog::{common, space};
use kira_query::error::error_text;
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button, badge, empty_state};
use kira_ui::mark::mark;
use kira_ui::tokens::{colours, lengths};
use kira_wire::codeworkspace::DiffContent;

use crate::diff_io::DiffIo;
use crate::language::language;

pub type GoToFile = Rc<dyn Fn(&mut App)>;

pub struct DiffSpec {
    pub path: String,
    /// The testid prefix: `<prefix>-editor`, `<prefix>-go-to-file`.
    pub prefix: &'static str,
    /// The right side is a task branch's uncommitted file.
    pub uncommitted: bool,
}

enum State {
    Loading,
    Found(Entity<DiffView>),
    /// Gone on the right, so only the old text shows: a diff against nothing paints a change on
    /// both sides.
    Deleted(Entity<Editor>),
    Binary,
    TooLarge,
    BothMissing,
    Error(SharedString),
}

pub struct DiffPane {
    spec: DiffSpec,
    io: Rc<dyn DiffIo>,
    go_to_file: Option<GoToFile>,
    state: State,
    shown: Option<DiffContent>,
    _activation: Option<Subscription>,
}

impl DiffPane {
    pub fn new(
        spec: DiffSpec,
        io: Rc<dyn DiffIo>,
        go_to_file: Option<GoToFile>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        // An uncommitted file follows the disk.
        let activation = spec.uncommitted.then(|| {
            cx.observe_window_activation(window, |this, window, cx| {
                if window.is_window_active() {
                    this.load(window, cx);
                }
            })
        });
        let mut pane = Self {
            spec,
            io,
            go_to_file,
            state: State::Loading,
            shown: None,
            _activation: activation,
        };
        pane.load(window, cx);
        pane
    }

    fn load(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let read = self.io.read(cx);
        cx.spawn_in(window, async move |this, cx| {
            let answer = read.await;
            this.update_in(cx, |this, window, cx| {
                match answer {
                    Ok(diff) => this.show(diff, window, cx),
                    Err(error) => this.state = State::Error(error_text(&error).into()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn show(&mut self, diff: DiffContent, window: &mut Window, cx: &mut Context<Self>) {
        if self.shown.as_ref() == Some(&diff) {
            return;
        }
        let kinds = (diff.head.kind.as_str(), diff.worktree.kind.as_str());
        self.state = match kinds {
            ("binary", _) | (_, "binary") => State::Binary,
            ("tooLarge", _) | (_, "tooLarge") => State::TooLarge,
            ("missing", "missing") => State::BothMissing,
            ("found", "missing") => {
                let options = EditorOptions {
                    language: language(&self.spec.path),
                    label: self.spec.path.clone().into(),
                    readonly: true,
                    flush: true,
                    soft_wrap: false,
                    auto_close: false,
                };
                State::Deleted(Editor::new(
                    options,
                    gpui::SharedString::from(diff.head.text.clone()),
                    window,
                    cx,
                ))
            }
            _ => {
                let (old, new) = (diff.head.text.clone(), diff.worktree.text.clone());
                let language = language(&self.spec.path);
                State::Found(cx.new(|cx| DiffView::new(old, new, language, cx)))
            }
        };
        self.shown = Some(diff);
    }

    fn toolbar(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let deleted = match self.state {
            State::Found(_) => false,
            State::Deleted(_) => true,
            _ => return None,
        };
        let prefix = self.spec.prefix;
        let go = self
            .go_to_file
            .clone()
            .filter(|_| !self.spec.uncommitted && !deleted);
        if go.is_none() && !deleted && !self.spec.uncommitted {
            return None;
        }
        let mut bar = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(gpui::px(lengths::S_4))
            .px(gpui::px(lengths::S_4))
            .py(gpui::px(lengths::S_2))
            .border_b_1()
            .border_color(colours::BORDER.hsla());
        if let Some(go) = go {
            bar = bar.child(
                action_button(format!("{prefix}-go-to-file"))
                    .variant(ButtonVariant::Toolbar)
                    .size(ButtonSize::Kira)
                    .icon("go-to-file")
                    .label(t(cx, common::GO_TO_FILE_LABEL, &[]))
                    .on_press(move |_, cx| go(cx)),
            );
        }
        if deleted {
            let label = t(cx, space::REPO_VIEW_DELETED_FILE_LABEL, &[]);
            bar = bar.child(badge(format!("{prefix}-deleted")).label(label));
        }
        if self.spec.uncommitted {
            let label = t(cx, common::CHANGES_UNCOMMITTED_LABEL, &[]);
            bar = bar.child(badge(format!("{prefix}-uncommitted")).label(label));
        }
        Some(bar.into_any_element())
    }
}

impl Render for DiffPane {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let prefix = self.spec.prefix;
        let empty = |icon: &'static str, message, cx: &App| {
            empty_state(t(cx, message, &[]))
                .icon(icon)
                .fill(true)
                .into_any_element()
        };
        let body = match &self.state {
            State::Loading => div().into_any_element(),
            State::Found(view) => mark(
                format!("{prefix}-editor"),
                div().size_full().child(view.clone()),
            )
            .into_any_element(),
            State::Deleted(editor) => mark(
                format!("{prefix}-editor"),
                div().size_full().child(editor.clone()),
            )
            .into_any_element(),
            State::Binary => empty("file-binary", space::REPO_VIEW_BINARY_COMPARE_EMPTY, cx),
            State::TooLarge => empty("warning", space::REPO_VIEW_TOO_LARGE_COMPARE_EMPTY, cx),
            State::BothMissing => empty("warning", space::REPO_VIEW_MISSING_EMPTY, cx),
            State::Error(error) => {
                let title = t(cx, space::REPO_VIEW_OPEN_DIFF_FAILED_ERROR, &[]);
                empty_state(title)
                    .icon("warning")
                    .description(error.clone())
                    .fill(true)
                    .into_any_element()
            }
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .min_h_0()
            .children(self.toolbar(cx))
            .child(div().flex_1().min_h_0().child(body))
    }
}
