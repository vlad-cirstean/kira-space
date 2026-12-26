//! Settings > Mobile access: the phone server, its trusted network, port and paired phones. These
//! act on a running server, so they bypass the dialog's draft.

use crate::field_error;
use kira_query::query::Answer as _;
use kira_ui::column;
use kira_ui::controls::clipped;
use kira_ui::controls::data_text;
use kira_ui::controls::hint;
use kira_ui::controls::muted_label;
use kira_ui::row;
use kira_ui::scale::Space;
use std::collections::HashSet;
use std::time::Duration;

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    Styled as _, Subscription, WeakEntity, Window, div,
};
use gpui_component::input::{InputEvent, InputState};
use kira_core::clock::Clock;
use kira_core::dialogs::confirm::Question;
use kira_core::mobile::MobileAccess;
use kira_core::stores::Shared;
use kira_core::terminals::mobile::MobileTerminals;
use kira_core::text::t;
use kira_core::timer::Interval;
use kira_core::view::confirm::ask;
use kira_i18n::Translator;
use kira_i18n::format;
use kira_i18n::messages::catalog::{common, space};
use kira_query::client;
use kira_query::hub;
use kira_ui::controls::{
    AlertVariant, ButtonSize, ButtonVariant, InlineKind, action_button, alert, field_help,
    inline_state,
};
use kira_ui::forms::{field, field_legend};
use kira_ui::forms::{form_switch, number_stepper};
use kira_ui::mark::{mark, text};
use kira_wire::agentsvc::Info;
use kira_wire::bridge::{
    AGENT_SERVICE_INFO, MOBILE_ACCESS_SERVICE_FORGET_NETWORK, MOBILE_ACCESS_SERVICE_REVOKE,
    MOBILE_ACCESS_SERVICE_SET_AGENT_INPUT_ENABLED, MOBILE_ACCESS_SERVICE_SET_DEVICE_PERMISSIONS,
    MOBILE_ACCESS_SERVICE_SET_ENABLED, MOBILE_ACCESS_SERVICE_SET_PORT,
    MOBILE_ACCESS_SERVICE_TRUST_CURRENT_NETWORK, MobileDevicePermissionsArgs, MobileIdArgs,
    MobileSetAgentInputArgs, MobileSetEnabledArgs, MobileSetPortArgs, MobileStatus,
};
use kira_wire::channels::{MOBILE_DEVICES, MOBILE_PAIRING, MOBILE_STATUS};
use kira_wire::model::MobileDevice;

use super::rows::{agent_names, field_set};

fn empty_line(words: String) -> AnyElement {
    inline_state(InlineKind::Empty)
        .child(text(words))
        .into_any_element()
}

const PORTS: (i64, i64) = (1024, 65535);
/// How often a phone's expiry is read again.
const AGE_TICK: Duration = Duration::from_secs(30);

fn fire<T: serde::de::DeserializeOwned + 'static>(
    call: kira_query::client::Call<T>,
    what: &'static str,
    cx: &App,
) {
    kira_core::log::fire(call, "settings", what, cx);
}

/// Calls `on_push` for each mobile access push, with whether it was the status. The shared model
/// holds the values and announces nothing; this subscribes after it, so it already holds the push.
pub(crate) fn follow_access<V: 'static>(
    cx: &mut Context<V>,
    on_push: impl Fn(bool, &mut App) + Clone + 'static,
) -> [Subscription; 3] {
    let (status, devices) = (on_push.clone(), on_push.clone());
    [
        hub::subscribe(MOBILE_STATUS, cx, move |_, cx| status(true, cx)),
        hub::subscribe(MOBILE_DEVICES, cx, move |_, cx| devices(false, cx)),
        hub::subscribe(MOBILE_PAIRING, cx, move |_, cx| on_push(false, cx)),
    ]
}

