//! Settings > Capture: the quick-capture switch and its global chord, recorded from the next key,
//! and what the OS accepted.

use gpui::{
    App, AppContext as _, Context, Entity, Focusable as _, IntoElement, Keystroke,
    ParentElement as _, Render, Styled as _, Subscription, Window, div, px,
};
use gpui_component::input::InputState;
use kira_core::shortcuts::is_mac;
use kira_i18n::messages::catalog::space;
use kira_query::hydrate::{Hydrated, hydrate};
use kira_ui::forms::form_input;
use kira_ui::mark::{mark, text};
use kira_ui::tokens::lengths;
use kira_wire::bridge::CAPTURE_SERVICE_STATUS;
use kira_wire::channels::CAPTURE_STATUS;
use kira_wire::model::{CapturePatch, CaptureSettings};
use kira_wire::shell::HotkeyState;

use super::draft::merged;
use super::muted;
use super::prelude::{SettingsDraft, SettingsStore, default_settings, t};
use super::rows::{FieldErrors, SwitchRow, edit, headed, resetter};

const HOTKEY: &str = "settings-capture-hotkey";

fn defaults() -> CaptureSettings {
    default_settings().capture
}

fn write(draft: &Entity<SettingsDraft>, cx: &mut App, change: impl FnOnce(&mut CapturePatch)) {
    edit(draft, cx, |p| change(p.capture.get_or_insert_default()));
}

/// The accelerator a key press makes, in the backend's syntax, once it is a complete global chord.
fn chord_of(key: &Keystroke, mac: bool) -> Option<String> {
    let name = key.key.as_str();
    let is_function = name
        .strip_prefix('f')
        .and_then(|n| n.parse::<u8>().ok())
        .is_some_and(|n| (1..=12).contains(&n));
    let name = match name {
        "space" => "Space".to_owned(),
        _ if is_function => name.to_uppercase(),
        _ => {
            let mut chars = name.chars();
            let c = chars.next().filter(|_| chars.next().is_none())?;
            if !c.is_ascii_alphanumeric() && !",./;'[]-=`".contains(c) {
                return None;
            }
            c.to_ascii_uppercase().to_string()
        }
    };
    let held = key.modifiers;
    if held.platform && !mac {
        return None;
    }
    let cmd_or_ctrl = if mac { held.platform } else { held.control };
    let ctrl = mac && held.control;
    if !cmd_or_ctrl && !ctrl && !held.alt {
        return None;
    }
    let mut parts: Vec<&str> = [
        (cmd_or_ctrl, "CmdOrCtrl"),
        (ctrl, "Ctrl"),
        (held.alt, "Alt"),
        (held.shift, "Shift"),
    ]
    .into_iter()
    .filter_map(|(on, part)| on.then_some(part))
    .collect();
    parts.push(&name);
    Some(parts.join("+"))
}

pub(crate) struct CapturePane {
    draft: Entity<SettingsDraft>,
    hotkey: Entity<InputState>,
    status: Hydrated<HotkeyState>,
    _subscriptions: Vec<Subscription>,
}

impl CapturePane {
    pub(crate) fn new(
        draft: Entity<SettingsDraft>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let example = t(cx, space::SETTINGS_CAPTURE_HOTKEY_PLACEHOLDER, &[]);
        let hotkey = cx.new(|cx| InputState::new(window, cx).placeholder(example));
        let status = hydrate(CAPTURE_STATUS, CAPTURE_SERVICE_STATUS, [], cx);
        let (pane, home) = (cx.weak_entity(), window.window_handle());
        // Before key bindings, so a chord the app binds is recorded, not run.
        let record = cx.intercept_keystrokes(move |event, window, cx| {
            if window.window_handle() != home {
                return;
            }
            pane.update(cx, |pane, cx| {
                if pane.record(&event.keystroke, window, cx) {
                    cx.stop_propagation();
                }
            })
            .ok();
        });
        let subscriptions = vec![
            cx.observe(&draft, |_, _, cx| cx.notify()),
            status.observe(cx),
            record,
        ];
        Self {
            draft,
            hotkey,
            status,
            _subscriptions: subscriptions,
        }
    }

