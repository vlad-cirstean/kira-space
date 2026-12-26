//! The Connections panel: header, search and the project tree.

use kira_ui::KiraStyle as _;
use kira_ui::Space;
use kira_ui::Width;
use kira_ui::controls::{clipped_tip, full_error};
use std::collections::HashSet;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, Empty, Entity, InteractiveElement as _, IntoElement, KeyDownEvent,
    ParentElement as _, Pixels, Point, Render, StatefulInteractiveElement as _, Styled as _,
    Subscription, Window, div,
};
use gpui_component::input::InputState;
use kira_core::behaviour::reorder::move_block_beside;
use kira_core::commands::{Commands, Registration};
use kira_core::dialogs::context_menu::{Entry, MenuItem};
use kira_core::mode::ModeStore;
use kira_core::shortcuts::{Shortcut, ShortcutId};
use kira_core::tabs::store::TabsStore;
use kira_core::text::t;
use kira_core::view::overlays::open_menu;
use kira_core::view::panel_search::{PanelSearch, panel_search};
use kira_core::view::tree_panel::{SearchField, TreePanel, header_button, tree_scope};
use kira_i18n::messages::catalog::{common, studio};
use kira_query::client::{self, Keep};
use kira_query::hub;
use kira_query::key::{Key, Prefix};
use kira_query::query::Query;
use kira_studio::Connections;
use kira_studio::objects::Uploads;
use kira_studio::tree::{Tree, TreeRow};
use kira_ui::controls::{
    AlertVariant, ButtonSize, ButtonVariant, Tone as ButtonTone, action_button, alert, empty_state,
};
use kira_ui::list::{ListHandle, ListRow, RowCtx, STICKY_MAX_ROWS};
use kira_ui::mark::{mark, text};
use kira_ui::overlay::point_popover;
use kira_ui::panel::{ToolbarKind, panel, toolbar};
use kira_ui::scale::Extent;
use kira_wire::bridge::CONNECTION_CONFIG_SERVICE_VIEW;
use kira_wire::channels::CONNECTION_CONFIG_CHANGED;
use kira_wire::connfiles::View;

use crate::datagrip::DatagripImport;
use crate::dialogs::Dialogs;
use crate::drag::DropAt;
use crate::menu::{self, Ctx};
use crate::row::{self, Under};

/// Draws the row at an index of the shown rows, or its pinned copy.
/// A row by index: the pinned copy, or the listed one with whether it is the tab stop.
type DrawRow = Rc<dyn Fn(usize, Option<bool>, &mut App) -> AnyElement>;

pub(crate) struct ProjectPanel {
    draw: Option<DrawRow>,
    ctx: Ctx,
    mode: Entity<ModeStore>,
    search: SearchField<Self>,
    list: ListHandle,
    /// Every connection file, for those that hold no connection.
    files: Option<Query<View>>,
    rows: Rc<Vec<TreeRow>>,
    /// The row whose failure is shown whole, and where.
    error: Option<(String, Point<Pixels>)>,
    /// New connection's chord, held while the panel's module is the shown one.
    new_chord: Option<Registration>,
    import: Entity<DatagripImport>,
    import_chord: Option<Registration>,
    drop: Option<DropAt>,
    _subscriptions: Vec<Subscription>,
}

impl ProjectPanel {
    pub(crate) fn new(
        dialogs: Entity<Dialogs>,
        import: Entity<DatagripImport>,
        mode: Entity<ModeStore>,
        tabs: Entity<TabsStore>,
        uploads: Entity<Uploads>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let tree = Tree::shared(cx);
        let connections = Connections::shared(cx);
        let (search, typed) = SearchField::new(
            window,
            cx,
            |this: &mut Self| &mut this.search,
            |this, query, cx| this.ctx.tree.update(cx, |t, cx| t.set_query(query, cx)),
        );
        let files = Key::new(CONNECTION_CONFIG_SERVICE_VIEW, &[(); 0])
            .ok()
            .map(|key| Query::new(&key, Keep::Idle, cx));
        let mut subscriptions = vec![
            cx.observe(&tree, |_, _, cx| cx.notify()),
            cx.observe(&connections, |_, _, cx| cx.notify()),
            cx.observe_in(&mode, window, |this, _, window, cx| {
                this.hold_chord(window, cx);
            }),
            typed,
            hub::subscribe(CONNECTION_CONFIG_CHANGED, cx, |_, cx| {
                client::invalidate(&Prefix::service("ConnectionConfigService"), cx);
            }),
        ];
        subscriptions.extend(files.as_ref().map(|q| q.observe(cx)));
        let mut panel = Self {
            ctx: Ctx {
                tree,
                connections,
                dialogs,
                tabs,
                uploads,
                window: window.window_handle().window_id(),
            },
            mode,
            search,
            list: ListHandle::keeping_scroll(),
            files,
            rows: Rc::default(),
            draw: None,
            error: None,
            new_chord: None,
            import_chord: None,
            drop: None,
            import,
            _subscriptions: subscriptions,
        };
        panel.hold_chord(window, cx);
        panel
    }

