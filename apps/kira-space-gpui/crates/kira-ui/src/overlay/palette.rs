//! The command palette view: a query field over a ranked list in a headerless dialog.
//!
//! The host ranks and passes `PaletteItem`s with the matched byte ranges; the view owns only the
//! highlighted row, which returns to the first when the list changes. Keys: Up and Down move with
//! wrap, Enter runs, Escape clears a typed query first and closes on an empty one.

use std::ops::Range;
use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, AppContext as _, Context, Entity, FontWeight, HighlightStyle, InteractiveElement as _,
    IntoElement, ParentElement as _, RenderOnce, Role, ScrollHandle, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, div, px,
};
use gpui_component::input::{InputEvent, InputState};

use crate::forms::{InputAppearance, form_input, pair_wrapping};
use crate::mark::{Widget, mark, text};
use crate::overlay::dialog::dialog;
use crate::overlay::nav::{Step, step};
use crate::overlay::parts::plain_key;
use crate::setters::setters;
use crate::style::{KiraStyle as _, TextSize, Truncate};
use crate::tokens::{colours, lengths};

type OnRun = Rc<dyn Fn(&str, &mut Window, &mut App)>;

const WIDTH: f32 = 420.0;
const LIST_MAX_H: f32 = 288.0;

#[derive(Clone)]
pub struct PaletteItem {
    pub id: SharedString,
    pub label: SharedString,
    /// Byte ranges of the label the query matched.
    pub matched: Vec<Range<usize>>,
}

impl PaletteItem {
    pub fn new(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            matched: Vec::new(),
        }
    }

    /// Marks a byte range of the label the query matched; call in order.
    #[must_use]
    pub fn matched(mut self, range: Range<usize>) -> Self {
        self.matched.push(range);
        self
    }
}

#[derive(Default)]
struct Selection {
    row: usize,
    /// The ids the row indexes; a different list starts over.
    ids: Vec<SharedString>,
    scroll: ScrollHandle,
}

/// The palette's query field. A host holds one per palette, so it never names `gpui_component`.
#[derive(Clone)]
pub struct PaletteQuery(Entity<InputState>);

impl PaletteQuery {
    pub fn new(placeholder: impl Into<SharedString>, window: &mut Window, cx: &mut App) -> Self {
        let placeholder = placeholder.into();
        Self(cx.new(|cx| InputState::new(window, cx).placeholder(placeholder)))
    }

    /// The typed text.
    /// The placeholder is set once; a render passes the current locale's.
    pub fn sync_placeholder<T>(
        &self,
        placeholder: SharedString,
        window: &mut Window,
        cx: &mut Context<T>,
    ) {
        crate::forms::sync_placeholder(&self.0, placeholder, window, cx);
    }

    pub fn text(&self, cx: &App) -> SharedString {
        self.0.read(cx).value()
    }

    /// Runs `f` on every edit of the text, so the host re-ranks.
    pub fn on_change<T: 'static>(
        &self,
        window: &mut Window,
        cx: &mut Context<T>,
        f: impl Fn(&mut T, &mut Window, &mut Context<T>) + 'static,
    ) -> Subscription {
        cx.subscribe_in(&self.0, window, move |this, _, event, window, cx| {
            if matches!(event, InputEvent::Change) {
                f(this, window, cx);
            }
        })
    }

    pub fn clear(&self, window: &mut Window, cx: &mut App) {
        self.0
            .update(cx, |state, cx| state.set_value("", window, cx));
    }
}

#[derive(IntoElement)]
pub struct Palette {
    query: Entity<InputState>,
    items: Vec<PaletteItem>,
    empty_label: SharedString,
    close_label: SharedString,
    title: SharedString,
    input_label: SharedString,
    top: bool,
    inline: bool,
    on_run: Option<OnRun>,
    on_close: Option<crate::overlay::Callback>,
}

pub fn palette(
    query: &PaletteQuery,
    items: Vec<PaletteItem>,
    empty_label: impl Into<SharedString>,
) -> Palette {
    Palette {
        query: query.0.clone(),
        items,
        empty_label: empty_label.into(),
        close_label: SharedString::default(),
        title: SharedString::default(),
        input_label: SharedString::default(),
        top: true,
        inline: false,
        on_run: None,
        on_close: None,
    }
}

setters!(Palette {
    /// The dialog's name; nothing draws it.
    title: text,
    /// The accessible name of the query field.
    input_label: text,
    top: val(bool),
    inline: val(bool),
    on_close: cb,
});

impl Palette {
    /// Runs with the id of the chosen item. The host closes the palette first.
    #[must_use]
    pub fn on_run(mut self, f: impl Fn(&str, &mut Window, &mut App) + 'static) -> Self {
        self.on_run = Some(Rc::new(f));
        self
    }
}

const ID: &str = "command-palette";

