//! Settings > Api: the HTTP client's version, limits, TLS check, redirects and cookie jar.

use gpui::{
    AnyElement, App, Context, Entity, IntoElement, ParentElement as _, Render, Subscription, Window,
};
use kira_i18n::messages::catalog::studio;
use kira_ui::column;
use kira_ui::controls::{AlertVariant, alert};
use kira_ui::forms::{ToggleItem, ToggleSize, ToggleVariant, toggle_group};
use kira_ui::mark::{mark, text};
use kira_ui::row;
use kira_ui::scale::Space;
use kira_wire::model::{ApiPatch, ApiSettings};

use super::draft::merged;
use super::prelude::{Message, SettingsDraft, SettingsStore, default_settings, t};
use super::rows::{NumberField, SwitchRow, edit, headed, range_error, resetter};

const HTTP_VERSIONS: [&str; 2] = ["1.1", "2"];
const TIMEOUT_MS: (i64, i64) = (0, 3_600_000);
const RESPONSE_MB: (i64, i64) = (0, 2048);
const REDIRECTS: (i64, i64) = (0, 100);

fn defaults() -> ApiSettings {
    default_settings().api
}

fn write(draft: &Entity<SettingsDraft>, cx: &mut App, change: impl FnOnce(&mut ApiPatch)) {
    edit(draft, cx, |p| change(p.api.get_or_insert_default()));
}

/// One switch of the pane: its leaf, its words and how it writes.
struct Switch {
    testid: &'static str,
    reset_testid: &'static str,
    label: Message,
    description: Option<Message>,
    read: fn(&ApiSettings) -> bool,
    write: fn(&mut ApiPatch, bool),
}

const SSL_VERIFY: Switch = Switch {
    testid: "settings-api-sslVerify",
    reset_testid: "settings-reset-api-sslVerify",
    label: studio::HTTP_SETTINGS_VERIFY_SSL_LABEL,
    description: None,
    read: |s| s.ssl_verify,
    write: |p, on| p.ssl_verify = Some(on),
};

const FOLLOW_REDIRECTS: Switch = Switch {
    testid: "settings-api-followRedirects",
    reset_testid: "settings-reset-api-followRedirects",
    label: studio::HTTP_SETTINGS_FOLLOW_REDIRECTS_LABEL,
    description: None,
    read: |s| s.follow_redirects,
    write: |p, on| p.follow_redirects = Some(on),
};

const COOKIE_JAR: Switch = Switch {
    testid: "settings-api-disableCookieJar",
    reset_testid: "settings-reset-api-disableCookieJar",
    label: studio::HTTP_SETTINGS_DISABLE_JAR_LABEL,
    description: Some(studio::SETTINGS_API_COOKIE_JAR_DESCRIPTION),
    read: |s| s.disable_cookie_jar,
    write: |p, on| p.disable_cookie_jar = Some(on),
};

pub(crate) struct ApiPane {
    draft: Entity<SettingsDraft>,
    timeout: NumberField,
    response: NumberField,
    redirects: NumberField,
    _subscriptions: Vec<Subscription>,
}

impl ApiPane {
    pub(crate) fn new(
        draft: Entity<SettingsDraft>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let timeout = NumberField::new(
            &draft,
            "settings-api-requestTimeoutMs",
            |value, cx| {
                let count =
                    kira_i18n::format::count(&kira_i18n::format::system_locale(), TIMEOUT_MS.1);
                range_error(
                    value,
                    TIMEOUT_MS.0,
                    TIMEOUT_MS.1,
                    studio::SETTINGS_RANGE_MS_STATUS,
                    [("min", TIMEOUT_MS.0.into()), ("max", count.into())],
                    cx,
                )
            },
            |p, value| p.api.get_or_insert_default().request_timeout_ms = Some(value),
            |this: &mut Self| &mut this.timeout,
            window,
            cx,
        );
        let response = NumberField::new(
            &draft,
            "settings-api-maxResponseMb",
            |value, cx| {
                range_error(
                    value,
                    RESPONSE_MB.0,
                    RESPONSE_MB.1,
                    studio::SETTINGS_RANGE_MB_STATUS,
                    [("min", RESPONSE_MB.0.into()), ("max", RESPONSE_MB.1.into())],
                    cx,
                )
            },
            |p, value| p.api.get_or_insert_default().max_response_mb = Some(value),
            |this: &mut Self| &mut this.response,
            window,
            cx,
        );
        let redirects = NumberField::new(
            &draft,
            "settings-api-maxRedirects",
            |value, cx| {
                range_error(
                    value,
                    REDIRECTS.0,
                    REDIRECTS.1,
                    studio::SETTINGS_RANGE_PLAIN_STATUS,
                    [("min", REDIRECTS.0.into()), ("max", REDIRECTS.1.into())],
                    cx,
                )
            },
            |p, value| p.api.get_or_insert_default().max_redirects = Some(value),
            |this: &mut Self| &mut this.redirects,
            window,
            cx,
        );
        let subscriptions = vec![cx.observe(&draft, |_, _, cx| cx.notify())];
        Self {
            draft,
            timeout,
            response,
            redirects,
            _subscriptions: subscriptions,
        }
    }

