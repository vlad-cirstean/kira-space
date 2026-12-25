//! The settings dialog of one window: the section list, the panes every slice contributes, and the
//! footer that saves the draft once.

mod about;
mod advanced;
mod agent;
mod api;
mod appearance;
mod cache;
mod capture;
mod cli_tools;
mod config_sync;
mod draft;
mod file_types;
mod git;
mod hosts;
mod llm;
mod mcp_kept;
mod mobile;
mod prelude;
mod qr;
mod rows;

use kira_ui::ThumbsOf as _;
use std::ops::Deref;
use std::rc::Rc;

use gpui::{
    AnyElement, AnyView, App, AppContext as _, Context, Entity, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, ScrollHandle, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, div, px,
};
use kira_core::behaviour::action::AsyncAction;
use kira_core::dialogs::confirm::{Choice, Question, Tone};
use kira_core::per_window::PerWindow;
use kira_core::settings::{SECTIONS, SettingsDialog, SettingsStore};
use kira_core::slices::{Contributions, SettingsDraft, SettingsPane};
use kira_core::text::t;
use kira_core::view::layers::{HostLayers, LayerSlot};
use kira_core::view::overlays::OverlayRegistry;
use kira_i18n::messages::catalog::{common, space, studio};
use kira_query::client::{self, Keep};
use kira_query::hub;
use kira_query::key::Key;
use kira_query::query::Query;
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button};
use kira_ui::mark::{mark, text};
use kira_ui::overlay::{DialogSize, dialog};
use kira_ui::panel::{SettingsEntry, settings_frame};
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::tokens::{colours, lengths};
use kira_wire::agentsvc::Info;
use kira_wire::bridge::{
    AGENT_SERVICE_INFO, LINK_SERVICE_OPEN_EXTERNAL, LinkOpenExternalArgs, SETTINGS_SERVICE_SET,
    SettingsSetArgs,
};
use kira_wire::channels::MENU_OPEN_SETTINGS;
use kira_wire::model::Settings;
use kira_wire::{Method, NoArgs};
use serde::de::DeserializeOwned;

use kira_core::view::confirm::ask_discard;

/// A read a pane follows while it lives: the query, or nothing when its key cannot be built.
struct Followed<T: 'static> {
    query: Option<Query<T>>,
    _subscription: Option<Subscription>,
}

impl<T: 'static> Deref for Followed<T> {
    type Target = Option<Query<T>>;

    fn deref(&self) -> &Self::Target {
        &self.query
    }
}

impl<T> Followed<T>
where
    T: DeserializeOwned + PartialEq + Send + Sync + 'static,
{
    fn new<V: 'static>(method: Method<NoArgs, T>, cx: &mut Context<V>) -> Self {
        let query = Key::new(method, &[(); 0])
            .ok()
            .map(|key| Query::new(&key, Keep::Idle, cx));
        let _subscription = query.as_ref().map(|q| q.observe(cx));
        Self {
            query,
            _subscription,
        }
    }
}

/// A link's press: opens it in the browser, its pending and failure in the pane's `action`.
fn opens<V: 'static>(
    url: String,
    action: fn(&mut V) -> &mut AsyncAction,
    cx: &mut Context<V>,
) -> impl Fn(&mut Window, &mut App) + 'static {
    let pane = cx.weak_entity();
    move |_, cx| {
        let call = client::call(
            LINK_SERVICE_OPEN_EXTERNAL,
            (LinkOpenExternalArgs { url: url.clone() },),
            cx,
        );
        pane.update(cx, |view, cx| {
            action(view).run(cx, action, move |_| call.wait(), |(), _, _| {});
        })
        .ok();
    }
}

pub(crate) use mobile::follow_access;

