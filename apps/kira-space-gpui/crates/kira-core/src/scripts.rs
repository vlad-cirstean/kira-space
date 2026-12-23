//! Custom scripts: the run files' snapshot, replaced whole by each push so a file edited in an
//! editor shows in every window, with reorders applied while they save.

use gpui::{App, Context, Subscription};
use kira_query::client;
use kira_query::error::error_text;
use kira_query::hydrate::{Hydrated, hydrate};
use kira_wire::bridge::{
    CUSTOM_SCRIPTS_SERVICE_LIST, CUSTOM_SCRIPTS_SERVICE_REORDER,
    CUSTOM_SCRIPTS_SERVICE_REORDER_COLLECTIONS,
};
use kira_wire::channels::CUSTOM_SCRIPTS_CHANGED;
use kira_wire::scripts::{Collection, CustomScript, ReorderArgs, ReorderCollectionsArgs, Snapshot};

use crate::behaviour::optimistic::OptimisticList;
use crate::behaviour::reorder::place_ordered;

#[derive(Default)]
pub struct CustomScripts {
    snapshot: Option<Hydrated<Snapshot>>,
    scripts: OptimisticList<CustomScript>,
    collections: OptimisticList<Collection>,
    pub error: Option<String>,
    followed: Option<Subscription>,
}

impl CustomScripts {
    pub fn follow(&mut self, cx: &mut Context<Self>) {
        let snapshot = hydrate(CUSTOM_SCRIPTS_CHANGED, CUSTOM_SCRIPTS_SERVICE_LIST, [], cx);
        self.followed = Some(snapshot.on_change(cx, |this, cx| {
            this.sync(cx);
            cx.notify();
        }));
        self.snapshot = Some(snapshot);
        self.sync(cx);
    }

    fn sync(&mut self, cx: &App) {
        let Some(value) = self.value(cx).cloned() else {
            return;
        };
        self.scripts.confirm_rows(value.scripts);
        self.collections.confirm_rows(value.collections);
    }

    fn value<'a>(&'a self, cx: &'a App) -> Option<&'a Snapshot> {
        self.snapshot
            .as_ref()
            .and_then(|s| s.state(cx).value.as_ref())
    }

    pub fn dir<'a>(&'a self, cx: &'a App) -> &'a str {
        self.value(cx).map_or("", |s| s.dir.as_str())
    }

    pub fn scripts(&self) -> &[CustomScript] {
        self.scripts.rows()
    }

    pub fn collections(&self) -> &[Collection] {
        self.collections.rows()
    }

    /// Shows the new order at once; a refused save takes it back and keeps the error.
    pub fn reorder_scripts(&mut self, collection: &str, ids: Vec<String>, cx: &mut Context<Self>) {
        let order = ids.clone();
        let ticket = self
            .scripts
            .apply(move |rows| *rows = place_ordered(rows, &order, |s| s.id.as_str()));
        let call = client::call(
            CUSTOM_SCRIPTS_SERVICE_REORDER,
            (ReorderArgs {
                collection: collection.to_owned(),
                ids,
            },),
            cx,
        );
        self.finish(
            call,
            move |this, saved| match saved {
                true => this.scripts.settle(ticket),
                false => this.scripts.roll_back(ticket),
            },
            cx,
        );
    }

    pub fn reorder_collections(&mut self, names: Vec<String>, cx: &mut Context<Self>) {
        let order = names.clone();
        let ticket = self
            .collections
            .apply(move |rows| *rows = place_ordered(rows, &order, |c| c.name.as_str()));
        let call = client::call(
            CUSTOM_SCRIPTS_SERVICE_REORDER_COLLECTIONS,
            (ReorderCollectionsArgs { names },),
            cx,
        );
        self.finish(
            call,
            move |this, saved| match saved {
                true => this.collections.settle(ticket),
                false => this.collections.roll_back(ticket),
            },
            cx,
        );
    }

    fn finish(
        &mut self,
        call: kira_backend::Call<()>,
        end: impl FnOnce(&mut Self, bool) + 'static,
        cx: &mut Context<Self>,
    ) {
        self.error = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = call.wait().await;
            this.update(cx, |this, cx| {
                end(this, result.is_ok());
                if let Err(error) = result {
                    this.error = Some(error_text(&error));
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}
