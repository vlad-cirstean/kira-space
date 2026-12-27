//! One file's diff: its read, the states a diff cannot be drawn in, and the header actions.

use gpui_component::v_flex;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, Task, WeakEntity, Window, div,
};
use kira_core::behaviour::answer::answered_in;
use kira_core::clock::Clock;
use kira_core::commands::{Commands, Registration};
use kira_core::persisted::Persisted;
use kira_core::settings::SettingsStore;
use kira_core::shortcuts::ShortcutId;
use kira_core::text::{t, toggle_items};
use kira_core::timer::Debounce;
use kira_core::work::review_nav::{Arrival, Direction, Landing, ReviewNavigation};
use kira_editor::{DiffCaret, DiffView, Editor, EditorOptions};
use kira_git_state::review_repaint::{MarkScope, Repaint, ReviewRepaint};
use kira_i18n::Translator;
use kira_i18n::messages::catalog::{common, space};
use kira_query::error::error_text;
use kira_ui::controls::{
    ActionButton, AlertVariant, ButtonSize, ButtonVariant, TINT, Tone, action_button, alert, badge,
    empty_state, tint, tool_button,
};
use kira_ui::forms::{Tint, ToggleGroup, icon_switch};
use kira_ui::mark::mark;
use kira_ui::panel::toolbar;

use kira_git_state::review_request::ReviewRequest;
use kira_wire::codeworkspace::DiffContent;

use crate::blame::{BlameSource, LineBlame, annotation};
use crate::diff_io::DiffIo;
use crate::language::language;
use crate::review::{MarkMoved, Notice, ReviewLayer, ReviewSource};

pub type GoToFile = Rc<dyn Fn(&mut App)>;

/// The per-device layout every repo diff follows.
const LAYOUT_KEY: &str = "kira.repo.diffLayout";
const INLINE: &str = "inline";

fn inline_layout(cx: &App) -> bool {
    Persisted::read::<String>(LAYOUT_KEY, cx).as_deref() == Some(INLINE)
}

/// Where a review diff finds the list it walks.
pub struct ReviewSite {
    pub window_key: String,
    /// The code repository's id.
    pub repo_id: String,
}

/// Every line of a deleted file, tinted as removed. The empty one after a final newline never
/// was a line of the file.
fn removed_lines(text: &str) -> Vec<Tint> {
    let text = text.strip_suffix('\n').unwrap_or(text);
    let mut start = 0;
    text.split('\n')
        .map(|line| {
            let range = start..start + line.len();
            start = range.end + 1;
            Tint {
                range,
                colour: tint(Tone::Error.colour(), TINT),
                part: "diff-line-removed",
            }
        })
        .collect()
}

/// How long the refused mark notice stays.
const REFUSED_FOR: Duration = Duration::from_millis(6000);

/// The review layer of a diff.
pub struct LayerSpec {
    pub source: Rc<dyn ReviewSource>,
    /// The change request a line comment may post to.
    pub requests: Option<WeakEntity<ReviewRequest>>,
}

pub struct DiffSpec {
    pub path: String,
    /// The testid prefix: `<prefix>-editor`, `<prefix>-go-to-file`.
    pub prefix: &'static str,
    /// The right side is a task branch's uncommitted file.
    pub uncommitted: bool,
    /// Blames the right side's caret line.
    pub blame: Option<Rc<dyn BlameSource>>,
    /// Set for a diff of a review, whose steps cross into the next file.
    pub review: Option<ReviewSite>,
    /// Comments and marks over the right side.
    pub layer: Option<LayerSpec>,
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
}

