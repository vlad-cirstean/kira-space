//! What the views that show one engine page at a time share: reading, counting, reconnecting,
//! their toolbar buttons and their row list.

use kira_ui::controls::error_alert;
use kira_ui::controls::tool_button;
use std::rc::Rc;

use gpui::prelude::*;
use gpui::{
    AnyElement, App, Context, Entity, FocusHandle, InteractiveElement, SharedString, Subscription,
    Task, Window, div,
};
use kira_core::clock::Clock;
use kira_core::commands::Registration;
use kira_core::dialogs::context_menu::MenuItem;
use kira_core::settings::SettingsStore;
use kira_core::shortcuts::{ShortcutId, chord};
use kira_core::tabs::{TabIcon, TabKind};
use kira_core::view::overlays::open_menu;
use kira_core::view::tree_panel::row_height;
use kira_i18n::Translator;
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::Connections;
use kira_studio::data::{self, Read, Scope};
use kira_studio::engine::EngineError;
use kira_studio::page::{Page, PagePosition};
use kira_studio::tab_requests::{self, TabRequest};
use kira_studio::tree::reveal_menu;
use kira_studio::view_op::{Failed, PagedState, Status};
use kira_ui::Mark;
use kira_ui::controls::{ActionButton, ButtonVariant, Tone, action_button};
use kira_ui::list::{ListHandle, ListRow, RowCtx, virtual_list};
use kira_ui::overlay::tooltip_card;
use kira_ui::table::Cell;
use kira_ui::timer::Interval;
use kira_ui::tokens::colours;
use kira_wire::Json;
use kira_wire::model::TabRecord;

use crate::filter_history::HistoryHost;
use crate::find::{self, Find, FindHost};
use crate::view::{self, say};
use kira_core::view::run_state::observe_ops;

/// What every page view holds besides its page.
pub(crate) struct Chrome {
    pub refresh_key: Option<Registration>,
    pub find_key: Option<Registration>,
    /// Dropping it stops waiting for the reply.
    pub loading: Option<Task<()>>,
    pub counting: Option<Task<()>>,
    pub reconnecting: bool,
    /// The session the shown page was read under.
    pub read_in: Option<i64>,
    pub tr: Translator,
    pub tick: Option<Interval>,
    /// Takes the focus of a click on nothing focusable, so a filter box blurs.
    pub root_focus: FocusHandle,
}

impl Chrome {
    pub(crate) fn new(cx: &mut App) -> Self {
        Self {
            refresh_key: None,
            find_key: None,
            loading: None,
            counting: None,
            reconnecting: false,
            read_in: None,
            tr: Translator::new(Clock::locale(cx).clone()),
            tick: None,
            root_focus: cx.focus_handle(),
        }
    }
}

/// The find and refresh shortcuts of a view, held while it draws as a tab.
pub(crate) fn keys<H: FindHost + PageHost>(
    view: &mut H,
    tab: bool,
    window: &mut Window,
    cx: &mut Context<H>,
) {
    let find = tab.then(|| view::command(ShortcutId::ViewFind, toggle_find, window, cx));
    let refresh = tab.then(|| {
        view::command(
            ShortcutId::ViewRefresh,
            |view: &mut H, _, cx| view.refresh(cx),
            window,
            cx,
        )
    });
    let chrome = view.chrome();
    chrome.find_key = find;
    chrome.refresh_key = refresh;
}

/// A read of the view's whole object at `$cursor`, marked as its running one.
macro_rules! whole_read {
    ($view:ident, $cursor:expr) => {
        kira_studio::data::Read {
            op_id: $view.state.begin(),
            tab_id: $view.tab_id.clone(),
            connection_id: $view.connection_id.clone(),
            path: $view.path.clone(),
            projection: None,
            filter: None,
            sort: None,
            page_size: $view.page_size,
            cursor: $cursor,
        }
    };
}
pub(crate) use whole_read;

/// The fields a [`PageHost`] keeps, under their own names.
macro_rules! page_fields {
    () => {
        fn connection(&self) -> &str {
            &self.connection_id
        }

        fn paged_state(&mut self) -> &mut kira_studio::view_op::PagedState {
            &mut self.state
        }

        fn chrome(&mut self) -> &mut crate::paged::Chrome {
            &mut self.chrome
        }

        fn read_in(&self) -> Option<i64> {
            self.chrome.read_in
        }
    };
}
pub(crate) use page_fields;

