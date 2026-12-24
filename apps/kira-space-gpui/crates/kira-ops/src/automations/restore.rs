//! The scripts a quit or crash ended: the panel's banner and the dialog that starts them again.
//! Nothing opens by itself.

use std::collections::HashMap;

use gpui::{
    AnyElement, App, Context, Entity, IntoElement, ParentElement as _, Render, Styled as _,
    Subscription, Window, div, px,
};
use kira_core::restore::{Confirmed, Picks, RestoreDialog, Sheet, restore_dialog, script_row};
use kira_core::tabs::repo::TerminalLaunch;
use kira_core::terminals::registry::Status;
use kira_core::terminals::{Launch, TerminalStore};
use kira_core::text::t;
use kira_core::view::PRODUCT;
use kira_core::view::dialog_host::DialogView;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{automations as msg, common};
use kira_query::client::{self, Keep};
use kira_query::error::error_text;
use kira_query::key::{Key, Prefix};
use kira_query::query::Query;
use kira_ui::controls::{AlertVariant, ButtonSize, ButtonVariant, action_button, alert};
use kira_ui::mark::{mark, text};
use kira_ui::tokens::lengths;
use kira_wire::bridge as b;
use kira_wire::scriptruns::{RestoreArgs, RestoreChoice, RestoreItem, RestoreState, Started};

use super::dialogs::Dialogs;
use super::flow::{self, TabKey, Win};
use super::host::{Slot, close, lost};

/// The grid a terminal starts at before any view has measured one.
const COLS: i64 = 80;
const ROWS: i64 = 24;

fn offer_query<V: 'static>(
    cx: &mut Context<V>,
) -> (Option<Query<RestoreState>>, Vec<Subscription>) {
    let query = Key::new(b::SCRIPT_RUNS_SERVICE_RESTORE_STATE, &[])
        .ok()
        .map(|key| Query::new(&key, Keep::WhileOpen, cx));
    let watch = query.iter().map(|q| q.observe(cx)).collect();
    (query, watch)
}

fn items(query: &Option<Query<RestoreState>>, cx: &App) -> Vec<RestoreItem> {
    query
        .as_ref()
        .and_then(|q| q.state(cx).data)
        .map(|s| s.items.clone())
        .unwrap_or_default()
}

/// Started runs leave the offer and the run list gains them.
fn settle(cx: &mut App) {
    client::invalidate(&Prefix::service("ScriptRunsService"), cx);
}

/// The banner over the panel while a restore is offered.
pub(crate) struct RestoreBanner {
    dialogs: Entity<Dialogs>,
    offer: Option<Query<RestoreState>>,
    _watch: Vec<Subscription>,
}

impl RestoreBanner {
    pub(crate) fn new(win: &Win, cx: &mut Context<Self>) -> Self {
        let (offer, watch) = offer_query(cx);
        Self {
            dialogs: Dialogs::of(&win.key, cx),
            offer,
            _watch: watch,
        }
    }
}

impl Render for RestoreBanner {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let count = items(&self.offer, cx).len();
        if count == 0 {
            return div();
        }
        let count = i64::try_from(count).unwrap_or(i64::MAX);
        let words = t(
            cx,
            msg::RESTORE_BANNER_BODY,
            &[("count", Arg::Count(count)), ("app", PRODUCT.into())],
        );
        let dialogs = self.dialogs.clone();
        let review = action_button("runs-restore-review")
            .label(t(cx, msg::RESTORE_BANNER_REVIEW_LABEL, &[]))
            .variant(ButtonVariant::Dialog)
            .size(ButtonSize::Kira)
            .on_press(move |_, cx| {
                settle(cx);
                dialogs.update(cx, Dialogs::open_restore);
            });
        let row = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(lengths::S_3))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex_basis(px(192.0))
                    .child(text(words)),
            )
            .child(div().flex_none().ml_auto().child(review));
        div().flex_none().child(mark(
            "runs-restore-banner",
            alert(AlertVariant::Info).strip(true).child(row.flex_1()),
        ))
    }
}

