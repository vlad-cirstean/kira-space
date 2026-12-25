//! The request's overrides of the API settings, one row per setting.

use crate::request::RequestView as _;
use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, IntoElement as _, ParentElement as _,
    SharedString, Styled as _, Subscription, Window,
};
use gpui_component::input::{InputEvent, InputState};
use kira_core::clock::Clock;
use kira_core::dialogs::confirm::Tone;
use kira_core::per_window::PerWindow;
use kira_core::settings::{SettingsDialog, SettingsStore};
use kira_core::text::t;
use kira_i18n::Translator;
use kira_i18n::format::{self, join_sentences};
use kira_i18n::messages::catalog::{common, studio};
use kira_query::error::error_text;
use kira_studio::api::request::{HttpState, Settings};
use kira_ui::KiraStyle as _;
use kira_ui::Space;
use kira_ui::column;
use kira_ui::controls::toned;
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button};
use kira_ui::forms::{ToggleItem, form_checkbox, form_input, toggle_group};
use kira_ui::mark::{mark, text};
use kira_ui::row;
use kira_wire::bridge::HTTP_SERVICE_CLEAR_COOKIES;
use kira_wire::model::ApiSettings;

use super::view::HttpView;
use crate::environments::confirm;

const HTTP_VERSIONS: [&str; 2] = ["1.1", "2"];

#[derive(Clone, Copy)]
enum Number {
    Timeout,
    ResponseMb,
    Redirects,
}

impl Number {
    const ALL: [Self; 3] = [Self::Timeout, Self::ResponseMb, Self::Redirects];

    fn testid(self) -> &'static str {
        match self {
            Self::Timeout => "http-settings-requestTimeoutMs",
            Self::ResponseMb => "http-settings-maxResponseMb",
            Self::Redirects => "http-settings-maxRedirects",
        }
    }

    fn max(self) -> i64 {
        match self {
            Self::Timeout => 3_600_000,
            Self::ResponseMb => 2048,
            Self::Redirects => 100,
        }
    }

    fn own(self, s: &Settings) -> Option<i64> {
        match self {
            Self::Timeout => s.request_timeout_ms,
            Self::ResponseMb => s.max_response_mb,
            Self::Redirects => s.max_redirects,
        }
    }

    fn global(self, s: &ApiSettings) -> i64 {
        match self {
            Self::Timeout => s.request_timeout_ms,
            Self::ResponseMb => s.max_response_mb,
            Self::Redirects => s.max_redirects,
        }
    }

    fn set(self, s: &mut Settings, value: Option<i64>) {
        match self {
            Self::Timeout => s.request_timeout_ms = value,
            Self::ResponseMb => s.max_response_mb = value,
            Self::Redirects => s.max_redirects = value,
        }
    }
}

/// Empty or unreadable text keeps the previous value.
fn bounded(text: &str, max: i64) -> Option<i64> {
    let raw: f64 = text.trim().parse().ok()?;
    raw.is_finite().then(|| (raw.trunc() as i64).clamp(0, max))
}

pub(super) struct SettingsInputs {
    numbers: [Entity<InputState>; 3],
    _subscriptions: Vec<Subscription>,
}

impl SettingsInputs {
    pub(super) fn new(window: &mut Window, cx: &mut Context<HttpView>) -> Self {
        let numbers: [Entity<InputState>; 3] =
            std::array::from_fn(|_| cx.new(|cx| InputState::new(window, cx)));
        let subscriptions = Number::ALL
            .into_iter()
            .zip(&numbers)
            .map(|(which, input)| {
                cx.subscribe_in(input, window, move |view, input, event, window, cx| {
                    if !matches!(event, InputEvent::Change) {
                        return;
                    }
                    let Some(value) = bounded(&input.read(cx).value(), which.max()) else {
                        return;
                    };
                    view.change(window, cx, |state| {
                        which.set(&mut state.settings, Some(value))
                    });
                })
            })
            .collect();
        Self {
            numbers,
            _subscriptions: subscriptions,
        }
    }

