//! A live listing of one connection behind a search field.

use std::rc::Rc;

use gpui::{AppContext as _, Context, Entity, SharedString, Subscription, Window};
use gpui_component::input::InputState;
use kira_query::query::Query;

use crate::file_dialog::FileDialog;

pub(crate) struct Listed<R: 'static> {
    pub(crate) search: Entity<InputState>,
    query: Option<(String, Query<R>, Subscription)>,
}

impl<R: 'static> Listed<R> {
    pub(crate) fn new(
        placeholder: SharedString,
        subscriptions: &mut Vec<Subscription>,
        window: &mut Window,
        cx: &mut Context<FileDialog>,
    ) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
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

/// What the last inputs derived, so a render only derives again after one of them moved.
pub(crate) struct Memo<K, V>(Option<(K, Rc<V>)>);

impl<K: PartialEq, V> Memo<K, V> {
    pub(crate) fn held(&self, key: &K) -> Option<Rc<V>> {
        self.0
            .as_ref()
            .filter(|(held, _)| held == key)
            .map(|(_, value)| value.clone())
    }

    pub(crate) fn keep(&mut self, key: K, value: V) -> Rc<V> {
        let value = Rc::new(value);
        self.0 = Some((key, value.clone()));
        value
    }
}

impl<K, V> Default for Memo<K, V> {
    fn default() -> Self {
        Self(None)
    }
}
