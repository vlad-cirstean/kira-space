//! Settings > Shared config: the repository, its fetch and pull, and each module's mode. It acts on
//! the service at once, outside the dialog's draft.

use kira_ui::column;
use kira_ui::controls::data_of;
use kira_ui::controls::data_text;
use kira_ui::controls::hint;
use kira_ui::row;
use kira_ui::scale::Space;
use kira_ui::scale::Width;
use kira_ui::table::{Cell, ColumnWidth, table, table_column, table_row};
use std::collections::HashMap;

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    Subscription, Window, div,
};
use gpui_component::input::{InputEvent, InputState};
use gpui_component::select::{SelectEvent, SelectState};
use kira_core::announce::announce;
use kira_core::behaviour::action::{AsyncAction, held};
use kira_core::clock::Clock;
use kira_core::dialogs::confirm::Question;
use kira_core::slices::SettingsDraft;
use kira_core::text::t;
use kira_core::view::confirm::ask;
use kira_i18n::format;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, space};
use kira_query::client::{self, Call, CallError};
use kira_query::error::error_text;
use kira_ui::controls::{
    AlertVariant, ButtonSize, ButtonVariant, action_button, alert, error_alert,
};
use kira_ui::forms::{Choice, SelectSize, field, form_input, form_select};
use kira_ui::mark::{mark, text};
use kira_wire::bridge::{
    CONFIG_SYNC_SERVICE_APPLY, CONFIG_SYNC_SERVICE_FETCH_NOW, CONFIG_SYNC_SERVICE_PREVIEW,
    CONFIG_SYNC_SERVICE_REMOVE_REPO, CONFIG_SYNC_SERVICE_SET_FETCH_MINUTES,
    CONFIG_SYNC_SERVICE_SET_MODE, CONFIG_SYNC_SERVICE_SET_REPO, ConfigSyncApplyArgs,
    ConfigSyncFetchArgs, ConfigSyncMinutesArgs, ConfigSyncModeArgs, ConfigSyncSetRepoArgs,
};
use kira_wire::configsync::{ModuleInfo, Status};

use crate::config_sync::{ConfigSync, module_label, open_review};

type Modes = SelectState<Vec<Choice>>;

/// Applies a pull in place; `false` when a conflict needs the review window. The status it leaves
/// comes by the push every change sends.
fn pull(cx: &App) -> impl Future<Output = Result<bool, CallError>> + use<> {
    let preview = client::call(CONFIG_SYNC_SERVICE_PREVIEW, [], cx);
    let cx = cx.to_async();
    async move {
        let preview = preview.wait().await?;
        if preview.rows.iter().any(|row| row.kind == "conflict") {
            return Ok(false);
        }
        let args = ConfigSyncApplyArgs {
            token: preview.token,
            choices: Default::default(),
        };
        let apply = cx.update(|cx| client::call(CONFIG_SYNC_SERVICE_APPLY, (args,), cx));
        apply.wait().await?;
        cx.update(|cx| {
            let pulled = t(cx, space::SETTINGS_CONFIG_SYNC_PULLED_ANNOUNCE, &[]);
            announce(pulled, cx);
        });
        Ok(true)
    }
}

/// A module's mode select, rebuilt when the modes or the chosen one change.
struct ModeSelect {
    state: Entity<Modes>,
    shown: (String, Vec<String>),
    _picked: Subscription,
}

pub(crate) struct ConfigSyncPane {
    window_key: String,
    shared: Entity<ConfigSync>,
    url: Entity<InputState>,
    branch: Entity<InputState>,
    minutes: Entity<InputState>,
    /// The interval the input last took.
    shown_minutes: Option<i64>,
    editing: bool,
    conflict: bool,
    action: AsyncAction,
    /// The button whose change `action` runs, so only that one spins.
    running: Option<&'static str>,
    pull: AsyncAction,
    modes: HashMap<String, ModeSelect>,
    _subscriptions: Vec<Subscription>,
}

fn mode_label(mode: &str, cx: &App) -> String {
    let message = match mode {
        "local" => space::SETTINGS_CONFIG_SYNC_MODE_LOCAL_OPTION,
        "shared" => space::SETTINGS_CONFIG_SYNC_MODE_SHARED_OPTION,
        "combined" => space::SETTINGS_CONFIG_SYNC_MODE_COMBINED_OPTION,
        other => return other.to_owned(),
    };
    t(cx, message, &[])
}