/// Asks in the window's confirm dialog before a destructive step.
fn ask(
    title: String,
    message: String,
    confirm_label: String,
    window: &mut Window,
    cx: &mut App,
    yes: impl FnOnce(&mut App) + 'static,
) {
    let Some(overlays) = OverlayRegistry::of(window.window_handle().window_id(), cx) else {
        return;
    };
    let question = Question {
        title,
        message,
        confirm_label,
        tone: Tone::Danger,
        secondary_label: String::new(),
        run: None,
    };
    overlays.confirm.update(cx, |dialog, cx| {
        dialog.ask(
            question,
            move |choice, cx| {
                if choice == Choice::Confirm {
                    yes(cx);
                }
            },
            cx,
        );
    });
}

/// The panes of this slice.
pub(crate) fn panes() -> Vec<SettingsPane> {
    vec![
        SettingsPane {
            section: "Appearance",
            order: 0,
            view: Rc::new(|draft, window, cx| {
                cx.new(|cx| appearance::AppearancePane::new(draft, window, cx))
                    .into()
            }),
        },
        SettingsPane {
            section: "Advanced",
            order: 0,
            view: Rc::new(|draft, window, cx| {
                cx.new(|cx| advanced::AdvancedPane::new(draft, window, cx))
                    .into()
            }),
        },
        SettingsPane {
            section: "Studio MCP variables",
            order: 0,
            view: Rc::new(|_, window, cx| cx.new(|cx| mcp_kept::KeptPane::new(window, cx)).into()),
        },
        SettingsPane {
            section: "Cache",
            order: 0,
            view: Rc::new(|draft, window, cx| {
                cx.new(|cx| cache::CachePane::new(draft, window, cx)).into()
            }),
        },
        SettingsPane {
            section: "Api",
            order: 0,
            view: Rc::new(|draft, window, cx| {
                cx.new(|cx| api::ApiPane::new(draft, window, cx)).into()
            }),
        },
        SettingsPane {
            section: "Mobile access",
            order: 0,
            view: Rc::new(|_, window, cx| cx.new(|cx| mobile::MobilePane::new(window, cx)).into()),
        },
        SettingsPane {
            section: "CLI tools",
            order: 0,
            view: Rc::new(|_, _, cx| cx.new(cli_tools::CliToolsPane::new).into()),
        },
        SettingsPane {
            section: "File types",
            order: 0,
            view: Rc::new(|_, _, cx| cx.new(file_types::FileTypesPane::new).into()),
        },
        SettingsPane {
            section: "Git",
            order: 0,
            view: Rc::new(|draft, window, cx| {
                cx.new(|cx| git::GitPane::new(draft, window, cx)).into()
            }),
        },
        SettingsPane {
            section: "Capture",
            order: 0,
            view: Rc::new(|draft, window, cx| {
                cx.new(|cx| capture::CapturePane::new(draft, window, cx))
                    .into()
            }),
        },
        SettingsPane {
            section: "Shared config",
            order: 0,
            view: Rc::new(|draft, window, cx| {
                cx.new(|cx| config_sync::ConfigSyncPane::new(&draft, window, cx))
                    .into()
            }),
        },
        SettingsPane {
            section: "Hosts",
            order: 0,
            view: Rc::new(|_, window, cx| cx.new(|cx| hosts::HostsPane::new(window, cx)).into()),
        },
        SettingsPane {
            section: "Agent",
            order: 0,
            view: Rc::new(|draft, window, cx| {
                cx.new(|cx| agent::AgentPane::new(draft, window, cx)).into()
            }),
        },
        SettingsPane {
            section: "About",
            order: 0,
            view: Rc::new(|_, _, cx| cx.new(about::AboutPane::new).into()),
        },
    ]
}

/// The dialog model of one window: what opens it, at a section or not.
pub fn settings_dialog(window_key: &str, cx: &mut App) -> Entity<SettingsDialog> {
    PerWindow::of(window_key, cx, |_| SettingsDialog::default())
}

pub(crate) fn muted(value: String) -> impl IntoElement {
    div()
        .text_scale(TextSize::Sm)
        .text_color(colours::FG_SUBTLE.hsla())
        .child(text(value))
}