    /// Whether the focused field took the press.
    fn record(&mut self, key: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.hotkey.focus_handle(cx).is_focused(window) || key.key == "tab" {
            return false;
        }
        match key.key.as_str() {
            "escape" => window.blur(cx),
            "backspace" | "delete" => {
                write(&self.draft, cx, |p| p.hotkey = Some(String::new()));
            }
            _ => {
                if let Some(chord) = chord_of(key, is_mac(cx)) {
                    write(&self.draft, cx, |p| p.hotkey = Some(chord));
                }
            }
        }
        true
    }

    fn status_text(&self, cx: &App) -> Option<String> {
        let held = self.status.state(cx).value.as_ref()?;
        let message = match held.state.as_str() {
            "active" => space::SETTINGS_CAPTURE_STATUS_ACTIVE_BODY,
            "failed" => space::SETTINGS_CAPTURE_STATUS_FAILED_BODY,
            "requested" => space::SETTINGS_CAPTURE_STATUS_REQUESTED_BODY,
            _ => space::SETTINGS_CAPTURE_STATUS_OFF_BODY,
        };
        let params = [
            ("accelerator", held.accelerator.clone().into()),
            ("reason", held.reason.clone().into()),
        ];
        Some(t(cx, message, &params))
    }
}

impl Render for CapturePane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let current = merged(&SettingsStore::get(cx), &self.draft.read(cx).patch).capture;
        let defaults = defaults();
        if self.hotkey.read(cx).value().as_ref() != current.hotkey {
            let value = current.hotkey.clone();
            self.hotkey
                .update(cx, |input, cx| input.set_value(value, window, cx));
        }
        let missing = current.enabled && current.hotkey.is_empty();
        FieldErrors::set(&self.draft, HOTKEY, missing, cx);

        let draft = self.draft.clone();
        let change = move |on: bool, _: &mut Window, cx: &mut App| {
            write(&draft, cx, |p| p.enabled = Some(on));
        };
        let reset = resetter(cx, self::defaults, |this: &mut Self, d, cx| {
            write(&this.draft, cx, |p| p.enabled = Some(d.enabled));
        });
        let enabled = SwitchRow {
            testid: "settings-capture-enabled",
            reset_testid: "settings-reset-capture-enabled".to_owned(),
            label: t(cx, space::SETTINGS_CAPTURE_ENABLED_LABEL, &[]),
            description: Some(t(cx, space::SETTINGS_CAPTURE_ENABLED_DESCRIPTION, &[])),
            on: current.enabled,
            disabled: false,
            at_default: current.enabled == defaults.enabled,
        }
        .render(cx, change, reset);

        let mut body = div().flex().flex_col().gap(px(lengths::S_1)).child(
            form_input(HOTKEY, &self.hotkey)
                .readonly(true)
                .disabled(!current.enabled)
                .invalid(missing),
        );
        if missing {
            body = body.child(mark(
                "settings-capture-hotkey-error",
                div().child(muted(t(
                    cx,
                    space::SETTINGS_CAPTURE_HOTKEY_REQUIRED_ERROR,
                    &[],
                ))),
            ));
        }
        body = body.child(muted(t(
            cx,
            space::SETTINGS_CAPTURE_HOTKEY_DESCRIPTION,
            &[],
        )));
        if let Some(status) = self.status_text(cx) {
            body = body.child(mark("settings-capture-status", div().child(text(status))));
        }
        let reset = resetter(cx, self::defaults, |this: &mut Self, d, cx| {
            write(&this.draft, cx, |p| p.hotkey = Some(d.hotkey));
        });
        let hotkey = headed(
            t(cx, space::SETTINGS_CAPTURE_HOTKEY_LABEL, &[]),
            "settings-reset-capture-hotkey",
            current.hotkey == defaults.hotkey,
            cx,
            reset,
            body,
        );
        div()
            .flex()
            .flex_col()
            .gap(px(lengths::S_4))
            .child(enabled)
            .child(hotkey)
    }
}
