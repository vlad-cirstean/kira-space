//! The tab strip's "+": a terminal at the slot's folder. Git repositories and Automations have it.

use gpui::{App, Entity, IntoElement, ParentElement as _, Styled as _, div, px};
use kira_i18n::messages::catalog::{automations, common, space};
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button};
use kira_ui::mark::mark;
use kira_ui::overlay::tooltip_card;
use kira_ui::tokens::lengths;

use crate::repos::CodeRepos;
use crate::shortcuts::{ShortcutId, chord};
use crate::stores::Shared;
use crate::tabs::repo::OpenTerminal;
use crate::tabs::store::TabsStore;
use crate::terminals::TerminalStore;
use crate::text::t;
use crate::workspace::{WorkspaceStore, repo_id_of_workspace};

const AUTOMATIONS: &str = "automations";

/// The terminal a slot's "+" opens.
#[derive(Clone)]
pub(super) struct Target {
    slot: String,
    repo: Option<String>,
    cwd: String,
}

/// `None` for a slot with no "+".
pub(super) fn target(slot: &str, cx: &mut App) -> Option<Target> {
    let (repo, cwd) = if slot == AUTOMATIONS {
        let store = TerminalStore::shared(cx);
        (None, store.read(cx).terminals.default_cwd.clone())
    } else {
        let repo = repo_id_of_workspace(slot)?;
        let repos = Shared::<CodeRepos>::try_get(cx)?;
        let root = repos.read(cx).record(repo)?.root.clone();
        (Some(repo.to_owned()), root)
    };
    Some(Target {
        slot: slot.to_owned(),
        repo,
        cwd,
    })
}

impl Target {
    pub(super) fn open(
        &self,
        tabs: &Entity<TabsStore>,
        workspace: &Entity<WorkspaceStore>,
        cx: &mut App,
    ) {
        if let Some(repo) = &self.repo {
            workspace.update(cx, |w, cx| w.open_repo_workspace(repo, cx));
        }
        let open = OpenTerminal {
            workspace_id: self.slot.clone(),
            cwd: self.cwd.clone(),
            code_repo_id: self.repo.clone().unwrap_or_default(),
            ..OpenTerminal::default()
        };
        tabs.update(cx, |tabs, cx| tabs.open_terminal(open, cx));
    }
}

pub(super) fn button(
    slot: &str,
    tabs: &Entity<TabsStore>,
    workspace: &Entity<WorkspaceStore>,
    cx: &mut App,
) -> Option<impl IntoElement + use<>> {
    let target = target(slot, cx)?;
    let card = if target.repo.is_some() {
        let tip = t(cx, space::REPO_NEW_TERMINAL_TOOLTIP, &[]);
        tooltip_card(tip).shortcut(chord(ShortcutId::AppNew, cx))
    } else if target.cwd.is_empty() {
        tooltip_card(t(cx, automations::START_HOME_UNAVAILABLE_TOOLTIP, &[]))
    } else {
        tooltip_card(t(cx, common::NEW_TERMINAL_LABEL, &[]))
    };
    let (tabs, workspace) = (tabs.clone(), workspace.clone());
    let add = action_button("tab-strip-new")
        .name(t(cx, common::NEW_TERMINAL_LABEL, &[]))
        .icon("add")
        .variant(ButtonVariant::Ghost)
        .size(ButtonSize::Title)
        .disabled(target.cwd.is_empty())
        .tooltip(card)
        .on_press(move |_, cx| target.open(&tabs, &workspace, cx));
    Some(mark(
        "tab-strip-actions",
        div()
            .flex()
            .flex_none()
            .items_center()
            .h_full()
            .px(px(lengths::S_1))
            .child(add),
    ))
}
