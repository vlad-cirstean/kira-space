//! The Connections panel: header, search and the project tree.

use std::collections::HashSet;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    KeyDownEvent, MouseButton, ParentElement as _, Pixels, Point, Render, SharedString,
    Styled as _, Subscription, Window, div, px,
};
use gpui_component::input::{InputEvent, InputState};
use kira_core::behaviour::reorder::move_block_beside;
use kira_core::commands::{Commands, Registration};
use kira_core::mode::ModeStore;
use kira_core::settings::SettingsStore;
use kira_core::shortcuts::{Scope, Shortcut, ShortcutId, chord};
use kira_core::tabs::store::TabsStore;
use kira_core::text::t;
use kira_core::view::overlays::{OverlayRegistry, open_menu};
use kira_core::view::panel_search::{PanelSearch, panel_search};
use kira_i18n::messages::catalog::{common, studio};
use kira_query::client::{self, Keep};
use kira_query::hub;
use kira_query::key::{Key, Prefix};
use kira_query::query::Query;
use kira_studio::Connections;
use kira_studio::tree::{Tree, TreeRow};
use kira_ui::controls::{
    AlertVariant, ButtonSize, ButtonVariant, action_button, alert, empty_state,
};
use kira_ui::forms::search_field;
use kira_ui::list::{ListHandle, ListRow, virtual_list};
use kira_ui::mark::{mark, text};
use kira_ui::overlay::point_popover;
use kira_ui::overlay::tooltip_card;
use kira_ui::panel::panel;
use kira_ui::style::Density;
use kira_ui::timer::Debounce;
use kira_ui::tokens::{colours, lengths};
use kira_wire::bridge::CONNECTION_CONFIG_SERVICE_VIEW;
use kira_wire::channels::CONNECTION_CONFIG_CHANGED;
use kira_wire::connfiles::View;

use crate::datagrip::DatagripImport;
use crate::dialogs::Dialogs;
use crate::drag::DropAt;
use crate::menu::{self, Ctx};
use crate::row::{self, Under};

const SEARCH_DEBOUNCE: Duration = Duration::from_millis(150);