    fn hold_chord(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.mode.read(cx).active() != "studio" {
            self.new_chord = None;
            self.import_chord = None;
            return;
        }
        if self.import_chord.is_none() {
            let import = self.import.clone();
            self.import_chord = Some(Commands::register(
                window,
                ShortcutId::AppImport,
                move |_, cx| import.update(cx, |import, cx| import.choose(cx)),
                cx,
            ));
        }
        if self.new_chord.is_none() {
            let dialogs = self.ctx.dialogs.clone();
            self.new_chord = Some(Commands::register(
                window,
                ShortcutId::AppNew,
                move |_, cx| dialogs.update(cx, |d, cx| d.open_new(cx)),
                cx,
            ));
        }
    }

    fn row(&self, key: &str) -> Option<&TreeRow> {
        self.rows.iter().find(|r| r.key == key)
    }

    /// The pointer left `connection_id`'s row: its drop line goes.
    pub(crate) fn leave(&mut self, connection_id: &str, cx: &mut Context<Self>) {
        if self
            .drop
            .as_ref()
            .is_some_and(|d| d.connection_id == connection_id)
        {
            self.hover(None, cx);
        }
    }

    pub(crate) fn hover(&mut self, drop: Option<DropAt>, cx: &mut Context<Self>) {
        if self.drop != drop {
            self.drop = drop;
            cx.notify();
        }
    }

    /// Moves the dragged connection to where the drop line is.
    pub(crate) fn reorder(&mut self, dragged: &str, cx: &mut Context<Self>) {
        let Some(drop) = self.drop.take() else {
            return;
        };
        cx.notify();
        let ids: Vec<String> = self
            .ctx
            .connections
            .read(cx)
            .records()
            .iter()
            .map(|r| r.id.clone())
            .collect();
        let Some(next) = moved(&ids, dragged, &drop.connection_id, drop.after) else {
            return;
        };
        let task = self.ctx.connections.update(cx, |c, cx| c.reorder(next, cx));
        let (tree, id) = (self.ctx.tree.clone(), dragged.to_owned());
        cx.spawn(async move |_, cx| {
            if let Err(error) = task.await {
                tree.update(cx, |tree, cx| tree.report(&id, "", &error, cx));
            }
        })
        .detach();
    }

    /// Escape drops a drag without moving anything.
    fn cancel_drag(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.key == "escape" && cx.has_active_drag() {
            cx.stop_active_drag(window);
            cx.stop_propagation();
            self.drop = None;
            cx.notify();
        }
    }

    fn broken_files(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let view = self.files.as_ref()?.state(cx).data?;
        let broken: Vec<String> = view
            .files
            .iter()
            .filter(|f| f.problem.is_some() && f.id.is_empty())
            .map(|f| f.file.clone())
            .collect();
        if broken.is_empty() {
            return None;
        }
        let rows = broken.into_iter().map(|file| {
            let name = file.trim_end_matches(".yaml").to_owned();
            let label = t(
                cx,
                studio::PROJECT_TREE_UNREADABLE_STATUS,
                &[("name", name.into())],
            );
            let dialogs = self.ctx.dialogs.clone();
            let words = clipped_tip(format!("tree-connection-broken-{file}-name"), label.clone());
            let button = action_button(format!("tree-connection-broken-{file}"))
                .name(label)
                .content(div().min_w_0().child(words))
                .align_start()
                .icon("error")
                .variant(ButtonVariant::Link)
                .tone(ButtonTone::Error)
                .on_press(move |_, cx| dialogs.update(cx, |d, cx| d.open_file(&file, cx)));
            div().w_full().min_w_0().child(button).into_any_element()
        });
        Some(
            mark(
                "tree-connection-broken",
                div()
                    .flex()
                    .flex_col()
                    .pad(Space::S1)
                    .children(rows.collect::<Vec<_>>()),
            )
            .into_any_element(),
        )
    }

