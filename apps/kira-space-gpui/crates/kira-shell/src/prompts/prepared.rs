//! What an agent prepared opens in a tab of its module, once the user stops typing. A prompt
//! carries metadata only and the backend hands the text out once, so a repeat take finds nothing.

use std::collections::HashSet;

use gpui::{App, Context, Window};
use kira_core::slices::{Contributions, SliceWindow};
use kira_core::tabs::repo::{OpenTerminal, TerminalLaunch};
use kira_core::terminals::store::TerminalStore;
use kira_core::text::t;
use kira_i18n::collate::natural_cmp;
use kira_i18n::messages::catalog::workbench;
use kira_query::client;
use kira_wire::bridge::PREPARED_SERVICE_TAKE;
use kira_wire::prepared::{Item, Kind as ItemKind};
use kira_wire::prompts::{IdArgs, Kind, Routed};

use super::PromptHost;

/// The refs already asked for, kept while their prompt is listed: a take runs once.
#[derive(Default)]
pub(super) struct Prepared {
    taken: HashSet<String>,
}

impl Prepared {
    pub(super) fn retain(&mut self, live: &[Routed]) {
        self.taken.retain(|id| live.iter().any(|p| &p.r#ref == id));
    }
}

/// The script shows above a new plain shell; nothing is written to it.
pub(crate) fn open_script(item: Item, win: &SliceWindow, _: &mut Window, cx: &mut App) {
    win.stores
        .mode
        .update(cx, |mode, cx| mode.set_mode("automations", cx));
    let cwd = TerminalStore::shared(cx)
        .read(cx)
        .terminals
        .default_cwd
        .clone();
    let launch = TerminalLaunch {
        kind: Some("shell".into()),
        label: t(cx, workbench::TERMINAL_PREPARED_TAB_LABEL_LABEL, &[]),
        color: Some("none".into()),
        prepared: item.text,
        ..TerminalLaunch::default()
    };
    let open = OpenTerminal {
        workspace_id: "automations".into(),
        cwd,
        launch: Some(launch),
        ..OpenTerminal::default()
    };
    win.stores
        .tabs
        .update(cx, |tabs, cx| tabs.open_terminal(open, cx));
}

fn opener_of(kind: &ItemKind, cx: &App) -> Option<kira_core::slices::PreparedOpener> {
    let openers = &cx.try_global::<Contributions>()?.prepared;
    openers
        .iter()
        .find(|(of, _)| of == kind)
        .map(|(_, open)| open.clone())
}

impl PromptHost {
    pub(super) fn open_prepared(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // A script tab needs the start folder, known shortly after boot.
        let cwd = &TerminalStore::shared(cx).read(cx).terminals.default_cwd;
        if self.typing.busy(cx) || cwd.is_empty() {
            return;
        }
        let mut pending: Vec<Routed> = self
            .entries(cx)
            .iter()
            .filter(|p| {
                p.kind == Kind::PREPARED
                    && p.target == self.window_key
                    && !self.prepared.taken.contains(&p.r#ref)
            })
            .cloned()
            .collect();
        pending.sort_by(|a, b| {
            a.created_at
                .cmp(&b.created_at)
                .then_with(|| natural_cmp(&a.id, &b.id))
        });
        for prompt in pending {
            let id = prompt.r#ref;
            self.prepared.taken.insert(id.clone());
            let call = client::call(PREPARED_SERVICE_TAKE, (IdArgs { id },), cx);
            cx.spawn_in(window, async move |this, cx| {
                let taken = call.wait().await;
                this.update_in(cx, |this, window, cx| {
                    match taken {
                        Ok(item) => {
                            if let Some(open) = opener_of(&item.kind, cx) {
                                open(item, &this.window, window, cx);
                            }
                        }
                        // Another window or an earlier take got it: nothing to open.
                        Err(error) => kira_core::log::warn("prepared", "take", Some(&error)),
                    }
                })
                .ok();
            })
            .detach();
        }
    }
}