pub struct DiffPane {
    spec: DiffSpec,
    io: Rc<dyn DiffIo>,
    go_to_file: Option<GoToFile>,
    state: State,
    /// The last read's failure, shown over whatever it left drawn.
    failed: Option<SharedString>,
    shown: Option<DiffContent>,
    /// The read in flight; a newer one drops it.
    loading: Option<Task<()>>,
    translator: Translator,
    blame: Option<(Entity<LineBlame>, Subscription)>,
    layer: Option<(Entity<ReviewLayer>, [Subscription; 2])>,
    /// Set for a while after a mark was refused because the file had moved on.
    refused: bool,
    hide_refused: Debounce<DiffPane>,
    /// Reads an uncommitted file again when its review moves.
    _moved: Option<Subscription>,
    _caret: Option<Subscription>,
    _view: Option<Subscription>,
    /// The app's Find, held while this pane is the drawn one.
    find_key: Option<Registration>,
    _activation: Option<Subscription>,
    _returns: Option<Subscription>,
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
        let moved = spec.uncommitted.then(|| {
            let bus = ReviewRepaint::bus(cx);
            let path = spec.path.clone();
            cx.subscribe_in(
                &bus,
                window,
                move |this, _, repaint: &Repaint, window, cx| {
                    if let Repaint::Mark {
                        scope: MarkScope::Working,
                        paths,
                        ..
                    } = repaint
                        && paths.contains(&path)
                    {
                        this.load(window, cx);
                    }
                },
            )
        });
        let mut pane = Self {
            refused: false,
            hide_refused: Debounce::new(REFUSED_FOR),
            _moved: moved,
            spec,
            io,
            go_to_file,
            state: State::Loading,
            failed: None,
            shown: None,
            loading: None,
            translator: Translator::new(Clock::locale(cx).clone()),
            blame: None,
            layer: None,
            _caret: None,
            _view: None,
            find_key: None,
            _activation: activation,
            _returns: None,
        };
        pane.load(window, cx);
        pane
    }

    /// Reads again when `returned` answers for a change of `of`: the disk side may have moved.
    pub fn reread_when<T: 'static>(
        &mut self,
        of: &Entity<T>,
        mut returned: impl FnMut(&T) -> bool + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let watch = cx.observe_in(of, window, move |this, of, window, cx| {
            if returned(of.read(cx)) {
                this.load(window, cx);
            }
        });
        self._returns = Some(watch);
    }

    fn load(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let read = self.io.read(cx);
        self.loading = Some(answered_in(read, window, cx, |this, answer, window, cx| {
            match answer {
                Ok(diff) => {
                    this.failed = None;
                    this.show(diff, window, cx);
                }
                // The view stays, and with it an open draft.
                Err(error) => this.failed = Some(error_text(&error).into()),
            }
        }));
    }

    fn show(&mut self, diff: DiffContent, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(layer) = &self.spec.layer {
            layer.source.shown(&diff);
        }
        if self.shown.as_ref() == Some(&diff) {
            return;
        }
        let kinds = (diff.head.kind.as_str(), diff.worktree.kind.as_str());
        // A found file that moved keeps its view, and with it the layer and the open draft.
        let found = !matches!(kinds.0, "binary" | "tooLarge")
            && !matches!(kinds.1, "binary" | "tooLarge" | "missing");
        if found && let State::Found(view) = &self.state {
            let (old, new) = (diff.head.text.clone(), diff.worktree.text.clone());
            view.update(cx, |view, cx| {
                view.set_blame(None, cx);
                view.set_texts(old, new, cx);
            });
            self.blame = None;
            if let Some((layer, _)) = &self.layer {
                layer.update(cx, |layer, cx| layer.reload(cx));
            }
            self.shown = Some(diff);
            return;
        }
        self.blame = None;
        self.layer = None;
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
                    wrap: kira_editor::Wrap::Off,
                    fixed_font: false,
                    auto_close: false,
                };
                let text = gpui::SharedString::from(diff.head.text.clone());
                let editor = Editor::new(options, text, window, cx);
                editor.update(cx, |editor, cx| {
                    editor.set_file_viewer(window, cx);
                    editor.set_tints(Rc::new(removed_lines), cx);
                });
                State::Deleted(editor)
            }
            _ => {
                let (old, new) = (diff.head.text.clone(), diff.worktree.text.clone());
                let language = language(&self.spec.path);
                let review = self.spec.layer.is_some();
                let view = cx.new(|cx| {
                    let view = DiffView::new(old, new, language, cx);
                    match review {
                        true => view.without_glyph_margin(),
                        false => view,
                    }
                });
                self._caret = Some(cx.subscribe(&view, Self::caret_moved));
                self._view = Some(cx.observe(&view, |_, _, cx| cx.notify()));
                self.layer = self.spec.layer.as_ref().map(|spec| {
                    let (source, requests) = (spec.source.clone(), spec.requests.clone());
                    let view = view.clone();
                    let layer = cx.new(|cx| ReviewLayer::new(source, view, requests, window, cx));
                    let changed = cx.observe(&layer, |_, _, cx| cx.notify());
                    let refused = cx.subscribe(&layer, |this: &mut Self, _, _: &MarkMoved, cx| {
                        this.refused = true;
                        this.hide_refused.call(cx, |this, cx| {
                            this.refused = false;
                            cx.notify();
                        });
                        cx.notify();
                    });
                    (layer, [changed, refused])
                });
                State::Found(view)
            }
        };
        self.shown = Some(diff);
    }

    fn caret_moved(&mut self, view: Entity<DiffView>, at: &DiffCaret, cx: &mut Context<Self>) {
        let DiffCaret::Modified(line) = *at else {
            view.update(cx, |view, cx| view.set_blame(None, cx));
            return;
        };
        let Some(source) = self.spec.blame.clone() else {
            return;
        };
        if !SettingsStore::get(cx).appearance.inline_blame {
            self.blame = None;
            view.update(cx, |view, cx| view.set_blame(None, cx));
            return;
        }
        let line = line as u32;
        if let Some((blame, _)) = &self.blame {
            blame.update(cx, |blame, cx| blame.at(line, cx));
        } else {
            let blame = cx.new(|cx| LineBlame::new(source, line, cx));
            let shown = cx.observe(&blame, |this, _, cx| this.paint_blame(cx));
            self.blame = Some((blame, shown));
        }
        self.paint_blame(cx);
    }

    fn paint_blame(&mut self, cx: &mut Context<Self>) {
        let (State::Found(view), Some((blame, _))) = (&self.state, &self.blame) else {
            return;
        };
        let text = annotation(&self.translator, blame.read(cx).shown(), cx).map(Into::into);
        view.update(cx, |view, cx| view.set_blame(text, cx));
    }

    /// The diff on screen; a failed read hides it.
    fn drawn_view(&self) -> Option<&Entity<DiffView>> {
        match &self.state {
            State::Found(view) if self.failed.is_none() => Some(view),
            _ => None,
        }
    }

    fn adjacent(&self, forward: bool, cx: &App) -> Option<String> {
        let site = self.spec.review.as_ref()?;
        let navigator = cx
            .try_global::<ReviewNavigation>()?
            .navigator_for(&site.window_key, &site.repo_id)?;
        let direction = match forward {
            true => Direction::Next,
            false => Direction::Previous,
        };
        navigator.adjacent_file(&self.spec.path, direction, cx)
    }

    fn can_step(&self, forward: bool, cx: &App) -> bool {
        let within = self
            .drawn_view()
            .is_some_and(|view| view.read(cx).can_step_change(forward));
        within || self.adjacent(forward, cx).is_some()
    }

    /// The next change of this file, else the next file of the review.
    fn step(&mut self, forward: bool, cx: &mut Context<Self>) {
        if let Some(view) = self.drawn_view()
            && view.update(cx, |view, cx| view.step_change(forward, cx))
        {
            return;
        }
        let Some(path) = self.adjacent(forward, cx) else {
            return;
        };
        let Some(site) = self.spec.review.as_ref() else {
            return;
        };
        let navigation = cx.default_global::<ReviewNavigation>();
        let Some(navigator) = navigation.navigator_for(&site.window_key, &site.repo_id) else {
            return;
        };
        navigation.request_arrival(Arrival {
            window_key: site.window_key.clone(),
            repo_id: site.repo_id.clone(),
            path: path.clone(),
            at: match forward {
                true => Landing::First,
                false => Landing::Last,
            },
        });
        navigator.select_file(&path, cx);
    }

    /// Takes the layout choice and a pending landing into the view about to be drawn.
    fn settle(&mut self, cx: &mut Context<Self>) {
        let State::Found(view) = &self.state else {
            return;
        };
        let view = view.clone();
        let inline = inline_layout(cx);
        view.update(cx, |view, cx| view.set_inline(inline, cx));
        let Some(site) = self.spec.review.as_ref() else {
            return;
        };
        let arrival = cx.default_global::<ReviewNavigation>().take_arrival(
            &site.window_key,
            &site.repo_id,
            &self.spec.path,
        );
        if let Some(at) = arrival {
            view.update(cx, |view, cx| view.land(at == Landing::Last, cx));
        }
    }

    fn step_button(&self, forward: bool, cx: &mut Context<Self>) -> ActionButton {
        let (suffix, icon, message) = match forward {
            true => ("next", "arrow-down", space::REPO_VIEW_NEXT_CHANGE_LABEL),
            false => ("prev", "arrow-up", space::REPO_VIEW_PREVIOUS_CHANGE_LABEL),
        };
        let pane = cx.entity();
        let id = format!("{}-{suffix}-change", self.spec.prefix);
        tool_button(id, icon, t(cx, message, &[]))
            .size(ButtonSize::Kira)
            .disabled(!self.can_step(forward, cx))
            .on_press(move |_, cx| pane.update(cx, |this, cx| this.step(forward, cx)))
    }

    /// The side by side or inline choice, one bordered pair.
    fn layout_switch(&self, cx: &mut Context<Self>) -> ToggleGroup {
        let items = toggle_items(
            &[
                (
                    "side-by-side",
                    space::REPO_VIEW_DIFF_LAYOUT_SIDE_BY_SIDE_LABEL,
                ),
                (INLINE, space::REPO_VIEW_DIFF_LAYOUT_INLINE_LABEL),
            ],
            cx,
        );
        let pane = cx.entity();
        icon_switch(
            format!("{}-layout", self.spec.prefix),
            items,
            ["split-horizontal", "diff-single"],
            inline_layout(cx),
            move |inline, _, cx| {
                let stored = if inline { INLINE } else { "sideBySide" };
                if let Err(error) = Persisted::write(LAYOUT_KEY, &stored, cx) {
                    kira_core::log::warn("review", "diff layout not saved", Some(&error));
                }
                pane.update(cx, |_, cx| cx.notify());
            },
        )
    }

    /// What the review layer is missing, above the diff.
    fn refusal(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.refused.then(|| {
            let said = t(cx, space::ADE_REVIEW_WORKING_MARK_REFUSED_BODY, &[]);
            let id = format!("{}-mark-refused", self.spec.prefix);
            mark(id, alert(AlertVariant::Warn).child(kira_ui::text(said))).into_any_element()
        })
    }

    fn notice(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let layer = self.layer.as_ref()?.0.clone();
        let (variant, message, retry) = match layer.read(cx).notice()? {
            Notice::Failed => (
                AlertVariant::Error,
                space::REPO_REVIEW_EDITOR_LOAD_ERROR_ERROR,
                true,
            ),
            Notice::NoBase => (
                AlertVariant::Info,
                space::REPO_REVIEW_EDITOR_NO_BASE_ERROR,
                false,
            ),
        };
        let retry = retry.then(|| {
            action_button("review-banner-retry")
                .variant(ButtonVariant::Link)
                .size(ButtonSize::Inline)
                .label(t(cx, common::ACTION_RETRY_LABEL, &[]))
                .on_press(move |_, cx| layer.update(cx, |layer, cx| layer.reload(cx)))
        });
        let said = alert(variant).child(kira_ui::text(t(cx, message, &[])));
        Some(match retry {
            Some(retry) => said.action(retry).into_any_element(),
            None => said.into_any_element(),
        })
    }

    /// "Go to file" for a diff that is drawn and has a file to lead to. A pane in a list of
    /// files leaves it to the file's header.
    pub(crate) fn go_button(&self, cx: &App) -> Option<ActionButton> {
        let found = self.failed.is_none() && matches!(self.state, State::Found(_));
        let go = self.go_to_file.clone();
        let go = go.filter(|_| found && !self.spec.uncommitted)?;
        let button = action_button(format!("{}-go-to-file", self.spec.prefix))
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::Kira)
            .icon("go-to-file")
            .label(t(cx, common::GO_TO_FILE_LABEL, &[]))
            .on_press(move |_, cx| go(cx));
        Some(button)
    }

    fn toolbar(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (found, deleted) = match self.state {
            _ if self.failed.is_some() => (false, false),
            State::Found(_) => (true, false),
            State::Deleted(_) => (true, true),
            State::Loading => return None,
            _ => (false, false),
        };
        // A file of a review that cannot be drawn still steps to its neighbours.
        if !found && self.spec.review.is_none() {
            return None;
        }
        let prefix = self.spec.prefix;
        let steps = prefix == "repo-diff";
        let go = steps.then(|| self.go_button(cx)).flatten();
        if !steps && go.is_none() && !deleted && !self.spec.uncommitted {
            return None;
        }
        let mut bar = toolbar();
        if steps {
            bar = bar
                .child(self.step_button(false, cx))
                .child(self.step_button(true, cx));
        }
        if let Some(go) = go {
            bar = bar.child(go);
        }
        if deleted {
            let label = t(cx, space::REPO_VIEW_DELETED_FILE_LABEL, &[]);
            bar = bar.child(badge(format!("{prefix}-deleted")).label(label));
        }
        if self.spec.uncommitted {
            let label = t(cx, common::CHANGES_UNCOMMITTED_LABEL, &[]);
            bar = bar.child(badge(format!("{prefix}-uncommitted")).label(label));
        }
        if steps && found && !deleted {
            bar = bar.child(div().ml_auto().child(self.layout_switch(cx)));
        }
        Some(bar.into_any_element())
    }
}

