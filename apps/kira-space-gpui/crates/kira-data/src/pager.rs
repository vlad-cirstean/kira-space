//! The page controls of a paged view: first, previous, the page number, next, last and the page
//! size.

use gpui::{
    AnyElement, App, Context, Entity, IntoElement, ParentElement as _, SharedString, Styled as _,
    Subscription, Window, div, px,
};
use gpui_component::input::{InputEvent, InputState};
use kira_core::settings::SettingsStore;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::page::Strategy;
use kira_studio::view_op::{Move, PagedState};
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button};
use kira_ui::forms::{InputSize, ToggleItem, ToggleSize, ToggleVariant, form_input, toggle_group};
use kira_ui::overlay::tooltip_card;
use kira_ui::tokens::colours;
use kira_ui::{mark, text};
use kira_wire::Json;

use crate::view::{say, say_with};

pub(crate) const PAGE_SIZES: [i64; 4] = [10, 100, 1000, 10_000];

/// The page size a saved tab state holds, when it is one the picker offers.
pub(crate) fn page_size_of(state: &Json, fallback: i64) -> i64 {
    state
        .get("pageSize")
        .and_then(Json::as_i64)
        .filter(|size| PAGE_SIZES.contains(size))
        .unwrap_or(fallback)
}

/// The page size a tab opens with: the saved one, else the default of the settings.
pub(crate) fn tab_page_size(state: &Json, cx: &App) -> i64 {
    page_size_of(state, SettingsStore::get(cx).data.default_page_size)
}

/// A view that shows one page of a longer result.
pub(crate) trait Paged: Sized + 'static {
    fn paged(&self) -> &PagedState;
    fn paged_mut(&mut self) -> &mut PagedState;
    /// Page index and size.
    fn position(&self) -> (i64, i64);
    /// The page number field.
    fn jump_input(&self) -> &Entity<InputState>;
    fn on_screen(&self, cx: &App) -> bool;
    /// Loads `to`, when there is such a page.
    fn go(&mut self, to: Option<Move>, window: &mut Window, cx: &mut Context<Self>);
    fn set_page_size(&mut self, size: i64, window: &mut Window, cx: &mut Context<Self>);

    /// A state-changing control goes back to page one: the tokens of the old query are stale.
    fn restart(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.paged_mut().reset_tokens();
        let (_, size) = self.position();
        self.go(Some(Move::to(0, size)), window, cx);
    }
}

/// [`Paged`] over a view's own fields; the host adds `set_page_size`.
macro_rules! paged_fields {
    () => {
        fn paged(&self) -> &PagedState {
            &self.state
        }

        fn paged_mut(&mut self) -> &mut PagedState {
            &mut self.state
        }

        fn position(&self) -> (i64, i64) {
            (self.page_index, self.page_size)
        }

        fn jump_input(&self) -> &Entity<InputState> {
            &self.jump
        }

        fn on_screen(&self, cx: &App) -> bool {
            self.tabs
                .read(cx)
                .tab(&self.tab_id)
                .is_some_and(|t| t.active)
        }

        fn go(&mut self, to: Option<Move>, window: &mut Window, cx: &mut Context<Self>) {
            if let Some(to) = to {
                self.load(to, cx);
                sync_jump(self, window, cx);
            }
        }
    };
}
pub(crate) use paged_fields;

/// Whether an event of a query box applies the query: Enter, or a blur while the tab is shown;
/// switching tabs takes the box away, and the draft waits there, unapplied.
pub(crate) fn applies<V: Paged>(view: &V, event: &InputEvent, cx: &App) -> bool {
    match event {
        InputEvent::PressEnter { .. } => true,
        InputEvent::Blur => view.on_screen(cx),
        _ => false,
    }
}

/// The gap between toolbar groups: the web draws no rule there.
pub(crate) fn separator() -> impl IntoElement {
    mark(
        "toolbar-separator",
        div().flex_none().mx_0p5().w(px(1.0)).h(px(14.0)),
    )
}

pub(crate) fn strategy_name(strategy: Strategy) -> &'static str {
    match strategy {
        Strategy::Keyset => "keyset",
        Strategy::Offset => "offset",
        Strategy::Cursor => "cursor",
        Strategy::OffsetWindow => "offsetWindow",
        Strategy::Batch => "batch",
    }
}

/// Applies the typed page number. Leaving a changed field applies it; a tab switch does not.
pub(crate) fn watch_jump<V: Paged>(
    input: &Entity<InputState>,
    window: &mut Window,
    cx: &mut Context<V>,
) -> Subscription {
    cx.subscribe_in(input, window, |view, input, event, window, cx| {
        let typed = input.read(cx).value().trim().parse::<i64>().ok();
        let apply = match event {
            InputEvent::PressEnter { .. } => true,
            InputEvent::Blur => typed != Some(view.position().0 + 1) && view.on_screen(cx),
            _ => false,
        };
        if apply {
            jump_to(view, typed, window, cx);
        }
    })
}

/// A rejected entry restores the current page number; a jump stops at the last known page.
fn jump_to<V: Paged>(view: &mut V, typed: Option<i64>, window: &mut Window, cx: &mut Context<V>) {
    let Some(typed) = typed.filter(|page| *page >= 1) else {
        sync_jump(view, window, cx);
        return;
    };
    let size = view.position().1;
    let last = view.paged().last(size).map(|m| m.page_index);
    let index = last.map_or(typed - 1, |last| last.min(typed - 1));
    view.go(Some(Move::to(index, size)), window, cx);
}

