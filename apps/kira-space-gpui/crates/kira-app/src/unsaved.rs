//! The window's unsaved file edits: the shell hears their count, so closing or quitting asks
//! first, and a held close is answered with the discard prompt.

use gpui::{App, AppContext as _, Context, Entity, Subscription, Window};
use kira_backend::{Call, CallError};
use kira_core::dialogs::confirm::{Choice, ConfirmDialog, Question, Tone};
use kira_core::slices::SliceWindow;
use kira_core::tabs::access::TabStores;
use kira_core::tabs::buffers::FileBuffers;
use kira_core::tabs::store::TabsStore;
use kira_core::text::t;
use kira_core::windows::Windows;
use kira_i18n::messages::catalog::{common, space};
use kira_query::{client, hub};
use kira_wire::bridge::{
    LIFECYCLE_SERVICE_CLOSE_DISCARDING, LIFECYCLE_SERVICE_SET_UNSAVED, LifecycleSetUnsavedArgs,
    LifecycleWindowArgs,
};
use kira_wire::channels::WINDOW_CLOSE_HELD;

fn dirty_in(
    key: &str,
    tabs: Option<&Entity<TabsStore>>,
    buffers: &Entity<FileBuffers>,
    cx: &App,
) -> Vec<String> {
    let buffers = buffers.read(cx);
    let in_tabs = tabs.into_iter().flat_map(|tabs| {
        let tabs = tabs.read(cx).tabs().iter();
        tabs.filter(|tab| buffers.is_dirty(&tab.id))
            .map(|tab| tab.id.clone())
    });
    in_tabs
        .chain(buffers.held_dirty(key).map(str::to_owned))
        .collect()
}

/// The files of window `key` with unsaved edits.
pub(crate) fn dirty_tabs(key: &str, cx: &mut App) -> Vec<String> {
    let buffers = FileBuffers::shared(cx);
    let tabs = TabStores::store(key, cx);
    dirty_in(key, tabs.as_ref(), &buffers, cx)
}

/// Tells the shell how many files window `key` holds unsaved.
pub(crate) fn report(key: &str, count: usize, cx: &App) -> Call<()> {
    let args = LifecycleSetUnsavedArgs {
        window_key: key.to_owned(),
        count: i64::try_from(count).unwrap_or(i64::MAX),
    };
    client::call(LIFECYCLE_SERVICE_SET_UNSAVED, (args,), cx)
}

/// Tells the shell every window's unsaved count that is not zero. A quit or close waits for the
/// answers: a restarted backend has no count yet, and runs what waits on it in no order.
pub(crate) fn report_all(cx: &mut App) -> Vec<Call<()>> {
    Windows::keys(cx)
        .into_iter()
        .filter_map(|key| {
            let count = dirty_tabs(&key, cx).len();
            (count > 0).then(|| report(&key, count, cx))
        })
        .collect()
}

pub(crate) async fn answered(calls: Vec<Call<()>>) -> Result<(), CallError> {
    for call in calls {
        call.await?;
    }
    Ok(())
}

pub(crate) fn discard_question(count: usize, cx: &App) -> Question {
    Question {
        title: t(cx, space::WINDOW_CLOSE_DISCARD_TITLE, &[]),
        message: t(
            cx,
            space::WINDOW_CLOSE_DISCARD_BODY,
            &[("count", count.into())],
        ),
        confirm_label: t(cx, common::ACTION_DISCARD_LABEL, &[]),
        tone: Tone::Danger,
        secondary_label: String::new(),
        run: None,
    }
}

pub(crate) struct Unsaved {
    win: SliceWindow,
    buffers: Entity<FileBuffers>,
    /// The count the shell was last told; it starts from none.
    told: usize,
    _subscriptions: Vec<Subscription>,
}

impl Unsaved {
    pub(crate) fn watch(
        win: &SliceWindow,
        confirm: Entity<ConfirmDialog>,
        window: &Window,
        cx: &mut App,
    ) -> Entity<Self> {
        let buffers = FileBuffers::shared(cx);
        let handle = window.window_handle();
        cx.new(|cx| {
            let me = cx.weak_entity();
            let key = win.key.clone();
            let held = hub::subscribe(WINDOW_CLOSE_HELD, cx, move |push, cx| {
                if !push.reaches(&key, handle, cx) {
                    return;
                }
                me.update(cx, |this: &mut Self, cx| this.ask(&confirm, cx))
                    .ok();
            });
            let resync = {
                let me = cx.weak_entity();
                // A backend that restarted knows of no unsaved file.
                hub::on_resync(cx, move |cx| {
                    me.update(cx, |this: &mut Self, cx| {
                        this.told = 0;
                        this.tell(cx);
                    })
                    .ok();
                })
            };
            Self {
                win: win.clone(),
                told: 0,
                _subscriptions: vec![
                    cx.observe(&buffers, |this, _, cx| this.tell(cx)),
                    cx.observe(&win.stores.tabs, |this, _, cx| this.tell(cx)),
                    held,
                    resync,
                ],
                buffers,
            }
        })
    }

    fn dirty(&self, cx: &App) -> Vec<String> {
        let tabs = Some(&self.win.stores.tabs);
        dirty_in(&self.win.key, tabs, &self.buffers, cx)
    }

    fn tell(&mut self, cx: &mut Context<Self>) {
        let count = self.dirty(cx).len();
        if count == self.told {
            return;
        }
        self.told = count;
        let call = report(&self.win.key, count, cx);
        kira_core::log::fire(call, "window", "cannot report unsaved files", cx);
    }

    fn ask(&mut self, confirm: &Entity<ConfirmDialog>, cx: &mut Context<Self>) {
        let question = discard_question(self.dirty(cx).len(), cx);
        let me = cx.weak_entity();
        confirm.update(cx, |dialog, cx| {
            dialog.ask(
                question,
                move |choice, cx| {
                    if choice == Choice::Confirm {
                        me.update(cx, Self::discard).ok();
                    }
                },
                cx,
            );
        });
    }

    fn discard(&mut self, cx: &mut Context<Self>) {
        // The last window hides, not closes: its drafts must go now.
        let ids = self.dirty(cx);
        // Only this window's: the edit sessions of every window share one store.
        kira_review::file_view::file_edit(cx).update(cx, |edit, cx| {
            edit.discard_drafts(|id| !ids.iter().any(|dirty| dirty == id));
            cx.notify();
        });
        self.buffers.update(cx, |buffers, cx| {
            for id in &ids {
                buffers.set_dirty(id, false, cx);
            }
        });
        let args = LifecycleWindowArgs {
            window_key: self.win.key.clone(),
        };
        let call = client::call(LIFECYCLE_SERVICE_CLOSE_DISCARDING, (args,), cx);
        kira_core::log::fire(call, "window", "cannot close the window", cx);
    }
}