    /// The twisty, and Right and Left on a row.
    pub(crate) fn toggle(&mut self, key: &str, _: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.row(key).cloned() else {
            return;
        };
        self.ctx.tree.update(cx, |tree, cx| {
            if row.kind == "group" {
                tree.toggle_group(&row.connection_id, &row.path, cx);
            } else if row.expanded {
                tree.collapse(&row.connection_id, &row.path, cx);
            } else {
                tree.expand(&row.connection_id, &row.path, cx).detach();
            }
        });
    }

    pub(crate) fn show_error(&mut self, key: &str, at: Point<Pixels>, cx: &mut Context<Self>) {
        self.error = Some((key.to_owned(), at));
        cx.notify();
    }

    fn under(connections: &Connections, unreadable: &HashSet<String>, row: &TreeRow) -> Under {
        let record = connections.record(&row.connection_id);
        let state = connections.state(&row.connection_id);
        let status = connections.status(&row.connection_id).to_owned();
        let status_detail = state.and_then(|s| {
            if status == "error" {
                s.error.clone()
            } else {
                s.server_version.clone()
            }
        });
        Under {
            colour: record.map(|r| r.color.clone()).unwrap_or_default(),
            engine: record.map(|r| r.kind.clone()).unwrap_or_default(),
            status,
            status_detail,
            unreadable: unreadable.contains(&row.connection_id),
            draggable: false,
            drop_after: None,
        }
    }

    fn tree(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let (shown, query, selected) = {
            let tree = self.ctx.tree.read(cx);
            (
                tree.rows(self.ctx.connections.read(cx)),
                tree.query().to_owned(),
                tree.selected().map(str::to_owned),
            )
        };
        self.rows = Rc::new(shown.rows);
        if let Some(key) = self.ctx.tree.update(cx, |t, _| t.take_scroll_to()) {
            self.list.reveal(key);
        }
        let list_rows: Vec<ListRow> = self
            .rows
            .iter()
            .map(|r| {
                let mut row = ListRow::new(r.key.clone(), "tree-row");
                row.label = Some(r.name.clone().into());
                row.depth = r.depth;
                row.has_children = r.has_children;
                row.expanded = r.expanded;
                row
            })
            .collect();

        let unreadable: HashSet<String> = self
            .files
            .as_ref()
            .and_then(|q| q.state(cx).data)
            .map(|view| {
                view.files
                    .iter()
                    .filter(|f| f.problem.is_some() && !f.id.is_empty())
                    .map(|f| f.id.clone())
                    .collect()
            })
            .unwrap_or_default();
        // A search shows a subset, so a move would have no clear meaning.
        // Read off the field, not the tree: its query lags behind the typing.
        let draggable = self.search.input.read(cx).value().trim().is_empty();
        let drop = self.drop.clone().filter(|_| cx.has_active_drag());
        let weak = cx.weak_entity();
        let (rows, connections) = (self.rows.clone(), self.ctx.connections.clone());
        let list = self.list.clone();
        let draw: DrawRow = {
            let selected = selected.clone();
            Rc::new(move |index: usize, listed: Option<bool>, cx: &mut App| {
                let Some(row) = rows.get(index) else {
                    return Empty.into_any_element();
                };
                let mut under = Self::under(connections.read(cx), &unreadable, row);
                under.draggable = draggable;
                under.drop_after = drop
                    .as_ref()
                    .filter(|d| row.kind == "connection" && d.connection_id == row.connection_id)
                    .map(|d| d.after);
                let on = selected.as_deref() == Some(row.key.as_str());
                let focus = listed.map(|stop| list.row_focus(&row.key, stop, cx));
                row::render(row, &under, &query, on, &weak, focus.as_ref(), cx)
            })
        };
        self.draw = Some(draw.clone());
        let row =
            move |at: RowCtx, _: &mut Window, cx: &mut App| draw(at.index, Some(at.active), cx);
        let mut view = tree_scope("tree-list", list_rows, row, self, cx)
            .capture_key_down(cx.listener(Self::cancel_drag));
        if shown.incomplete {
            view = view.child(mark(
                "search-incomplete-note",
                alert(AlertVariant::Info).child(text(t(
                    cx,
                    studio::PROJECT_TREE_SEARCH_INCOMPLETE_BODY,
                    &[],
                ))),
            ));
        }
        view.into_any_element()
    }