/// The button that puts one setting back to its default.
pub(crate) fn reset_button(
    testid: String,
    at_default: bool,
    cx: &App,
    reset: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    action_button(testid)
        .label(t(cx, common::ACTION_RESET_TO_DEFAULT_LABEL, &[]))
        .icon("discard")
        .variant(ButtonVariant::Ghost)
        .size(ButtonSize::KiraIcon)
        .disabled(at_default)
        .on_press(reset)
}

fn section_label(section: &str, agent: Option<&Info>, cx: &App) -> String {
    let message = match section {
        "Appearance" => common::APPEARANCE_LABEL,
        "Git" => common::MODULE_GIT_LABEL,
        "Shared config" => space::SETTINGS_NAV_SHARED_CONFIG_LABEL,
        "CLI tools" => space::SETTINGS_NAV_CLI_TOOLS_LABEL,
        "File types" => space::SETTINGS_NAV_FILE_TYPES_LABEL,
        "Capture" => space::SETTINGS_NAV_CAPTURE_LABEL,
        "Mobile access" => space::SETTINGS_NAV_MOBILE_ACCESS_LABEL,
        "Hosts" => space::SETTINGS_NAV_HOSTS_LABEL,
        "Data" => studio::SETTINGS_NAV_DATA_LABEL,
        "Cache" => studio::SETTINGS_NAV_CACHE_LABEL,
        "Api" => studio::MODE_API_LABEL,
        "Studio MCP" => common::MODULE_STUDIO_MCP_LABEL,
        "Studio MCP connections" => common::MODULE_CONNECTIONS_LABEL,
        "Studio MCP scripts" => common::MODULE_SCRIPTS_LABEL,
        "Studio MCP exec" => studio::SETTINGS_NAV_STUDIO_MCP_EXEC_LABEL,
        "Studio MCP variables" => common::TEMPORARY_VARIABLES_LABEL,
        "Prompts" => llm::NAV_LABEL,
        "Advanced" => common::ADVANCED_LABEL,
        "About" => space::SETTINGS_NAV_ABOUT_LABEL,
        "Agent" => {
            return agent.map_or_else(
                || t(cx, common::ORIGIN_AGENT_LABEL, &[]),
                |info| info.product_label.clone(),
            );
        }
        other => return other.to_owned(),
    };
    t(cx, message, &[])
}

/// One open dialog: its draft lives as long as it.
struct SettingsView {
    model: Entity<SettingsDialog>,
    draft: Entity<SettingsDraft>,
    /// The settings the dialog opened on.
    base: Settings,
    section: &'static str,
    /// The contributed panes in order, each built when its section is first shown.
    panes: Vec<(SettingsPane, Option<AnyView>)>,
    /// Names the Agent section.
    agent: Followed<Info>,
    /// The Prompts section, built when first shown; its drafts wait for Save with the settings.
    prompts: Option<Entity<llm::LlmPane>>,
    saving: AsyncAction,
    /// The shown section's scroll, marked so a control below the fold can be reached.
    scroll: ScrollHandle,
    top: bool,
    _subscription: Subscription,
}

impl SettingsView {
    fn new(
        window_key: String,
        model: Entity<SettingsDialog>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let linked = model.update(cx, |m, _| m.take_section());
        let draft = cx.new(|_| SettingsDraft {
            window_key: window_key.clone(),
            ..SettingsDraft::default()
        });
        let mut contributed = cx.global::<Contributions>().settings_panes.clone();
        contributed.sort_by_key(|p| p.order);
        let panes = contributed.into_iter().map(|p| (p, None)).collect();
        let subscription = cx.observe(&draft, |_, _, cx| cx.notify());
        let mut view = Self {
            model,
            draft,
            base: SettingsStore::get(cx),
            section: SECTIONS[0],
            panes,
            agent: Followed::new(AGENT_SERVICE_INFO, cx),
            prompts: None,
            saving: AsyncAction::default(),
            scroll: ScrollHandle::new(),
            top: true,
            _subscription: subscription,
        };
        view.show(linked.unwrap_or(SECTIONS[0]), window, cx);
        view
    }