pub(crate) struct RestoreSheet {
    win: Win,
    offer: Option<Query<RestoreState>>,
    picks: Picks,
    pending: bool,
    dismissing: bool,
    call_error: String,
    /// Started terminals still waiting for their shell: run id and tab id.
    starting: Vec<(String, String)>,
    /// Failures of the last restore by run id.
    errors: HashMap<String, String>,
    top: bool,
    _watch: Vec<Subscription>,
}

impl DialogView for RestoreSheet {
    fn set_top(&mut self, top: bool) {
        self.top = top;
    }
}

impl Slot for RestoreSheet {
    type Key = ();

    fn wanted(dialogs: &Dialogs) -> Option<()> {
        dialogs.restore.then_some(())
    }

    fn clear(dialogs: &mut Dialogs) {
        dialogs.restore = false;
    }

    fn build((): (), win: &Win, _: &mut Window, cx: &mut Context<Self>) -> Self {
        let (offer, mut watch) = offer_query(cx);
        let terminals = TerminalStore::shared(cx);
        watch.push(cx.observe(&terminals, |this, _, cx| this.answer(cx)));
        Self {
            win: win.clone(),
            offer,
            picks: Picks::default(),
            pending: false,
            dismissing: false,
            call_error: String::new(),
            starting: Vec::new(),
            errors: HashMap::new(),
            top: true,
            _watch: watch,
        }
    }
}

impl RestoreSheet {
    fn shut(&mut self, cx: &mut Context<Self>) {
        close::<Self>(&Dialogs::of(&self.win.key, cx), cx);
    }

    /// Opens the started run's tab the way the run dialog does.
    fn open_started(&mut self, item: &RestoreItem, started: Started, cx: &mut App) {
        let key = TabKey {
            script_id: item.script_id.clone(),
            task_id: item.task_id.clone(),
            branch_id: item.branch_id.clone(),
        };
        let Some(terminal) = started.terminal else {
            flow::open_run(&self.win, &key, &started.run_id, &item.script_name, cx);
            return;
        };
        let launch = TerminalLaunch {
            command: item.command.clone(),
            label: item.script_name.clone(),
            color: Some(item.color.clone()),
            kind: Some("script".into()),
            script_id: key.script_id,
            launch_token: terminal.token,
            task_id: key.task_id,
            branch_id: key.branch_id,
            ..TerminalLaunch::default()
        };
        // Every restored script starts now: a tab's view would only start it once shown.
        let start = Launch {
            cwd: terminal.cwd.clone(),
            cols: COLS,
            rows: ROWS,
            window_key: self.win.key.clone(),
            command: launch.command.clone(),
            launch_kind: "script".into(),
            script_id: launch.script_id.clone(),
            launch_token: launch.launch_token.clone(),
            ..Launch::default()
        };
        let tab_id = flow::open_terminal(&self.win, terminal.cwd, launch, cx);
        let start = Launch {
            tab_id: tab_id.clone(),
            ..start
        };
        self.starting.push((item.run_id.clone(), tab_id));
        TerminalStore::shared(cx).update(cx, |store, cx| store.open(start, cx));
    }

    /// Takes the answers of the started terminals; closes the dialog when everything is up.
    fn answer(&mut self, cx: &mut Context<Self>) {
        if self.starting.is_empty() {
            return;
        }
        let store = TerminalStore::shared(cx);
        let store = store.read(cx);
        let mut failed = Vec::new();
        self.starting.retain(|(run, tab)| {
            let Some(session) = store.session(tab) else {
                return false;
            };
            if session.status == Status::Failed {
                failed.push((run.clone(), session.error.clone().unwrap_or_default()));
                return false;
            }
            session.status == Status::Starting && session.shell.is_empty()
        });
        self.errors.extend(failed);
        if !self.starting.is_empty() {
            return;
        }
        self.pending = false;
        if self.errors.is_empty() {
            self.shut(cx);
        }
        cx.notify();
    }

