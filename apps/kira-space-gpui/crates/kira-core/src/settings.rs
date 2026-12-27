//! The app's settings: the backend's whole state, followed by its events, and the dialog's open
//! section.

use std::rc::Rc;

use gpui::{App, Context, Global};
use kira_backend::{BackendGone, CallError};
use kira_query::hydrate::{Hydrated, hydrate};
use kira_wire::bridge::{self, SettingsSetArgs};
use kira_wire::channels;
use kira_wire::model::{
    AdeSettings, AdvancedSettings, AgentSettings, ApiSettings, Appearance, CacheSettings,
    CaptureSettings, DataSettings, DbMcpSettings, GitSettings, MobileSettings, Settings,
    SettingsPatch,
};

use crate::behaviour::ordered::OrderedWrites;
use crate::log;

const DEFAULT_AGENT_PROVIDER: &str = "claude";
const DEFAULT_CAPTURE_HOTKEY: &str = "CmdOrCtrl+Shift+K";
const KEPT_RETENTION_MINUTES_DEFAULT: i64 = 60;

/// The values of a fresh install, which the backend reads as the same.
pub fn default_settings() -> Settings {
    Settings {
        appearance: Appearance {
            font_family: "Menlo, monospace".into(),
            font_size: 12,
            row_density: "comfortable".into(),
            word_wrap: true,
            row_coloring: true,
            inline_blame: true,
            date_format: "relative".into(),
        },
        advanced: AdvancedSettings {
            git_log_level: "info".into(),
            notify_prompts: true,
            op_log_retention_days: 30,
            expensive_query_rows: 100_000,
        },
        git: GitSettings {
            protected_branches: vec!["main".into(), "master".into(), "release/*".into()],
            fetch_auto_interval_minutes: 0,
            git_path: String::new(),
            graph_font_size: 0,
        },
        ade: AdeSettings {
            history_days: 14,
            off_days: Vec::new(),
            work_weekend_days: Vec::new(),
            workday_hours: 6.0,
            span_day_share: 0.5,
            headless_setting_sources: "all".into(),
        },
        agent: AgentSettings {
            provider: DEFAULT_AGENT_PROVIDER.into(),
            hermetic: false,
            keep_awake_with_agents: false,
            notify_enabled: true,
            notify_on_finished: true,
            notify_on_needs_input: true,
            notify_on_run_ended: true,
            notify_include_message: true,
            usage_enabled: true,
            stop_gate: false,
            confirm_task_create: false,
            step_agents_spawn: true,
        },
        mobile: MobileSettings {
            enabled: false,
            port: 7790,
            agent_input: false,
        },
        capture: CaptureSettings {
            enabled: true,
            hotkey: DEFAULT_CAPTURE_HOTKEY.into(),
        },
        data: DataSettings {
            default_page_size: 100,
        },
        cache: CacheSettings { l2_budget_mb: 64 },
        api: ApiSettings {
            http_version: "2".into(),
            request_timeout_ms: 0,
            max_response_mb: 5,
            ssl_verify: true,
            follow_redirects: true,
            max_redirects: 10,
            disable_cookie_jar: true,
        },
        db_mcp: DbMcpSettings {
            server_enabled: false,
            preview_responses: false,
            focus_on_approval: true,
            exec_rules: Vec::new(),
            exec_defaults: Default::default(),
            exec_review: Default::default(),
            exec_rules_invalid: false,
            kept_retention_minutes: KEPT_RETENTION_MINUTES_DEFAULT,
            exec_tool: false,
            exec_unknown: "allow".into(),
        },
    }
}

/// The panes of the settings dialog, in its order.
pub const SECTIONS: [&str; 20] = [
    "Appearance",
    "Git",
    "Shared config",
    "CLI tools",
    "File types",
    "Capture",
    "Mobile access",
    "Hosts",
    "Agent",
    "Data",
    "Cache",
    "Api",
    "Studio MCP",
    "Studio MCP connections",
    "Studio MCP scripts",
    "Studio MCP exec",
    "Studio MCP variables",
    "Prompts",
    "Advanced",
    "About",
];

/// The settings of the app, set at boot. A write shows once the backend confirms: its event
/// carries the new whole state. Writes go one at a time, in the order they were made.
pub struct SettingsStore {
    live: Rc<Hydrated<Settings>>,
    writes: Rc<OrderedWrites<Write>>,
    /// Puts the Appearance settings into the theme.
    _themed: gpui::Subscription,
}