impl RenderOnce for Palette {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let selection =
            window.use_keyed_state(SharedString::from(format!("{ID}:row")), cx, |_, _| {
                Selection::default()
            });
        let ids: Vec<SharedString> = self.items.iter().map(|item| item.id.clone()).collect();
        if selection.read(cx).ids != ids {
            selection.update(cx, |s, _| {
                s.row = 0;
                s.ids.clone_from(&ids);
                s.scroll.scroll_to_item(0);
            });
        }
        let row = selection
            .read(cx)
            .row
            .min(self.items.len().saturating_sub(1));

        let (query, on_run, on_close) = (
            self.query.clone(),
            self.on_run.clone(),
            self.on_close.clone(),
        );
        let (key_ids, key_selection) = (ids.clone(), selection.clone());
        let keys = move |event: &gpui::KeyDownEvent, window: &mut Window, cx: &mut App| {
            let Some(key) = plain_key(event) else { return };
            let to = match key {
                "down" => Some(Step::Next),
                "up" => Some(Step::Prev),
                _ => None,
            };
            if let Some(to) = to {
                cx.stop_propagation();
                let at = key_selection.read(cx).row;
                if let Some(next) = step(&vec![true; key_ids.len()], Some(at), to) {
                    key_selection.update(cx, |s, cx| {
                        s.row = next;
                        s.scroll.scroll_to_item(next);
                        cx.notify();
                    });
                }
            } else if key == "enter" {
                cx.stop_propagation();
                let at = key_selection.read(cx).row;
                if let (Some(id), Some(run)) = (key_ids.get(at), &on_run) {
                    run(id, window, cx);
                }
            } else if key == "escape" && !query.read(cx).value().is_empty() {
                cx.stop_propagation();
                query.update(cx, |state, cx| state.set_value("", window, cx));
            }
        };

        let list = if self.items.is_empty() {
            mark(
                format!("{ID}-empty"),
                div()
                    .py(px(lengths::S_4))
                    .flex()
                    .justify_center()
                    .text_scale(TextSize::Md)
                    .text_color(colours::FG_SUBTLE.hsla())
                    .child(text(self.empty_label)),
            )
            .into_any_element()
        } else {
            let rows = self.items.into_iter().enumerate().map(|(at, item)| {
                let (run, hover) = (self.on_run.clone(), selection.clone());
                let id = item.id.clone();
                let highlights = item.matched.iter().map(|range| {
                    (
                        range.clone(),
                        HighlightStyle {
                            font_weight: Some(FontWeight::MEDIUM),
                            color: Some(colours::FG.hsla()),
                            ..HighlightStyle::default()
                        },
                    )
                });
                let el = div()
                    .id(SharedString::from(format!("{ID}:{at}")))
                    .flex()
                    .items_center()
                    .radius_sm()
                    .px(px(lengths::S_4))
                    .py(px(lengths::S_3))
                    .cursor_pointer()
                    .text_color(colours::FG_MUTED.hsla())
                    .when(at == row, |el| {
                        el.bg(colours::BG_INPUT.hsla())
                            .text_color(colours::FG.hsla())
                    })
                    .child(
                        div()
                            .truncated(Truncate::End)
                            .child(text(item.label.clone()).highlights(highlights)),
                    )
                    .on_hover(move |hovered, _, cx| {
                        if *hovered {
                            hover.update(cx, |s, cx| {
                                s.row = at;
                                cx.notify();
                            });
                        }
                    })
                    .on_click(move |_, window, cx| {
                        if let Some(run) = &run {
                            run(&id, window, cx);
                        }
                    })
                    .role(Role::ListBoxOption)
                    .aria_selected(at == row);
                mark(format!("{ID}-item"), el)
                    .data("command-id", item.id)
                    .widget(Widget {
                        role: Some(Role::ListBoxOption),
                        label: Some(item.label),
                        ..Widget::default()
                    })
            });
            div()
                .id(SharedString::from(format!("{ID}:list")))
                .flex()
                .flex_col()
                .p(px(lengths::S_2))
                .max_h(px(LIST_MAX_H))
                .overflow_y_scroll()
                .track_scroll(&selection.read(cx).scroll)
                .children(rows)
                .into_any_element()
        };

        let command = div()
            .capture_key_down(keys)
            .flex()
            .flex_col()
            .bg(colours::BG_DIALOG.hsla())
            .child(
                div()
                    .px(px(lengths::S_2))
                    .pt(px(lengths::S_2))
                    .child(pair_wrapping(
                        &self.query,
                        form_input(format!("{ID}-input"), &self.query)
                            .label(self.input_label)
                            .appearance(InputAppearance::Search),
                    )),
            )
            .child(list);
        let body = mark("command", command).data("slot", "command");
        let input_focus = self.query.read(cx).presentation().focus_handle().clone();
        let mut dlg = dialog(ID, self.title, self.close_label)
            .headerless()
            .flush_body()
            .width(WIDTH)
            .upper(true)
            .top(self.top)
            .inline(self.inline)
            .initial_focus(&input_focus)
            .body(body);
        if let Some(close) = on_close {
            dlg = dlg.on_close(move |window, cx| close(window, cx));
        }
        dlg
    }
}