    fn body(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let offer = items(&self.offer, cx);
        if offer.is_empty() {
            return None;
        }
        let group = String::new();
        let rows: Vec<_> = offer
            .iter()
            .map(|item| script_row(item, &group, &self.errors, cx))
            .collect();
        let sheet = Sheet {
            title: t(cx, msg::RESTORE_DIALOG_TITLE, &[]),
            description: t(
                cx,
                msg::RESTORE_DIALOG_DESCRIPTION,
                &[("app", PRODUCT.into())],
            ),
            dismiss_label: Some(t(cx, common::ACTION_DONT_RESTORE_LABEL, &[])),
            dismissing: self.dismissing,
            rows: &rows,
            pending: self.pending,
            call_error: &self.call_error,
        };
        Some(restore_dialog(self, sheet, cx))
    }
}

impl Render for RestoreSheet {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut host = div().absolute().inset_0();
        if let Some(sheet) = self.body(cx) {
            host = host.child(sheet);
        }
        host
    }
}

impl RestoreDialog for RestoreSheet {
    fn picks(&self) -> &Picks {
        &self.picks
    }

    fn picks_mut(&mut self) -> &mut Picks {
        &mut self.picks
    }

    fn confirm(&mut self, choice: Confirmed, cx: &mut Context<Self>) {
        if self.pending {
            return;
        }
        let offer = items(&self.offer, cx);
        let chosen: Vec<RestoreChoice> = offer
            .iter()
            .filter(|i| choice.ids.contains(&i.run_id))
            .map(|i| RestoreChoice {
                run_id: i.run_id.clone(),
                hash: i.hash.clone(),
            })
            .collect();
        self.pending = true;
        self.call_error.clear();
        self.errors.clear();
        cx.notify();
        let call = client::call(
            b::SCRIPT_RUNS_SERVICE_RESTORE,
            (RestoreArgs { items: chosen },),
            cx,
        );
        // Held until the answer: closing the dialog must not leave runs without their terminals.
        let held = cx.entity();
        cx.spawn(async move |_, cx| {
            let answer = call.wait().await;
            held.update(cx, |this, cx| {
                match answer {
                    Ok(result) => {
                        for outcome in result.items {
                            let Some(started) = outcome.started else {
                                if !outcome.error.is_empty() {
                                    this.errors.insert(outcome.run_id, outcome.error);
                                }
                                continue;
                            };
                            if let Some(item) = offer.iter().find(|i| i.run_id == outcome.run_id) {
                                this.open_started(item, started, cx);
                            }
                        }
                        settle(cx);
                        if this.starting.is_empty() {
                            this.pending = false;
                            if this.errors.is_empty() {
                                this.shut(cx);
                            }
                        }
                    }
                    Err(error) => {
                        this.pending = false;
                        this.call_error = error_text(&error);
                        if !Dialogs::of(&this.win.key, cx).read(cx).restore {
                            lost(this.call_error.clone(), cx);
                        }
                        settle(cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        self.shut(cx);
    }

    fn dismiss(&mut self, cx: &mut Context<Self>) {
        self.dismissing = true;
        self.call_error.clear();
        cx.notify();
        let call = client::call(b::SCRIPT_RUNS_SERVICE_RESTORE_DISMISS, [], cx);
        // Held until the answer: closing the dialog must not leave runs without their terminals.
        let held = cx.entity();
        cx.spawn(async move |_, cx| {
            let answer = call.wait().await;
            held.update(cx, |this, cx| {
                this.dismissing = false;
                settle(cx);
                match answer {
                    Ok(()) => this.shut(cx),
                    Err(error) => this.call_error = error_text(&error),
                }
                cx.notify();
            });
        })
        .detach();
    }
}