/// [`PageHost`] over a view that steps from page to page and keeps the shown one in `$page`.
macro_rules! turned_host {
    ($page:ident, $($path:ident).+) => {
        fn reload(&mut self, cx: &mut Context<Self>) {
            let path = self.$($path).+.clone();
            self.invalidated(&path, cx, |view, cx| view.load_here(cx));
        }

        fn has_page(&self) -> bool {
            self.$page.is_some()
        }

        fn load_if_due(&mut self, cx: &mut Context<Self>) {
            if self.due(cx) {
                self.load(Move::to(self.page_index, self.page_size), cx);
            }
            cx.notify();
        }
    };
}
pub(crate) use turned_host;

/// The index and size of a [`TurnedPages`] view.
macro_rules! turned_fields {
    () => {
        fn page_index(&mut self) -> &mut i64 {
            &mut self.page_index
        }
    };
}
pub(crate) use turned_fields;

/// A page reply of a kind the view does not show.
pub(crate) fn unexpected(page: &Page) -> EngineError {
    EngineError {
        code: String::new(),
        message: format!("unexpected {} page", page.kind()),
        details: None,
    }
}

pub(crate) trait PageHost: Sized + 'static {
    fn connection(&self) -> &str;
    fn paged_state(&mut self) -> &mut PagedState;
    fn chrome(&mut self) -> &mut Chrome;
    fn read_in(&self) -> Option<i64>;
    /// Reads the shown position again.
    fn load_here(&mut self, cx: &mut Context<Self>);
    /// Drops the cached results of the view's object, then reads it again.
    fn reload(&mut self, cx: &mut Context<Self>);
    fn has_page(&self) -> bool;
    fn load_if_due(&mut self, cx: &mut Context<Self>);

    /// The shown page no longer reflects a live connection.
    fn stale(&self, cx: &mut App) -> bool {
        self.has_page() && view::outdated(self.connection(), self.read_in(), cx)
    }

    /// Applies the position of a page that landed and stamps its session. `false`: a newer read
    /// superseded it.
    fn accept(&mut self, op_id: &str, position: &PagePosition, cx: &mut App) -> bool {
        if !self.paged_state().apply(op_id, position) {
            return false;
        }
        let session = view::session(self.connection(), cx);
        self.chrome().read_in = session;
        true
    }

    /// Refresh: reloads over a live connection, else connects again.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        if view::connected(self.connection(), cx) {
            self.reload(cx);
        } else {
            self.reconnect(cx);
        }
    }

    /// A live connection and no page yet, read or being read.
    fn due(&mut self, cx: &mut App) -> bool {
        let idle = self.paged_state().status == Status::Idle;
        idle && !self.has_page()
            && self.chrome().loading.is_none()
            && view::connected(self.connection(), cx)
    }

    /// Sends `read` and hands its reply to `landed`.
    fn send_read(
        &mut self,
        read: &Read,
        cx: &mut Context<Self>,
        landed: impl FnOnce(&mut Self, Result<Page, EngineError>, &mut Context<Self>) + 'static,
    ) {
        let reply = data::read(read, cx);
        self.chrome().loading = Some(cx.spawn(async move |this, cx| {
            let reply = reply.await;
            this.update(cx, |view, cx| {
                // Cleared first: `landed` may start the next read.
                view.chrome().loading = None;
                landed(view, reply, cx);
            })
            .ok();
        }));
        cx.notify();
    }

    fn send_count(
        &mut self,
        tab_id: &str,
        path: &str,
        filter: Option<&str>,
        cx: &mut Context<Self>,
    ) {
        let (stamp, refresh) = self.paged_state().begin_count();
        let connection = self.connection().to_owned();
        let reply = data::count(tab_id, &connection, path, filter, refresh, cx);
        self.chrome().counting = Some(cx.spawn(async move |this, cx| {
            let reply = reply.await;
            this.update(cx, |view, cx| {
                view.paged_state().apply_count(stamp, reply);
                view.chrome().counting = None;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    /// Records a failed read. `true`: the page still shown is the one before.
    fn settle(&mut self, op_id: &str, error: Option<EngineError>) -> bool {
        error.is_some_and(|error| self.paged_state().fail(op_id, error) != Failed::Superseded)
    }

    fn stop(&mut self, cx: &mut Context<Self>) {
        if let Some(op_id) = self.paged_state().op_id.clone() {
            data::cancel(&op_id, cx);
        }
    }

    /// Drops the cached results of `path`, then runs `next`.
    fn invalidated(
        &mut self,
        path: &str,
        cx: &mut Context<Self>,
        next: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
    ) {
        let dropped = data::invalidate(self.connection(), path, None::<Scope>, cx);
        cx.spawn(async move |this, cx| {
            // A failed invalidation shows as the read's own error, or not at all.
            dropped.await.ok();
            this.update(cx, next).ok();
        })
        .detach();
    }

    fn reconnect(&mut self, cx: &mut Context<Self>) {
        let id = self.connection().to_owned();
        view::reconnect(&id, reconnecting::<Self>, Self::reconnected, self, cx);
    }

    fn reconnected(&mut self, result: Result<(), String>, cx: &mut Context<Self>) {
        match result {
            Ok(()) => {
                // A connect can answer without a connection: the page and its strip stay.
                if !view::connected(self.connection(), cx) {
                    return;
                }
                if self.has_page() {
                    self.load_here(cx);
                    return;
                }
                // The connections observer may have started the read already.
                if self.chrome().loading.is_none() {
                    self.paged_state().status = Status::Idle;
                }
                self.load_if_due(cx);
            }
            Err(error) => {
                let state = self.paged_state();
                state.status = Status::Error;
                state.error = Some(EngineError {
                    code: String::new(),
                    message: error,
                    details: None,
                });
            }
        }
    }
}

/// A page view that steps through its pages: a failed step keeps the page shown, and its index.
pub(crate) trait TurnedPages: PageHost {
    fn page_index(&mut self) -> &mut i64;
    /// Takes the page `op_id` asked for; one of another kind comes back.
    fn show_page(
        &mut self,
        op_id: &str,
        page: Page,
        cx: &mut Context<Self>,
    ) -> Result<(), Box<Page>>;
    fn save_view(&mut self, cx: &mut Context<Self>);
    /// Runs last, with whether the page arrived. A read may start here.
    fn turned(&mut self, _landed: bool, _cx: &mut Context<Self>) {}

    /// Sends `read`; `before` is the page index it leaves.
    fn turn_page(&mut self, read: &Read, before: i64, cx: &mut Context<Self>) {
        let op_id = read.op_id.clone();
        self.send_read(read, cx, move |view, reply, cx| {
            let error = match reply.map(|page| view.show_page(&op_id, page, cx)) {
                Ok(Ok(())) => None,
                Ok(Err(other)) => Some(unexpected(&other)),
                Err(error) => Some(error),
            };
            let landed = error.is_none();
            if view.settle(&op_id, error) {
                *view.page_index() = before;
            }
            view.save_view(cx);
            cx.notify();
            view.turned(landed, cx);
        });
    }
}

/// Runs what the tab's other panels asked of the view; `shape` takes a column request.
pub(crate) fn take_requests<V: HistoryHost>(
    view: &mut V,
    tab_id: &str,
    count: fn(&mut V, &mut Context<V>),
    shape: fn(&mut V, TabRequest, &mut Window, &mut Context<V>),
    window: &mut Window,
    cx: &mut Context<V>,
) {
    for asked in tab_requests::take(tab_id, cx) {
        match asked {
            TabRequest::Count => count(view, cx),
            TabRequest::Apply { filter, sort } => view.apply(filter, sort, window, cx),
            asked @ (TabRequest::Project(_) | TabRequest::Sort(_)) => {
                shape(view, asked, window, cx)
            }
        }
    }
}

/// What every page view follows: its connection, its find box, the settings and the op log.
pub(crate) fn follow<H: PageHost + FindHost>(
    find: &Find,
    window: &mut Window,
    cx: &mut Context<H>,
) -> Vec<Subscription> {
    let connections = Connections::shared(cx);
    let mut subscriptions = vec![
        cx.observe(&connections, |view, _, cx| view.load_if_due(cx)),
        find.subscribe(window, cx),
        SettingsStore::observe(cx),
    ];
    subscriptions.extend(observe_ops(cx));
    subscriptions
}

fn reconnecting<H: PageHost>(view: &mut H) -> &mut bool {
    &mut view.chrome().reconnecting
}

/// The button that opens and closes the search over the loaded page.
pub(crate) fn search_toggle<H: FindHost>(
    id: &'static str,
    open: bool,
    cx: &mut Context<H>,
) -> ActionButton {
    let label = say(studio::COMMON_SEARCH_PAGE_LABEL, cx);
    tool_button(id, "search", label.clone())
        .pressed(open)
        .tooltip(tooltip_card(label).shortcut(chord(ShortcutId::ViewFind, cx)))
        .on_press(press(cx, toggle_find))
}

/// Runs `run` on the view of `cx` when a control is pressed.
pub(crate) fn press<V: 'static>(
    cx: &mut Context<V>,
    run: fn(&mut V, &mut Window, &mut Context<V>),
) -> impl Fn(&mut Window, &mut App) + 'static + use<V> {
    let view = cx.entity();
    move |window, cx| view.update(cx, |view, cx| run(view, window, cx))
}

pub(crate) fn toggle_find<H: FindHost>(view: &mut H, window: &mut Window, cx: &mut Context<H>) {
    if view.find().open {
        find::close(view, window, cx);
    } else {
        find::open(view, window, cx);
    }
}

/// The focus a drawn row holds: `stop` is the list's roving stop.
pub(crate) struct RowStop {
    pub stop: bool,
    pub focus: FocusHandle,
}

impl RowStop {
    pub(crate) fn of(list: &ListHandle, key: &str, row: RowCtx, cx: &App) -> Self {
        Self {
            stop: row.active,
            focus: list.row_focus(key, row.active, cx),
        }
    }

    pub(crate) fn mark<E: InteractiveElement>(&self, mark: Mark<E>) -> Mark<E> {
        let tabindex = if self.stop { "0" } else { "-1" };
        mark.focus(&self.focus).data("tabindex", tabindex)
    }
}

/// What the row list of a page view does with a row of the page.
pub(crate) struct RowActs<V> {
    pub draw: fn(&V, usize, &RowStop, &Entity<V>, &App) -> AnyElement,
    pub select: fn(&mut V, usize, &mut Context<V>),
    /// The keys or a Tab brought the focus to the row, which the web's lists take as selection.
    pub moved: fn(&mut V, usize, &mut Context<V>),
    pub menu: fn(&mut V, usize, &mut Window, &mut Context<V>) -> Vec<MenuItem>,
}

/// The virtual list over the `drawn` page rows.
pub(crate) fn row_list<V: 'static>(
    id: &'static str,
    testid: &'static str,
    drawn: Vec<usize>,
    handle: &ListHandle,
    acts: RowActs<V>,
    cx: &mut Context<V>,
) -> AnyElement {
    let drawn = Rc::new(drawn);
    let rows: Vec<ListRow> = drawn
        .iter()
        .map(|row| ListRow::new(row.to_string(), testid))
        .collect();
    let view = cx.entity();
    let render = {
        let (view, drawn, list) = (view.clone(), drawn.clone(), handle.clone());
        move |row: RowCtx, _: &mut Window, cx: &mut App| {
            let at = drawn[row.index];
            let stop = RowStop::of(&list, &at.to_string(), row, cx);
            (acts.draw)(view.read(cx), at, &stop, &view, cx)
        }
    };
    let on_row = |act: fn(&mut V, usize, &mut Context<V>)| {
        let (view, drawn) = (view.clone(), drawn.clone());
        move |index: usize, _: &mut Window, cx: &mut App| {
            view.update(cx, |view, cx| act(view, drawn[index], cx));
        }
    };
    let (select, moved, focused) = (on_row(acts.select), on_row(acts.moved), on_row(acts.moved));
    let menu = move |index: usize, at, window: &mut Window, cx: &mut App| {
        let items = view.update(cx, |view, cx| (acts.menu)(view, drawn[index], window, cx));
        open_menu(window, at, items, cx);
    };
    virtual_list(id, rows, row_height(cx), render)
        .handle(handle)
        .on_select(select)
        .on_move(moved)
        .on_row_focus(focused)
        .on_menu(menu)
        .into_any_element()
}

/// The Refresh button of a toolbar, with its shortcut on the tooltip.
pub(crate) fn refresh_button(id: &'static str, disabled: bool, cx: &App) -> ActionButton {
    let label = view::say(common::ACTION_REFRESH_LABEL, cx);
    tool_button(id, "refresh", label.clone())
        .tooltip(tooltip_card(label).shortcut(chord(ShortcutId::ViewRefresh, cx)))
        .disabled(disabled)
}

/// A Stop button, red while a read runs.
pub(crate) fn halt_button(id: &'static str, loading: bool, cx: &App) -> ActionButton {
    let label = view::say(common::ACTION_STOP_LABEL, cx);
    let stop = tool_button(id, "debug-stop", label).disabled(!loading);
    if loading {
        stop.tone(Tone::Error)
    } else {
        stop
    }
}

/// The Stop button of a paged view's toolbar.
pub(crate) fn stop_button<H: PageHost>(
    id: &'static str,
    loading: bool,
    cx: &mut Context<H>,
) -> ActionButton {
    halt_button(id, loading, cx).on_press(press(cx, |view: &mut H, _, cx| view.stop(cx)))
}

/// The exact-count button of a toolbar: red once a count failed, amber while the count is stale.
pub(crate) fn count_button(
    id: &'static str,
    tip: SharedString,
    failed: bool,
    stale: bool,
) -> ActionButton {
    let count = tool_button(id, "symbol-number", tip);
    if failed {
        count.tone(Tone::Error)
    } else if stale {
        count.tone(Tone::Warn)
    } else {
        count
    }
}

/// The error strips under a toolbar, for the messages there are.
pub(crate) fn error_strips<const N: usize>(
    errors: [(&'static str, Option<String>); N],
) -> impl Iterator<Item = gpui::Div> {
    errors.into_iter().filter_map(|(testid, message)| {
        let strip = error_alert(testid, Some(message?)).strip();
        Some(div().children(strip))
    })
}

/// The find methods of a view whose rows are a [`row_list`], searched cell by cell.
macro_rules! list_find {
    () => {
        fn find_rows(&self) -> Option<usize> {
            self.shown.as_ref().map(|p| p.row_count)
        }

        fn find_position(&self, row: usize, column: usize) -> Option<(usize, usize)> {
            Some((row, column))
        }

        fn find_reveal(&mut self, row: usize, _: usize, cx: &mut Context<Self>) {
            self.list.reveal(row.to_string());
            cx.notify();
        }

        fn find_focus(&self, window: &mut Window, cx: &mut Context<Self>) {
            self.chrome.root_focus.clone().focus(window, cx);
        }

        fn find_redraw(&mut self, _: bool, cx: &mut Context<Self>) {
            cx.notify();
        }
    };
}
pub(crate) use list_find;

/// The tab kind of a tree node read a page at a time.
pub(crate) struct NodeKind {
    pub kind: &'static str,
    pub icon: &'static str,
    /// The saved state from what was stored; `Null` gives the default.
    pub parse: fn(&Json) -> Json,
    /// The state of a copy of the tab, back at page one.
    pub duplicate: fn(&Json) -> Json,
}

impl TabKind for NodeKind {
    fn kind(&self) -> &'static str {
        self.kind
    }

    fn parse(&self, stored: Json) -> Option<Json> {
        Some((self.parse)(&stored))
    }

    fn default_state(&self) -> Json {
        (self.parse)(&Json::Null)
    }

    fn duplicate(&self, tab: &TabRecord) -> Json {
        (self.duplicate)(&tab.state)
    }

    view::node_tab_methods!();

    fn drop_resources(&self, _: &str, _: &mut App) {}

    fn icon(&self, tab: &TabRecord, _cx: &App) -> TabIcon {
        // An S3 object opens in the key/value view; its tab keeps the file glyph.
        TabIcon::Named(match kira_studio::path::tail(&tab.path) {
            Some(("object", _)) => "file".into(),
            _ => self.icon.into(),
        })
    }

    fn module(&self) -> Option<&'static str> {
        Some("studio")
    }
}

/// A match cell, tinted for the find bar.
pub(crate) fn found(cell: Cell, matched: Option<bool>) -> Cell {
    match matched {
        Some(true) => cell
            .ground(colours::SEARCH_MATCH_CURRENT.hsla())
            .ink(colours::BG),
        Some(false) => cell.ground(kira_ui::search_match()),
        None => cell,
    }
}

/// The next-page button of a toolbar.
pub(crate) fn next_button<H: PageHost>(
    id: &'static str,
    has_more: bool,
    next: fn(&mut H, &mut Window, &mut Context<H>),
    cx: &mut Context<H>,
) -> ActionButton {
    let label = view::say(common::ACTION_NEXT_PAGE_LABEL, cx);
    tool_button(id, "arrow-right", label)
        .disabled(!has_more)
        .on_press(press(cx, next))
}

/// A Save button that waits while a save runs.
pub(crate) fn save_button(id: &'static str, saving: bool, cx: &App) -> ActionButton {
    action_button(id)
        .label(view::say(common::ACTION_SAVE_LABEL, cx))
        .variant(ButtonVariant::Toolbar)
        .disabled(saving)
}