/// Sends a write unless one of `key` is on the wire, and shows its answer ahead of the push.
fn apply(
    pane: &WeakEntity<MobilePane>,
    key: &'static str,
    what: &'static str,
    cx: &mut App,
    send: impl FnOnce(&mut App) -> kira_query::client::Call<MobileStatus>,
) {
    let free = pane.update(cx, |pane, cx| {
        cx.notify();
        pane.busy.insert(key).then_some(pane.pushes)
    });
    let Ok(Some(pushes)) = free else { return };
    let (pane, call) = (pane.clone(), send(cx));
    cx.spawn(async move |cx| {
        let answer = call.wait().await;
        pane.update(cx, |pane, cx| {
            pane.busy.remove(key);
            match answer {
                // A status pushed meanwhile is newer than the answer.
                Ok(status) if pane.pushes == pushes => pane.answered = Some(status),
                Ok(_) => {}
                Err(error) => kira_core::log::warn("settings", what, Some(&error)),
            }
            cx.notify();
        })
        .ok();
    })
    .detach();
}

pub(crate) struct MobilePane {
    access: Option<Entity<MobileAccess>>,
    phones: Option<Entity<MobileTerminals>>,
    port: Entity<InputState>,
    /// What the last write answered, until the status channel pushes.
    answered: Option<MobileStatus>,
    /// Status pushes seen.
    pushes: u64,
    /// The writes on the wire.
    busy: HashSet<&'static str>,
    /// The server port the input last took.
    shown_port: Option<i64>,
    _tick: Interval,
    _subscriptions: Vec<Subscription>,
    /// The chosen agent, which the agent input switch names.
    info: super::Followed<Info>,
}