impl ConfigSyncPane {
    pub(crate) fn new(
        draft: &Entity<SettingsDraft>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let shared = ConfigSync::shared(cx);
        let url = cx.new(|cx| InputState::new(window, cx));
        let branch = cx.new(|cx| InputState::new(window, cx).default_value("main"));
        let minutes = cx.new(|cx| InputState::new(window, cx));
        let subscriptions = vec![
            cx.observe(&shared, |_, _, cx| cx.notify()),
            cx.subscribe(&url, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            }),
            cx.subscribe(&minutes, |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Blur | InputEvent::PressEnter { .. }) {
                    this.save_minutes(cx);
                }
            }),
        ];
        Self {
            window_key: draft.read(cx).window_key.clone(),
            shared,
            url,
            branch,
            minutes,
            shown_minutes: None,
            editing: false,
            conflict: false,
            action: AsyncAction::default(),
            running: None,
            pull: AsyncAction::default(),
            modes: HashMap::new(),
            _subscriptions: subscriptions,
        }
    }

    /// Sends a change and shows the status it answers with.
    fn change(&mut self, call: Call<Status>, cx: &mut Context<Self>) {
        self.running = None;
        let shared = self.shared.clone();
        self.pull.reset();
        self.action.run_latest(
            cx,
            |this| &mut this.action,
            move |cx| {
                held(cx, call.wait(), move |result, cx| {
                    if let Ok(status) = result {
                        shared.update(cx, |shared, cx| shared.set(status.clone(), cx));
                    }
                })
            },
            |_, this, _| this.editing = false,
        );
        cx.notify();
    }

    fn spinning(&self, button: &str) -> bool {
        self.action.pending() && self.running == Some(button)
    }

    fn save_repo(&mut self, cx: &mut Context<Self>) {
        let args = ConfigSyncSetRepoArgs {
            url: self.url.read(cx).value().to_string(),
            branch: self.branch.read(cx).value().to_string(),
            window_key: self.window_key.clone(),
        };
        self.change(client::call(CONFIG_SYNC_SERVICE_SET_REPO, (args,), cx), cx);
        self.running = Some("add");
    }

    fn save_minutes(&mut self, cx: &mut Context<Self>) {
        let typed: Option<i64> = self.minutes.read(cx).value().trim().parse().ok();
        let Some(minutes) = typed.filter(|m| *m > 0 && Some(*m) != self.shown_minutes) else {
            return;
        };
        self.shown_minutes = Some(minutes);
        let args = (ConfigSyncMinutesArgs { minutes },);
        self.change(
            client::call(CONFIG_SYNC_SERVICE_SET_FETCH_MINUTES, args, cx),
            cx,
        );
    }

    fn start_change(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let held = self.shared.read(cx).status(cx).cloned().unwrap_or_default();
        let branch = if held.branch.is_empty() {
            "main".to_owned()
        } else {
            held.branch
        };
        self.url
            .update(cx, |i, cx| i.set_value(held.url, window, cx));
        self.branch
            .update(cx, |i, cx| i.set_value(branch, window, cx));
        self.editing = true;
        cx.notify();
    }

    /// Applies a pull without conflicts in place; a conflict needs the review window. A pull once
    /// started runs to its end, pane or no pane.
    fn pull_now(&mut self, cx: &mut Context<Self>) {
        self.conflict = false;
        self.action.reset();
        self.pull.run(
            cx,
            |this| &mut this.pull,
            |cx| held(cx, pull(cx), |_, _| {}),
            |applied, this, cx| {
                if !applied {
                    this.conflict = true;
                    open_review(cx);
                }
            },
        );
    }

    fn mode_select(
        &mut self,
        module: &ModuleInfo,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<Modes> {
        let shown = (module.mode.clone(), module.modes.clone());
        if let Some(held) = self.modes.get(&module.name)
            && held.shown == shown
        {
            return held.state.clone();
        }
        let options: Vec<Choice> = module
            .modes
            .iter()
            .map(|mode| Choice(mode_label(mode, cx).into()))
            .collect();
        let chosen = Choice(mode_label(&module.mode, cx).into()).0;
        let state = cx.new(|cx| {
            let mut state = SelectState::new(options, None, window, cx);
            state.set_selected_value(&chosen, window, cx);
            state
        });
        let (name, modes) = (module.name.clone(), module.modes.clone());
        let picked = cx.subscribe(
            &state,
            move |this: &mut Self, _, event: &SelectEvent<Vec<Choice>>, cx| {
                let SelectEvent::Confirm(Some(label)) = event else {
                    return;
                };
                let Some(mode) = modes.iter().find(|mode| mode_label(mode, cx) == **label) else {
                    return;
                };
                let args = ConfigSyncModeArgs {
                    module: name.clone(),
                    mode: mode.clone(),
                };
                this.change(client::call(CONFIG_SYNC_SERVICE_SET_MODE, (args,), cx), cx);
            },
        );
        self.modes.insert(
            module.name.clone(),
            ModeSelect {
                state: state.clone(),
                shown,
                _picked: picked,
            },
        );
        state
    }

    fn button(
        testid: &'static str,
        label: Message,
        variant: ButtonVariant,
        cx: &mut Context<Self>,
        press: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> kira_ui::controls::ActionButton {
        let pane = cx.weak_entity();
        let size = if variant == ButtonVariant::Link {
            ButtonSize::Inline
        } else {
            ButtonSize::KiraLg
        };
        action_button(testid)
            .label(t(cx, label, &[]))
            .variant(variant)
            .size(size)
            .on_press(move |window, cx| {
                pane.update(cx, |pane, cx| press(pane, window, cx)).ok();
            })
    }

    fn form(&self, cx: &mut Context<Self>) -> AnyElement {
        let typed = self.url.read(cx).value().trim().is_empty();
        let add = Self::button(
            "config-sync-add",
            space::SETTINGS_CONFIG_SYNC_ADD_LABEL,
            ButtonVariant::DialogPrimary,
            cx,
            |this, _, cx| this.save_repo(cx),
        )
        .disabled(typed || self.action.pending())
        .pending(self.spinning("add"));
        column(Space::S5)
            .child(
                field(t(cx, space::SETTINGS_CONFIG_SYNC_URL_LABEL, &[]))
                    .child(form_input("config-sync-url", &self.url)),
            )
            .child(
                field(t(cx, common::FIELD_BRANCH_LABEL, &[]))
                    .child(form_input("config-sync-branch", &self.branch)),
            )
            .child(row(Space::S0).child(add))
            .into_any_element()
    }

    fn repository(&mut self, status: &Status, cx: &mut Context<Self>) -> AnyElement {
        let change = Self::button(
            "config-sync-change",
            space::SETTINGS_CONFIG_SYNC_CHANGE_LABEL,
            ButtonVariant::Link,
            cx,
            |this, window, cx| this.start_change(window, cx),
        );
        let remove = Self::button(
            "config-sync-remove",
            common::ACTION_REMOVE_LABEL,
            ButtonVariant::Link,
            cx,
            |_, window, cx| {
                let pane = cx.weak_entity();
                let title = t(cx, space::SETTINGS_CONFIG_SYNC_REMOVE_CONFIRM_TITLE, &[]);
                let body = t(cx, space::SETTINGS_CONFIG_SYNC_REMOVE_CONFIRM_BODY, &[]);
                let confirm = t(cx, common::ACTION_REMOVE_LABEL, &[]);
                ask(
                    Question::danger(title, body, confirm),
                    window.window_handle().window_id(),
                    cx,
                    move |cx| {
                        pane.update(cx, |pane, cx| {
                            let call = client::call(CONFIG_SYNC_SERVICE_REMOVE_REPO, [], cx);
                            pane.change(call, cx);
                        })
                        .ok();
                    },
                );
            },
        );
        mark(
            "config-sync-repo",
            column(Space::S2)
                .child(mark("config-sync-repo-url", data_text(status.url.clone())))
                .child(data_of(hint(status.branch.clone())))
                .child(row(Space::S5).child(change).child(remove)),
        )
        .into_any_element()
    }

    fn changes(&self, status: &Status, cx: &mut Context<Self>) -> AnyElement {
        let words = if status.changes > 0 {
            let count = [("count", status.changes.into())];
            t(cx, space::SETTINGS_CONFIG_SYNC_CHANGES_STATUS, &count)
        } else {
            t(cx, space::SETTINGS_CONFIG_SYNC_UP_TO_DATE_STATUS, &[])
        };
        let mut line =
            row(Space::S5).child(mark("config-sync-changes-status", div().child(text(words))));
        if status.changes > 0 {
            line = line
                .child(Self::button(
                    "config-sync-review",
                    space::CONFIG_SYNC_TOAST_REVIEW_LABEL,
                    ButtonVariant::Dialog,
                    cx,
                    |_, _, cx| open_review(cx),
                ))
                .child(
                    Self::button(
                        "config-sync-pull",
                        common::ACTION_PULL_LABEL,
                        ButtonVariant::DialogPrimary,
                        cx,
                        |this, _, cx| this.pull_now(cx),
                    )
                    .pending(self.pull.pending()),
                );
        }
        mark("config-sync-changes", line).into_any_element()
    }

    fn modules(
        &mut self,
        status: &Status,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // The widths the web's automatic layout gives these words and the mode select.
        let columns = [
            (space::SETTINGS_CONFIG_SYNC_MODULE_LABEL, ColumnWidth::Grow),
            (common::MODE_LABEL, ColumnWidth::Fixed(Width::W40.px())),
            (
                space::SETTINGS_CONFIG_SYNC_UNITS_LABEL,
                ColumnWidth::Fixed(Width::W18.px()),
            ),
            (
                space::SETTINGS_CONFIG_SYNC_DEACTIVATED_LABEL,
                ColumnWidth::Fixed(Width::W30.px()),
            ),
        ]
        .map(|(label, width)| table_column(t(cx, label, &[])).width(width));
        let mut rows = Vec::new();
        for module in &status.modules {
            let name = module_label(&module.name, cx);
            let state = self.mode_select(module, window, cx);
            let aria = t(
                cx,
                space::SETTINGS_CONFIG_SYNC_MODE_ARIA,
                &[("module", name.clone().into())],
            );
            let options: Vec<gpui::SharedString> = module
                .modes
                .iter()
                .map(|mode| mode_label(mode, cx).into())
                .collect();
            let testid = format!("config-sync-mode-{}", module.name);
            let select = form_select(
                format!("{testid}-box"),
                &state,
                aria,
                SelectSize::Kira,
                false,
                false,
                &options,
            );
            let mode = mark(testid, div().child(select)).text_input(module.mode.clone());
            let row = table_row([
                Cell::text(name),
                Cell::element(mode),
                Cell::text(module.units.to_string()),
                Cell::text(module.deactivated.to_string()),
            ]);
            rows.push(row.testid(format!("config-sync-module-{}", module.name)));
        }
        table("config-sync-modules", columns)
            .rows(rows)
            .into_any_element()
    }
}

impl Render for ConfigSyncPane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shared = self.shared.read(cx);
        let status = shared.status(cx).cloned();
        let failure = self
            .action
            .error()
            .or_else(|| self.pull.error())
            .map(str::to_owned)
            .or_else(|| shared.error(cx).map(error_text));
        let configured = status.as_ref().is_some_and(|s| s.configured);
        let mut view =
            column(Space::S5).child(hint(t(cx, space::SETTINGS_CONFIG_SYNC_DESCRIPTION, &[])));
        view = view.children(error_alert("config-sync-pane-error", failure));
        if !configured || self.editing {
            view = view.child(self.form(cx));
        }
        let Some(status) = status.filter(|s| s.configured && !self.editing) else {
            return view;
        };
        if self.shown_minutes != Some(status.fetch_minutes) {
            self.shown_minutes = Some(status.fetch_minutes);
            let value = status.fetch_minutes.to_string();
            self.minutes
                .update(cx, |i, cx| i.set_value(value, window, cx));
        }
        view = view.child(self.repository(&status, cx));
        if let Some(problem) = &status.problem {
            view = view.child(mark(
                "config-sync-problem",
                alert(AlertVariant::Warn).child(text(problem.message.clone())),
            ));
        }
        let fetched = if status.fetched_at.is_empty() {
            t(cx, space::SETTINGS_CONFIG_SYNC_NEVER_FETCHED_STATUS, &[])
        } else {
            let time = status
                .fetched_at
                .parse::<jiff::Timestamp>()
                .ok()
                .and_then(|at| {
                    format::date_time(Clock::locale(cx), at.as_millisecond(), &Clock::zone(cx))
                })
                .unwrap_or_default();
            t(
                cx,
                space::SETTINGS_CONFIG_SYNC_FETCHED_STATUS,
                &[("time", time.into())],
            )
        };
        let fetch = Self::button(
            "config-sync-fetch",
            space::SETTINGS_CONFIG_SYNC_FETCH_NOW_LABEL,
            ButtonVariant::Dialog,
            cx,
            |this, _, cx| {
                let args = ConfigSyncFetchArgs {
                    window_key: this.window_key.clone(),
                };
                let call = client::call(CONFIG_SYNC_SERVICE_FETCH_NOW, (args,), cx);
                this.change(call, cx);
                this.running = Some("fetch");
            },
        )
        .disabled(status.fetching || self.action.pending())
        .pending(status.fetching || self.spinning("fetch"));
        view = view
            .child(
                field(t(cx, space::SETTINGS_CONFIG_SYNC_INTERVAL_LABEL, &[]))
                    .child(form_input("config-sync-interval", &self.minutes)),
            )
            .child(
                row(Space::S5)
                    .child(fetch)
                    .child(mark("config-sync-fetched", div().child(hint(fetched)))),
            )
            .child(self.changes(&status, cx));
        if self.conflict {
            view = view.child(mark(
                "config-sync-conflict-hint",
                div().child(hint(t(
                    cx,
                    space::SETTINGS_CONFIG_SYNC_PULL_CONFLICTS_HINT,
                    &[],
                ))),
            ));
        }
        if !status.modules.is_empty() {
            view = view.child(self.modules(&status, window, cx));
        }
        view
    }
}
