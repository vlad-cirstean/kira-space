//! The grid: a row per name, a column per file, and the menus of its rows and columns.

use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, ClipboardItem, Context, Div, Entity, FocusHandle, InteractiveElement as _,
    IntoElement, KeyDownEvent, MouseButton, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, WeakEntity, Window, div, px,
};
use kira_core::dialogs::confirm::Tone;
use kira_core::dialogs::context_menu::{Entry, MenuItem, RadioOption, RadioRow, run_shortcut};
use kira_core::shortcuts::{Scope, Shortcut, ShortcutId};
use kira_core::text::t;
use kira_core::view::hue::{band, hue};
use kira_core::view::overlays::open_menu;
use kira_i18n::messages::catalog::{common, workbench};
use kira_studio::environments::matrix::{Lock, Matrix, Owner};
use kira_ui::controls::{
    ActionButton, BadgeVariant, ButtonSize, ButtonVariant, DATA_FONT, action_button, badge,
};
use kira_ui::forms::{InlineEdit, InputSize, form_input};
use kira_ui::mark::{mark, text};
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::tokens::{colours, lengths};

use super::actions;
use super::data::refresh;
use super::dialog::open_file;
use super::view::{EnvironmentsView, RowEdit, RowMode, inline_field};

pub(super) const NAME_WIDTH: f32 = 224.0;
pub(super) const COLUMN_MIN: f32 = 176.0;
const MENU_WIDTH: f32 = 40.0;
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
        .child(
            div()
                .text_color(ink.hsla())
                .child(mark("matrix-col-name", text(owner.name.clone()))),
        )
}
const ROW_HEIGHT: f32 = 28.0;

