//! Connections: the project tree and the connection dialogs.

// Declared ahead of their first use: Cargo denies an unused dependency.
use kira_markdown as _;
use kira_query::error::error_text;

mod config_form;
mod credentials_dialog;
mod datagrip;
mod dialogs;
mod drag;
mod engines;
mod file_dialog;
mod file_form;
mod file_secrets;
mod filter_tree;
mod filters_dialog;
mod held;
mod held_prompt;
mod listing;
mod mask_review;
mod masking_prompt;
mod mcp_settings;
mod mcp_tab;
mod mcp_tables;
mod menu;
mod new_dialog;
mod paint;
mod panel;
mod paste_panel;
mod privacy_tab;
mod recent;
mod routed_prompt;
mod row;
mod start;
mod uri;

use std::rc::Rc;

use gpui::{AnyView, App, AppContext as _, Window};
use kira_core::boot::{BootPhase, BootStep};
use kira_core::slices::{ModuleDef, PromptFactory, SettingsPane, Slice, SliceWindow};
use kira_i18n::messages::catalog::studio;
use kira_studio::objects::Uploads;
use kira_studio::{Connections, tree::Tree};
use kira_wire::prompts::Kind;

pub struct ConnectSlice;

impl Slice for ConnectSlice {
    fn name(&self) -> &'static str {
        "connect"
    }

    fn boot_steps(&self) -> Vec<BootStep> {
        vec![BootStep {
            name: "connections",
            phase: BootPhase::BeforeMount,
            run: Rc::new(|cx: &mut App| {
                Tree::shared(cx);
                let hydrate = Connections::shared(cx).update(cx, |c, cx| c.hydrate(cx));
                cx.spawn(async move |_| {
                    hydrate
                        .await
                        .map_err(|e| std::io::Error::other(error_text(&e)).into())
                })
            }),
        }]
    }

    fn modules(&self) -> Vec<ModuleDef> {
        let mut module = ModuleDef::new("studio", studio::MODE_STUDIO_LABEL, "database");
        module.panel = Some(Rc::new(
            |win: &SliceWindow, window: &mut Window, cx: &mut App| -> AnyView {
                let dialogs = dialogs::Dialogs::of(&win.key, cx);
                let mode = win.stores.mode.clone();
                let tabs = win.stores.tabs.clone();
                let import = datagrip::DatagripImport::of(&win.key, cx);
                let uploads = Uploads::of(&win.key, cx);
                cx.new(|cx| {
                    panel::ProjectPanel::new(dialogs, import, mode, tabs, uploads, window, cx)
                })
                .into()
            },
        ));
        module.start = Some(Rc::new(|win: &SliceWindow, _, cx: &mut App| -> AnyView {
            cx.new(|cx| start::StudioStart::new(win, cx)).into()
        }));
        vec![module]
    }

    fn prompts(&self) -> Vec<(Kind, PromptFactory)> {
        let masking: PromptFactory = Rc::new(masking_prompt::MaskingPrompt::routed);
        let held: PromptFactory = Rc::new(held_prompt::HeldPrompt::routed);
        vec![(Kind::MASKING, masking), (Kind::MCP_HELD, held)]
    }

    fn settings_panes(&self) -> Vec<SettingsPane> {
        mcp_settings::panes()
    }

    fn window_hosts(&self, win: &SliceWindow, window: &mut Window, cx: &mut App) -> Vec<AnyView> {
        vec![
            cx.new(|cx| dialogs::ConnectHost::new(&win.key, window, cx))
                .into(),
        ]
    }
}
