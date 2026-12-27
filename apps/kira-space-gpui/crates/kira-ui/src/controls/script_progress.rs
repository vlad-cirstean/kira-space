//! The status block of a worktree prepare script: output as children, an action beside the title.

use gpui::{
    AnyElement, App, IntoElement, ParentElement, RenderOnce, SharedString, Styled as _, Window, div,
};

use super::{CardVariant, SpinnerIcon, card, spinner};
use crate::icon::icon;
use crate::mark::{mark, text};
use crate::style::{KiraStyle as _, TextSize};
use crate::tokens::colours;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScriptState {
    Running,
    Ready,
    Failed,
}

#[derive(IntoElement)]
pub struct ScriptProgress {
    state: ScriptState,
    title: SharedString,
    running_label: SharedString,
    elapsed: SharedString,
    note: SharedString,
    action: Option<AnyElement>,
    children: Vec<AnyElement>,
}

/// `running_label` names the spinner.
pub fn script_progress(
    state: ScriptState,
    title: impl Into<SharedString>,
    running_label: impl Into<SharedString>,
) -> ScriptProgress {
    ScriptProgress {
        state,
        title: title.into(),
        running_label: running_label.into(),
        elapsed: SharedString::default(),
        note: SharedString::default(),
        action: None,
        children: Vec::new(),
    }
}

impl ScriptProgress {
    #[must_use]
    pub fn elapsed(mut self, elapsed: impl Into<SharedString>) -> Self {
        self.elapsed = elapsed.into();
        self
    }

    /// Why it failed; drawn only for a failed script.
    #[must_use]
    pub fn note(mut self, note: impl Into<SharedString>) -> Self {
        self.note = note.into();
        self
    }

    #[must_use]
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.action = Some(action.into_any_element());
        self
    }
}

impl ParentElement for ScriptProgress {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for ScriptProgress {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let glyph = match self.state {
            ScriptState::Running => {
                spinner(12.0, SpinnerIcon::Loading, Some(self.running_label)).into_any_element()
            }
            ScriptState::Ready => div()
                .text_color(colours::OK.hsla())
                .child(icon("check").size(13.0))
                .into_any_element(),
            ScriptState::Failed => div()
                .text_color(colours::ERROR.hsla())
                .child(icon("error").size(13.0))
                .into_any_element(),
        };
        let elapsed = (!self.elapsed.is_empty()).then(|| {
            mark(
                "script-progress-elapsed",
                div()
                    .flex_none()
                    .text_scale(TextSize::Sm)
                    .text_color(colours::FG_MUTED.hsla())
                    .child(text(self.elapsed)),
            )
        });
        let head = div()
            .flex()
            .items_center()
            .gap_2()
            .min_w_0()
            .child(glyph)
            .child(mark(
                "script-progress-title",
                div().min_w_0().truncate().child(text(self.title)),
            ))
            .children(elapsed)
            .child(div().flex_1())
            .children(self.action);
        let reason = (self.state == ScriptState::Failed && !self.note.is_empty()).then(|| {
            mark(
                "script-progress-reason",
                div()
                    .text_color(colours::ERROR.hsla())
                    .child(text(self.note)),
            )
        });
        let block = card(CardVariant::Inset)
            .child(head)
            .children(reason)
            .children(self.children);
        mark("script-progress", div().child(block))
    }
}