    fn popover(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (key, at) = self.error.clone()?;
        let message = self.row(&key)?.error.clone()?;
        let close = cx.listener(|this, _: &(), _, cx| {
            this.error = None;
            cx.notify();
        });
        let close = Rc::new(close);
        let dismiss = close.clone();
        let copied = message.clone();
        Some(
            point_popover("error-popover", at)
                .width(f32::from(Width::W96.px()))
                .flush(true)
                .on_close(move |window, cx| dismiss(&(), window, cx))
                .child(
                    div()
                        .id("error-popover-body")
                        .max_h(Extent::H50.px())
                        .overflow_y_scroll()
                        .pad(Space::S3)
                        .child(full_error(message)),
                )
                .child(
                    toolbar()
                        .kind(ToolbarKind::Footer)
                        .child(
                            action_button("error-popover-copy")
                                .label(t(cx, common::ACTION_COPY_LABEL, &[]))
                                .icon("copy")
                                .variant(ButtonVariant::Toolbar)
                                .size(ButtonSize::Kira)
                                .on_press(move |_, cx| {
                                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                                        copied.clone(),
                                    ));
                                }),
                        )
                        .child(
                            action_button("error-popover-close")
                                .label(t(cx, common::ACTION_CLOSE_LABEL, &[]))
                                .icon("close")
                                .variant(ButtonVariant::Toolbar)
                                .size(ButtonSize::Kira)
                                .on_press(move |window, cx| close(&(), window, cx)),
                        ),
                )
                .into_any_element(),
        )
    }
}

/// `ids` with `dragged` next to `target`, or `None` when that changes nothing.
fn moved(ids: &[String], dragged: &str, target: &str, after: bool) -> Option<Vec<String>> {
    let next = move_block_beside(ids, &[dragged.to_owned()], target, after);
    (next != ids).then_some(next)
}

impl TreePanel for ProjectPanel {
    const STICKY: usize = STICKY_MAX_ROWS;

    fn sticky_row(&mut self, index: usize, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let row = self.draw.as_ref().map(|draw| draw(index, None, cx));
        // Its own id scope: the row's ids repeat those of the row in the list.
        div()
            .id("tree-pinned")
            .size_full()
            .children(row)
            .into_any_element()
    }

    kira_core::tree_row_keys!();

    fn select(&mut self, key: &str, _: &mut Window, cx: &mut Context<Self>) {
        self.ctx.tree.update(cx, |t, cx| t.select(key, cx));
    }

    fn focused(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.select(key, window, cx);
    }

    /// Double click and Enter: open a tab, else expand or collapse.
    fn open(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.row(key).cloned() else {
            return;
        };
        match menu::tab_kind(&self.ctx, &row, cx).filter(|_| row.kind != "group") {
            Some(kind) => {
                menu::open(&self.ctx, kind, &row.connection_id, &row.path, true, cx);
            }
            None if row.has_children => self.toggle(key, window, cx),
            None => {}
        }
    }

    fn set_open(&mut self, key: &str, _: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.toggle(key, window, cx);
    }

    fn row_menu(
        &mut self,
        key: &str,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(row) = self.row(key).cloned() else {
            return;
        };
        self.ctx.tree.update(cx, |t, cx| t.select(key, cx));
        // A relation's menu lists its saved filters: read before it opens.
        let relation = matches!(row.kind.as_str(), "table" | "view" | "matview");
        let load = relation.then(|| {
            self.ctx.tree.update(cx, |t, cx| {
                t.load_saved_queries(&row.connection_id, &row.path, cx)
            })
        });
        let Some(load) = load else {
            let items = menu::for_row(&self.ctx, &row, window.window_handle(), cx);
            open_menu(window, at, items, cx);
            return;
        };
        cx.spawn_in(window, async move |this, cx| {
            load.await;
            this.update_in(cx, |this, window, cx| {
                let items = menu::for_row(&this.ctx, &row, window.window_handle(), cx);
                open_menu(window, at, items, cx);
            })
            .ok();
        })
        .detach();
    }