/// The ellipsis of a row or a column, named after it.
fn actions_button(
    testid: String,
    name: &str,
    view: Entity<EnvironmentsView>,
    items: impl Fn(&mut EnvironmentsView, &mut Context<EnvironmentsView>) -> Vec<MenuItem> + 'static,
    cx: &App,
) -> ActionButton {
    action_button(testid)
        .icon("ellipsis")
        .label(t(
            cx,
            workbench::ENVIRONMENTS_VARIABLES_ACTIONS_ARIA,
            &[("name", name.to_owned().into())],
        ))
        .variant(ButtonVariant::Toolbar)
        .size(ButtonSize::KiraIcon)
        .on_press(move |window, cx| {
            let at = window.mouse_position();
            let rows = view.update(cx, |this, cx| items(this, cx));
            open_menu(window, at, rows, cx);
        })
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
    RadioRow::Option(Box::new(RadioOption {
        entry: Entry {
            id: value.clone().into(),
            test_id: Some(testid.into()),
            label: label.to_owned().into(),
            swatch: swatch.map(Into::into),
            ..Entry::default()
        },
        value: Some(value.into()),
        rerun: false,
        run: Rc::new(move |cx: &mut App| {
            view.update(cx, |view, cx| {
                set(view, chosen.clone(), cx);
                cx.notify();
            })
            .ok();
        }),
    }))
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

/// A menu item that updates the view.
fn item(
    id: &'static str,
    label: String,
    icon: &'static str,
    view: &WeakEntity<EnvironmentsView>,
    disabled: bool,
    run: impl Fn(&mut EnvironmentsView, &mut Window, &mut Context<EnvironmentsView>) + 'static,
) -> MenuItem {
    let view = view.clone();
    let run = Rc::new(run);
    MenuItem::item(
        Entry {
            id: id.into(),
            label: label.into(),
            icon: Some(icon.into()),
            disabled,
            ..Entry::default()
        },
        move |cx| {
            let (view, run) = (view.clone(), run.clone());
            // A menu row runs inside its window's update, which cannot be entered twice.
            cx.defer(move |cx| {
                let Some(handle) = view.upgrade().map(|v| v.read(cx).window) else {
                    return;
                };
                handle
                    .update(cx, |_, window, cx| {
                        view.update(cx, |view, cx| run(view, window, cx)).ok();
                    })
                    .ok();
            });
        },
    )
}

fn danger(mut item: MenuItem) -> MenuItem {
    if let MenuItem::Item { danger, .. } = &mut item {
        *danger = true;
    }
    item
}

fn chorded(mut item: MenuItem, id: ShortcutId) -> MenuItem {
    if let MenuItem::Item { shortcut, .. } = &mut item {
        *shortcut = Some(id);
    }
    item
}

impl EnvironmentsView {
    pub(super) fn cell_menu(
        &self,
        owner: &Owner,
        name: &str,
        cx: &mut Context<Self>,
    ) -> Vec<MenuItem> {
        let weak = cx.weak_entity();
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
            chorded(
                item(
                    "edit",
                    say(cx, common::ACTION_EDIT_LABEL),
                    "edit",
                    &weak,
                    !editable,
                    move |this, window, cx| this.begin_cell(&edit_at.0, &edit_at.1, window, cx),
                ),
                ShortcutId::GridEdit,
            ),
            chorded(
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
                ),
                ShortcutId::GridCopy,
            ),
            chorded(
                item(
                    "paste",
                    say(cx, common::ACTION_PASTE_LABEL),
                    "clippy",
                    &weak,
                    !editable,
                    move |this, _, cx| this.paste_into(&paste_at.0, &paste_at.1, cx),
                ),
                ShortcutId::GridPaste,
            ),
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
                move |this, window, cx| this.open_history(&history_at.0, &history_at.1, window, cx),
            ),
        ]
    }

    pub(super) fn row_menu(&self, name: &str, cx: &mut Context<Self>) -> Vec<MenuItem> {
        let weak = cx.weak_entity();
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
            chorded(
                item(
                    "rename",
                    say(cx, common::ACTION_RENAME_LABEL),
                    "rename",
                    &weak,
                    !editable,
                    move |this, window, cx| {
                        this.begin_row_edit(&rename, RowMode::Rename, window, cx);
                    },
                ),
                ShortcutId::GridRename,
            ),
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
                        weak.update(cx, |this, cx| this.share(&id, &name, !checked, cx))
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
            move |this, window, cx| {
                if let Some(owner) = &history {
                    this.open_history(owner, &past, window, cx);
                }
            },
        ));
        items.push(MenuItem::Separator);
        items.push(danger(chorded(
            item(
                "delete",
                say(cx, common::ACTION_DELETE_LABEL),
                "trash",
                &weak,
                !editable,
                move |this, _, cx| this.ask_remove_row(&remove, cx),
            ),
            ShortcutId::GridDeleteRows,
        )));
        items
    }

    fn column_menu(&self, owner: &Owner, cx: &mut Context<Self>) -> Vec<MenuItem> {
        let weak = cx.weak_entity();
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
                "rename",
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
            danger(item(
                "delete",
                say(cx, common::ACTION_DELETE_LABEL),
                "trash",
                &weak,
                false,
                move |this, _, cx| this.ask_delete_environment(remove.clone(), &label, cx),
            )),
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
        let question = (
            t(cx, workbench::ENVIRONMENTS_DELETE_CONFIRM_TITLE, &[]),
            kira_i18n::format::join_sentences(&[&body, &irreversible]),
            t(cx, common::ACTION_DELETE_LABEL, &[]),
            Tone::Danger,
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
        let question = (
            t(
                cx,
                workbench::ENVIRONMENTS_VARIABLES_DELETE_CONFIRM_TITLE,
                &[],
            ),
            body,
            t(cx, common::ACTION_DELETE_LABEL, &[]),
            Tone::Danger,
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
        let question = (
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
            Tone::Danger,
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
        let field = inline_field(
            ("matrix-row-input", label),
            &start,
            mode == RowMode::Describe,
            move |this, value, cx| this.commit_row_edit(&target, mode, value, cx),
            move |this| this.close_row_edit(&kept, mode),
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
                let mut cell = div()
                    .flex()
                    .flex_1()
                    .items_center()
                    .gap(px(lengths::S_2))
                    .min_w(px(COLUMN_MIN))
                    .px(px(lengths::S_4))
                    .border_r_1()
                    .border_color(colours::BORDER.hsla())
                    .text_scale(TextSize::Sm);
                if owner.is_environment() {
                    let (id, activate) = (owner.id.clone(), view.clone());
                    let active = owner.is_active;
                    cell = cell.child(
                        action_button(format!("matrix-activate-{}", owner.id))
                            .icon(if active {
                                "circle-filled"
                            } else {
                                "circle-large"
                            })
                            .label(t(
                                cx,
                                workbench::ENVIRONMENTS_ACTIVE_ARIA,
                                &[("name", owner.name.clone().into())],
                            ))
                            .pressed(active)
                            .variant(ButtonVariant::Toolbar)
                            .size(ButtonSize::KiraIcon)
                            .on_press(move |_, cx| {
                                let id = id.clone();
                                activate.update(cx, |this, cx| this.set_active(id, cx));
                            }),
                    );
                    cell = cell.child(owner_chip(owner));
                    if active {
                        cell = cell.child(badge("badge").label(t(
                            cx,
                            workbench::ENVIRONMENTS_ACTIVE_TOOLTIP,
                            &[],
                        )));
                    }
                } else {
                    cell = cell
                        .text_scale(TextSize::Md)
                        .text_color(colours::FG_MUTED.hsla())
                        .child(kira_ui::icon("library").size(13.0))
                        .child(mark("matrix-col-name", text(owner.name.clone())));
                }
                if owner.broken {
                    cell = cell.child(
                        div()
                            .text_color(colours::WARN.hsla())
                            .child(kira_ui::icon("warning").size(12.0)),
                    );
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

    /// Adds what follows the Name column to `line`. Scrolled sideways, it is clipped at that
    /// column's right edge. Painted in reading order either way: Tab follows paint order.
    fn scrolled(&self, line: Div, cells: Vec<AnyElement>) -> Div {
        let under = -self.scroll.offset().x;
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
        div()
            .flex()
            .flex_none()
            .items_center()
            .w(px(NAME_WIDTH))
            .h_full()
            .px(px(lengths::S_4))
            .relative()
            .left(-self.scroll.offset().x)
            .border_r_1()
            .border_color(colours::BORDER.hsla())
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
            .gap(px(lengths::S_2))
            .min_w_0();
        match &self.row_edit {
            Some(edit) if edit.name == name => inner = inner.child(edit.field.clone()),
            _ => {
                let label = match lock {
                    Lock::None => workbench::ENVIRONMENTS_VARIABLES_ROW_LOCK_LABEL,
                    Lock::All => workbench::ENVIRONMENTS_VARIABLES_ROW_UNLOCK_LABEL,
                    Lock::Mixed => workbench::ENVIRONMENTS_VARIABLES_ROW_LOCK_MIXED_LABEL,
                };
                inner = inner.child(
                    div()
                        .truncate()
                        .font_family(DATA_FONT)
                        .child(text(name.clone())),
                );
                if !matrix.description(&name).is_empty() {
                    let description: SharedString = matrix.description(&name).to_owned().into();
                    inner = inner.child(
                        div()
                            .id(SharedString::from(format!("note-{name}")))
                            .text_color(colours::FG_SUBTLE.hsla())
                            .tooltip(kira_ui::overlay::tooltip_of(
                                kira_ui::overlay::tooltip_card(description),
                            ))
                            .child(kira_ui::icon("note").size(12.0)),
                    );
                }
                let (lock_view, lock_name) = (view.clone(), name.clone());
                let switch = div()
                    .flex_none()
                    .when(lock == Lock::None, |el| {
                        el.opacity(0.0)
                            .group_hover(NAME_GROUP, |style| style.opacity(1.0))
                    })
                    .child(
                        action_button(format!("matrix-secret-{name}"))
                            .icon(if lock == Lock::None { "unlock" } else { "lock" })
                            .label(t(cx, label, &[]))
                            .pressed(lock == Lock::All)
                            .variant(ButtonVariant::Toolbar)
                            .size(ButtonSize::KiraIcon)
                            .on_press(move |_, cx| {
                                lock_view.update(cx, |this, cx| this.toggle_lock(&lock_name, cx));
                            }),
                    );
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
                .child(inner),
        )
        .focus(&focus)
        .into_any_element()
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
            cells.push(
                div()
                    .id(SharedString::from(format!("cell-host-{name}-{}", owner.id)))
                    .key_context(Scope::Grid.key_context().unwrap_or_default())
                    .flex()
                    .flex_1()
                    .h_full()
                    .min_w(px(COLUMN_MIN))
                    .border_r_1()
                    .border_color(colours::BORDER.hsla())
                    .on_key_down(Self::cell_keys((row, index + 1), names_for_key, total, cx))
                    .on_action(Self::cell_chords(
                        chord_focus,
                        name_chord,
                        Some(owner_chord),
                        cx,
                    ))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                            cx.stop_propagation();
                            let items = this.cell_menu(&owner_menu, &name_menu, cx);
                            open_menu(window, event.position, items, cx);
                        }),
                    )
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
                .w(px(MENU_WIDTH))
                .child(menu)
                .into_any_element(),
        );
        let line = div()
            .flex()
            .flex_none()
            .h(px(ROW_HEIGHT))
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
                let mut cell = div()
                    .flex()
                    .flex_1()
                    .items_center()
                    .min_w(px(COLUMN_MIN))
                    .px(px(lengths::S_4))
                    .border_r_1()
                    .border_color(colours::BORDER.hsla());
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
        cells.push(div().flex_none().w(px(MENU_WIDTH)).into_any_element());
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
        let line = div().flex().flex_none().h(px(ROW_HEIGHT)).child(name);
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
        let width = NAME_WIDTH + MENU_WIDTH + COLUMN_MIN * columns.len() as f32;
        let add = (!self.narrow).then(|| {
            let view = cx.entity();
            action_button("matrix-add-env-col")
                .icon("add")
                .label(t(cx, workbench::ENVIRONMENTS_NEW_LABEL, &[]))
                .variant(ButtonVariant::Toolbar)
                .size(ButtonSize::KiraIcon)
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
                .w(px(MENU_WIDTH))
                .children(add)
                .into_any_element(),
        );
        let head = div()
            .flex()
            .flex_none()
            .h(px(ROW_HEIGHT))
            .border_b_1()
            .edge()
            .bg(colours::BG_ELEVATED.hsla())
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
                .track_scroll(&self.scroll)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .w_full()
                        .min_w(px(width))
                        .children(rows),
                ),
        )
        .scroll(&self.scroll)
        .into_any_element()
    }
}
