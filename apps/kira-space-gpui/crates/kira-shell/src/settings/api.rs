//! Settings > Api: the HTTP client's version, limits, TLS check, redirects and cookie jar.

use gpui::{
    AnyElement, App, Context, Entity, IntoElement, ParentElement as _, Render, Subscription, Window,
};
use kira_core::view::choice::framed_pick;
use kira_i18n::messages::catalog::studio;
use kira_ui::column;
use kira_ui::controls::{AlertVariant, alert};
use kira_ui::forms::ToggleItem;
use kira_ui::mark::{mark, text};
use kira_ui::row;
use kira_ui::scale::Space;
use kira_wire::model::{ApiPatch, ApiSettings};

use super::draft::merged;
use super::prelude::{SettingsDraft, SettingsStore, default_settings, t};
use super::rows::{NumberField, Switch, SwitchLook, edit, headed, resetter};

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

const SSL_VERIFY: Switch<ApiSettings> = Switch {
    testid: "settings-api-sslVerify",
    reset_testid: "settings-reset-api-sslVerify",
    label: studio::HTTP_SETTINGS_VERIFY_SSL_LABEL,
    description: None,
    get: |s| s.ssl_verify,
    set: |p, on| p.api.get_or_insert_default().ssl_verify = Some(on),
};

const FOLLOW_REDIRECTS: Switch<ApiSettings> = Switch {
    testid: "settings-api-followRedirects",
    reset_testid: "settings-reset-api-followRedirects",
    label: studio::HTTP_SETTINGS_FOLLOW_REDIRECTS_LABEL,
    description: None,
    get: |s| s.follow_redirects,
    set: |p, on| p.api.get_or_insert_default().follow_redirects = Some(on),
};

const COOKIE_JAR: Switch<ApiSettings> = Switch {
    testid: "settings-api-disableCookieJar",
    reset_testid: "settings-reset-api-disableCookieJar",
    label: studio::HTTP_SETTINGS_DISABLE_JAR_LABEL,
    description: Some(studio::SETTINGS_API_COOKIE_JAR_DESCRIPTION),
    get: |s| s.disable_cookie_jar,
    set: |p, on| p.api.get_or_insert_default().disable_cookie_jar = Some(on),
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
        let timeout = NumberField::ranged(
            &draft,
            "settings-api-requestTimeoutMs",
            (TIMEOUT_MS, studio::SETTINGS_RANGE_MS_STATUS),
            |p, value| p.api.get_or_insert_default().request_timeout_ms = Some(value),
            |this: &mut Self| &mut this.timeout,
            window,
            cx,
        );
        let response = NumberField::ranged(
            &draft,
            "settings-api-maxResponseMb",
            (RESPONSE_MB, studio::SETTINGS_RANGE_MB_STATUS),
            |p, value| p.api.get_or_insert_default().max_response_mb = Some(value),
            |this: &mut Self| &mut this.response,
            window,
            cx,
        );
        let redirects = NumberField::ranged(
            &draft,
            "settings-api-maxRedirects",
            (REDIRECTS, studio::SETTINGS_RANGE_PLAIN_STATUS),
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
        let toggles = framed_pick(
            "settings-api-httpVersion",
            items,
            current.http_version.clone(),
            move |version, _, cx| {
                write(&draft, cx, |p| p.http_version = Some(version.to_string()));
            },
        );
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
        let timeout = self.timeout.headed(
            t(cx, studio::HTTP_SETTINGS_TIMEOUT_LABEL, &[]),
            "settings-reset-api-requestTimeoutMs",
            (current.request_timeout_ms, defaults.request_timeout_ms),
            help(studio::SETTINGS_API_REQUEST_TIMEOUT_DESCRIPTION, cx),
            cx,
        );
        let response = self.response.headed(
            t(cx, studio::HTTP_SETTINGS_MAX_RESPONSE_LABEL, &[]),
            "settings-reset-api-maxResponseMb",
            (current.max_response_mb, defaults.max_response_mb),
            help(studio::SETTINGS_API_MAX_RESPONSE_DESCRIPTION, cx),
            cx,
        );
        let ssl = SSL_VERIFY.render(&self.draft, &current, &defaults, SwitchLook::default(), cx);
        let follow =
            FOLLOW_REDIRECTS.render(&self.draft, &current, &defaults, SwitchLook::default(), cx);
        let jar = COOKIE_JAR.render(&self.draft, &current, &defaults, SwitchLook::default(), cx);
        let off = (!current.follow_redirects)
            .then(|| t(cx, studio::HTTP_SETTINGS_REDIRECTS_OFF_DESCRIPTION, &[]));
        let redirects = self.redirects.headed(
            t(cx, studio::HTTP_SETTINGS_MAX_REDIRECTS_LABEL, &[]),
            "settings-reset-api-maxRedirects",
            (current.max_redirects, defaults.max_redirects),
            off,
            cx,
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