impl Render for DiffPane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.settle(cx);
        self.find_key = match self.drawn_view() {
            Some(view) => {
                let view = view.downgrade();
                let open = move |window: &mut Window, cx: &mut App| {
                    view.update(cx, |view, cx| view.open_search(window, cx))
                        .ok();
                };
                Some(Commands::register(window, ShortcutId::ViewFind, open, cx))
            }
            None => None,
        };
        let prefix = self.spec.prefix;
        let empty = |icon: &'static str, message, cx: &App| {
            empty_state(t(cx, message, &[]))
                .icon(icon)
                .fill(true)
                .into_any_element()
        };
        let failed = self.failed.clone().map(|error| {
            let title = t(cx, space::REPO_VIEW_OPEN_DIFF_FAILED_ERROR, &[]);
            empty_state(title)
                .icon("warning")
                .description(error)
                .fill(true)
                .into_any_element()
        });
        let body = failed.unwrap_or_else(|| match &self.state {
            State::Loading => div().into_any_element(),
            State::Found(view) => {
                let ready = self
                    .layer
                    .as_ref()
                    .is_some_and(|(layer, _)| layer.read(cx).ready());
                let editor = mark(
                    format!("{prefix}-editor"),
                    div().size_full().child(view.clone()),
                );
                match ready {
                    true => editor.data("review-ready", "true").into_any_element(),
                    false => editor.into_any_element(),
                }
            }
            State::Deleted(editor) => mark(
                format!("{prefix}-editor"),
                div().size_full().child(editor.clone()),
            )
            .into_any_element(),
            State::Binary => empty("file-binary", space::REPO_VIEW_BINARY_COMPARE_EMPTY, cx),
            State::TooLarge => empty("warning", space::REPO_VIEW_TOO_LARGE_COMPARE_EMPTY, cx),
            State::BothMissing => empty("warning", space::REPO_VIEW_MISSING_EMPTY, cx),
        });
        v_flex()
            .size_full()
            .min_h_0()
            .children(self.toolbar(cx))
            .children(self.refusal(cx))
            .children(self.notice(cx))
            .child(div().flex_1().min_h_0().child(body))
    }
}
