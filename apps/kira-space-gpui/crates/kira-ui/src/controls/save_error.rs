//! A failed save. A conflict (the file changed on disk) offers Refresh and Overwrite.

use std::rc::Rc;

use gpui::{
    AnyElement, App, IntoElement, ParentElement as _, RenderOnce, SharedString, Styled as _,
    Window, div, px,
};

use super::{AlertVariant, ButtonVariant, action_button, alert};
use crate::mark::{mark, text};
use crate::tokens::lengths;

type Run = Rc<dyn Fn(&mut Window, &mut App)>;

struct Choices {
    refresh: (SharedString, Run),
    overwrite: (SharedString, Run),
}

#[derive(IntoElement)]
pub struct SaveError {
    prefix: SharedString,
    message: SharedString,
    variant: AlertVariant,
    conflict: Option<Choices>,
    action: Option<AnyElement>,
}

/// Ids are `<prefix>-save-error`, `-reload` and `-overwrite`. Show it only while there is an error.
pub fn save_error(prefix: impl Into<SharedString>, message: impl Into<SharedString>) -> SaveError {
    SaveError {
        prefix: prefix.into(),
        message: message.into(),
        variant: AlertVariant::Error,
        conflict: None,
        action: None,
    }
}

impl SaveError {
    #[must_use]
    pub fn variant(mut self, variant: AlertVariant) -> Self {
        self.variant = variant;
        self
    }

    /// The labels and presses of a conflict's two ways out.
    #[must_use]
    pub fn conflict(
        mut self,
        refresh: impl Into<SharedString>,
        on_refresh: impl Fn(&mut Window, &mut App) + 'static,
        overwrite: impl Into<SharedString>,
        on_overwrite: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.conflict = Some(Choices {
            refresh: (refresh.into(), Rc::new(on_refresh)),
            overwrite: (overwrite.into(), Rc::new(on_overwrite)),
        });
        self
    }

    /// What a failure without a conflict offers.
    #[must_use]
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.action = Some(action.into_any_element());
        self
    }
}

impl RenderOnce for SaveError {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let prefix = self.prefix;
        let button = |name: &str, (label, run): (SharedString, Run)| {
            action_button(format!("{prefix}-{name}"))
                .label(label)
                .variant(ButtonVariant::Link)
                .on_press(move |window, cx| run(window, cx))
                .into_any_element()
        };
        let actions: Vec<AnyElement> = match self.conflict {
            Some(choices) => vec![
                button("reload", choices.refresh),
                button("overwrite", choices.overwrite),
            ],
            None => self.action.into_iter().collect(),
        };
        let row = div()
            .flex()
            .items_start()
            .gap(px(lengths::S_4))
            .child(div().flex_1().min_w_0().child(text(self.message)))
            .children(actions);
        mark(
            format!("{prefix}-save-error"),
            div().child(alert(self.variant).child(row)),
        )
    }
}