    fn version(&self, current: &ApiSettings, cx: &mut Context<Self>) -> AnyElement {
        let items = HTTP_VERSIONS
            .iter()
            .map(|version| ToggleItem {
                value: (*version).into(),
                label: t(
                    cx,
                    studio::HTTP_SETTINGS_VERSION_OPTION_OPTION,
                    &[("version", (*version).to_owned().into())],
                )
                .into(),
                icon: None,
            })
            .collect();
        let draft = self.draft.clone();
        let toggles = toggle_group(
            "settings-api-httpVersion",
            items,
            vec![current.http_version.clone().into()],
        )
        .variant(ToggleVariant::Outline)
        .size(ToggleSize::KiraLg)
        .on_change(move |chosen, _, cx| {
            // Pressing the pressed one keeps it.
            if let Some(version) = chosen.first() {
                write(&draft, cx, |p| p.http_version = Some(version.to_string()));
            }
        });
        let reset = resetter(cx, defaults, |this: &mut Self, d, cx| {
            write(&this.draft, cx, |p| p.http_version = Some(d.http_version));
        });
        headed(
            t(cx, studio::HTTP_SETTINGS_VERSION_LABEL, &[]),
            "settings-reset-api-httpVersion",
            current.http_version == defaults().http_version,
            cx,
            reset,
            row(Space::S0).child(toggles),
        )
    }

    fn switch(&self, switch: Switch, current: &ApiSettings, cx: &mut Context<Self>) -> AnyElement {
        let Switch {
            testid,
            reset_testid,
            label,
            description,
            read,
            write: set,
        } = switch;
        let draft = self.draft.clone();
        let change = move |on: bool, _: &mut Window, cx: &mut App| {
            write(&draft, cx, |p| set(p, on));
        };
        let reset = resetter(cx, defaults, move |this: &mut Self, d, cx| {
            write(&this.draft, cx, |p| set(p, read(&d)));
        });
        SwitchRow {
            testid,
            reset_testid: reset_testid.to_owned(),
            label: t(cx, label, &[]),
            description: description.map(|d| t(cx, d, &[])),
            on: read(current),
            disabled: false,
            at_default: read(current) == read(&defaults()),
        }
        .render(cx, change, reset)
    }
}

impl Render for ApiPane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let current = merged(&SettingsStore::get(cx), &self.draft.read(cx).patch).api;
        let defaults = defaults();
        self.timeout.show(current.request_timeout_ms, window, cx);
        self.response.show(current.max_response_mb, window, cx);
        self.redirects.show(current.max_redirects, window, cx);
        self.redirects.set_disabled(!current.follow_redirects);
        let version = self.version(&current, cx);
        let help = |message, cx: &App| Some(t(cx, message, &[]));
        let reset = resetter(cx, self::defaults, |this: &mut Self, d, cx| {
            this.timeout.reshow();
            write(&this.draft, cx, |p| {
                p.request_timeout_ms = Some(d.request_timeout_ms);
            });
        });
        let timeout = headed(
            t(cx, studio::HTTP_SETTINGS_TIMEOUT_LABEL, &[]),
            "settings-reset-api-requestTimeoutMs",
            current.request_timeout_ms == defaults.request_timeout_ms,
            cx,
            reset,
            self.timeout.render(
                t(cx, studio::HTTP_SETTINGS_TIMEOUT_LABEL, &[]),
                help(studio::SETTINGS_API_REQUEST_TIMEOUT_DESCRIPTION, cx),
                cx,
            ),
        );
        let reset = resetter(cx, self::defaults, |this: &mut Self, d, cx| {
            this.response.reshow();
            write(&this.draft, cx, |p| {
                p.max_response_mb = Some(d.max_response_mb)
            });
        });
        let response = headed(
            t(cx, studio::HTTP_SETTINGS_MAX_RESPONSE_LABEL, &[]),
            "settings-reset-api-maxResponseMb",
            current.max_response_mb == defaults.max_response_mb,
            cx,
            reset,
            self.response.render(
                t(cx, studio::HTTP_SETTINGS_MAX_RESPONSE_LABEL, &[]),
                help(studio::SETTINGS_API_MAX_RESPONSE_DESCRIPTION, cx),
                cx,
            ),
        );
        let ssl = self.switch(SSL_VERIFY, &current, cx);
        let follow = self.switch(FOLLOW_REDIRECTS, &current, cx);
        let jar = self.switch(COOKIE_JAR, &current, cx);
        let off = (!current.follow_redirects)
            .then(|| t(cx, studio::HTTP_SETTINGS_REDIRECTS_OFF_DESCRIPTION, &[]));
        let reset = resetter(cx, self::defaults, |this: &mut Self, d, cx| {
            this.redirects.reshow();
            write(&this.draft, cx, |p| p.max_redirects = Some(d.max_redirects));
        });
        let redirects = headed(
            t(cx, studio::HTTP_SETTINGS_MAX_REDIRECTS_LABEL, &[]),
            "settings-reset-api-maxRedirects",
            current.max_redirects == defaults.max_redirects,
            cx,
            reset,
            self.redirects.render(
                t(cx, studio::HTTP_SETTINGS_MAX_REDIRECTS_LABEL, &[]),
                off,
                cx,
            ),
        );
        let mut view = column(Space::S5)
            .child(version)
            .child(timeout)
            .child(response)
            .child(ssl);
        if !current.ssl_verify {
            view = view.child(mark(
                "settings-api-sslVerify-warning",
                alert(AlertVariant::Warn).child(text(t(
                    cx,
                    studio::SETTINGS_API_SSL_VERIFY_WARNING_ERROR,
                    &[],
                ))),
            ));
        }
        view.child(follow).child(redirects).child(jar)
    }
}