/// One queued write, and who waits for its answer.
struct Write {
    patch: SettingsPatch,
    answer: Option<async_channel::Sender<Result<Settings, CallError>>>,
}

impl Global for SettingsStore {}

impl SettingsStore {
    pub fn install(cx: &mut App) {
        let live = Rc::new(hydrate(
            channels::SETTINGS_CHANGED,
            bridge::SETTINGS_SERVICE_GET_ALL,
            [],
            cx,
        ));
        let app = cx.to_async();
        let written = live.clone();
        let writes = OrderedWrites::new(
            move |_, batch: Vec<Write>| {
                let app = app.clone();
                let written = written.clone();
                Box::pin(async move {
                    // Each write stands alone: a refused one does not drop those behind it.
                    for Write { patch, answer } in batch {
                        let call = app.update(|cx| {
                            kira_query::client::call(
                                bridge::SETTINGS_SERVICE_SET,
                                (SettingsSetArgs { patch },),
                                cx,
                            )
                        });
                        let result = call.wait().await;
                        // The reply is the state written; the event may come later.
                        if let Ok(settings) = &result {
                            app.update(|cx| written.set(settings.clone(), cx));
                        }
                        let unheard = match answer {
                            Some(answer) => answer.try_send(result).err().map(|e| e.into_inner()),
                            None => Some(result),
                        };
                        if let Some(Err(error)) = unheard {
                            log::warn("settings", "cannot save settings", Some(&error));
                        }
                    }
                    Ok(())
                })
            },
            |_, _| {},
        );
        let themed = live.watch(cx, |cx| {
            let appearance = Self::get(cx).appearance.clone();
            kira_ui::theme::set_font_size(appearance.font_size as f32, cx);
            kira_ui::theme::set_data_font(&appearance.font_family, cx);
            let density = match appearance.row_density.as_str() {
                "compact" => kira_ui::Density::Compact,
                _ => kira_ui::Density::Comfortable,
            };
            kira_ui::theme::set_density(density, cx);
            kira_ui::theme::set_word_wrap(appearance.word_wrap, cx);
        });
        cx.set_global(Self {
            _themed: themed,
            live,
            writes: Rc::new(writes),
        });
    }

    /// The backend's settings, the defaults until it answered.
    pub fn get(cx: &App) -> Settings {
        cx.global::<Self>()
            .live
            .state(cx)
            .value
            .clone()
            .unwrap_or_else(default_settings)
    }

    /// True once the backend answered, or an event came.
    pub fn loaded(cx: &App) -> bool {
        cx.global::<Self>().live.state(cx).value.is_some()
    }

    /// Ends with the first settings, or with the first failure: a boot step waits on it.
    pub fn ready(cx: &mut App) -> gpui::Task<Result<(), CallError>> {
        let live = cx.global::<Self>().live.clone();
        live.ready(cx)
    }

    /// Takes the settings a write outside [`Self::patch`] answered with.
    pub fn apply(settings: Settings, cx: &mut App) {
        let live = cx.global::<Self>().live.clone();
        live.set(settings, cx);
    }

    /// [`Self::patch`] for a view that shows the write's pending and failure itself. The write and
    /// its answer are taken in whoever still waits.
    pub fn send(
        patch: SettingsPatch,
        cx: &mut App,
    ) -> impl Future<Output = Result<Settings, CallError>> + use<> {
        let (answer, waiter) = async_channel::bounded(1);
        Self::queue(patch, Some(answer), cx);
        async move {
            // Closed without an answer only when the app drops the queue on its way out.
            waiter
                .recv()
                .await
                .unwrap_or_else(|_| Err(CallError::BackendGone(BackendGone::default())))
        }
    }

    /// Writes `patch`, after the writes before it. A failure is only logged.
    pub fn patch(patch: SettingsPatch, cx: &mut App) {
        Self::queue(patch, None, cx);
    }

    fn queue(
        patch: SettingsPatch,
        answer: Option<async_channel::Sender<Result<Settings, CallError>>>,
        cx: &App,
    ) {
        let writes = cx.global::<Self>().writes.clone();
        writes.write("settings", vec![Write { patch, answer }], cx);
    }

