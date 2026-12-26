//! The tab strip's "+": a module's menu, else a terminal at the slot's folder, which Git
//! repositories and Automations have.

use gpui::{AnyElement, App, Entity, IntoElement as _, ParentElement as _, Styled as _, div, px};
use kira_i18n::messages::catalog::{automations, common, space};
use kira_ui::controls::{ActionButton, ButtonSize, ButtonVariant, action_button};
use kira_ui::mark::mark;
use kira_ui::overlay::{TooltipCard, tooltip_card};
use kira_ui::tokens::lengths;

use super::overlays::open_menu;
use crate::repos::CodeRepos;
use crate::shortcuts::{ShortcutId, chord};
use crate::slices::{Contributions, NewTabMenu};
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
) -> Option<AnyElement> {
    if let Some(menu) = module_menu(slot, cx) {
        let label = t(cx, common::TAB_NEW_LABEL, &[]);
        let tabs = tabs.clone();
        let add = plus(label.clone(), tooltip_card(label)).on_press_at(move |drawn, window, cx| {
            let items = menu(&tabs, cx);
            open_menu(window, drawn.bottom_left(), items, cx);
        });
        return Some(actions(add));
    }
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
    let add = plus(t(cx, common::NEW_TERMINAL_LABEL, &[]), card)
        .disabled(target.cwd.is_empty())
        .on_press(move |_, cx| target.open(&tabs, &workspace, cx));
    Some(actions(add))
}

fn module_menu(slot: &str, cx: &App) -> Option<NewTabMenu> {
    let added = cx.try_global::<Contributions>()?;
    let module = added.modules.iter().find(|m| m.mode == slot)?;
    module.new_tab.clone()
}

fn plus(name: String, card: TooltipCard) -> ActionButton {
    action_button("tab-strip-new")
        .name(name)
        .icon("add")
        .variant(ButtonVariant::Ghost)
        .size(ButtonSize::Title)
        .tooltip(card)
}

fn actions(button: ActionButton) -> AnyElement {
    mark(
        "tab-strip-actions",
        div()
            .flex()
            .flex_none()
            .items_center()
            .h_full()
            .px(px(lengths::S_1))
            .child(button),
    )
    .into_any_element()
}
