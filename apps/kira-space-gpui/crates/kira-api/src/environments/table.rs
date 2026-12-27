//! The grid: a row per name, a column per file, and the menus of its rows and columns.

use kira_ui::Height;
use kira_ui::IconSize;
use kira_ui::Space;
use kira_ui::ThumbsOf as _;
use kira_ui::Width;
use kira_ui::controls::inked;
use kira_ui::controls::muted;
use kira_ui::controls::tool_button;
use kira_ui::controls::{MenuAt, RowMenu as _, measured};
use kira_ui::controls::{clipped, data_of};
use kira_ui::layout::{Side, ruled_row};
use kira_ui::overlay::DelayedTooltip as _;
use kira_ui::overlay::tooltip::tipped;
use kira_ui::row;
use kira_ui::scale::MATRIX_COLUMN_MIN;
use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyElement, AnyWindowHandle, App, Bounds, ClipboardItem, Context, Div, Entity, FocusHandle,
    InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Pixels, SharedString,
    StatefulInteractiveElement as _, Styled as _, WeakEntity, Window, canvas, div, point, px,
};
use kira_core::dialogs::confirm::Question;
use kira_core::dialogs::context_menu::{Entry, MenuItem, RadioRow, run_shortcut};
use kira_core::shortcuts::{Scope, Shortcut, ShortcutId};
use kira_core::text::t;
use kira_core::view::hue::{band, hue};
use kira_core::view::inline_edit::applied_edit;
use kira_core::view::overlays::open_menu;
use kira_i18n::messages::catalog::{common, workbench};
use kira_studio::environments::matrix::{Lock, Matrix, Owner};
use kira_ui::controls::{BadgeVariant, badge};
use kira_ui::forms::{InlineEdit, InputSize, form_input, form_radio};
use kira_ui::mark::{mark, text};
use kira_ui::style::{KiraStyle as _, TextSize, revealed};
use kira_ui::tokens::colours;

use super::actions;
use super::data::refresh;
use super::dialog::open_file;
use super::view::{EnvironmentsView, RowEdit, RowMode};

pub(super) const NAME_WIDTH: Width = Width::W56;
const MENU_WIDTH: Width = Width::W10;
/// Shows a row's lock switch while the pointer is over its name.
const NAME_GROUP: &str = "matrix-name";

/// An environment's name on its band; a grey or missing hue sits on the field fill.
fn owner_chip(owner: &Owner) -> impl IntoElement + use<> {
    let tint = band(&owner.color).filter(|_| owner.color != "grey");
    let fill = tint.map_or(colours::BG_INPUT, |(rest, _)| rest);
    let ink = if hue(&owner.color).is_some() {
        colours::FG
    } else {
        colours::FG_MUTED
    };
    badge("badge")
        .variant(BadgeVariant::Chip)
        .fill(fill.hsla())
        .truncate(true)
        .child(mark("matrix-col-name", inked(ink, owner.name.clone())))
}

/// The ellipsis of a row or a column, named after it.
fn actions_button(
    testid: String,
    name: &str,
    view: Entity<EnvironmentsView>,
    items: impl Fn(&mut EnvironmentsView, &mut Context<EnvironmentsView>) -> Vec<MenuItem> + 'static,
    cx: &App,
) -> Div {
    // Under the button's left edge, as the web's menu button opens.
    let under = Rc::new(Cell::new(Bounds::default()));
    let held = under.clone();
    let button = tool_button(
        testid,
        "ellipsis",
        t(
            cx,
            workbench::ENVIRONMENTS_VARIABLES_ACTIONS_ARIA,
            &[("name", name.to_owned().into())],
        ),
    )
    .on_press(move |window, cx| {
        let at = under.get().bottom_left() + point(px(0.0), Space::S1.px());
        let rows = view.update(cx, |this, cx| items(this, cx));
        open_menu(window, at, rows, cx);
    });
    measured(held, button)
}

/// A radio row of a picker menu.
pub(crate) fn radio<V: 'static>(
    testid: &'static str,
    id: &str,
    label: &str,
    swatch: Option<String>,
    view: &WeakEntity<V>,
    set: impl Fn(&mut V, String, &mut Context<V>) + 'static,
) -> RadioRow {
    let (view, value) = (view.clone(), id.to_owned());
    let chosen = value.clone();
    RadioRow::value(
        value,
        testid,
        label.to_owned(),
        swatch.map(Into::into),
        move |cx| {
            view.update(cx, |view, cx| {
                set(view, chosen.clone(), cx);
                cx.notify();
            })
            .ok();
        },
    )
}

pub(crate) fn radios(
    id: &'static str,
    current: Option<String>,
    items: Vec<RadioRow>,
) -> Vec<MenuItem> {
    vec![MenuItem::Radio {
        id: id.into(),
        value: current.map(Into::into),
        items,
    }]
}

/// The view a menu item updates, in its window.
type Target = (WeakEntity<EnvironmentsView>, AnyWindowHandle);

