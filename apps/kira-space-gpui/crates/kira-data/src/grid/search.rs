//! The data grid as a search host, and what covers it when the search hides every row.

use gpui::{AnyElement, Context, Entity, IntoElement as _, ParentElement as _, Styled as _, div};
use kira_grid::GridView;
use kira_i18n::messages::catalog::studio;
use kira_studio::page::TabularPage;
use kira_ui::controls::{ButtonVariant, action_button, empty_state};
use kira_ui::mark;

use super::DataView;
use super::privacy::Masks;
use crate::find::{self, Find, FindHost};
use crate::view::say;

impl FindHost for DataView {
    const PREFIX: &'static str = "";

    fn find(&self) -> &Find {
        &self.find
    }

    fn find_mut(&mut self) -> &mut Find {
        &mut self.find
    }

    fn find_grid(&self) -> Entity<GridView> {
        self.grid.clone()
    }

    fn find_page(&self) -> Option<&TabularPage> {
        self.rows.as_ref().map(|rows| &**rows.page())
    }

    fn find_masks(&self) -> Option<&Masks> {
        self.privacy.masks.as_deref()
    }

    fn find_masked(&self) -> bool {
        self.privacy.on()
    }

    fn find_position(&self, row: usize, column: usize) -> Option<(usize, usize)> {
        let column = self.order().iter().position(|&c| c == column)?;
        Some((self.display_row(row)?, column))
    }

    fn find_redraw(&mut self, keep: bool, cx: &mut Context<Self>) {
        self.redraw(keep, cx);
    }
}

impl DataView {
    /// Covers the grid when the search filters every loaded row away.
    pub(super) fn no_matches(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let none = self.shown.as_ref().is_some_and(|rows| rows.is_empty())
            && self.pending.inserts().is_empty();
        if !none {
            return None;
        }
        let view = cx.entity().downgrade();
        let show_all = action_button("grid-show-all-rows")
            .label(say(studio::SEARCH_SHOW_ALL_ROWS_LABEL, cx))
            .variant(ButtonVariant::Dialog)
            .on_press(move |_, cx| {
                view.update(cx, find::show_all).ok();
            });
        let panel = empty_state(say(studio::COMMON_NO_MATCHING_ROWS_EMPTY, cx))
            .icon("table")
            .child(show_all);
        let note = div().absolute().inset_0().child(panel);
        Some(mark("grid-no-matching-rows", note).into_any_element())
    }
}
