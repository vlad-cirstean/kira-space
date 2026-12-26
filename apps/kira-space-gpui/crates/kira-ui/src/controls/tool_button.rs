//! The icon button of a toolbar and the small buttons built on it, as the web's
//! `TooltipIconButton`, `CopyIconButton`, `ResetToDefaultButton` and `ShowMoreButton`.

use std::rc::Rc;
use std::time::Duration;

use gpui::{
    App, ClipboardItem, Context, ElementId, Entity, IntoElement, RenderOnce, SharedString, Window,
};

use super::button::{ActionButton, ButtonSize, ButtonVariant, action_button};
use super::press::Press;
use crate::overlay::tooltip_card;
use crate::timer::Debounce;

/// An icon button with no tooltip, as the web's `size="icon"` button with only an `aria-label`.
pub fn icon_button(
    testid: impl Into<SharedString>,
    icon: impl Into<SharedString>,
    label: impl Into<SharedString>,
) -> ActionButton {
    action_button(testid)
        .icon(icon)
        .name(label)
        .variant(ButtonVariant::Toolbar)
        .size(ButtonSize::KiraIcon)
}

/// An [`icon_button`] named by its tooltip. Set `pressed`, `tone`, `pending`, `disabled` or
/// `tip_chord` on the result.
pub fn tool_button(
    testid: impl Into<SharedString>,
    icon: impl Into<SharedString>,
    label: impl Into<SharedString>,
) -> ActionButton {
    let label = label.into();
    icon_button(testid, icon, label.clone()).tooltip(tooltip_card(label))
}

/// The "x" that closes a panel or drops a chosen item.
pub fn close_button(
    testid: impl Into<SharedString>,
    label: impl Into<SharedString>,
) -> ActionButton {
    tool_button(testid, "close", label)
}

/// The ghost icon button that takes a row of a form out of its list.
pub fn remove_button(
    testid: impl Into<SharedString>,
    icon: impl Into<SharedString>,
    label: impl Into<SharedString>,
) -> ActionButton {
    action_button(testid)
        .icon(icon)
        .label(label)
        .variant(ButtonVariant::Ghost)
        .size(ButtonSize::KiraIcon)
}

/// Puts one setting back to its default; disabled while it holds it.
pub fn reset_button(
    testid: impl Into<SharedString>,
    label: impl Into<SharedString>,
    at_default: bool,
) -> ActionButton {
    tool_button(testid, "discard", label).disabled(at_default)
}

/// "Show more" under a capped list.
pub fn show_more(testid: impl Into<SharedString>, label: impl Into<SharedString>) -> ActionButton {
    action_button(testid)
        .label(label)
        .variant(ButtonVariant::LinkMuted)
        .size(ButtonSize::Row)
        .align_start()
}

/// How long the button shows that it copied: the web's `copiedFeedback`.
const COPIED_FOR: Duration = Duration::from_millis(1500);

/// Whether a control just copied, so it shows that for a moment. [`copy_button`] keeps its own; a
/// button with words of its own, or one whose text comes late, holds one by [`Copied::keyed`].
pub struct Copied {
    on: bool,
    clear: Debounce<Copied>,
}

impl Copied {
    pub fn keyed(key: impl Into<SharedString>, window: &mut Window, cx: &mut App) -> Entity<Self> {
        let key = ElementId::Name(format!("copied:{}", key.into()).into());
        window.use_keyed_state(key, cx, |_, _| Self {
            on: false,
            clear: Debounce::new(COPIED_FOR),
        })
    }

    pub fn on(&self) -> bool {
        self.on
    }

    pub fn show(&mut self, cx: &mut Context<Self>) {
        self.on = true;
        cx.notify();
        self.clear.call(cx, |this, cx| {
            this.on = false;
            cx.notify();
        });
    }
}

type Source = Rc<dyn Fn(&App) -> String>;

#[derive(IntoElement)]
pub struct CopyButton {
    testid: SharedString,
    label: SharedString,
    source: Source,
    disabled: bool,
    size: ButtonSize,
    on_copied: Option<Press>,
    focus_key: Option<SharedString>,
}

/// An icon button that copies what `text` returns and shows a check for a moment.
pub fn copy_button(
    testid: impl Into<SharedString>,
    label: impl Into<SharedString>,
    text: impl Fn(&App) -> String + 'static,
) -> CopyButton {
    CopyButton {
        testid: testid.into(),
        label: label.into(),
        source: Rc::new(text),
        disabled: false,
        size: ButtonSize::KiraIcon,
        on_copied: None,
        focus_key: None,
    }
}

impl CopyButton {
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Tells apart the buttons of rows that share one test id.
    #[must_use]
    pub fn focus_key(mut self, key: impl Into<SharedString>) -> Self {
        self.focus_key = Some(key.into());
        self
    }

    /// Where the web button is not the toolbar's size.
    #[must_use]
    pub fn size(mut self, size: ButtonSize) -> Self {
        self.size = size;
        self
    }

    /// Runs after a copy, for the caller's announcement.
    #[must_use]
    pub fn on_copied(mut self, run: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_copied = Some(Rc::new(run));
        self
    }
}

impl RenderOnce for CopyButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = self
            .focus_key
            .clone()
            .unwrap_or_else(|| self.testid.clone());
        let copied = Copied::keyed(key, window, cx);
        let glyph = if copied.read(cx).on { "check" } else { "copy" };
        let (source, on_copied) = (self.source, self.on_copied);
        let mut button = tool_button(self.testid, glyph, self.label).size(self.size);
        if let Some(key) = self.focus_key {
            button = button.focus_key(key);
        }
        button.disabled(self.disabled).on_press(move |window, cx| {
            // The press must not reach a row under the button.
            cx.stop_propagation();
            cx.write_to_clipboard(ClipboardItem::new_string(source(cx)));
            copied.update(cx, Copied::show);
            if let Some(run) = &on_copied {
                run(window, cx);
            }
        })
    }
}