    /// Rewrites an input only when its text means another number than the one in force.
    pub(super) fn sync(&self, state: &HttpState, window: &mut Window, cx: &mut Context<HttpView>) {
        let global = SettingsStore::get(cx).api;
        for (which, input) in Number::ALL.into_iter().zip(&self.numbers) {
            let value = which
                .own(&state.settings)
                .unwrap_or_else(|| which.global(&global));
            if bounded(&input.read(cx).value(), which.max()) != Some(value) {
                input.update(cx, |i, cx| i.set_value(value.to_string(), window, cx));
            }
        }
    }
}

fn muted(value: String) -> AnyElement {
    kira_ui::controls::muted(value).into_any_element()
}

impl HttpView {
    fn inherit_box(
        &self,
        testid: &'static str,
        inherited: bool,
        set: fn(&mut Settings, &ApiSettings, bool),
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let view = cx.weak_entity();
        form_checkbox(testid, t(cx, common::STATE_INHERIT_OPTION, &[]))
            .checked(inherited)
            .on_change(move |on, window, cx| {
                let global = SettingsStore::get(cx).api;
                view.update(cx, |view, cx| {
                    view.change(window, cx, |state| set(&mut state.settings, &global, on));
                })
                .ok();
            })
            .into_any_element()
    }

    fn flag_box(
        &self,
        testid: &'static str,
        label: String,
        value: bool,
        inherited: bool,
        set: fn(&mut Settings, bool),
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let view = cx.weak_entity();
        form_checkbox(testid, label)
            .checked(value)
            .disabled(inherited)
            .on_change(move |on, window, cx| {
                view.update(cx, |view, cx| {
                    view.change(window, cx, |state| set(&mut state.settings, on));
                })
                .ok();
            })
            .into_any_element()
    }

