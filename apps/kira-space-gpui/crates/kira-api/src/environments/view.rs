//! The tab's state, its toolbar, strips and footer.

use kira_core::behaviour::action::AsyncAction;
use kira_ui::IconSize;
use kira_ui::Space;
use kira_ui::Width;
use kira_ui::controls::close_button;
use kira_ui::controls::error_alert;
use kira_ui::controls::note_of;
use kira_ui::controls::{Tone as UiTone, toned, toned_icon};
use kira_ui::layout::row;
use kira_ui::panel::toolbar;
use kira_ui::scale::BODY_LINE;
use kira_ui::scale::MATRIX_ONE_COLUMN_W;
use kira_ui::spacer;
use kira_ui::{Side, ruled_row};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    AnyWindowHandle, App, AppContext as _, Bounds, Context, Entity, FocusHandle,
    InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Render, ScrollHandle,
    Styled as _, Subscription, Window, canvas, div, px, relative,
};
use gpui_component::input::{InputEvent, InputState};
use kira_core::slices::SliceWindow;
use kira_core::text::t;
use kira_core::view::hue::band;
use kira_core::view::overlays::open_menu;
use kira_i18n::messages::catalog::{common, workbench};
use kira_query::error::error_text;
use kira_studio::environments::matrix::Matrix;
use kira_ui::controls::{
    AlertVariant, ButtonSize, ButtonVariant, action_button, alert, empty_state,
};
use kira_ui::forms::{InlineEdit, InputSize, search_field, sync_placeholder};
use kira_ui::mark::{mark, text};
use kira_ui::style::KiraStyle as _;
use kira_ui::tokens::colours;
use kira_wire::environments::VariableEdit;

use super::actions;
use super::cells::CellEdit;
use super::data::EnvData;
use super::dialog::DialogHost;
use super::history::History;
use super::reveal::Key;
use super::{ConfigProblems, Focus, dialog_host, focus_of};
use crate::panel::CollectionsPanel;
use kira_core::view::reveal::{Ask, GRACE, Revealed, Reveals};
use kira_ui::controls::picker_trigger;
use kira_wire::model::VariableScope;

/// Below this the grid shows one column, picked in the toolbar.

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum RowMode {
    Rename,
    Describe,
}

pub(crate) struct RowEdit {
    pub name: String,
    pub mode: RowMode,
    pub field: Entity<InlineEdit>,
}

pub(crate) struct EnvironmentsView {
    pub(super) window: AnyWindowHandle,
    pub(super) data: EnvData,
    pub(super) filter: Entity<InputState>,
    pub(super) new_name: Entity<InputState>,
    pub(super) new_value: Entity<InputState>,
    /// The collection behind the default column; empty is the first.
    pub(super) collection: String,
    /// Narrow mode's one column; `None` follows the active environment.
    pub(super) shown: Option<String>,
    pub(super) editing: Option<CellEdit>,
    pub(super) row_edit: Option<RowEdit>,
    adding: Option<Entity<InlineEdit>>,
    started_adding: bool,
    /// The last rename: requests are not rewritten, so the tab offers a search for the old name.
    pub(super) renamed: Option<(String, String)>,
    pub(super) error: Option<String>,
    pub(super) revealed: Revealed<Self>,
    pub(super) history: Option<History>,
    pub(super) history_read: AsyncAction,
    /// Where each name cell was last drawn: a row's history opens under it.
    pub(super) name_cells: Rc<RefCell<HashMap<String, Bounds<Pixels>>>>,
    /// Keyed by (row name, column), column 0 being the name cell.
    pub(super) focus: HashMap<(String, usize), FocusHandle>,
    pub(super) scroll: ScrollHandle,
    pub(super) dialogs: Entity<DialogHost>,
    panel: Entity<CollectionsPanel>,
    problems: Entity<ConfigProblems>,
    pub(super) narrow: bool,
    wanted: Entity<Focus>,
    _subscriptions: Vec<Subscription>,
}