/// A menu item that updates the view.
fn item(
    id: &'static str,
    label: String,
    icon: &'static str,
    (view, handle): &Target,
    disabled: bool,
    run: impl Fn(&mut EnvironmentsView, &mut Window, &mut Context<EnvironmentsView>) + 'static,
) -> MenuItem {
    let entry = Entry {
        id: id.into(),
        label: label.into(),
        icon: Some(icon.into()),
        disabled,
        ..Entry::default()
    };
    MenuItem::on_view(entry, view.clone(), *handle, run)
}

impl EnvironmentsView {
    pub(super) fn cell_menu(
        &self,
        owner: &Owner,
        name: &str,
        cx: &mut Context<Self>,
    ) -> Vec<MenuItem> {
        let weak = (cx.weak_entity(), self.window);
        let matrix = self.matrix(cx);
        let variable = matrix.variable(&owner.id, name).cloned();
        let (owner_id, name) = (owner.id.clone(), name.to_owned());
        let editable = !owner.broken;
        let say = |cx: &App, message| t(cx, message, &[]);
        let target = |id: &str, name: &str| (id.to_owned(), name.to_owned());
        let edit_at = target(&owner_id, &name);
        let paste_at = target(&owner_id, &name);
        let clear_at = target(&owner_id, &name);
        let history_at = target(&owner_id, &name);
        let copy_value = variable
            .as_ref()
            .filter(|v| !v.is_secret)
            .map(|v| v.value.clone());
        vec![
            item(
                "edit",
                say(cx, common::ACTION_EDIT_LABEL),
                "edit",
                &weak,
                !editable,
                move |this, window, cx| this.begin_cell(&edit_at.0, &edit_at.1, window, cx),
            )
            .chorded(ShortcutId::GridEdit),
            item(
                "copy",
                say(cx, common::ACTION_COPY_LABEL),
                "copy",
                &weak,
                copy_value.is_none(),
                move |_, _, cx| {
                    if let Some(value) = &copy_value {
                        cx.write_to_clipboard(ClipboardItem::new_string(value.clone()));
                    }
                },
            )
            .chorded(ShortcutId::GridCopy),
            item(
                "paste",
                say(cx, common::ACTION_PASTE_LABEL),
                "clippy",
                &weak,
                !editable,
                move |this, _, cx| this.paste_into(&paste_at.0, &paste_at.1, cx),
            )
            .chorded(ShortcutId::GridPaste),
            item(
                "clear",
                say(cx, workbench::ENVIRONMENTS_VARIABLES_CELL_CLEAR_LABEL),
                "discard",
                &weak,
                !editable || variable.is_none(),
                move |this, _, cx| this.clear_cell(&clear_at.0, &clear_at.1, cx),
            ),
            MenuItem::Separator,
            item(
                "history",
                say(cx, common::MODULE_HISTORY_LABEL),
                "history",
                &weak,
                variable.is_none(),
                move |this, _, cx| this.open_history(&history_at.0, &history_at.1, cx),
            ),
        ]
    }