    pub(super) fn settings_pane(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let own = self.core.state.settings.clone();
        let global = SettingsStore::get(cx).api;
        let version_text = |version: &str, cx: &App| {
            t(
                cx,
                studio::HTTP_SETTINGS_VERSION_OPTION_OPTION,
                &[("version", version.into())],
            )
        };
        let status = |value: String, cx: &App| {
            t(
                cx,
                studio::HTTP_SETTINGS_GLOBAL_STATUS,
                &[("value", value.into())],
            )
        };
        let on_off = |on: bool, cx: &App| {
            let message = if on {
                studio::HTTP_SETTINGS_GLOBAL_ON_STATUS
            } else {
                studio::HTTP_SETTINGS_GLOBAL_OFF_STATUS
            };
            t(cx, message, &[])
        };
        let header = |label: String, inherit: AnyElement| {
            row(Space::S2)
                .justify_between()
                .child(text(label))
                .child(inherit)
        };
        let field = || column(Space::S1);
        let mut pane = column(Space::S3).pad(Space::S3);

        let items = HTTP_VERSIONS
            .iter()
            .map(|v| ToggleItem {
                value: SharedString::from(*v),
                label: version_text(v, cx).into(),
                icon: None,
            })
            .collect();
        let version = own
            .http_version
            .clone()
            .unwrap_or_else(|| global.http_version.clone());
        let view = cx.weak_entity();
        let overridden = own.http_version.is_some();
        let shown = SharedString::from(version);
        let current = shown.clone();
        let versions = toggle_group("http-settings-httpVersion", items, vec![shown]).on_change(
            move |values, window, cx| {
                if !overridden {
                    return;
                }
                let Some(picked) = values.iter().find(|v| **v != current).cloned() else {
                    return;
                };
                view.update(cx, |view, cx| {
                    view.change(window, cx, |state| {
                        state.settings.http_version = Some(picked.to_string());
                    });
                })
                .ok();
            },
        );
        let inherit = self.inherit_box(
            "http-settings-httpVersion-inherit",
            own.http_version.is_none(),
            |s, g, on| s.http_version = (!on).then(|| g.http_version.clone()),
            cx,
        );
        let note = status(version_text(&global.http_version, cx), cx);
        pane = pane.child(
            field()
                .child(header(
                    t(cx, studio::HTTP_SETTINGS_VERSION_LABEL, &[]),
                    inherit,
                ))
                .child(versions)
                .child(muted(note)),
        );

        let number = |which: Number, label: String, disabled: bool| {
            form_input(which.testid(), &self.settings.numbers[which as usize])
                .label(label)
                .disabled(disabled)
        };

        let label = t(cx, studio::HTTP_SETTINGS_TIMEOUT_LABEL, &[]);
        let inherit = self.inherit_box(
            "http-settings-requestTimeoutMs-inherit",
            own.request_timeout_ms.is_none(),
            |s, g, on| s.request_timeout_ms = (!on).then_some(g.request_timeout_ms),
            cx,
        );
        let note = if global.request_timeout_ms == 0 {
            t(cx, studio::HTTP_SETTINGS_GLOBAL_NO_TIMEOUT_STATUS, &[])
        } else {
            let translator = Translator::new(Clock::locale(cx).clone());
            let value = format::duration(&translator, global.request_timeout_ms as f64);
            status(value, cx)
        };
        pane = pane.child(
            field()
                .child(header(label.clone(), inherit))
                .child(number(
                    Number::Timeout,
                    label,
                    own.request_timeout_ms.is_none(),
                ))
                .child(muted(note)),
        );

        let label = t(cx, studio::HTTP_SETTINGS_MAX_RESPONSE_LABEL, &[]);
        let inherit = self.inherit_box(
            "http-settings-maxResponseMb-inherit",
            own.max_response_mb.is_none(),
            |s, g, on| s.max_response_mb = (!on).then_some(g.max_response_mb),
            cx,
        );
        let note = if global.max_response_mb == 0 {
            t(cx, studio::HTTP_SETTINGS_GLOBAL_UNLIMITED_STATUS, &[])
        } else {
            let bytes = global.max_response_mb as f64 * 1024.0 * 1024.0;
            status(format::bytes(bytes), cx)
        };
        pane = pane.child(
            field()
                .child(header(label.clone(), inherit))
                .child(number(
                    Number::ResponseMb,
                    label,
                    own.max_response_mb.is_none(),
                ))
                .child(muted(note)),
        );

        let verify = self.flag_box(
            "http-settings-sslVerify",
            t(cx, studio::HTTP_SETTINGS_VERIFY_SSL_LABEL, &[]),
            own.ssl_verify.unwrap_or(global.ssl_verify),
            own.ssl_verify.is_none(),
            |s, on| s.ssl_verify = Some(on),
            cx,
        );
        let inherit = self.inherit_box(
            "http-settings-sslVerify-inherit",
            own.ssl_verify.is_none(),
            |s, g, on| s.ssl_verify = (!on).then_some(g.ssl_verify),
            cx,
        );
        let note = on_off(global.ssl_verify, cx);
        pane = pane.child(
            field()
                .child(
                    row(Space::S0)
                        .items_stretch()
                        .justify_between()
                        .child(verify)
                        .child(inherit),
                )
                .child(muted(note)),
        );

        let follow = self.flag_box(
            "http-settings-followRedirects",
            t(cx, studio::HTTP_SETTINGS_FOLLOW_REDIRECTS_LABEL, &[]),
            own.follow_redirects.unwrap_or(global.follow_redirects),
            own.follow_redirects.is_none(),
            |s, on| s.follow_redirects = Some(on),
            cx,
        );
        let inherit = self.inherit_box(
            "http-settings-followRedirects-inherit",
            own.follow_redirects.is_none(),
            |s, g, on| s.follow_redirects = (!on).then_some(g.follow_redirects),
            cx,
        );
        let note = on_off(global.follow_redirects, cx);
        pane = pane.child(
            field()
                .child(
                    row(Space::S0)
                        .items_stretch()
                        .justify_between()
                        .child(follow)
                        .child(inherit),
                )
                .child(muted(note)),
        );

        let follows = own.follow_redirects.unwrap_or(global.follow_redirects);
        let label = t(cx, studio::HTTP_SETTINGS_MAX_REDIRECTS_LABEL, &[]);
        let inherit = self.inherit_box(
            "http-settings-maxRedirects-inherit",
            own.max_redirects.is_none(),
            |s, g, on| s.max_redirects = (!on).then_some(g.max_redirects),
            cx,
        );
        let note = if follows {
            status(global.max_redirects.to_string(), cx)
        } else {
            t(cx, studio::HTTP_SETTINGS_REDIRECTS_OFF_DESCRIPTION, &[])
        };
        pane = pane.child(
            field()
                .child(header(label.clone(), inherit))
                .child(number(
                    Number::Redirects,
                    label,
                    own.max_redirects.is_none() || !follows,
                ))
                .child(muted(note)),
        );

        let jar = self.flag_box(
            "http-settings-disableCookieJar",
            t(cx, studio::HTTP_SETTINGS_DISABLE_JAR_LABEL, &[]),
            own.disable_cookie_jar.unwrap_or(global.disable_cookie_jar),
            own.disable_cookie_jar.is_none(),
            |s, on| s.disable_cookie_jar = Some(on),
            cx,
        );
        let inherit = self.inherit_box(
            "http-settings-disableCookieJar-inherit",
            own.disable_cookie_jar.is_none(),
            |s, g, on| s.disable_cookie_jar = (!on).then_some(g.disable_cookie_jar),
            cx,
        );
        // The setting disables the jar, so "on" reads as off.
        let note = on_off(!global.disable_cookie_jar, cx);
        pane = pane.child(
            field()
                .child(
                    row(Space::S0)
                        .items_stretch()
                        .justify_between()
                        .child(jar)
                        .child(inherit),
                )
                .child(muted(note)),
        );

        let handle = window.window_handle();
        let view = cx.weak_entity();
        let win_key = self.core.win_key.clone();
        pane = pane.child(
            row(Space::S3)
                .items_stretch()
                .child(
                    action_button("http-settings-clear-jar")
                        .label(t(cx, studio::HTTP_SETTINGS_CLEAR_JAR_LABEL, &[]))
                        .variant(ButtonVariant::Toolbar)
                        .size(ButtonSize::Kira)
                        .on_press(move |_, cx| {
                            view.update(cx, |_, cx| clear_jar(handle, cx)).ok();
                        }),
                )
                .child(
                    action_button("http-settings-edit-global")
                        .label(t(cx, studio::HTTP_SETTINGS_EDIT_GLOBAL_LABEL, &[]))
                        .variant(ButtonVariant::Toolbar)
                        .size(ButtonSize::Kira)
                        .on_press(move |_, cx| {
                            PerWindow::of(&win_key, cx, |_| SettingsDialog::default())
                                .update(cx, |dialog, cx| dialog.open_at("Api", cx));
                        }),
                ),
        );
        if let Some(error) = self.jar_error.clone() {
            pane = pane.child(mark(
                "http-settings-clear-jar-error",
                toned(kira_ui::controls::Tone::Error, error),
            ));
        }
        mark("http-settings-pane", pane).into_any_element()
    }
}

/// The jar is shared by every request, so this asks first.
fn clear_jar(window: gpui::AnyWindowHandle, cx: &mut Context<HttpView>) {
    let body = t(cx, studio::HTTP_SETTINGS_CLEAR_JAR_CONFIRM_BODY, &[]);
    let irreversible = t(cx, common::CONFIRM_IRREVERSIBLE_BODY, &[]);
    let question = (
        t(cx, studio::HTTP_SETTINGS_CLEAR_JAR_CONFIRM_TITLE, &[]),
        join_sentences(&[&body, &irreversible]),
        t(cx, common::ACTION_CLEAR_LABEL, &[]),
        Tone::Danger,
    );
    confirm(question, cx, window, |view, cx| {
        view.jar_error = None;
        let call = kira_query::client::call(HTTP_SERVICE_CLEAR_COOKIES, [(); 0], cx);
        cx.spawn(async move |view, cx| {
            let result = call.wait().await;
            view.update(cx, |view, cx| {
                view.jar_error = result.err().map(|e| error_text(&e).into());
                cx.notify();
            })
            .ok();
        })
        .detach();
    });
}