    fn show(&mut self, section: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        if self.section != section {
            self.scroll.set_offset(gpui::Point::default());
        }
        self.section = section;
        if section == "Prompts" && self.prompts.is_none() {
            let pane = cx.new(llm::LlmPane::new);
            cx.observe(&pane, |_, _, cx| cx.notify()).detach();
            self.prompts = Some(pane);
        }
        for (pane, view) in &mut self.panes {
            if pane.section == section && view.is_none() {
                *view = Some((pane.view)(self.draft.clone(), window, cx));
            }
        }
        cx.notify();
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        rows::FieldErrors::clear(&self.draft, cx);
        self.model.update(cx, |m, cx| m.close(cx));
    }

    /// Prompts first, then the settings patch; a failure keeps the dialog open.
    fn save(&mut self, cx: &mut Context<Self>) {
        let patch = draft::pending(&self.draft.read(cx).patch, &self.base);
        let prompts = self
            .prompts
            .clone()
            .and_then(|pane| pane.update(cx, |pane, cx| pane.save(cx)));
        if patch.is_none() && prompts.is_none() {
            self.close(cx);
            return;
        }
        // Built when its turn comes: the settings are not written if the prompts are refused.
        self.saving.run(
            cx,
            |this| &mut this.saving,
            move |cx| {
                cx.spawn(async move |_, cx| {
                    if let Some(prompts) = prompts {
                        prompts.await?;
                    }
                    if let Some(patch) = patch {
                        let call = cx.update(|cx| {
                            client::call(SETTINGS_SERVICE_SET, (SettingsSetArgs { patch },), cx)
                        });
                        let settings = call.wait().await?;
                        cx.update(|cx| SettingsStore::apply(settings, cx));
                    }
                    Ok(())
                })
            },
            |(), this, cx| this.close(cx),
        );
    }

    fn nav(&self, cx: &mut Context<Self>) -> AnyElement {
        let agent = self.agent.as_ref().and_then(|q| q.state(cx).data.cloned());
        let entries = SECTIONS
            .iter()
            .map(|section| SettingsEntry {
                id: SharedString::new_static(section),
                label: section_label(section, agent.as_ref(), cx).into(),
                depth: usize::from(section.starts_with("Studio MCP ")),
            })
            .collect();
        let weak = cx.weak_entity();
        let content = div()
            .id("settings-pane-scroll")
            .h_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .flex()
            .flex_col()
            .gap(px(lengths::S_5))
            .p(px(lengths::S_5))
            .children(
                self.panes
                    .iter()
                    .filter(|(pane, _)| pane.section == self.section)
                    .filter_map(|(_, view)| view.clone()),
            )
            .thumbs_of(&self.scroll);
        let content = mark("settings-pane-scroll", content).scroll(&self.scroll);
        // The prompts pane scrolls its two columns itself.
        let content = match &self.prompts {
            Some(pane) if self.section == "Prompts" => pane.clone().into_any_element(),
            _ => content.into_any_element(),
        };
        settings_frame("settings", entries, self.section)
            .content(content)
            .on_select(move |id, window, cx| {
                let Some(section) = SECTIONS.iter().copied().find(|s| *s == id) else {
                    return;
                };
                weak.update(cx, |this, cx| this.show(section, window, cx))
                    .ok();
            })
            .into_any_element()
    }
}

