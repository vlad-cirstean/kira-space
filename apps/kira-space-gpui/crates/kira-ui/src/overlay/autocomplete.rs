//! The suggestion list under a field: label, muted detail and a kind icon per row, with the
//! highlighted row marked.
//!
//! Focus stays in the field, so the host's key handler calls `AutocompleteState::key` and the list
//! only draws. `gpui-component`'s completion menu is tied to its code editor.

use crate::ThumbsOf as _;
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Point,
    RenderOnce, Role, ScrollHandle, SharedString, StatefulInteractiveElement as _, Styled as _,
    Window, anchored, deferred, div, px,
};

use crate::icon::icon;
use crate::mark::{Widget, mark, text};
use crate::overlay::nav::{Step, step};
use crate::overlay::surface::Surface as _;
use crate::style::{KiraStyle as _, TextSize, Truncate};
use crate::tokens::{colours, lengths, numbers};

type OnPick = std::rc::Rc<dyn Fn(usize, &mut Window, &mut App)>;

const WIDTH: f32 = 288.0;
const LIST_MAX_H: f32 = 224.0;

#[derive(Clone)]
pub struct Completion {
    pub label: SharedString,
    pub detail: Option<SharedString>,
    /// Icon name of the item's kind.
    pub kind: Option<SharedString>,
}

impl Completion {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            detail: None,
            kind: None,
        }
    }

    #[must_use]
    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    #[must_use]
    pub fn kind(mut self, kind: impl Into<SharedString>) -> Self {
        self.kind = Some(kind.into());
        self
    }
}

/// What a key did to the list.
#[derive(Debug, Eq, PartialEq)]
pub enum Reply {
    /// Not a list key: the field keeps it.
    Ignored,
    Moved,
    Accept(usize),
    Dismiss,
}

/// The highlighted row of a suggestion list, kept by the host next to its field.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct AutocompleteState {
    pub selected: Option<usize>,
}

impl AutocompleteState {
    /// Applies a key over `len` rows. Down and Up wrap, Tab and Enter accept the highlighted row
    /// (the first when none is), Escape dismisses.
    pub fn key(&mut self, len: usize, key: &str) -> Reply {
        if len == 0 {
            return Reply::Ignored;
        }
        let rows = vec![true; len];
        let mut go = |to: Step| {
            self.selected = step(&rows, self.selected, to);
            Reply::Moved
        };
        match key {
            "down" => go(Step::Next),
            "up" => go(Step::Prev),
            "tab" | "enter" => Reply::Accept(self.selected.unwrap_or(0)),
            "escape" => Reply::Dismiss,
            _ => Reply::Ignored,
        }
    }
}

#[derive(IntoElement)]
pub struct Autocomplete {
    items: Vec<Completion>,
    selected: Option<usize>,
    at: Option<Point<Pixels>>,
    on_pick: Option<OnPick>,
}

pub fn autocomplete(items: Vec<Completion>, selected: Option<usize>) -> Autocomplete {
    Autocomplete {
        items,
        selected,
        at: None,
        on_pick: None,
    }
}

impl Autocomplete {
    /// Opens the list at a point of the window, over everything else. Without it the list draws
    /// where it stands.
    #[must_use]
    pub fn at(mut self, at: Point<Pixels>) -> Self {
        self.at = Some(at);
        self
    }

    #[must_use]
    pub fn on_pick(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_pick = Some(std::rc::Rc::new(f));
        self
    }
}

/// The list's scroller and the row it last brought into view.
#[derive(Default)]
struct Reveal {
    scroll: ScrollHandle,
    row: Option<usize>,
}

impl RenderOnce for Autocomplete {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let reveal = window.use_keyed_state("completion-list:scroll", cx, |_, _| Reveal::default());
        // Only a change scrolls, so the wheel can move the list away from the highlight.
        let selected = self.selected;
        let scroll = reveal.update(cx, |reveal, _| {
            if reveal.row != selected {
                reveal.row = selected;
                if let Some(row) = selected {
                    reveal.scroll.scroll_to_item(row);
                }
            }
            reveal.scroll.clone()
        });
        let rows: Vec<AnyElement> = self
            .items
            .into_iter()
            .enumerate()
            .map(|(at, item)| {
                let on_pick = self.on_pick.clone();
                let on = self.selected == Some(at);
                let el = div()
                    .id(SharedString::from(format!("completion:{at}")))
                    .flex()
                    .items_center()
                    .list_row()
                    .cursor_pointer()
                    .when(on, |el| el.bg(colours::BG_INPUT.hsla()))
                    .children(item.kind.map(|kind| div().flex_none().child(icon(kind))))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncated(Truncate::End)
                            .child(text(item.label.clone())),
                    )
                    .children(item.detail.map(|detail| {
                        div()
                            .flex_none()
                            .text_scale(TextSize::Sm)
                            .text_color(colours::FG_MUTED.hsla())
                            .child(text(detail))
                    }))
                    .on_click(move |_, window, cx| {
                        if let Some(pick) = &on_pick {
                            pick(at, window, cx);
                        }
                    })
                    .role(Role::ListBoxOption)
                    .aria_selected(on);
                mark("completion-item", el)
                    .selected(on)
                    .widget(Widget {
                        role: Some(Role::ListBoxOption),
                        label: Some(item.label),
                        ..Widget::default()
                    })
                    .into_any_element()
            })
            .collect();
        let list = mark(
            "completion-list",
            div()
                .id("completion-list")
                .flex()
                .flex_col()
                .w(px(WIDTH))
                .max_h(px(LIST_MAX_H))
                .overflow_y_scroll()
                .track_scroll(&scroll)
                .p(px(lengths::S_1))
                .floating_surface()
                .text_scale(TextSize::Md)
                .children(rows)
                .thumbs_of(&scroll),
        )
        .widget(Widget {
            role: Some(Role::ListBox),
            ..Widget::default()
        });
        match self.at {
            Some(at) => deferred(
                anchored()
                    .position(at)
                    .snap_to_window_with_margin(px(lengths::S_1))
                    .child(list),
            )
            .priority(numbers::Z_AUTOCOMPLETE as usize)
            .into_any_element(),
            None => list.into_any_element(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_move_accept_and_dismiss() {
        let mut state = AutocompleteState::default();
        assert_eq!(state.key(0, "down"), Reply::Ignored);
        assert_eq!(state.key(3, "down"), Reply::Moved);
        assert_eq!(state.selected, Some(0));
        assert_eq!(state.key(3, "up"), Reply::Moved);
        assert_eq!(state.selected, Some(2));
        assert_eq!(state.key(3, "enter"), Reply::Accept(2));
        assert_eq!(AutocompleteState::default().key(3, "tab"), Reply::Accept(0));
        assert_eq!(state.key(3, "escape"), Reply::Dismiss);
        assert_eq!(state.key(3, "a"), Reply::Ignored);
    }
}