impl MobilePane {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let access = Shared::<MobileAccess>::try_get(cx);
        let phones = Shared::<MobileTerminals>::try_get(cx);
        let port = cx.new(|cx| InputState::new(window, cx));
        let mut subscriptions = vec![cx.subscribe(&port, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        })];
        let pane = cx.weak_entity();
        subscriptions.extend(follow_access(cx, move |status, cx| {
            pane.update(cx, |pane, cx| {
                if status {
                    pane.pushes += 1;
                    pane.answered = None;
                }
                cx.notify();
            })
            .ok();
        }));
        if let Some(phones) = &phones {
            subscriptions.push(cx.observe(phones, |_, _, cx| cx.notify()));
        }
        let info = super::Followed::new(AGENT_SERVICE_INFO, cx);
        Self {
            info,
            access,
            phones,
            port,
            answered: None,
            pushes: 0,
            busy: HashSet::new(),
            shown_port: None,
            _tick: Interval::new(AGE_TICK, cx, |_, cx| cx.notify()),
            _subscriptions: subscriptions,
        }
    }

    fn status(&self, cx: &App) -> MobileStatus {
        if let Some(status) = &self.answered {
            return status.clone();
        }
        self.access
            .as_ref()
            .map_or_else(kira_core::mobile::default_status, |a| a.read(cx).status(cx))
    }

    fn typed_port(&self, cx: &App) -> Option<i64> {
        self.port.read(cx).value().trim().parse().ok()
    }

    fn port_error(&self, cx: &App) -> Option<String> {
        match self.typed_port(cx) {
            None => Some(t(cx, common::ENTER_WHOLE_NUMBER_ERROR, &[])),
            Some(p) if p < PORTS.0 || p > PORTS.1 => Some(t(
                cx,
                space::SETTINGS_MOBILE_ACCESS_PORT_RANGE_ERROR,
                &[
                    ("min", PORTS.0.to_string().into()),
                    ("max", PORTS.1.to_string().into()),
                ],
            )),
            Some(_) => None,
        }
    }

    fn enabled_row(&self, status: &MobileStatus, cx: &mut Context<Self>) -> AnyElement {
        let label = t(cx, space::SETTINGS_MOBILE_ACCESS_ENABLED_LABEL, &[]);
        let mut body = column(Space::S1)
            .flex_1()
            .min_w_0()
            .child(muted_label(label.clone()))
            .child(field_help(t(
                cx,
                space::SETTINGS_MOBILE_ACCESS_ENABLED_DESCRIPTION,
                &[],
            )));
        if !status.error.is_empty() {
            body = body.child(field_error("mobile-access-error", status.error.clone()));
        }
        let pane = cx.weak_entity();
        row(Space::S3)
            .items_start()
            .child(
                form_switch("mobile-access-enabled", label)
                    .checked(status.enabled)
                    .disabled(self.busy.contains("enabled"))
                    .on_change(move |enabled, _, cx| {
                        apply(&pane, "enabled", "cannot switch mobile access", cx, |cx| {
                            let args = (MobileSetEnabledArgs { enabled },);
                            client::call(MOBILE_ACCESS_SERVICE_SET_ENABLED, args, cx)
                        });
                    }),
            )
            .child(body)
            .into_any_element()
    }

    fn network(&self, status: &MobileStatus, cx: &mut Context<Self>) -> AnyElement {
        let mut set = column(Space::S6);
        let trusted = match &status.trusted {
            Some(net) => {
                let mut params = vec![
                    ("subnet", net.subnet.clone().into()),
                    ("router", net.router_ip.clone().into()),
                    ("mac", net.router_mac.clone().into()),
                    ("interface", net.interface.clone().into()),
                ];
                let date = (status.trusted_at > 0)
                    .then(|| {
                        format::date_time(Clock::locale(cx), status.trusted_at, &Clock::zone(cx))
                    })
                    .flatten();
                let message = if let Some(date) = date {
                    params.push(("date", date.into()));
                    space::SETTINGS_MOBILE_ACCESS_NETWORK_TRUSTED_AT_STATUS
                } else {
                    space::SETTINGS_MOBILE_ACCESS_NETWORK_TRUSTED_STATUS
                };
                t(cx, message, &params)
            }
            None => t(cx, space::SETTINGS_MOBILE_ACCESS_NETWORK_NONE_EMPTY, &[]),
        };
        // A trusted network reads as data of the set, the lack of one as an empty state.
        let trusted = match status.trusted {
            Some(_) => div().child(text(trusted)).into_any_element(),
            None => empty_line(trusted),
        };
        set = set.child(mark("mobile-access-trusted", div().child(trusted)));
        let current = match &status.current {
            Some(net) => t(
                cx,
                space::SETTINGS_MOBILE_ACCESS_NETWORK_CURRENT_STATUS,
                &[
                    ("address", net.address.clone().into()),
                    ("subnet", net.subnet.clone().into()),
                    ("router", net.router_ip.clone().into()),
                    ("mac", net.router_mac.clone().into()),
                ],
            ),
            None => t(
                cx,
                space::SETTINGS_MOBILE_ACCESS_NETWORK_OFF_NETWORK_EMPTY,
                &[],
            ),
        };
        let current = match status.current {
            Some(_) => hint(current).into_any_element(),
            None => empty_line(current),
        };
        set = set.child(mark("mobile-access-current", div().child(current)));
        let can_trust = status.current.as_ref().is_some_and(|now| {
            status.trusted.as_ref().is_none_or(|was| {
                was.subnet != now.subnet
                    || was.router_ip != now.router_ip
                    || was.router_mac != now.router_mac
            })
        });
        let network = status.current.clone();
        let (trusts, forgets) = (cx.weak_entity(), cx.weak_entity());
        let mut buttons = row(Space::S3).child(
            action_button("mobile-access-trust")
                .label(t(
                    cx,
                    space::SETTINGS_MOBILE_ACCESS_NETWORK_TRUST_LABEL,
                    &[],
                ))
                .variant(ButtonVariant::Dialog)
                .size(ButtonSize::KiraLg)
                .disabled(!can_trust || self.busy.contains("network"))
                .on_press(move |window, cx| {
                    let Some(now) = network.clone() else { return };
                    let pane = trusts.clone();
                    ask(
                        Question::danger(
                            t(cx, space::SETTINGS_MOBILE_ACCESS_TRUST_CONFIRM_TITLE, &[]),
                            t(
                                cx,
                                space::SETTINGS_MOBILE_ACCESS_TRUST_CONFIRM_BODY,
                                &[
                                    ("subnet", now.subnet.into()),
                                    ("mac", now.router_mac.into()),
                                ],
                            ),
                            t(
                                cx,
                                space::SETTINGS_MOBILE_ACCESS_NETWORK_TRUST_VERB_LABEL,
                                &[],
                            ),
                        ),
                        window.window_handle().window_id(),
                        cx,
                        move |cx| {
                            apply(&pane, "network", "cannot trust the network", cx, |cx| {
                                client::call(MOBILE_ACCESS_SERVICE_TRUST_CURRENT_NETWORK, [], cx)
                            });
                        },
                    );
                }),
        );
        if status.trusted.is_some() {
            buttons = buttons.child(
                action_button("mobile-access-forget")
                    .label(t(
                        cx,
                        space::SETTINGS_MOBILE_ACCESS_NETWORK_FORGET_LABEL,
                        &[],
                    ))
                    .variant(ButtonVariant::Dialog)
                    .size(ButtonSize::KiraLg)
                    .disabled(self.busy.contains("network"))
                    .on_press(move |window, cx| {
                        let pane = forgets.clone();
                        ask(
                            Question::danger(
                                t(cx, space::SETTINGS_MOBILE_ACCESS_FORGET_CONFIRM_TITLE, &[]),
                                t(cx, space::SETTINGS_MOBILE_ACCESS_FORGET_CONFIRM_BODY, &[]),
                                t(cx, space::SETTINGS_MOBILE_ACCESS_NETWORK_FORGET_LABEL, &[]),
                            ),
                            window.window_handle().window_id(),
                            cx,
                            move |cx| {
                                apply(&pane, "network", "cannot forget the network", cx, |cx| {
                                    client::call(MOBILE_ACCESS_SERVICE_FORGET_NETWORK, [], cx)
                                });
                            },
                        );
                    }),
            );
        }
        set = set.child(buttons);
        if status.enabled && !status.running && !status.stop_detail.is_empty() {
            set = set.child(mark(
                "mobile-access-stopped-reason",
                div().child(text(status.stop_detail.clone())),
            ));
        }
        let legend = t(cx, space::SETTINGS_MOBILE_ACCESS_NETWORK_TITLE, &[]);
        mark(
            "mobile-access-network",
            field_set(field_legend(legend), set),
        )
        .into_any_element()
    }

    fn port_field(&self, status: &MobileStatus, cx: &mut Context<Self>) -> AnyElement {
        let error = self.port_error(cx);
        let unchanged = self.typed_port(cx) == Some(status.port);
        let port = self.typed_port(cx);
        let pane = cx.weak_entity();
        let mut port_field = field(t(cx, common::PORT_LABEL, &[])).child(
            number_stepper("mobile-access-port", &self.port)
                .label(t(cx, common::PORT_LABEL, &[]))
                .into_any_element(),
        );
        if let Some(error) = &error {
            port_field = port_field.error_at("mobile-access-port-error", error.clone());
        }
        column(Space::S2)
            .child(port_field)
            // In a row of its own, so the button keeps its width.
            .child(
                row(Space::S0).child(
                    action_button("mobile-access-apply-port")
                        .label(t(cx, space::SETTINGS_MOBILE_ACCESS_PORT_APPLY_LABEL, &[]))
                        .variant(ButtonVariant::Dialog)
                        .size(ButtonSize::KiraLg)
                        .disabled(error.is_some() || unchanged || self.busy.contains("port"))
                        .on_press(move |_, cx| {
                            let Some(port) = port else { return };
                            apply(&pane, "port", "cannot set the port", cx, |cx| {
                                client::call(
                                    MOBILE_ACCESS_SERVICE_SET_PORT,
                                    (MobileSetPortArgs { port },),
                                    cx,
                                )
                            });
                        }),
                ),
            )
            .into_any_element()
    }

    fn permission(
        device: &MobileDevice,
        testid: String,
        label: String,
        on: bool,
        disabled: bool,
        args: impl Fn(bool) -> (bool, bool) + 'static,
    ) -> AnyElement {
        let id = device.id.clone();
        row(Space::S2)
            .child(
                form_switch(testid, label.clone())
                    .checked(on)
                    .disabled(disabled)
                    .on_change(move |on, _, cx| {
                        let (write, agent_input) = args(on);
                        let call = client::call(
                            MOBILE_ACCESS_SERVICE_SET_DEVICE_PERMISSIONS,
                            (MobileDevicePermissionsArgs {
                                id: id.clone(),
                                write,
                                agent_input,
                            },),
                            cx,
                        );
                        fire(call, "cannot set the phone permissions", cx);
                    }),
            )
            .child(muted_label(label))
            .into_any_element()
    }

    fn device(
        &self,
        device: &MobileDevice,
        agent_input: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let translator = Translator::new(Clock::locale(cx).clone());
        let now = Clock::now(cx).as_millisecond();
        let when = format::relative(&translator, device.last_seen_at, now);
        let seen = if device.last_ip.is_empty() {
            t(
                cx,
                space::SETTINGS_MOBILE_ACCESS_DEVICES_LAST_SEEN_STATUS,
                &[("when", when.into())],
            )
        } else {
            t(
                cx,
                space::SETTINGS_MOBILE_ACCESS_DEVICES_LAST_SEEN_FROM_STATUS,
                &[
                    ("when", when.into()),
                    ("address", device.last_ip.clone().into()),
                ],
            )
        };
        let expires = t(
            cx,
            space::SETTINGS_MOBILE_ACCESS_DEVICES_EXPIRES_STATUS,
            &[(
                "when",
                format::relative(&translator, device.expires_at, now).into(),
            )],
        );
        let name = if device.label.is_empty() {
            device.id.clone()
        } else {
            device.label.clone()
        };
        let mut body = column(Space::S0)
            .flex_1()
            .min_w_0()
            .child(clipped(name.clone()))
            .child(hint(seen))
            .child(mark(
                format!("mobile-device-expires-{}", device.id),
                hint(expires),
            ));
        let count = self
            .phones
            .as_ref()
            .map_or(0, |p| p.read(cx).count_for(&device.id, cx));
        if count > 0 {
            body = body.child(mark(
                format!("mobile-device-terminals-{}", device.id),
                div().child(text(t(
                    cx,
                    space::SETTINGS_MOBILE_ACCESS_DEVICES_TERMINALS_STATUS,
                    &[("count", count.into())],
                ))),
            ));
        }
        let (write, input) = (device.can_write, device.can_agent_input);
        let id = device.id.clone();
        let revoke = action_button(format!("mobile-device-revoke-{}", device.id))
            .label(t(
                cx,
                space::SETTINGS_MOBILE_ACCESS_DEVICES_REVOKE_LABEL,
                &[],
            ))
            .icon("trash")
            .variant(ButtonVariant::Ghost)
            .size(ButtonSize::KiraIcon)
            .on_press(move |window, cx| {
                let id = id.clone();
                ask(
                    Question::danger(
                        t(cx, space::SETTINGS_MOBILE_ACCESS_REVOKE_CONFIRM_TITLE, &[]),
                        t(
                            cx,
                            space::SETTINGS_MOBILE_ACCESS_REVOKE_CONFIRM_BODY,
                            &[("name", name.clone().into())],
                        ),
                        t(cx, space::SETTINGS_MOBILE_ACCESS_DEVICES_REVOKE_LABEL, &[]),
                    ),
                    window.window_handle().window_id(),
                    cx,
                    move |cx| {
                        let call =
                            client::call(MOBILE_ACCESS_SERVICE_REVOKE, (MobileIdArgs { id },), cx);
                        fire(call, "cannot revoke the phone", cx);
                    },
                );
            });
        let row = row(Space::S2)
            .justify_between()
            .child(body)
            .child(Self::permission(
                device,
                format!("mobile-device-write-{}", device.id),
                t(cx, common::CHANGES_LABEL, &[]),
                write,
                false,
                move |on| (on, input),
            ))
            .child(Self::permission(
                device,
                format!("mobile-device-agent-input-{}", device.id),
                t(
                    cx,
                    space::SETTINGS_MOBILE_ACCESS_DEVICES_AGENT_INPUT_LABEL,
                    &[],
                ),
                input,
                !agent_input,
                move |on| (write, on),
            ))
            .child(revoke);
        mark(format!("mobile-device-row-{}", device.id), row).into_any_element()
    }

    fn devices(&self, agent_input: bool, cx: &mut Context<Self>) -> AnyElement {
        let now = Clock::now(cx).as_millisecond();
        let devices: Vec<MobileDevice> = self
            .access
            .as_ref()
            .map(|a| a.read(cx).devices(cx).to_vec())
            .unwrap_or_default()
            .into_iter()
            .filter(|d| d.revoked_at.is_none() && d.expires_at > now)
            .collect();
        let mut list = column(Space::S2).child(field_legend(t(
            cx,
            space::SETTINGS_MOBILE_ACCESS_DEVICES_TITLE,
            &[],
        )));
        if devices.is_empty() {
            list = list.child(mark(
                "mobile-devices-empty",
                hint(t(cx, space::SETTINGS_MOBILE_ACCESS_DEVICES_NONE_EMPTY, &[])),
            ));
        }
        for device in &devices {
            list = list.child(self.device(device, agent_input, cx));
        }
        list.into_any_element()
    }
}

