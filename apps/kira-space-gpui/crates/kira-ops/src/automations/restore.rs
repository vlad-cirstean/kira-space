//! The scripts a quit or crash ended: the panel's banner and the dialog that starts them again.
//! Nothing opens by itself.

use kira_ui::layout::row;
use kira_ui::scale::Space;
use kira_ui::scale::Width;
use std::collections::HashMap;

use gpui::{
    AnyElement, App, Context, Entity, IntoElement, ParentElement as _, Render, Styled as _,
    Subscription, Window, div,
};
use kira_core::behaviour::action::{AsyncAction, held};
use kira_core::restore::{Confirmed, Picks, RestoreDialog, Sheet, restore_dialog, script_row};
use kira_core::tabs::repo::TerminalLaunch;
use kira_core::terminals::START_SIZE;
use kira_core::terminals::{Launch, TerminalStore};
use kira_core::text::t;
use kira_core::view::PRODUCT;
use kira_core::view::dialog_host::DialogView;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{automations as msg, common};
use kira_query::client::{self, CallError, Keep};
use kira_query::error::error_text;
use kira_query::key::{Key, Prefix};
use kira_query::query::Query;
use kira_ui::controls::{AlertVariant, ButtonSize, ButtonVariant, action_button, alert, muted};
use kira_ui::mark::mark;
use kira_wire::bridge as b;
use kira_wire::scriptruns::{
    RestoreArgs, RestoreChoice, RestoreItem, RestoreResult, RestoreState, Started,
};

use super::dialogs::Dialogs;
use super::flow::{self, TabKey, Win};
use super::host::{Slot, close, lost};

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
        let row = row(Space::S3)
            .flex_wrap()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex_basis(Width::W48.px())
                    .child(muted(words)),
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
    restoring: AsyncAction,
    dismissing: AsyncAction,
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
            restoring: AsyncAction::default(),
            dismissing: AsyncAction::default(),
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
            cols: START_SIZE.0,
            rows: START_SIZE.1,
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
        self.errors.extend(store.take_failed(&mut self.starting));
        if !self.starting.is_empty() {
            return;
        }
        if self.errors.is_empty() {
            self.shut(cx);
        }
        cx.notify();
    }

    /// Whether a restore is being asked, or its terminals are still coming up.
    fn pending(&self) -> bool {
        self.restoring.pending() || !self.starting.is_empty()
    }

    /// Takes what a restore answered; runs even once the dialog is gone.
    fn restored(
        &mut self,
        offer: &[RestoreItem],
        answer: &Result<RestoreResult, CallError>,
        cx: &mut Context<Self>,
    ) {
        match answer {
            Ok(result) => {
                for outcome in &result.items {
                    let Some(started) = &outcome.started else {
                        if !outcome.error.is_empty() {
                            self.errors
                                .insert(outcome.run_id.clone(), outcome.error.clone());
                        }
                        continue;
                    };
                    if let Some(item) = offer.iter().find(|i| i.run_id == outcome.run_id) {
                        self.open_started(item, started.clone(), cx);
                    }
                }
                if self.starting.is_empty() && self.errors.is_empty() {
                    self.shut(cx);
                }
            }
            Err(error) => {
                if !Dialogs::of(&self.win.key, cx).read(cx).restore {
                    lost(error_text(error), cx);
                }
            }
        }
        settle(cx);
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
            dismissing: self.dismissing.pending(),
            rows: &rows,
            pending: self.pending(),
            unasked: false,
            call_error: self
                .restoring
                .error()
                .or(self.dismissing.error())
                .unwrap_or_default(),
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
    kira_core::picks_field!(picks);

    fn confirm(&mut self, choice: Confirmed, cx: &mut Context<Self>) {
        if self.pending() {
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
        self.errors.clear();
        self.dismissing.reset();
        let call = client::call(
            b::SCRIPT_RUNS_SERVICE_RESTORE,
            (RestoreArgs { items: chosen },),
            cx,
        );
        // Held until the answer: closing the dialog must not leave runs without their terminals.
        let keep = cx.entity();
        self.restoring.run(
            cx,
            |this: &mut Self| &mut this.restoring,
            |cx| {
                held(cx, call.wait(), move |answer, cx| {
                    keep.update(cx, |this, cx| this.restored(&offer, answer, cx));
                })
            },
            |_, _, _| {},
        );
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        self.shut(cx);
    }

    fn dismiss(&mut self, cx: &mut Context<Self>) {
        self.restoring.reset();
        let call = client::call(b::SCRIPT_RUNS_SERVICE_RESTORE_DISMISS, [], cx);
        // Held until the answer: a dismissed offer must leave the screen.
        let keep = cx.entity();
        self.dismissing.run(
            cx,
            |this: &mut Self| &mut this.dismissing,
            |cx| {
                held(cx, call.wait(), move |answer, cx| {
                    settle(cx);
                    if answer.is_ok() {
                        keep.update(cx, |this, cx| this.shut(cx));
                    }
                })
            },
            |_, _, _| {},
        );
    }
}