/// A field over `start`, focused with its text selected.
pub(crate) fn inline_field<V: 'static>(
    (testid, label): (&'static str, String),
    start: &str,
    allow_empty: bool,
    commit: impl Fn(&mut V, String, &mut Context<V>) + Clone + 'static,
    cancel: impl Fn(&mut V) + 'static,
    window: &mut Window,
    cx: &mut Context<V>,
) -> Entity<InlineEdit> {
    let (commits, cancels) = (cx.weak_entity(), cx.weak_entity());
    let field = cx.new(|cx| {
        InlineEdit::new(
            testid,
            label,
            start,
            move |value, _, cx| {
                let (view, value) = (commits.clone(), value.to_owned());
                let commit = commit.clone();
                cx.spawn(async move |cx| {
                    cx.update(|cx| {
                        view.update(cx, |this, cx| commit(this, value, cx)).ok();
                    });
                    Ok(())
                })
            },
            move |_, cx| {
                cancels
                    .update(cx, |this, cx| {
                        cancel(this);
                        cx.notify();
                    })
                    .ok();
            },
            window,
            cx,
        )
        .allow_empty(allow_empty)
    });
    let focus = field.clone();
    window.defer(cx, move |window, cx| {
        focus.update(cx, |field, cx| field.focus(window, cx));
    });
    field
}

impl actions::ShowsError for EnvironmentsView {
    fn show_error(&mut self, error: Option<String>) {
        self.set_error(error);
    }
}

impl Reveals for EnvironmentsView {
    type Key = Key;

    fn revealed(&mut self) -> &mut Revealed<Self> {
        &mut self.revealed
    }

    fn ask(&self, key: &Key, cx: &App) -> Ask {
        key.ask(cx)
    }

    fn failed(&mut self, _: &Key, message: String) {
        self.set_error(Some(message));
    }
}

impl EnvironmentsView {
    pub(super) fn new(win: &SliceWindow, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input =
            |window: &mut Window, cx: &mut Context<Self>| cx.new(|cx| InputState::new(window, cx));
        let filter = input(window, cx);
        let new_name = input(window, cx);
        let new_value = input(window, cx);
        let dialogs = dialog_host(win, window, cx);
        let panel = crate::panel_of(win, window, cx);
        let problems = cx.new(|cx| ConfigProblems::new(win, window, cx));
        let wanted = focus_of(&win.key, cx);
        let subscriptions = vec![
            cx.observe(&filter, |_, _, cx| cx.notify()),
            cx.observe(&wanted, |this, _, cx| this.take_focus(cx)),
            cx.subscribe_in(
                &new_name,
                window,
                |this, _, event: &InputEvent, window, cx| {
                    this.new_row_event(event, window, cx);
                },
            ),
            cx.subscribe_in(
                &new_value,
                window,
                |this, _, event: &InputEvent, window, cx| {
                    this.new_row_event(event, window, cx);
                },
            ),
        ];
        let data = EnvData::new(cx);
        let mut view = Self {
            window: window.window_handle(),
            data,
            filter,
            new_name,
            new_value,
            collection: String::new(),
            shown: None,
            editing: None,
            row_edit: None,
            adding: None,
            started_adding: false,
            renamed: None,
            error: None,
            revealed: Revealed::new(GRACE),
            history: None,
            history_read: AsyncAction::default(),
            name_cells: Rc::default(),
            focus: HashMap::new(),
            scroll: ScrollHandle::new(),
            dialogs,
            panel,
            problems,
            narrow: false,
            wanted,
            _subscriptions: subscriptions,
        };
        view.take_focus(cx);
        view
    }

    fn take_focus(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.wanted.update(cx, |focus, _| focus.0.take()) {
            self.collection = id;
            cx.notify();
        }
    }

    pub(super) fn matrix(&self, cx: &App) -> Rc<Matrix> {
        self.data.matrix(&self.collection, cx)
    }

    /// Also drops a failed history read, so the newest failure shows.
    pub(super) fn set_error(&mut self, error: Option<String>) {
        self.history_read.reset();
        self.error = error;
    }

    /// Sends `edits`; `done` runs when they were written.
    pub(super) fn apply(
        &mut self,
        edits: Vec<VariableEdit>,
        cx: &mut Context<Self>,
        done: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
    ) {
        if edits.is_empty() {
            return;
        }
        let call = actions::send(edits, cx);
        actions::run(call, cx, |this, result, cx| match result {
            Ok(_) => {
                this.set_error(None);
                done(this, cx);
            }
            Err(error) => this.set_error(Some(error_text(&error))),
        });
    }