impl Render for MobilePane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let status = self.status(cx);
        if self.shown_port != Some(status.port) {
            self.shown_port = Some(status.port);
            self.port
                .update(cx, |i, cx| i.set_value(status.port.to_string(), window, cx));
        }
        let mut view = column(Space::S5)
            .child(self.enabled_row(&status, cx))
            .child(mark(
                "mobile-access-plaintext-warning",
                alert(AlertVariant::Warn).child(text(t(
                    cx,
                    space::SETTINGS_MOBILE_ACCESS_PLAINTEXT_BODY,
                    &[],
                ))),
            ))
            .child(self.network(&status, cx));
        if status.running {
            view = view.child(mark(
                "mobile-access-step-app",
                field_set(
                    field_legend(t(cx, space::SETTINGS_MOBILE_ACCESS_OPEN_APP_TITLE, &[])),
                    column(Space::S6)
                        .children(super::qr::qr(
                            &status.app_url,
                            t(
                                cx,
                                space::SETTINGS_MOBILE_ACCESS_QR_ARIA,
                                &[("url", status.app_url.clone().into())],
                            ),
                        ))
                        .child(data_text(status.app_url.clone())),
                ),
            ));
        }
        let label = t(cx, space::SETTINGS_MOBILE_ACCESS_AGENT_INPUT_LABEL, &[]);
        let names = agent_names(self.info.data(cx), cx);
        let pane = cx.weak_entity();
        view.child(
            row(Space::S3)
                .items_start()
                .child(
                    form_switch("mobile-access-agent-input", label.clone())
                        .checked(status.agent_input)
                        .disabled(self.busy.contains("input"))
                        .on_change(move |enabled, _, cx| {
                            apply(&pane, "input", "cannot switch agent input", cx, |cx| {
                                client::call(
                                    MOBILE_ACCESS_SERVICE_SET_AGENT_INPUT_ENABLED,
                                    (MobileSetAgentInputArgs { enabled },),
                                    cx,
                                )
                            });
                        }),
                )
                .child(
                    column(Space::S1)
                        .flex_1()
                        .min_w_0()
                        .child(muted_label(label))
                        .child(field_help(t(
                            cx,
                            space::SETTINGS_MOBILE_ACCESS_AGENT_INPUT_DESCRIPTION,
                            &names,
                        ))),
                ),
        )
        .child(self.port_field(&status, cx))
        .child(self.devices(status.agent_input, cx))
    }
}
