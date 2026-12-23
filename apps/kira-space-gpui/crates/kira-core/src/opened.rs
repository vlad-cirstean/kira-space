//! Files other apps handed to the files window. The window's role itself is
//! `windows::WindowRole::OpenedFiles`.

use gpui::{Context, Entity, Subscription, Task};
use kira_query::{client, hub};
use kira_wire::bridge::{self, OpenedFilesPendingArgs};
use kira_wire::channels;
use kira_wire::openedfiles::Target;

use crate::log;
use crate::tabs::repo::{OpenRepoFile, Reveal};
use crate::tabs::store::TabsStore;

/// Opens one target in the files window. A `line` places the cursor; `col` refines it.
fn open_target(tabs: &mut TabsStore, target: &Target, cx: &mut Context<TabsStore>) {
    let reveal = (target.line > 0).then_some(Reveal {
        line: target.line,
        column: (target.col > 0).then_some(target.col),
        end_column: None,
    });
    if target.repo_id.is_empty() {
        tabs.open_local_file(&target.path, reveal, cx);
    } else {
        tabs.open_repo_file(
            &target.repo_id,
            &target.rel_path,
            OpenRepoFile {
                preview: false,
                reveal,
                rev: None,
            },
            cx,
        );
    }
}

/// Drains the files waiting for this window; the last one ends up active. A failure is logged.
pub fn open_pending_files(
    tabs: &Entity<TabsStore>,
    window_key: &str,
    cx: &mut gpui::App,
) -> Task<()> {
    let call = client::call(
        bridge::OPENED_FILES_SERVICE_PENDING,
        (OpenedFilesPendingArgs {
            window_key: window_key.to_owned(),
        },),
        cx,
    );
    let tabs = tabs.downgrade();
    cx.spawn(async move |cx| match call.await {
        Ok(targets) => {
            tabs.update(cx, |store, cx| {
                for target in &targets {
                    open_target(store, target, cx);
                }
            })
            .ok();
        }
        Err(error) => log::error("bootstrap", "opening pending files failed", Some(&error)),
    })
}

/// Opens the pending files now and on every arrival. Hold the result for the window's life.
pub fn follow_arrivals(
    tabs: &Entity<TabsStore>,
    window_key: &str,
    cx: &mut gpui::App,
) -> Subscription {
    let (tabs, key) = (tabs.clone(), window_key.to_owned());
    open_pending_files(&tabs, &key, cx).detach();
    hub::subscribe(channels::OPENED_FILES_ARRIVED, cx, move |_, cx| {
        open_pending_files(&tabs, &key, cx).detach();
    })
}