impl Render for SettingsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let drafts = self.prompts.as_ref().map(|pane| &pane.read(cx).drafts);
        let dirty = drafts.is_some_and(|d| d.dirty())
            || draft::pending(&self.draft.read(cx).patch, &self.base).is_some();
        let invalid = drafts.is_some_and(|d| !d.valid()) || rows::FieldErrors::any(&self.draft, cx);
        let status = match self.saving.error() {
            Some(error) => mark(
                "settings-save-error",
                div()
                    .flex_1()
                    .text_color(colours::ERROR.hsla())
                    .child(text(error.to_owned())),
            ),
            None => mark(
                "settings-footer-status",
                div().flex_1().child(text(if dirty {
                    t(cx, common::STATE_UNSAVED_CHANGES_STATUS, &[])
                } else {
                    String::new()
                })),
            ),
        };
        let weak = cx.weak_entity();
        let close = move |_: &mut Window, cx: &mut App| {
            weak.update(cx, |this, cx| this.close(cx)).ok();
        };
        let weak = cx.weak_entity();
        let save = move |_: &mut Window, cx: &mut App| {
            weak.update(cx, |this, cx| this.save(cx)).ok();
        };
        let cancel = close.clone();
        let weak = cx.weak_entity();
        let discard = move |window: &mut Window, cx: &mut App| {
            let weak = weak.clone();
            ask_discard(window, cx, move |cx| {
                weak.update(cx, |this, cx| this.close(cx)).ok();
            });
        };
        dialog(
            "settings-dialog",
            t(cx, common::MODULE_SETTINGS_LABEL, &[]),
            t(cx, common::ACTION_CLOSE_LABEL, &[]),
        )
        .size(DialogSize::Xl)
        .fixed_height(true)
        .dirty(dirty)
        .top(self.top)
        .on_close(close)
        .on_discard(discard)
        .body(self.nav(cx))
        .footer(status)
        .footer(
            action_button("settings-cancel")
                .label(t(cx, common::ACTION_CANCEL_LABEL, &[]))
                .variant(ButtonVariant::Dialog)
                .size(ButtonSize::KiraLg)
                .on_press(cancel),
        )
        .footer(
            action_button("settings-save")
                .label(t(cx, common::ACTION_SAVE_LABEL, &[]))
                .variant(ButtonVariant::DialogPrimary)
                .size(ButtonSize::KiraLg)
                .disabled(self.saving.pending() || invalid)
                .on_press(save),
        )
    }
}

/// Holds the window's dialog while it is open, and opens it from the application menu.
pub(crate) struct SettingsHost {
    key: String,
    view: Option<Entity<SettingsView>>,
    layer: LayerSlot,
    layers: HostLayers,
    _subscriptions: Vec<Subscription>,
}

impl SettingsHost {
    pub(crate) fn new(window_key: &str, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let model = settings_dialog(window_key, cx);
        let handle = window.window_handle();
        let layers = HostLayers::of(window, cx);
        let mut subscriptions = vec![cx.observe_in(&model, window, Self::sync)];
        let (key, opened) = (window_key.to_owned(), model.clone());
        subscriptions.push(hub::subscribe(MENU_OPEN_SETTINGS, cx, move |push, cx| {
            if push.reaches(&key, handle, cx) {
                opened.update(cx, |m, cx| m.open(cx));
            }
        }));
        Self {
            key: window_key.to_owned(),
            view: None,
            layer: LayerSlot::default(),
            layers,
            _subscriptions: subscriptions,
        }
    }

    fn sync(&mut self, model: Entity<SettingsDialog>, window: &mut Window, cx: &mut Context<Self>) {
        match (model.read(cx).is_open(), self.view.is_some()) {
            (true, false) => {
                let key = self.key.clone();
                self.view = Some(cx.new(|cx| SettingsView::new(key, model, window, cx)));
            }
            (false, true) => self.view = None,
            _ => {}
        }
        self.layers
            .sync(&mut self.layer, self.view.is_some(), window, cx);
        cx.notify();
    }
}

impl Render for SettingsHost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let top = self.layers.is_top(&self.layer, cx);
        // The dialog is the root: its absolute scrim would clip to nothing in a wrapping box.
        match &self.view {
            Some(view) => {
                view.update(cx, |v, _| v.top = top);
                view.clone().into_any_element()
            }
            None => gpui::Empty.into_any_element(),
        }
    }
}