pub(crate) struct ProjectPanel {
    ctx: Ctx,
    mode: Entity<ModeStore>,
    search: Entity<InputState>,
    show_search: bool,
    debounce: Debounce<Self>,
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
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let tree = Tree::shared(cx);
        let connections = Connections::shared(cx);
        let confirm =
            OverlayRegistry::of(window.window_handle().window_id(), cx).map(|o| o.confirm);
        let search = cx.new(|cx| InputState::new(window, cx));
        let files = Key::new(CONNECTION_CONFIG_SERVICE_VIEW, &[(); 0])
            .ok()
            .map(|key| Query::new(&key, Keep::Idle, cx));
        let mut subscriptions = vec![
            cx.observe(&tree, |_, _, cx| cx.notify()),
            cx.observe(&connections, |_, _, cx| cx.notify()),
            cx.observe_in(&mode, window, |this, _, window, cx| {
                this.hold_chord(window, cx);
            }),
            cx.subscribe(&search, |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.debounce.call(cx, |this, cx| {
                        let query = this.search.read(cx).value().to_string();
                        this.ctx.tree.update(cx, |t, cx| t.set_query(&query, cx));
                    });
                }
            }),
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
                confirm,
            },
            mode,
            search,
            show_search: false,
            debounce: Debounce::new(SEARCH_DEBOUNCE),
            list: ListHandle::new(),
            files,
            rows: Rc::default(),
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
            action_button(format!("tree-connection-broken-{file}"))
                .label(label)
                .icon("error")
                .variant(ButtonVariant::Link)
                .on_press(move |_, cx| dialogs.update(cx, |d, cx| d.open_file(&file, cx)))
                .into_any_element()
        });
        Some(
            mark(
                "tree-connection-broken",
                div()
                    .flex()
                    .flex_col()
                    .items_start()
                    .p(px(lengths::S_1))
                    .text_color(colours::ERROR.hsla())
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

    fn open_menu(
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
        let items = menu::for_row(&self.ctx, &row, window.window_handle(), cx);
        open_menu(window, at, items, cx);
    }

    fn background_menu(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        use kira_core::dialogs::context_menu::MenuItem;
        let dialogs = self.ctx.dialogs.clone();
        let (tree, connections) = (self.ctx.tree.clone(), self.ctx.connections.clone());
        let label = t(
            cx,
            studio::PROJECT_CONNECTION_DIALOG_NEW_CONNECTION_TITLE,
            &[],
        );
        let items = vec![
            MenuItem::Item {
                entry: menu::entry("new-connection", label, "add"),
                danger: false,
                shortcut: Some(ShortcutId::AppNew),
                run: Rc::new(move |cx| dialogs.update(cx, |d, cx| d.open_new(cx))),
            },
            MenuItem::item(
                menu::entry(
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
        let height = row_height(cx);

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
        let draggable = self.search.read(cx).value().trim().is_empty();
        let drop = self.drop.clone().filter(|_| cx.has_active_drag());
        let weak = cx.weak_entity();
        let (rows, connections) = (self.rows.clone(), self.ctx.connections.clone());
        let list = {
            let weak = weak.clone();
            let selected = selected.clone();
            virtual_list("tree-list", list_rows, height, move |at, _, cx| {
                let row = &rows[at.index];
                let mut under = Self::under(connections.read(cx), &unreadable, row);
                under.draggable = draggable;
                under.drop_after = drop
                    .as_ref()
                    .filter(|d| row.kind == "connection" && d.connection_id == row.connection_id)
                    .map(|d| d.after);
                let on = selected.as_deref() == Some(row.key.as_str());
                row::render(row, &under, &query, on, &weak, cx)
            })
        };
        let keyed = |f: fn(&mut Self, &str, &mut Window, &mut Context<Self>)| {
            let (weak, rows) = (weak.clone(), self.rows.clone());
            move |index: usize, window: &mut Window, cx: &mut App| {
                if let Some(row) = rows.get(index) {
                    weak.update(cx, |this, cx| f(this, &row.key, window, cx))
                        .ok();
                }
            }
        };
        let select = keyed(|this, key, _, cx| this.ctx.tree.update(cx, |t, cx| t.select(key, cx)));
        let open = keyed(|this, key, window, cx| this.open(key, window, cx));
        let toggle = keyed(|this, key, window, cx| this.toggle(key, window, cx));
        let menu = {
            let (weak, rows) = (weak.clone(), self.rows.clone());
            move |index: usize, at: Point<Pixels>, window: &mut Window, cx: &mut App| {
                if let Some(row) = rows.get(index) {
                    weak.update(cx, |this, cx| this.open_menu(&row.key, at, window, cx))
                        .ok();
                }
            }
        };
        let list = list
            .handle(&self.list)
            .on_select(select)
            .on_open(open)
            .on_toggle(move |index, _, window, cx| toggle(index, window, cx))
            .on_menu(menu);

        let mut view = div()
            .key_context(Scope::Tree.key_context().unwrap_or_default())
            .flex()
            .flex_col()
            .size_full()
            .on_action(cx.listener(Self::chord))
            .capture_key_down(cx.listener(Self::cancel_drag))
            .child(mark(
                "tree-background",
                div()
                    .flex_1()
                    .min_h_0()
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(|this, event: &gpui::MouseDownEvent, window, cx| {
                            this.background_menu(event.position, window, cx);
                        }),
                    )
                    .child(list),
            ));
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
                .on_close(move |window, cx| dismiss(&(), window, cx))
                .child(
                    div()
                        .max_h(px(200.0))
                        .p(px(lengths::S_2))
                        .text_color(colours::ERROR.hsla())
                        .child(text(message)),
                )
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap(px(lengths::S_2))
                        .child(
                            action_button("error-popover-copy")
                                .label(t(cx, common::ACTION_COPY_LABEL, &[]))
                                .icon("copy")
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

impl PanelSearch for ProjectPanel {
    fn search_input(&self) -> &Entity<InputState> {
        &self.search
    }

    fn show_field(&mut self, cx: &mut Context<Self>) -> bool {
        if self.ctx.connections.read(cx).records().is_empty() {
            return false;
        }
        self.show_search = true;
        true
    }

    fn typed(&mut self, value: &str, cx: &mut Context<Self>) {
        self.ctx.tree.update(cx, |t, cx| t.set_query(value, cx));
    }
}

impl Render for ProjectPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let empty = self.ctx.connections.read(cx).records().is_empty();
        let add_label = SharedString::from(t(
            cx,
            studio::PROJECT_CONNECTION_DIALOG_NEW_CONNECTION_TITLE,
            &[],
        ));
        let search_label = if self.show_search {
            t(cx, common::ACTION_HIDE_SEARCH_LABEL, &[])
        } else {
            t(cx, common::ACTION_SEARCH_LABEL, &[])
        };
        let toggle = cx.listener(|this, _: &(), window, cx| {
            this.show_search =
                !this.show_search && !this.ctx.connections.read(cx).records().is_empty();
            if this.show_search {
                this.search
                    .read(cx)
                    .presentation()
                    .focus_handle()
                    .clone()
                    .focus(window, cx);
            } else {
                this.search.update(cx, |s, cx| s.set_value("", window, cx));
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
            if self.show_search {
                column = column.child(div().p(px(lengths::S_2)).child(search_field(
                    "tree-search",
                    &self.search,
                    t(cx, common::ACTION_SEARCH_LABEL, &[]),
                    t(cx, common::ACTION_CLOSE_LABEL, &[]),
                )));
            }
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
                    action_button("toggle-search")
                        .icon("search")
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::KiraIcon)
                        .pressed(self.show_search)
                        .label(search_label)
                        .on_press(move |window, cx| toggle(&(), window, cx)),
                )
                .action(
                    action_button("add-connection")
                        .icon("add")
                        .label(add_label.clone())
                        .tooltip(tooltip_card(add_label).shortcut(chord(ShortcutId::AppNew, cx)))
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::KiraIcon)
                        .on_press(move |_, cx| dialogs.update(cx, |d, cx| d.open_new(cx))),
                )
                .body(body),
            )
            .children(popover)
    }
}

/// One row of a list at the user's density.
pub(crate) fn row_height(cx: &App) -> Pixels {
    match SettingsStore::get(cx).appearance.row_density.as_str() {
        "compact" => Density::Compact,
        _ => Density::Comfortable,
    }
    .row_height()
}
