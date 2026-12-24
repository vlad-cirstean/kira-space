//! A live listing of one connection behind a search field.

use gpui::{AppContext as _, Context, Entity, Subscription, Window};
use gpui_component::input::InputState;
use kira_query::query::Query;

use crate::file_dialog::FileDialog;

pub(crate) struct Listed<R: 'static> {
    pub(crate) search: Entity<InputState>,
    query: Option<(String, Query<R>, Subscription)>,
}

impl<R: 'static> Listed<R> {
    pub(crate) fn new(
        subscriptions: &mut Vec<Subscription>,
        window: &mut Window,
        cx: &mut Context<FileDialog>,
    ) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx));
        subscriptions.push(cx.observe(&search, |_, _, cx| cx.notify()));
        Self {
            search,
            query: None,
        }
    }

    /// Reads the listing of `id`, once.
    pub(crate) fn listen(
        &mut self,
        id: &str,
        read: impl FnOnce(&str, &mut Context<FileDialog>) -> Option<(Query<R>, Subscription)>,
        cx: &mut Context<FileDialog>,
    ) {
        if self.query.as_ref().is_some_and(|(held, ..)| held == id) {
            return;
        }
        self.query = read(id, cx).map(|(query, watch)| (id.to_owned(), query, watch));
    }

    pub(crate) fn query(&self) -> Option<&Query<R>> {
        self.query.as_ref().map(|(_, query, _)| query)
    }
}