    fn new_row_event(&mut self, event: &InputEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            InputEvent::PressEnter { .. } => self.add_row(window, cx),
            InputEvent::Change => cx.notify(),
            InputEvent::Focus | InputEvent::Blur => {}
        }
    }

    pub(super) fn clear_new_row(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for state in [&self.new_name, &self.new_value] {
            state.update(cx, |state, cx| state.set_value("", window, cx));
        }
        cx.notify();
    }

    fn add_row(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.new_name.read(cx).value().trim().to_owned();
        let value = self.new_value.read(cx).value().to_string();
        let matrix = self.matrix(cx);
        let Some(owner) = self.target(&matrix) else {
            return;
        };
        if name.is_empty() {
            return;
        }
        let mut edit = actions::edit(owner, &name, "set");
        edit.value = Some(value);
        let handle = window.window_handle();
        self.apply(vec![edit], cx, move |_, cx| {
            let this_view = cx.weak_entity();
            cx.defer(move |cx| {
                handle
                    .update(cx, |_, window, cx| {
                        this_view
                            .update(cx, |this, cx| {
                                this.clear_new_row(window, cx);
                                this.focus_new_row(window, cx);
                            })
                            .ok();
                    })
                    .ok();
            });
        });
    }

    fn focus_new_row(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The table holds the new-row field, so an empty view has to draw it first.
        self.started_adding = true;
        cx.notify();
        self.new_name
            .update(cx, |state, cx| state.focus(window, cx));
    }

    /// Where a new row's value lands: the active environment's column when shown, else the first.
    pub(super) fn target<'a>(
        &self,
        matrix: &'a Matrix,
    ) -> Option<&'a kira_studio::environments::matrix::Owner> {
        let columns = self.columns(matrix);
        columns
            .iter()
            .find(|o| o.is_active)
            .or_else(|| columns.first())
            .copied()
    }

    pub(super) fn columns<'a>(
        &self,
        matrix: &'a Matrix,
    ) -> Vec<&'a kira_studio::environments::matrix::Owner> {
        if self.narrow {
            matrix.shown(self.shown.as_deref()).into_iter().collect()
        } else {
            matrix.owners().iter().collect()
        }
    }

    pub(super) fn start_adding(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let weak = cx.weak_entity();
        let cancel = cx.weak_entity();
        let handle = window.window_handle();
        let field = cx.new(|cx| {
            InlineEdit::new(
                "matrix-new-env-name",
                t(cx, workbench::ENVIRONMENTS_NEW_LABEL, &[]),
                "",
                move |name, _, cx| {
                    let name = name.to_owned();
                    let weak = weak.clone();
                    cx.spawn(async move |cx| {
                        cx.update(|cx| {
                            weak.update(cx, |this, cx| this.create_environment(name, cx))
                                .ok();
                        });
                        Ok(())
                    })
                },
                move |_, cx| {
                    cancel
                        .update(cx, |this, cx| {
                            this.adding = None;
                            cx.notify();
                        })
                        .ok();
                },
                window,
                cx,
            )
        });
        let focus = field.clone();
        cx.defer(move |cx| {
            handle
                .update(cx, |_, window, cx| {
                    focus.update(cx, |field, cx| field.focus(window, cx));
                })
                .ok();
        });
        self.adding = Some(field);
        cx.notify();
    }

    fn create_environment(&mut self, name: String, cx: &mut Context<Self>) {
        self.adding = None;
        let call = actions::create_environment(name, cx);
        actions::run(call, cx, |this, result, _| match result {
            Ok(created) => this.shown = Some(created.id),
            Err(error) => this.set_error(Some(error_text(&error))),
        });
        cx.notify();
    }

    fn collection_menu(
        &self,
        window: &Window,
        at: gpui::Point<gpui::Pixels>,
        cx: &mut Context<Self>,
    ) {
        let weak = cx.weak_entity();
        let current = self
            .data
            .collection(&self.collection, cx)
            .map(|c| c.id.clone());
        let items = self
            .data
            .collections(cx)
            .iter()
            .map(|c| {
                super::table::radio(
                    "matrix-collection-option",
                    &c.id,
                    &c.name,
                    None,
                    &weak,
                    |this: &mut Self, id, _| this.collection = id,
                )
            })
            .collect();
        open_menu(
            window,
            at,
            super::table::radios("collection", current, items),
            cx,
        );
    }

    fn owner_menu(&self, window: &Window, at: gpui::Point<gpui::Pixels>, cx: &mut Context<Self>) {
        let weak = cx.weak_entity();
        let matrix = self.matrix(cx);
        let current = matrix.shown(self.shown.as_deref()).map(|o| o.id.clone());
        let items = matrix
            .owners()
            .iter()
            .map(|o| {
                super::table::radio(
                    "matrix-env-option",
                    &o.id,
                    &o.name,
                    o.is_environment().then(|| o.color.clone()),
                    &weak,
                    |this: &mut Self, id, _| this.shown = Some(id),
                )
            })
            .collect();
        open_menu(
            window,
            at,
            super::table::radios("owner", current, items),
            cx,
        );
    }

    /// The view head, on the shown environment's band.
    fn head(&self, matrix: &Matrix, cx: &App) -> impl IntoElement + use<> {
        let shown = matrix.shown(self.shown.as_deref());
        let tint = shown
            .filter(|o| o.is_environment())
            .and_then(|o| band(&o.color));
        let mut head = toolbar();
        if let Some((rest, _)) = tint {
            head = head.band(rest.hsla());
        }
        head.child(
            div()
                .flex()
                .flex_none()
                .justify_center()
                .w(IconSize::Md.px())
                .child(
                    kira_ui::icon("variable-group")
                        .sized(IconSize::Sm)
                        .ink(colours::FG_MUTED),
                ),
        )
        .child(
            mark(
                "variables-target",
                text(t(cx, common::MODULE_VARIABLES_LABEL, &[])),
            )
            .heading(1),
        )
    }

    fn toolbar(&self, matrix: &Matrix, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view = cx.entity();
        let button = |id: &'static str, label: gpui::SharedString, icon: &'static str| {
            action_button(id)
                .label(label)
                .icon(icon)
                .variant(ButtonVariant::Toolbar)
                .size(ButtonSize::Kira)
        };
        let collections = self.data.collections(cx);
        let collection = self
            .data
            .collection(&self.collection, cx)
            .map(|c| c.name.clone())
            .unwrap_or_default();
        let shown = matrix.shown(self.shown.as_deref());
        let mut bar = toolbar().child(
            search_field(
                "variables-filter",
                &self.filter,
                t(cx, common::FIELD_FILTER_BY_NAME_PLACEHOLDER, &[]),
                t(cx, common::ACTION_CLEAR_SEARCH_LABEL, &[]),
            )
            .size(InputSize::Kira)
            .fit(kira_ui::Fit::Wide(Width::W56)),
        );
        if collections.len() > 1 {
            let at = view.clone();
            bar = bar.child(
                button("matrix-collection-picker", collection.into(), "library").on_press(
                    move |window, cx| {
                        let point = window.mouse_position();
                        at.update(cx, |this, cx| this.collection_menu(window, point, cx));
                    },
                ),
            );
        }
        if self.narrow && !matrix.owners().is_empty() {
            let at = view.clone();
            let name = shown.map(|o| o.name.clone()).unwrap_or_default();
            let collection_owner = shown.is_some_and(|o| o.scope != VariableScope::ENVIRONMENT);
            let value = div()
                .flex()
                .items_center()
                .gap_by(Space::S3)
                .children(collection_owner.then(|| kira_ui::icon("library").sized(IconSize::Sm)))
                .child(text(name));
            bar = bar.child(picker_trigger("matrix-env-picker", value).on_press(
                move |window, cx| {
                    let point = window.mouse_position();
                    at.update(cx, |this, cx| this.owner_menu(window, point, cx));
                },
            ));
        }
        bar = bar.child(spacer());
        match &self.adding {
            Some(field) => bar = bar.child(div().wide(Width::W48).child(field.clone())),
            None => {
                let at = view.clone();
                bar = bar.child(
                    button(
                        "matrix-new-env",
                        t(cx, workbench::ENVIRONMENTS_NEW_LABEL, &[]).into(),
                        "server-environment",
                    )
                    .on_press(move |window, cx| {
                        at.update(cx, |this, cx| this.start_adding(window, cx));
                    }),
                );
            }
        }
        if !matrix.owners().is_empty() {
            bar = bar.child(
                button(
                    "matrix-add",
                    t(cx, common::ACTION_ADD_VARIABLE_LABEL, &[]).into(),
                    "add",
                )
                .on_press(move |window, cx| {
                    view.update(cx, |this, cx| this.focus_new_row(window, cx));
                }),
            );
        }
        bar
    }

    fn strip(&self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        let view = cx.entity();
        let dismiss = |id: &'static str, run: fn(&mut Self)| {
            let view = view.clone();
            close_button(id, t(cx, common::ACTION_DISMISS_LABEL, &[])).on_press(move |_, cx| {
                view.update(cx, |this, cx| {
                    run(this);
                    cx.notify();
                });
            })
        };
        if let Some(error) = self.history_read.error().or(self.error.as_deref()) {
            let dismiss = dismiss("variables-error-dismiss", |this| this.set_error(None));
            return error_alert("variables-error", Some(error.to_owned()))
                .strip()
                .action(dismiss)
                .into_iter()
                .next()
                .map(IntoElement::into_any_element);
        }
        if let Some((from, to)) = &self.renamed {
            let message = t(
                cx,
                workbench::ENVIRONMENTS_VARIABLES_RENAME_NOTICE_DESCRIPTION,
                &[("from", from.clone().into()), ("to", to.clone().into())],
            );
            let usages = view.clone();
            return Some(
                mark(
                    "variables-renamed",
                    alert(AlertVariant::Info)
                        .strip(true)
                        .child(div().flex_1().child(text(message)))
                        .child(
                            action_button("variables-find-usages")
                                .icon("search")
                                .label(t(
                                    cx,
                                    workbench::ENVIRONMENTS_VARIABLES_RENAME_FIND_USAGES_LABEL,
                                    &[],
                                ))
                                .variant(ButtonVariant::Toolbar)
                                .size(ButtonSize::Kira)
                                .on_press(move |window, cx| {
                                    usages.update(cx, |this, cx| this.find_usages(window, cx));
                                }),
                        )
                        .child(dismiss("variables-renamed-dismiss", |this| {
                            this.renamed = None;
                        })),
                )
                .into_any_element(),
            );
        }
        let storage = &self.data.config(cx)?.storage;
        if storage.available {
            return None;
        }
        Some(
            mark(
                "variables-secrets-unavailable",
                alert(AlertVariant::Warn)
                    .strip(true)
                    .child(text(storage.reason.clone().unwrap_or_default())),
            )
            .into_any_element(),
        )
    }

    /// The collections search for `{{old}}`, in the side panel.
    fn find_usages(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((from, _)) = self.renamed.take() else {
            return;
        };
        let query = format!("{{{{{from}}}}}");
        self.panel
            .update(cx, |panel, cx| panel.search_for(query, window, cx));
        cx.notify();
    }

    fn empty(&self, matrix: &Matrix, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view = cx.entity();
        let button = |id: &'static str, label: String, icon: &'static str, primary: bool| {
            action_button(id)
                .label(label)
                .icon(icon)
                .variant(if primary {
                    ButtonVariant::DialogPrimary
                } else {
                    ButtonVariant::Dialog
                })
                .size(ButtonSize::KiraLg)
        };
        let mut actions_row = div().flex().gap_by(Space::S3);
        if !matrix.owners().is_empty() {
            let at = view.clone();
            actions_row = actions_row.child(
                button(
                    "matrix-empty-add",
                    t(cx, common::ACTION_ADD_VARIABLE_LABEL, &[]),
                    "add",
                    true,
                )
                .on_press(move |window, cx| {
                    at.update(cx, |this, cx| this.focus_new_row(window, cx));
                }),
            );
        }
        let at = view.clone();
        actions_row = actions_row.child(
            button(
                "matrix-empty-new-env",
                t(cx, workbench::ENVIRONMENTS_NEW_LABEL, &[]),
                "server-environment",
                false,
            )
            .on_press(move |window, cx| {
                at.update(cx, |this, cx| this.start_adding(window, cx));
            }),
        );
        if self.data.collections(cx).is_empty() {
            let panel = self.panel.clone();
            actions_row = actions_row.child(
                button(
                    "matrix-empty-new-collection",
                    t(cx, common::NEW_COLLECTION_LABEL, &[]),
                    "new-folder",
                    false,
                )
                .on_press(move |_, cx| {
                    panel.update(cx, |panel, cx| panel.create_collection(cx));
                }),
            );
        }
        mark(
            "matrix-empty",
            div().flex().flex_col().flex_1().child(
                empty_state(t(cx, workbench::ENVIRONMENTS_VARIABLES_EMPTY_TITLE, &[]))
                    .icon("variable-group")
                    .description(t(
                        cx,
                        workbench::ENVIRONMENTS_VARIABLES_EMPTY_DESCRIPTION,
                        &[],
                    ))
                    .fill(true)
                    .child(actions_row),
            ),
        )
    }

    fn footer(&self, matrix: &Matrix, cx: &App) -> impl IntoElement + use<> {
        let count = |message, count: usize| t(cx, message, &[("count", count.into())]);
        let counts = t(
            cx,
            common::COMMA_PAIR_LABEL,
            &[
                (
                    "first",
                    count(common::FIELD_VARIABLE_COUNT_LABEL, matrix.name_count()).into(),
                ),
                (
                    "second",
                    count(
                        workbench::ENVIRONMENTS_VARIABLES_FOOTER_ENVIRONMENTS_LABEL,
                        matrix.environments().count(),
                    )
                    .into(),
                ),
            ],
        );
        let mut footer = ruled_row(Side::Top, Space::S5, None)
            .pad_x(Space::S5)
            .pad_y(Space::S3)
            .child(mark("matrix-footer-counts", text(counts)));
        let missing = matrix.missing();
        if missing > 0 {
            let words = count(
                workbench::ENVIRONMENTS_VARIABLES_FOOTER_MISSING_STATUS,
                missing,
            );
            footer = footer.child(mark(
                "matrix-footer-missing",
                row(Space::S2)
                    .child(toned_icon(UiTone::Warn, "warning", IconSize::Xs))
                    .child(toned(UiTone::Warn, words)),
            ));
        }
        if !self.narrow {
            footer = footer.child(div().flex_1()).child(text(t(
                cx,
                workbench::ENVIRONMENTS_VARIABLES_FOOTER_SAVED_HINT,
                &[],
            )));
        }
        mark("matrix-footer", note_of(UiTone::Muted, footer).flex_none())
    }
}