    /// Runs `run` on every change of the settings.
    pub fn on_change<V: 'static>(
        cx: &mut Context<V>,
        run: impl Fn(&mut V, &mut Context<V>) + 'static,
    ) -> gpui::Subscription {
        let live = cx.global::<Self>().live.clone();
        live.on_change(cx, run)
    }

    /// Renders `V` again on every change of the settings.
    pub fn observe<V: 'static>(cx: &mut Context<V>) -> gpui::Subscription {
        let live = cx.global::<Self>().live.clone();
        live.observe(cx)
    }
}

/// The dialog and the pane it opens on.
#[derive(Default)]
pub struct SettingsDialog {
    open: bool,
    /// A deep link, read once when the dialog mounts, so a plain open never keeps a stale pane.
    section: Option<&'static str>,
}

impl SettingsDialog {
    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn open(&mut self, cx: &mut Context<Self>) {
        self.open = true;
        cx.notify();
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        self.open = false;
        cx.notify();
    }

    /// Opens on `section`, one of [`SECTIONS`].
    pub fn open_at(&mut self, section: &'static str, cx: &mut Context<Self>) {
        self.section = Some(section);
        self.open(cx);
    }

    /// The deep link, cleared by the read.
    pub fn take_section(&mut self) -> Option<&'static str> {
        self.section.take()
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use gpui::{TestAppContext, px};
    use gpui_component::theme::Theme;
    use kira_backend::fake::Fake;
    use kira_ui::TextSize;
    use kira_wire::model::SettingsPatch;
    use serde_json::json;

    use super::{SettingsStore, default_settings};

    #[gpui::test]
    fn the_appearance_settings_reach_the_shared_tokens(cx: &mut TestAppContext) {
        let fake = Fake::new();
        fake.answer_later();
        cx.update(|cx| {
            gpui_component::init(cx);
            kira_ui::theme::apply(cx);
            crate::testing::install_backend(&fake, cx);
            SettingsStore::install(cx);
        });
        cx.run_until_parked();
        let read = fake.take_calls();
        assert_eq!(TextSize::Md.size(), px(12.));

        let mut settings = default_settings();
        settings.appearance.font_size = 16;
        settings.appearance.font_family = "'No Such Face', monospace".into();
        settings.appearance.row_density = "compact".into();
        settings.appearance.word_wrap = false;
        fake.answer(read[0].id, Ok(json!(settings)));
        cx.run_until_parked();
        assert_eq!(TextSize::Xs.size(), px(14.));
        assert_eq!(TextSize::Lg.size(), px(17.));
        assert_eq!(TextSize::Xl.size(), px(20.));
        cx.update(|cx| {
            assert_eq!(Theme::global(cx).font_size, px(16.));
            assert_eq!(Theme::global(cx).mono_font_size, px(16.));
        });
        assert_eq!(kira_ui::scale::Height::Row.px(), px(22.));
        assert!(!kira_ui::style::word_wrap());
        // The test platform lists no system face, so the stack ends at the bundled one.
        assert_eq!(kira_ui::style::data_font(), "JetBrains Mono");
    }

    /// A dialog's write waits for the patch before it: it cannot overtake it.
    #[gpui::test]
    fn a_sent_write_goes_after_the_patch_before_it(cx: &mut TestAppContext) {
        let fake = Fake::new();
        fake.answer_later();
        cx.update(|cx| {
            crate::testing::install_backend(&fake, cx);
            SettingsStore::install(cx);
        });
        cx.run_until_parked();
        fake.take_calls();

        let answered = Rc::new(Cell::new(false));
        let seen = answered.clone();
        cx.update(|cx| {
            SettingsStore::patch(SettingsPatch::default(), cx);
            let sent = SettingsStore::send(SettingsPatch::default(), cx);
            cx.spawn(async move |_| seen.set(sent.await.is_ok()))
                .detach();
        });
        cx.run_until_parked();
        let first = fake.take_calls();
        assert_eq!(first.len(), 1, "the second write must wait");

        fake.answer(first[0].id, Ok(json!(default_settings())));
        cx.run_until_parked();
        let second = fake.take_calls();
        assert_eq!(second.len(), 1);
        assert!(!answered.get());

        fake.answer(second[0].id, Ok(json!(default_settings())));
        cx.run_until_parked();
        assert!(answered.get());
    }

    #[test]
    fn defaults_are_the_web_defaults() {
        let golden: kira_wire::model::Settings =
            serde_json::from_str(include_str!("../testdata/default-settings.json")).unwrap();
        assert_eq!(default_settings(), golden);
    }
}
