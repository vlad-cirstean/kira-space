//! The page controls of a paged view: first, previous, the page number, next, last and the page
//! size.

use gpui::{
    AnyElement, App, Context, Entity, IntoElement, ParentElement as _, SharedString, Styled as _,
    Subscription, Window, div,
};
use gpui_component::input::{InputEvent, InputState};
use kira_core::settings::SettingsStore;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::page::Strategy;
use kira_studio::view_op::{Move, PagedState};
use kira_ui::controls::muted_sm;
use kira_ui::controls::tool_button;
use kira_ui::forms::{InputSize, ToggleItem, ToggleSize, ToggleVariant, form_input, single_pick};
use kira_ui::mark;
use kira_ui::overlay::tooltip_card;
use kira_ui::row;
use kira_ui::style::KiraStyle as _;
use kira_ui::{Space, Width};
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
/// The field also follows a page the view moves to by itself: a failed or emptied page.
pub(crate) fn watch_jump<V: Paged>(
    input: &Entity<InputState>,
    window: &mut Window,
    cx: &mut Context<V>,
) -> Subscription {
    let view = cx.entity();
    let mut shown = None;
    let follow = cx.observe_in(&view, window, move |view, _, window, cx| {
        let page = view.position().0;
        if shown.replace(page) != Some(page) {
            sync_jump(view, window, cx);
        }
    });
    let typed = cx.subscribe_in(input, window, |view, input, event, window, cx| {
        let typed = input.read(cx).value().trim().parse::<i64>().ok();
        let apply = match event {
            InputEvent::PressEnter { .. } => true,
            InputEvent::Blur => typed != Some(view.position().0 + 1) && view.on_screen(cx),
            _ => false,
        };
        if apply {
            jump_to(view, typed, window, cx);
        }
    });
    Subscription::join(follow, typed)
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
    let button =
        |name: &str, icon: &'static str, label: SharedString| tool_button(id(name), icon, label);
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
    // Without a count there is no last page: the button says so.
    let last_tip = say(
        match (&last, prefix.is_empty()) {
            (Some(_), _) => studio::PAGER_LAST_PAGE_LABEL,
            (None, true) => studio::GRID_PAGER_COUNT_FIRST_TOOLTIP,
            (None, false) => studio::DOCUMENTS_PAGER_COUNT_FIRST_TOOLTIP,
        },
        cx,
    );
    let input = view.jump_input();
    let value = input.read(cx).value();
    let bar = row(Space::S0)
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
                    .mx(Space::S1.px())
                    .wide(Width::W14)
                    .child(form_input(id("pager-page-field"), input).size(InputSize::Kira)),
            )
            .text_input(value),
        )
        .child(muted_sm(of_total(view, cx)).mr(Space::S1.px()))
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
            .tooltip(tooltip_card(last_tip))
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
    let id = format!("{prefix}page-size");
    let group = single_pick(id, items, size.to_string(), move |value, window, cx| {
        if let Ok(size) = value.parse() {
            host.update(cx, |view, cx| set(view, size, window, cx));
        }
    })
    .variant(ToggleVariant::Outline)
    .size(ToggleSize::Kira);
    mark(format!("{prefix}page-size-picker"), div().child(group)).into_any_element()
}