impl Render for EnvironmentsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.data.ensure(&self.collection, cx);
        for (input, placeholder) in [
            (&self.filter, common::FIELD_FILTER_BY_NAME_PLACEHOLDER),
            (&self.new_name, common::ACTION_ADD_VARIABLE_LABEL),
        ] {
            sync_placeholder(input, t(cx, placeholder, &[]).into(), window, cx);
        }
        let matrix = self.matrix(cx);
        let empty = !self.started_adding
            && !matrix.has_names()
            && matrix.environments().next().is_none()
            && self.filter.read(cx).value().is_empty();
        let weak = cx.weak_entity();
        let narrow = self.narrow;
        let probe = canvas(
            move |bounds, _, cx| {
                let next = bounds.size.width < px(MATRIX_ONE_COLUMN_W);
                if next != narrow {
                    weak.update(cx, |this, cx| {
                        this.narrow = next;
                        cx.notify();
                    })
                    .ok();
                }
            },
            |_, (), _, _| {},
        )
        .absolute()
        .size_full();
        let mut view = div()
            .id("variables-root")
            .bg(colours::BG.hsla())
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .line_height(relative(BODY_LINE))
            .child(probe)
            .child(self.head(&matrix, cx))
            .child(self.toolbar(&matrix, cx))
            .children(self.strip(cx))
            .child(self.problems.clone());
        if empty {
            view = view.child(self.empty(&matrix, cx));
        } else {
            view = view
                .child(self.table(&matrix, window, cx))
                .child(self.footer(&matrix, cx));
        }
        view = view.children(self.history_popover(cx));
        mark("variables-matrix", view)
    }
}