/// Puts the current page number in the field.
pub(crate) fn sync_jump<V: Paged>(view: &V, window: &mut Window, cx: &mut Context<V>) {
    let page = (view.position().0 + 1).to_string();
    view.jump_input()
        .update(cx, |input, cx| input.set_value(page, window, cx));
}

/// The pages the last count gives, after the page number.
fn of_total<V: Paged>(view: &V, cx: &mut Context<V>) -> SharedString {
    let total = view.paged().last(view.position().1);
    let total = total.map(|to| to.page_index + 1);
    let total = total.map_or_else(|| Arg::from("?"), Arg::from);
    let args = [("value", Arg::from("")), ("total", total)];
    say_with(common::OF_TOTAL_LABEL, &args, cx)
        .trim()
        .to_owned()
        .into()
}

/// The controls, their marks prefixed with `prefix`. `has_page` is off until a page shows.
pub(crate) fn pager<V: Paged>(
    prefix: &str,
    view: &V,
    has_page: bool,
    strategy: &'static str,
    cx: &mut Context<V>,
) -> AnyElement {
    let id = |name: &str| format!("{prefix}{name}");
    let button = |name: &str, icon: &'static str, label: SharedString| {
        action_button(id(name))
            .icon(icon)
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::KiraIcon)
            .tooltip(tooltip_card(label))
    };
    let host = cx.entity();
    let press = |to: fn(&V) -> Option<Move>| {
        let host = host.clone();
        move |window: &mut Window, cx: &mut App| {
            host.update(cx, |view, cx| {
                let next = to(view);
                view.go(next, window, cx);
            });
        }
    };
    let page = view.position().0;
    let state = view.paged();
    let last = state.last(view.position().1);
    let input = view.jump_input();
    let value = input.read(cx).value();
    let bar = div()
        .flex()
        .items_center()
        .child(
            button(
                "pager-first",
                "chevron-left",
                say(studio::PAGER_FIRST_PAGE_LABEL, cx),
            )
            .disabled(!has_page || page == 0)
            .on_press(press(|view| Some(Move::to(0, view.position().1)))),
        )
        .child(
            button(
                "pager-prev",
                "arrow-left",
                say(common::ACTION_PREVIOUS_PAGE_LABEL, cx),
            )
            .disabled(!has_page || page == 0)
            .on_press(press(|view| {
                let (index, size) = view.position();
                view.paged().previous(index, size)
            })),
        )
        .child(
            mark(
                id("pager-page-input"),
                div()
                    .mx_0p5()
                    .w(px(56.0))
                    .child(form_input(id("pager-page-field"), input).size(InputSize::Kira)),
            )
            .text_input(value),
        )
        .child(
            div()
                .mr_0p5()
                .text_size(px(11.0))
                .text_color(colours::FG_MUTED.hsla())
                .child(text(of_total(view, cx))),
        )
        .child(
            button(
                "pager-next",
                "arrow-right",
                say(common::ACTION_NEXT_PAGE_LABEL, cx),
            )
            .disabled(!state.has_more)
            .on_press(press(|view| {
                let (index, size) = view.position();
                view.paged().next(index, size)
            })),
        )
        .child(
            button(
                "pager-last",
                "chevron-right",
                say(studio::PAGER_LAST_PAGE_LABEL, cx),
            )
            .disabled(last.is_none())
            .on_press(press(|view| view.paged().last(view.position().1))),
        );
    mark(id("pager"), bar)
        .data("pagination", strategy)
        .into_any_element()
}

pub(crate) fn page_sizes<V: 'static>(
    prefix: &str,
    size: i64,
    set: fn(&mut V, i64, &mut Window, &mut Context<V>),
    cx: &mut Context<V>,
) -> AnyElement {
    page_sizes_up_to(prefix, size, None, set, cx)
}

/// The sizes a connection takes: all of them, or those up to `max`.
pub(crate) fn sizes_up_to(max: Option<i64>) -> impl Iterator<Item = i64> {
    PAGE_SIZES
        .into_iter()
        .filter(move |size| max.is_none_or(|max| *size <= max))
}

pub(crate) fn page_sizes_up_to<V: 'static>(
    prefix: &str,
    size: i64,
    max: Option<i64>,
    set: fn(&mut V, i64, &mut Window, &mut Context<V>),
    cx: &mut Context<V>,
) -> AnyElement {
    let host = cx.entity();
    let items = sizes_up_to(max)
        .map(|size| ToggleItem {
            value: size.to_string().into(),
            label: match size / 1000 {
                0 => size.to_string(),
                thousands => format!("{thousands}k"),
            }
            .into(),
            icon: None,
        })
        .collect();
    let group = toggle_group(
        format!("{prefix}page-size"),
        items,
        vec![size.to_string().into()],
    )
    .variant(ToggleVariant::Outline)
    .size(ToggleSize::Kira)
    .on_change(move |chosen, window, cx| {
        // Pressing the current size clears a toggle group; a page always has a size.
        if let Some(size) = chosen.first().and_then(|v| v.parse().ok()) {
            host.update(cx, |view, cx| set(view, size, window, cx));
        }
    });
    mark(format!("{prefix}page-size-picker"), div().child(group)).into_any_element()
}