    pub(super) fn row_menu(&self, name: &str, cx: &mut Context<Self>) -> Vec<MenuItem> {
        let weak = (cx.weak_entity(), self.window);
        let matrix = self.matrix(cx);
        let holders: Vec<Owner> = matrix.holders(name).cloned().collect();
        let history = holders
            .iter()
            .find(|o| o.is_active)
            .or_else(|| holders.first())
            .map(|o| o.id.clone());
        let editable = holders.iter().all(|o| !o.broken);
        let say = |cx: &App, message| t(cx, message, &[]);
        let name = name.to_owned();
        let (rename, describe, reference, remove, past) = (
            name.clone(),
            name.clone(),
            name.clone(),
            name.clone(),
            name.clone(),
        );
        let mut items = vec![
            item(
                "rename",
                say(cx, common::ACTION_RENAME_LABEL),
                "edit",
                &weak,
                !editable,
                move |this, window, cx| {
                    this.begin_row_edit(&rename, RowMode::Rename, window, cx);
                },
            )
            .chorded(ShortcutId::GridRename),
            item(
                "describe",
                say(cx, workbench::ENVIRONMENTS_VARIABLES_ROW_DESCRIBE_LABEL),
                "note",
                &weak,
                !editable,
                move |this, window, cx| {
                    this.begin_row_edit(&describe, RowMode::Describe, window, cx);
                },
            ),
            item(
                "copy-reference",
                say(
                    cx,
                    workbench::ENVIRONMENTS_VARIABLES_ROW_COPY_REFERENCE_LABEL,
                ),
                "copy",
                &weak,
                false,
                move |_, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(format!(
                        "{{{{{reference}}}}}"
                    )));
                },
            ),
        ];
        let shares: Vec<MenuItem> = holders
            .iter()
            .filter(|o| o.is_environment())
            .map(|o| {
                let checked = matrix.is_shared(&o.id, &name);
                let (weak, id, name) = (weak.clone(), o.id.clone(), name.clone());
                MenuItem::Checkbox {
                    entry: Entry {
                        id: format!("share-{}", o.id).into(),
                        label: o.name.clone().into(),
                        ..Entry::default()
                    },
                    checked,
                    keep_open: false,
                    run: Rc::new(move |cx| {
                        weak.0
                            .update(cx, |this, cx| this.share(&id, &name, !checked, cx))
                            .ok();
                    }),
                }
            })
            .collect();
        if !shares.is_empty() {
            items.push(MenuItem::Submenu {
                entry: Entry {
                    id: "share".into(),
                    label: say(cx, workbench::ENVIRONMENTS_VARIABLES_ROW_SHARE_LABEL).into(),
                    icon: Some("hubot".into()),
                    ..Entry::default()
                },
                items: shares,
            });
        }
        let none = history.is_none();
        items.push(item(
            "history",
            say(cx, common::MODULE_HISTORY_LABEL),
            "history",
            &weak,
            none,
            move |this, _, cx| {
                if let Some(owner) = &history {
                    this.open_history(owner, &past, cx);
                }
            },
        ));
        items.push(MenuItem::Separator);
        items.push(
            item(
                "delete",
                say(cx, common::ACTION_DELETE_LABEL),
                "trash",
                &weak,
                !editable,
                move |this, _, cx| this.ask_remove_row(&remove, cx),
            )
            .chorded(ShortcutId::GridDeleteRows)
            .danger(),
        );
        items
    }

    fn column_menu(&self, owner: &Owner, cx: &mut Context<Self>) -> Vec<MenuItem> {
        let weak = (cx.weak_entity(), self.window);
        let say = |cx: &App, message| t(cx, message, &[]);
        let file = owner.file.clone();
        let yaml = {
            let file = file.clone();
            item(
                "yaml",
                say(cx, workbench::ENVIRONMENTS_VARIABLES_COLUMN_YAML_LABEL),
                "file-code",
                &weak,
                false,
                move |this, window, cx| this.open_file(&file, "yaml", window, cx),
            )
        };
        if !owner.is_environment() {
            return vec![yaml];
        }
        let order: Vec<String> = self
            .data
            .environments(cx)
            .iter()
            .map(|e| e.id.clone())
            .collect();
        let at = order.iter().position(|id| id == &owner.id);
        let first = at == Some(0);
        let last = at.is_some_and(|at| at + 1 == order.len());
        let moved = |step: isize| {
            let id = owner.id.clone();
            move |this: &mut Self, _: &mut Window, cx: &mut Context<Self>| {
                this.move_environment(&id, step, cx);
            }
        };
        let (rename, agent) = (file.clone(), file);
        let (duplicate, remove) = (owner.id.clone(), owner.id.clone());
        let label = owner.name.clone();
        vec![
            item(
                "rename",
                say(cx, workbench::ENVIRONMENTS_VARIABLES_COLUMN_RENAME_LABEL),
                "edit",
                &weak,
                false,
                move |this, window, cx| this.open_file(&rename, "environment", window, cx),
            ),
            item(
                "agent",
                say(cx, workbench::ENVIRONMENTS_VARIABLES_COLUMN_AGENT_LABEL),
                "hubot",
                &weak,
                false,
                move |this, window, cx| this.open_file(&agent, "agent", window, cx),
            ),
            yaml,
            MenuItem::Separator,
            item(
                "move-left",
                say(cx, workbench::ENVIRONMENTS_VARIABLES_COLUMN_MOVE_LEFT_LABEL),
                "arrow-left",
                &weak,
                first,
                moved(-1),
            ),
            item(
                "move-right",
                say(
                    cx,
                    workbench::ENVIRONMENTS_VARIABLES_COLUMN_MOVE_RIGHT_LABEL,
                ),
                "arrow-right",
                &weak,
                last,
                moved(1),
            ),
            MenuItem::Separator,
            item(
                "duplicate",
                say(cx, common::ACTION_DUPLICATE_LABEL),
                "files",
                &weak,
                false,
                move |_, _, cx| {
                    let call = actions::duplicate_environment(duplicate.clone(), cx);
                    actions::report(call, cx);
                },
            ),
            item(
                "delete",
                say(cx, common::ACTION_DELETE_LABEL),
                "trash",
                &weak,
                false,
                move |this, _, cx| this.ask_delete_environment(remove.clone(), &label, cx),
            )
            .danger(),
        ]
    }

    fn open_file(
        &mut self,
        file: &str,
        section: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (file, section) = (file.to_owned(), section.to_owned());
        self.dialogs
            .update(cx, |host, cx| open_file(host, file, section, window, cx));
    }

    fn move_environment(&mut self, id: &str, step: isize, cx: &mut Context<Self>) {
        let mut ids: Vec<String> = self
            .data
            .environments(cx)
            .iter()
            .map(|e| e.id.clone())
            .collect();
        let Some(from) = ids.iter().position(|x| x == id) else {
            return;
        };
        let Some(to) = from.checked_add_signed(step).filter(|to| *to < ids.len()) else {
            return;
        };
        ids.swap(from, to);
        let call = actions::reorder_environments(ids, cx);
        actions::report(call, cx);
    }

    fn ask_delete_environment(&mut self, id: String, name: &str, cx: &mut Context<Self>) {
        let irreversible = t(cx, common::CONFIRM_IRREVERSIBLE_BODY, &[]);
        let body = t(
            cx,
            workbench::ENVIRONMENTS_DELETE_CONFIRM_BODY,
            &[("name", name.to_owned().into())],
        );
        let question = Question::delete(
            t(cx, workbench::ENVIRONMENTS_DELETE_CONFIRM_TITLE, &[]),
            kira_i18n::format::join_sentences(&[&body, &irreversible]),
            cx,
        );
        let window = self.window;
        actions::confirm(question, cx, window, move |_, cx| {
            let call = actions::delete_environment(id, cx);
            actions::report(call, cx);
        });
    }

    fn ask_remove_row(&mut self, name: &str, cx: &mut Context<Self>) {
        let body = t(
            cx,
            workbench::ENVIRONMENTS_VARIABLES_DELETE_CONFIRM_BODY,
            &[("name", name.to_owned().into())],
        );
        let question = Question::delete(
            t(
                cx,
                workbench::ENVIRONMENTS_VARIABLES_DELETE_CONFIRM_TITLE,
                &[],
            ),
            body,
            cx,
        );
        let name = name.to_owned();
        let window = self.window;
        actions::confirm(question, cx, window, move |this, cx| {
            let edits = this
                .matrix(cx)
                .holders(&name)
                .map(|o| actions::edit(o, &name, "unset"))
                .collect();
            this.apply(edits, cx, |_, _| {});
        });
    }

    /// Shares or unshares in one environment. A secret may only go to named hosts.
    fn share(&mut self, environment: &str, name: &str, on: bool, cx: &mut Context<Self>) {
        let matrix = self.matrix(cx);
        let (Some(owner), Some(variable)) = (
            matrix.owner(environment),
            matrix.variable(environment, name),
        ) else {
            return;
        };
        let mut hosts = Vec::new();
        if on && variable.is_secret {
            hosts = actions::default_agent_hosts(
                self.data
                    .variables(environment, cx)
                    .iter()
                    .map(|v| (v.name.as_str(), v.value.as_str())),
            );
            if hosts.is_empty() {
                // The dialog asks for the hosts.
                let file = owner.file.clone();
                let window = self.window;
                let dialogs = self.dialogs.clone();
                cx.defer(move |cx| {
                    window
                        .update(cx, |_, window, cx| {
                            dialogs.update(cx, |host, cx| {
                                open_file(host, file, "agent".to_owned(), window, cx);
                            });
                        })
                        .ok();
                });
                return;
            }
        }
        let mut edit = actions::edit(owner, name, "share");
        edit.agent = Some(on);
        edit.agent_hosts = hosts;
        self.apply(vec![edit], cx, |_, _| {});
    }

    fn toggle_lock(&mut self, name: &str, cx: &mut Context<Self>) {
        let matrix = self.matrix(cx);
        let unlock = matrix.lock(name) == Lock::All;
        let op = if unlock { "unlock" } else { "lock" };
        let edits: Vec<_> = matrix
            .holders(name)
            .map(|o| actions::edit(o, name, op))
            .collect();
        if !unlock {
            self.apply(edits, cx, |_, _| {});
            return;
        }
        let question = Question::danger(
            t(
                cx,
                workbench::ENVIRONMENTS_VARIABLES_UNLOCK_CONFIRM_TITLE,
                &[],
            ),
            t(
                cx,
                workbench::ENVIRONMENTS_VARIABLES_UNLOCK_CONFIRM_BODY,
                &[("name", name.to_owned().into())],
            ),
            t(cx, workbench::ENVIRONMENTS_VARIABLES_ROW_UNLOCK_LABEL, &[]),
        );
        let window = self.window;
        actions::confirm(question, cx, window, move |_, cx| {
            let call = actions::unlock(edits, cx);
            actions::report(call, cx);
        });
    }

    pub(super) fn begin_row_edit(
        &mut self,
        name: &str,
        mode: RowMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self
            .row_edit
            .as_ref()
            .is_some_and(|e| e.name == name && e.mode == mode)
        {
            return;
        }
        self.settle_open(window, cx);
        let matrix = self.matrix(cx);
        let start = match mode {
            RowMode::Rename => name.to_owned(),
            RowMode::Describe => matrix.description(name).to_owned(),
        };
        let label = match mode {
            RowMode::Rename => workbench::ENVIRONMENTS_VARIABLES_ROW_NAME_ARIA,
            RowMode::Describe => workbench::ENVIRONMENTS_VARIABLES_ROW_DESCRIPTION_ARIA,
        };
        let label = t(cx, label, &[("name", name.to_owned().into())]);
        let (target, kept) = (name.to_owned(), name.to_owned());
        let field = applied_edit(
            ("matrix-row-input", label),
            &start,
            mode == RowMode::Describe,
            move |this, value, cx| this.commit_row_edit(&target, mode, value, cx),
            move |this, _| this.close_row_edit(&kept, mode),
            window,
            cx,
        );
        self.row_edit = Some(RowEdit {
            name: name.to_owned(),
            mode,
            field,
        });
        cx.notify();
    }

    fn close_row_edit(&mut self, name: &str, mode: RowMode) {
        if self
            .row_edit
            .as_ref()
            .is_some_and(|e| e.name == name && e.mode == mode)
        {
            self.row_edit = None;
        }
    }

    pub(super) fn row_field(&self) -> Option<Entity<InlineEdit>> {
        self.row_edit.as_ref().map(|e| e.field.clone())
    }

    fn commit_row_edit(
        &mut self,
        name: &str,
        mode: RowMode,
        value: String,
        cx: &mut Context<Self>,
    ) {
        self.close_row_edit(name, mode);
        let name = name.to_owned();
        cx.notify();
        let op = match mode {
            RowMode::Rename => "rename",
            RowMode::Describe => "describe",
        };
        let edits: Vec<_> = self
            .matrix(cx)
            .holders(&name)
            .map(|o| {
                let mut edit = actions::edit(o, &name, op);
                match mode {
                    RowMode::Rename => edit.new_name.clone_from(&value),
                    RowMode::Describe => edit.description = Some(value.clone()),
                }
                edit
            })
            .collect();
        if mode == RowMode::Describe {
            self.apply(edits, cx, |_, _| {});
        } else if value != name {
            self.apply(edits, cx, move |this, _| {
                this.renamed = Some((name, value));
            });
        }
    }

    fn set_active(&mut self, id: String, cx: &mut Context<Self>) {
        let call = actions::set_active_environment(id, cx);
        actions::report(call, cx);
        refresh(cx);
    }

    fn cell_focus(
        &mut self,
        name: &str,
        column: usize,
        cx: &mut Context<Self>,
    ) -> gpui::FocusHandle {
        self.focus
            .entry((name.to_owned(), column))
            .or_insert_with(|| cx.focus_handle().tab_stop(true))
            .clone()
    }

    /// Arrows move between cells; a chord runs the matching item of the cell's or row's menu.
    fn cell_key(
        &mut self,
        at: (usize, usize),
        names: &[String],
        columns: usize,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let own = self.cell_focus(&names[at.0], at.1, cx);
        if !own.is_focused(window) {
            return;
        }
        let (dr, dc): (isize, isize) = match event.keystroke.key.as_str() {
            "up" => (-1, 0),
            "down" => (1, 0),
            "left" => (0, -1),
            "right" => (0, 1),
            _ => return,
        };
        let row = at.0.checked_add_signed(dr).filter(|r| *r < names.len());
        let column = at.1.checked_add_signed(dc).filter(|c| *c <= columns);
        if let (Some(row), Some(column)) = (row, column) {
            cx.stop_propagation();
            let handle = self.cell_focus(&names[row], column, cx);
            handle.focus(window, cx);
        }
    }

    fn chord(&mut self, name: &str, owner: Option<&Owner>, id: ShortcutId, cx: &mut Context<Self>) {
        let items = match (id, owner) {
            (ShortcutId::GridRename | ShortcutId::GridDeleteRows, _) => self.row_menu(name, cx),
            (_, Some(owner)) => self.cell_menu(owner, name, cx),
            (ShortcutId::GridEdit, None) => self.row_menu(name, cx),
            _ => return,
        };
        let id = if owner.is_none() && id == ShortcutId::GridEdit {
            ShortcutId::GridRename
        } else {
            id
        };
        cx.defer(move |cx| {
            run_shortcut(&items, id, cx);
        });
    }

    fn header(&mut self, columns: &[Owner], cx: &mut Context<Self>) -> Vec<AnyElement> {
        let view = cx.entity();
        columns
            .iter()
            .map(|owner| {
                let mut cell = ruled_row(Side::Right, Space::S2, None)
                    .flex_1()
                    .min_w(px(MATRIX_COLUMN_MIN))
                    .pad_x(Space::S4)
                    .text_scale(TextSize::Sm);
                if owner.is_environment() {
                    let (id, activate) = (owner.id.clone(), view.clone());
                    let active = owner.is_active;
                    let radio = form_radio(
                        format!("matrix-activate-{}", owner.id),
                        t(
                            cx,
                            workbench::ENVIRONMENTS_ACTIVE_ARIA,
                            &[("name", owner.name.clone().into())],
                        ),
                        active,
                    )
                    .on_press(move |_, cx| {
                        let id = id.clone();
                        activate.update(cx, |this, cx| this.set_active(id, cx));
                    });
                    let hint = if active {
                        workbench::ENVIRONMENTS_ACTIVE_TOOLTIP
                    } else {
                        workbench::ENVIRONMENTS_VARIABLES_COLUMN_MAKE_ACTIVE_TOOLTIP
                    };
                    cell = cell.child(tipped(
                        SharedString::from(format!("matrix-activate-tip-{}", owner.id)),
                        "matrix-activate-tip",
                        t(cx, hint, &[]),
                        div(),
                        radio,
                    ));
                    cell = cell.child(owner_chip(owner));
                    if active {
                        cell = cell.child(badge("badge").label(t(
                            cx,
                            workbench::ENVIRONMENTS_ACTIVE_TOOLTIP,
                            &[],
                        )));
                    }
                } else {
                    let title = row(Space::S2)
                        .min_w_0()
                        .child(
                            kira_ui::icon("library")
                                .sized(IconSize::Sm)
                                .ink(colours::FG_MUTED),
                        )
                        .child(mark("matrix-col-name", muted(owner.name.clone())));
                    cell = cell.text_scale(TextSize::Md).child(tipped(
                        SharedString::from(format!("matrix-default-tip-{}", owner.id)),
                        "matrix-default-tip",
                        t(
                            cx,
                            workbench::ENVIRONMENTS_VARIABLES_COLUMN_DEFAULT_TOOLTIP,
                            &[],
                        ),
                        div().min_w_0(),
                        title,
                    ));
                }
                if owner.broken {
                    let warning = kira_ui::icon("warning")
                        .sized(IconSize::Xs)
                        .ink(colours::WARN);
                    cell = cell.child(tipped(
                        SharedString::from(format!("matrix-broken-tip-{}", owner.id)),
                        "matrix-broken-tip",
                        t(
                            cx,
                            workbench::ENVIRONMENTS_VARIABLES_COLUMN_BROKEN_TOOLTIP,
                            &[],
                        ),
                        div(),
                        warning,
                    ));
                }
                let (menu_view, column) = (view.clone(), owner.clone());
                cell = cell.child(div().flex_1()).child(actions_button(
                    format!("matrix-col-menu-{}", owner.id),
                    &owner.name,
                    menu_view,
                    move |this, cx| this.column_menu(&column, cx),
                    cx,
                ));
                let cell = mark(format!("matrix-col-{}", owner.id), cell);
                let cell = if owner.broken {
                    cell.data("broken", "true")
                } else {
                    cell
                };
                cell.into_any_element()
            })
            .collect()
    }

    /// How far the value columns are scrolled. A wheel adds past the end and gpui clamps only in
    /// layout, after this view is built.
    fn sideways(&self) -> Pixels {
        (-self.scroll.offset().x).clamp(px(0.0), self.scroll.max_offset().x)
    }

    /// Adds what follows the Name column to `line`. Scrolled sideways, it is clipped at that
    /// column's right edge. Painted in reading order either way: Tab follows paint order.
    fn scrolled(&self, line: Div, cells: Vec<AnyElement>) -> Div {
        let under = self.sideways();
        if under <= px(0.0) {
            // No wrapper: its extra measure pass shapes truncated text that is never drawn.
            return line.children(cells);
        }
        let clip = div()
            .flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_hidden()
            .ml(under);
        line.child(clip.child(div().flex().flex_1().min_w_0().ml(-under).children(cells)))
    }

    /// A cell of the Name column, which stays put while the value columns scroll under it.
    fn pinned(&self) -> Div {
        ruled_row(Side::Right, Space::S0, None)
            .flex_none()
            .wide(NAME_WIDTH)
            .h_full()
            .pad_x(Space::S4)
            .relative()
            .left(self.sideways())
            .occlude()
    }

    fn name_cell(
        &mut self,
        matrix: &Matrix,
        row: usize,
        names: &Rc<Vec<String>>,
        columns: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let name = names[row].clone();
        let lock = matrix.lock(&name);
        let focus = self.cell_focus(&name, 0, cx);
        let view = cx.entity();
        let mut inner = div()
            .flex()
            .flex_1()
            .items_center()
            .gap_by(Space::S2)
            .min_w_0();
        match &self.row_edit {
            Some(edit) if edit.name == name => inner = inner.child(edit.field.clone()),
            _ => {
                let label = match lock {
                    Lock::None => workbench::ENVIRONMENTS_VARIABLES_ROW_LOCK_LABEL,
                    Lock::All => workbench::ENVIRONMENTS_VARIABLES_ROW_UNLOCK_LABEL,
                    Lock::Mixed => workbench::ENVIRONMENTS_VARIABLES_ROW_LOCK_MIXED_LABEL,
                };
                inner = inner.child(data_of(clipped(name.clone())));
                if !matrix.description(&name).is_empty() {
                    let description: SharedString = matrix.description(&name).to_owned().into();
                    inner = inner.child(
                        div()
                            .id(SharedString::from(format!("note-{name}")))
                            .delayed_tooltip(kira_ui::overlay::tooltip_of(
                                kira_ui::overlay::tooltip_card(description),
                            ))
                            .child(
                                kira_ui::icon("note")
                                    .sized(IconSize::Xs)
                                    .ink(colours::FG_SUBTLE),
                            ),
                    );
                }
                let (lock_view, lock_name) = (view.clone(), name.clone());
                let switch = div().flex_none().child(
                    tool_button(
                        format!("matrix-secret-{name}"),
                        if lock == Lock::None { "unlock" } else { "lock" },
                        t(cx, label, &[]),
                    )
                    .pressed(lock == Lock::All)
                    .on_press(move |_, cx| {
                        lock_view.update(cx, |this, cx| this.toggle_lock(&lock_name, cx));
                    }),
                );
                let switch = if lock == Lock::None {
                    revealed(switch, NAME_GROUP).into_any_element()
                } else {
                    switch.into_any_element()
                };
                inner = inner.child(div().flex_1()).child(switch);
            }
        }
        let (names, chord_name) = (names.clone(), name.clone());
        let chord_focus = focus.clone();
        mark(
            format!("matrix-name-{name}"),
            self.pinned()
                .group(NAME_GROUP)
                .id(SharedString::from(format!("matrix-name-{name}")))
                .key_context(Scope::Grid.key_context().unwrap_or_default())
                .track_focus(&focus)
                .bg(colours::BG.hsla())
                .on_key_down(Self::cell_keys((row, 0), names.clone(), columns, cx))
                .on_action(Self::cell_chords(chord_focus, chord_name, None, cx))
                .child(inner)
                .child(self.cell_bounds(name)),
        )
        .focus(&focus)
        .into_any_element()
    }

    fn cell_bounds(&self, name: String) -> impl IntoElement + use<> {
        let drawn = self.name_cells.clone();
        canvas(
            move |bounds, _, _| {
                drawn.borrow_mut().insert(name, bounds);
            },
            |_, (), _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }

    fn cell_keys(
        at: (usize, usize),
        names: Rc<Vec<String>>,
        columns: usize,
        cx: &mut Context<Self>,
    ) -> impl Fn(&KeyDownEvent, &mut Window, &mut App) + 'static {
        cx.listener(move |this, event: &KeyDownEvent, window, cx| {
            this.cell_key(at, &names, columns, event, window, cx);
        })
    }

    fn cell_chords(
        focus: FocusHandle,
        name: String,
        owner: Option<Owner>,
        cx: &mut Context<Self>,
    ) -> impl Fn(&Shortcut, &mut Window, &mut App) + 'static {
        cx.listener(move |this, chord: &Shortcut, window, cx| {
            if !focus.is_focused(window) {
                return cx.propagate();
            }
            this.chord(&name, owner.as_ref(), chord.id, cx);
        })
    }

    fn data_row(
        &mut self,
        matrix: &Matrix,
        row: usize,
        names: &Rc<Vec<String>>,
        columns: &[Owner],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let name = names[row].clone();
        let lock = matrix.lock(&name);
        let view = cx.entity();
        let menu_name = name.clone();
        let menu = actions_button(
            format!("matrix-row-menu-{name}"),
            &name,
            view,
            move |this, cx| this.row_menu(&menu_name, cx),
            cx,
        );
        let mut cells: Vec<AnyElement> = Vec::new();
        for (index, owner) in columns.iter().enumerate() {
            let focus = self.cell_focus(&name, index + 1, cx);
            let cell = self.cell(matrix, owner, &name, &focus, window, cx);
            let chord_focus = focus.clone();
            let (names_for_key, total) = (names.clone(), columns.len());
            let (owner_menu, name_menu) = (owner.clone(), name.clone());
            let (owner_chord, name_chord) = (owner.clone(), name.clone());
            let table = cx.weak_entity();
            let open_cell_menu: MenuAt = Rc::new(move |at, window, cx| {
                table
                    .update(cx, |this, cx| {
                        let items = this.cell_menu(&owner_menu, &name_menu, cx);
                        open_menu(window, at, items, cx);
                    })
                    .ok();
            });
            cells.push(
                div()
                    .id(SharedString::from(format!("cell-host-{name}-{}", owner.id)))
                    .key_context(Scope::Grid.key_context().unwrap_or_default())
                    .flex()
                    .flex_1()
                    .h_full()
                    .min_w(px(MATRIX_COLUMN_MIN))
                    .on_key_down(Self::cell_keys((row, index + 1), names_for_key, total, cx))
                    .on_action(Self::cell_chords(
                        chord_focus,
                        name_chord,
                        Some(owner_chord),
                        cx,
                    ))
                    .row_menu(&focus, open_cell_menu)
                    .child(cell)
                    .into_any_element(),
            );
        }
        cells.push(
            div()
                .flex()
                .flex_none()
                .justify_center()
                .items_center()
                .wide(MENU_WIDTH)
                .child(menu)
                .into_any_element(),
        );
        let line = div()
            .flex()
            .flex_none()
            .tall(Height::Row)
            .child(self.name_cell(matrix, row, names, columns.len(), cx));
        let line = self.scrolled(line, cells);
        mark(format!("matrix-row-{name}"), line)
            .data("lock", lock.name())
            .into_any_element()
    }

    fn new_row(
        &mut self,
        matrix: &Matrix,
        columns: &[Owner],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let target = self.target(matrix).map(|o| o.id.clone());
        let named = !self.new_name.read(cx).value().is_empty();
        let mut cells: Vec<AnyElement> = columns
            .iter()
            .map(|owner| {
                let mut cell = ruled_row(Side::Right, Space::S0, None)
                    .flex_1()
                    .min_w(px(MATRIX_COLUMN_MIN))
                    .pad_x(Space::S4);
                if named && target.as_deref() == Some(owner.id.as_str()) {
                    let label = t(
                        cx,
                        workbench::ENVIRONMENTS_VARIABLES_NEW_VALUE_ARIA,
                        &[("name", owner.name.clone().into())],
                    );
                    cell = cell.child(
                        form_input("matrix-new-value", &self.new_value)
                            .label(label)
                            .size(InputSize::Kira)
                            .font_data(),
                    );
                }
                cell.into_any_element()
            })
            .collect();
        cells.push(div().flex_none().wide(MENU_WIDTH).into_any_element());
        let escape = cx.listener(|this, event: &KeyDownEvent, window, cx| {
            if event.keystroke.key == "escape" {
                cx.stop_propagation();
                this.clear_new_row(window, cx);
            }
        });
        let name = self
            .pinned()
            .id("matrix-new-row")
            .bg(colours::BG.hsla())
            .on_key_down(escape)
            .child(
                form_input("matrix-new-name", &self.new_name)
                    .label(t(cx, common::ACTION_ADD_VARIABLE_LABEL, &[]))
                    .size(InputSize::Kira)
                    .font_data()
                    .disabled(target.is_none()),
            );
        let line = div().flex().flex_none().tall(Height::Row).child(name);
        self.scrolled(line, cells).into_any_element()
    }

    pub(super) fn table(
        &mut self,
        matrix: &Matrix,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let columns: Vec<Owner> = self.columns(matrix).into_iter().cloned().collect();
        let names: Rc<Vec<String>> = Rc::new(
            matrix
                .filtered(&self.filter.read(cx).value())
                .into_iter()
                .map(str::to_owned)
                .collect(),
        );
        // A renamed, deleted or filtered row keeps no box.
        self.name_cells
            .borrow_mut()
            .retain(|name, _| names.contains(name));
        let width = f32::from(NAME_WIDTH.px())
            + f32::from(MENU_WIDTH.px())
            + MATRIX_COLUMN_MIN * columns.len() as f32;
        let add = (!self.narrow).then(|| {
            let view = cx.entity();
            tool_button(
                "matrix-add-env-col",
                "add",
                t(cx, workbench::ENVIRONMENTS_NEW_LABEL, &[]),
            )
            .on_press(move |window, cx| {
                view.update(cx, |this, cx| this.start_adding(window, cx));
            })
        });
        let mut heads = self.header(&columns, cx);
        heads.push(
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .wide(MENU_WIDTH)
                .children(add)
                .into_any_element(),
        );
        let head = ruled_row(Side::Bottom, Space::S0, colours::BG_ELEVATED.hsla())
            .items_stretch()
            .flex_none()
            .tall(Height::Row)
            .child(
                self.pinned()
                    .bg(colours::BG_ELEVATED.hsla())
                    .text_scale(TextSize::Sm)
                    .text_color(colours::FG_MUTED.hsla())
                    .child(text(t(cx, common::FIELD_NAME_LABEL, &[]))),
            );
        let head = self.scrolled(head, heads);
        let mut rows: Vec<AnyElement> = Vec::with_capacity(names.len() + 2);
        rows.push(head.into_any_element());
        for row in 0..names.len() {
            rows.push(self.data_row(matrix, row, &names, &columns, window, cx));
        }
        rows.push(self.new_row(matrix, &columns, cx));
        mark(
            "variables-matrix-scroll",
            div()
                .id("variables-matrix-scroll")
                .flex_1()
                .min_h_0()
                .overflow_scroll()
                .restrict_scroll_to_axis()
                .track_scroll(&self.scroll)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .w_full()
                        .min_w(px(width))
                        .children(rows),
                )
                .thumbs_of(&self.scroll),
        )
        .scroll(&self.scroll)
        .into_any_element()
    }
}