    fn background_menu(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let dialogs = self.ctx.dialogs.clone();
        let (tree, connections) = (self.ctx.tree.clone(), self.ctx.connections.clone());
        let label = t(
            cx,
            studio::PROJECT_CONNECTION_DIALOG_NEW_CONNECTION_TITLE,
            &[],
        );
        let items = vec![
            MenuItem::action(
                Entry::new("new-connection", label, "add"),
                Some(ShortcutId::AppNew),
                false,
                move |cx| dialogs.update(cx, |d, cx| d.open_new(cx)),
            ),
            MenuItem::item(
                Entry::new(
                    "refresh-all",
                    t(cx, common::REFRESH_ALL_LABEL, &[]),
                    "refresh",
                ),
                move |cx| {
                    let ids: Vec<String> = connections
                        .read(cx)
                        .records()
                        .iter()
                        .map(|r| r.id.clone())
                        .collect();
                    tree.update(cx, |tree, cx| {
                        for id in ids {
                            tree.refresh_connection(&id, cx);
                        }
                    });
                },
            ),
            menu::collapse_all(&self.ctx.tree, cx),
        ];
        open_menu(window, at, items, cx);
    }

    /// The tree's chords, bound in the tree's key context.
    fn chord(&mut self, chord: &Shortcut, window: &mut Window, cx: &mut Context<Self>) {
        let key = self
            .list
            .active()
            .map(|k| k.to_string())
            .or_else(|| self.ctx.tree.read(cx).selected().map(str::to_owned));
        let Some(row) = key.and_then(|k| self.row(&k).cloned()) else {
            cx.propagate();
            return;
        };
        if chord.id == ShortcutId::TreeOpen {
            self.open(&row.key, window, cx);
            return;
        }
        let items = menu::for_row(&self.ctx, &row, window.window_handle(), cx);
        if !kira_core::dialogs::context_menu::run_shortcut(&items, chord.id, cx) {
            cx.propagate();
        }
    }
}

impl PanelSearch for ProjectPanel {
    fn search_input(&self) -> &Entity<InputState> {
        &self.search.input
    }

    fn show_field(&mut self, cx: &mut Context<Self>) -> bool {
        if self.ctx.connections.read(cx).records().is_empty() {
            return false;
        }
        self.search.shown = true;
        true
    }

    fn typed(&mut self, value: &str, cx: &mut Context<Self>) {
        self.ctx.tree.update(cx, |t, cx| t.set_query(value, cx));
    }
}

impl Render for ProjectPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let empty = self.ctx.connections.read(cx).records().is_empty();
        let add_label = t(
            cx,
            studio::PROJECT_CONNECTION_DIALOG_NEW_CONNECTION_TITLE,
            &[],
        );
        let toggle = cx.listener(|this, _: &(), window, cx| {
            let searchable = !this.ctx.connections.read(cx).records().is_empty();
            this.search.toggle(searchable, window, cx);
            if !this.search.shown {
                this.ctx.tree.update(cx, |t, cx| t.set_query("", cx));
            }
            cx.notify();
        });
        let dialogs = self.ctx.dialogs.clone();
        let body = if empty {
            empty_state(t(cx, studio::PROJECT_PANEL_EMPTY_EMPTY, &[]))
                .icon("database")
                .fill(true)
                .into_any_element()
        } else {
            let mut column = div().flex().flex_col().size_full();
            column = column.children(self.search.field("tree-search", cx));
            column
                .child(div().flex_1().min_h_0().child(self.tree(cx)))
                .into_any_element()
        };
        let popover = self.popover(cx);
        let body = div()
            .flex()
            .flex_col()
            .size_full()
            .child(div().flex_1().min_h_0().child(body))
            .children(self.broken_files(cx));
        panel_search(div().size_full(), cx)
            .child(
                panel(
                    "connections-panel",
                    t(cx, common::MODULE_CONNECTIONS_LABEL, &[]),
                )
                .action(
                    self.search
                        .button(cx)
                        .on_press(move |window, cx| toggle(&(), window, cx)),
                )
                .action(
                    header_button(
                        "add-connection",
                        "add",
                        add_label,
                        Some(ShortcutId::AppNew),
                        cx,
                    )
                    .on_press(move |_, cx| dialogs.update(cx, |d, cx| d.open_new(cx))),
                )
                .body(body),
            )
            .children(popover)
    }
}
