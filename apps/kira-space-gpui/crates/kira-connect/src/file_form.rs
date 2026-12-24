//! The file dialog's frame and its form tabs.

use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _, Role,
    StatefulInteractiveElement as _, Styled as _, Toggled, Window, div, px,
};
use gpui_component::input::Enter;
use kira_core::settings::SettingsStore;
use kira_core::shortcuts::{ShortcutId, chord};
use kira_core::text::t;
use kira_core::view::confirm::ask_discard;
use kira_core::view::hue::hue;
use kira_i18n::format::{count, system_locale};
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, shared, studio};
use kira_query::client;
use kira_query::key::Prefix;
use kira_ui::controls::{
    AlertVariant, BadgeVariant, ButtonSize, ButtonVariant, action_button, alert, badge, save_error,
};
use kira_ui::forms::{
    ToggleItem, ToggleSize, ToggleSpec, ToggleVariant, field, form_checkbox, form_input,
    form_textarea, number_stepper, secret_input, toggle_button, toggle_group,
};
use kira_ui::mark::{mark, text};
use kira_ui::overlay::{DialogSize, dialog};
use kira_ui::tokens::{colours, lengths};
use kira_wire::Json;
use kira_wire::bridge::{
    CONNECTION_CONFIG_SERVICE_FILE, FILES_SERVICE_CHOOSE_OPEN, FileFilter, FilesChooseOpenArgs,
};

use crate::engines::{Pick, by_kind, engine_grid, is_aws, is_file};
use crate::file_dialog::{FileDialog, Section};
use crate::file_secrets::SecretKind;

const COLOURS: [&str; 12] = [
    "none", "red", "orange", "amber", "lime", "green", "teal", "sky", "blue", "violet", "magenta",
    "grey",
];
const THROTTLE_RANGE: (f64, f64) = (0.01, 1000.0);
const THRESHOLD_RANGE: (f64, f64) = (1_000.0, 1_000_000_000.0);
const DELAY_MAX: f64 = 300.0;

fn colour_label(name: &str) -> Message {
    match name {
        "red" => common::COLOUR_RED_LABEL,
        "orange" => common::COLOUR_ORANGE_LABEL,
        "amber" => common::COLOUR_AMBER_LABEL,
        "lime" => common::COLOUR_LIME_LABEL,
        "green" => common::COLOUR_GREEN_LABEL,
        "teal" => common::COLOUR_TEAL_LABEL,
        "sky" => common::COLOUR_SKY_LABEL,
        "blue" => common::COLOUR_BLUE_LABEL,
        "violet" => common::COLOUR_VIOLET_LABEL,
        "magenta" => common::COLOUR_MAGENTA_LABEL,
        "grey" => common::COLOUR_GREY_LABEL,
        _ => common::FIELD_NO_COLOUR_LABEL,
    }
}

fn min_version(kind: &str) -> Option<Message> {
    Some(match kind {
        "postgres" => shared::CONNECTION_MIN_VERSION_POSTGRES_HINT,
        "mariadb" => shared::CONNECTION_MIN_VERSION_MARIADB_HINT,
        "mysql" => shared::CONNECTION_MIN_VERSION_MYSQL_HINT,
        "sqlite" => shared::CONNECTION_MIN_VERSION_SQLITE_HINT,
        "clickhouse" => shared::CONNECTION_MIN_VERSION_CLICKHOUSE_HINT,
        "mongodb" => shared::CONNECTION_MIN_VERSION_MONGODB_HINT,
        "redis" => shared::CONNECTION_MIN_VERSION_REDIS_HINT,
        "kafka" => shared::CONNECTION_MIN_VERSION_KAFKA_HINT,
        _ => return None,
    })
}

fn note(testid: &str, body: String) -> impl IntoElement {
    mark(
        testid.to_owned(),
        div()
            .text_color(colours::FG_SUBTLE.hsla())
            .child(text(body)),
    )
}

fn failure(testid: &str, body: String) -> impl IntoElement {
    mark(
        testid.to_owned(),
        div().text_color(colours::ERROR.hsla()).child(text(body)),
    )
}

/// A link button inside a line of a problem.
fn link(
    testid: &str,
    label: String,
    press: impl Fn(&mut Window, &mut gpui::App) + 'static,
) -> AnyElement {
    action_button(testid.to_owned())
        .label(label)
        .variant(ButtonVariant::Link)
        .on_press(press)
        .into_any_element()
}

impl FileDialog {
    pub(crate) fn dialog_view(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let title = t(
            cx,
            studio::CONNECTIONS_FILE_TITLE,
            &[("name", self.name(cx).into())],
        );
        let close = cx.entity().downgrade();
        let discard = close.clone();
        let submit = cx.entity().downgrade();
        let body = self.body_view(window, cx);
        let mut view = dialog(
            "connection-file-dialog",
            title,
            t(cx, common::ACTION_CLOSE_LABEL, &[]),
        )
        .size(DialogSize::Xxl)
        .fixed_height(true)
        .dirty(self.draft.dirty())
        .top(self.top)
        .close_testid("connection-file-close")
        .keep_on_outside_click()
        .on_close(move |_, cx| {
            close.update(cx, |this, cx| this.close(cx)).ok();
        })
        .on_discard(move |window, cx| {
            let view = discard.clone();
            ask_discard(window, cx, move |cx| {
                cx.defer(move |cx| {
                    view.update(cx, |this, cx| this.close(cx)).ok();
                });
            });
        })
        .body(
            div()
                .flex()
                .flex_col()
                .gap(px(lengths::S_3))
                .capture_action(move |enter: &Enter, _, cx| {
                    if enter.secondary {
                        cx.stop_propagation();
                        submit.update(cx, |this, cx| this.save(cx)).ok();
                    }
                })
                .child(body),
        );
        for item in self.footer_view(cx) {
            view = view.footer(item);
        }
        view
    }

    fn body_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let mut body = div().flex().flex_col().gap(px(lengths::S_3));
        let Some(detail) = self.detail(cx) else {
            let Some(error) = self.load_error(cx) else {
                return body.into_any_element();
            };
            return body
                .child(mark(
                    "connection-file-error",
                    alert(AlertVariant::Error).child(text(error)).child(link(
                        "connection-file-retry",
                        t(cx, common::ACTION_RETRY_LABEL, &[]),
                        |_, cx| {
                            client::invalidate(&Prefix::method(CONNECTION_CONFIG_SERVICE_FILE), cx);
                        },
                    )),
                ))
                .into_any_element();
        };
        let (editable, last_good, problem) =
            (detail.editable, detail.last_good, detail.problem.clone());
        if last_good {
            body = body.child(note(
                "connection-file-last-good",
                t(cx, studio::CONNECTIONS_FILE_LAST_GOOD_HINT, &[]),
            ));
        }
        let yaml = self.section == Section::Yaml;
        let unclaimed = self.unclaimed().filter(|_| editable && !yaml).cloned();
        // The file's own problem, unless the form already shows the same one.
        let file_problem = problem.filter(|p| {
            unclaimed
                .as_ref()
                .is_none_or(|s| s.line != p.line || s.message != p.message)
        });
        if editable {
            body = body.child(self.tabs(window, cx));
        }
        if file_problem.is_some() {
            let mut row = alert(AlertVariant::Error).child(text(t(
                cx,
                common::CONFIG_FORM_UNREADABLE_STATUS,
                &[],
            )));
            if editable && !yaml {
                row = row.child(self.show_yaml("config-file-problem-show-yaml", cx));
            }
            body = body.child(mark("config-file-problem", row));
        }
        if !editable {
            return body
                .child(note(
                    "connection-file-read-only",
                    t(cx, common::CONTENT_READ_ONLY_HINT, &[]),
                ))
                .into_any_element();
        }
        if let Some(problem) = unclaimed {
            let message = t(
                cx,
                common::CONFIG_FORM_PROBLEM_STATUS,
                &[
                    ("line", problem.line.into()),
                    ("message", problem.message.into()),
                ],
            );
            let show = self.show_yaml("connection-file-problem-show-yaml", cx);
            body = body.child(mark(
                "connection-file-problem",
                alert(AlertVariant::Error).child(text(message)).child(show),
            ));
        }
        if yaml {
            body = body.child(mark(
                "connection-file-text",
                div().h(px(288.0)).child(self.editor.clone()),
            ));
        } else if self.loaded {
            body = body.child(match self.section {
                Section::Advanced => self.advanced(cx),
                Section::Preconnect => self.preconnect(cx),
                _ => self.general(cx),
            });
        }
        body.children(self.save_failure(cx)).into_any_element()
    }

    fn show_yaml(&self, testid: &str, cx: &Context<Self>) -> AnyElement {
        let this = cx.entity().downgrade();
        link(
            testid,
            t(cx, common::CONFIG_FORM_SHOW_YAML_LABEL, &[]),
            move |_, cx| {
                this.update(cx, |this, cx| this.show(Section::Yaml, cx))
                    .ok();
            },
        )
    }

    fn tabs(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let mut bar = div().flex().items_center().gap(px(lengths::S_1));
        for section in Section::ALL {
            let label = match section {
                Section::General => t(cx, studio::PROJECT_CONNECTION_DIALOG_TAB_GENERAL_LABEL, &[]),
                Section::Advanced => t(cx, common::ADVANCED_LABEL, &[]),
                Section::Preconnect => t(
                    cx,
                    studio::PROJECT_CONNECTION_DIALOG_TAB_PRECONNECT_LABEL,
                    &[],
                ),
                Section::Yaml => t(cx, common::YAML_LABEL, &[]),
            };
            let this = cx.entity().downgrade();
            let testid = format!("connection-tab-{}", section.id());
            let failing = section
                .pointers()
                .iter()
                .any(|p| self.pointer_error(p).is_some());
            let spec = ToggleSpec {
                testid: testid.clone().into(),
                label: label.into(),
                glyph: None,
                pressed: self.section == section,
                variant: ToggleVariant::Default,
                size: ToggleSize::Default,
                on_press: Some(Rc::new(move |_, cx| {
                    this.update(cx, |this, cx| this.show(section, cx)).ok();
                })),
            };
            bar = bar.child(toggle_button(spec, window, cx));
            if failing {
                bar = bar.child(
                    badge(format!("{testid}-errors"))
                        .variant(BadgeVariant::Error)
                        .label("1"),
                );
            }
        }
        bar.into_any_element()
    }

    fn save_failure(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let message = self
            .draft
            .save_error()
            .or_else(|| self.lifecycle.error())
            .or_else(|| self.flush.error())?
            .to_owned();
        let mut view = save_error("connection-file", message);
        if self.draft.conflict() {
            let refresh = cx.entity().downgrade();
            let overwrite = refresh.clone();
            view = view.conflict(
                t(cx, common::ACTION_REFRESH_LABEL, &[]),
                move |_, cx| {
                    refresh.update(cx, |this, cx| this.refetch(false, cx)).ok();
                },
                t(cx, common::ACTION_OVERWRITE_LABEL, &[]),
                move |_, cx| {
                    overwrite.update(cx, |this, cx| this.refetch(true, cx)).ok();
                },
            );
        }
        Some(view.into_any_element())
    }

    fn footer_view(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let detail = self.detail(cx);
        let loaded = detail.is_some();
        let saved = self.connection_id(cx).is_some();
        let dirty = self.draft.dirty();
        let button = |testid: &str, label: Message, cx: &mut Context<Self>| {
            action_button(testid.to_owned())
                .label(t(cx, label, &[]))
                .variant(ButtonVariant::Dialog)
                .size(ButtonSize::KiraLg)
        };
        let this = cx.entity().downgrade();
        let press = |run: fn(&mut Self, &mut Context<Self>)| {
            let this = this.clone();
            move |_: &mut Window, cx: &mut gpui::App| {
                this.update(cx, run).ok();
            }
        };
        let mut items = vec![
            button("connection-duplicate", common::ACTION_DUPLICATE_LABEL, cx)
                .icon("files")
                .disabled(!saved || dirty)
                .on_press(press(Self::duplicate))
                .into_any_element(),
            button("connection-delete", common::ACTION_DELETE_LABEL, cx)
                .icon("trash")
                .disabled(!loaded)
                .on_press(press(Self::ask_delete))
                .into_any_element(),
        ];
        if saved && dirty {
            items.push(
                note(
                    "connection-save-first",
                    t(cx, studio::PROJECT_CONNECTION_DIALOG_SAVE_FIRST_HINT, &[]),
                )
                .into_any_element(),
            );
        }
        items.push(
            button(
                "connection-test",
                studio::PROJECT_CONNECTION_DIALOG_TEST_LABEL,
                cx,
            )
            .icon("plug")
            .disabled(!saved || dirty)
            .pending(self.test.pending())
            .on_press(press(Self::run_test))
            .into_any_element(),
        );
        if let Some((ok, message)) = &self.tested {
            items.push(
                badge("connection-test-result")
                    .variant(if *ok {
                        BadgeVariant::Ok
                    } else {
                        BadgeVariant::Error
                    })
                    .truncate(true)
                    .label(message.clone())
                    .into_any_element(),
            );
        }
        items.push(div().flex_1().into_any_element());
        items.push(
            button("connection-file-discard", common::ACTION_DISCARD_LABEL, cx)
                .disabled(!dirty)
                .on_press(press(Self::discard))
                .into_any_element(),
        );
        items.push(
            button("connection-file-save", common::ACTION_SAVE_LABEL, cx)
                .variant(ButtonVariant::DialogPrimary)
                .shortcut(chord(ShortcutId::FormSubmit, cx))
                .disabled(!self.can_save(cx))
                .pending(self.saving())
                .on_press(press(Self::save))
                .into_any_element(),
        );
        items
    }

    fn general(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let kind = self.text_of(&["kind"]).to_owned();
        let mut view = div().flex().flex_col().gap(px(lengths::S_3));
        if self.picking {
            let this = cx.entity().downgrade();
            let pick: Pick = Rc::new(move |next, _, cx| {
                this.update(cx, |this, cx| this.pick_kind(next, cx)).ok();
            });
            view = view.child(engine_grid(&self.search, &kind, &pick, cx));
            return mark("connection-section-general", view).into_any_element();
        }
        let disabled = self.form.undecodable;
        let name_label = t(cx, common::FIELD_NAME_LABEL, &[]);
        let mut name = field(name_label.clone()).child(
            form_input("connection-name", &self.inputs.name)
                .label(name_label)
                .disabled(disabled)
                .invalid(self.pointer_error("/name").is_some()),
        );
        if let Some(error) = self.pointer_error("/name") {
            name = name.child(failure("connection-name-error", error.to_owned()));
        }
        view = view.child(
            div()
                .flex()
                .items_start()
                .gap(px(lengths::S_2))
                .child(div().flex_1().child(name))
                .child(field(t(cx, common::FIELD_COLOUR_LABEL, &[])).child(self.swatches(cx))),
        );
        let pick = cx.listener(|this, _: &(), _, cx| {
            this.picking = true;
            cx.notify();
        });
        view = view.child(
            div().flex().child(
                action_button("connection-change-engine")
                    .label(t(
                        cx,
                        studio::PROJECT_CONNECTION_DIALOG_CHANGE_ENGINE_TITLE,
                        &[],
                    ))
                    .icon("arrow-swap")
                    .variant(ButtonVariant::Dialog)
                    .size(ButtonSize::KiraLg)
                    .disabled(disabled)
                    .on_press(move |window, cx| pick(&(), window, cx)),
            ),
        );
        if let Some(error) = self.pointer_error("/kind") {
            view = view.child(failure("connection-kind-error", error.to_owned()));
        }
        if let Some(hint) = min_version(&kind) {
            view = view.child(note("connection-min-version", t(cx, hint, &[])));
        }
        let uri_mode = self.text_of(&["mode"]) == "uri";
        view = view.child(self.mode_toggle(uri_mode, disabled, cx));
        if uri_mode {
            let label = t(cx, studio::PROJECT_CONNECTION_DIALOG_MODE_URI_LABEL, &[]);
            let secret = self.secret_field(SecretKind::Uri, label, cx);
            view = view.child(secret);
        } else if is_file(&kind) {
            view = view.child(self.database_file(cx));
        } else if is_aws(&kind) {
            view = view.child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(lengths::S_2))
                    .child(div().flex_1().child(self.text_field(
                        "connection-database",
                        studio::PROJECT_CONNECTION_DIALOG_REGION_LABEL,
                        &self.inputs.database,
                        "/database",
                        cx,
                    )))
                    .child(div().flex_1().child(self.text_field(
                        "connection-username",
                        studio::PROJECT_CONNECTION_DIALOG_AWS_PROFILE_LABEL,
                        &self.inputs.username,
                        "/username",
                        cx,
                    ))),
            );
        } else {
            view = view.child(self.network_fields(cx));
        }
        let shows_secret = uri_mode || (!is_aws(&kind) && !is_file(&kind));
        if shows_secret && !self.storage_available(cx) {
            view = view.child(note(
                "connection-secret-storage-off",
                t(cx, studio::CONNECTIONS_FILE_SECRETS_STORAGE_OFF_HINT, &[]),
            ));
        }
        mark("connection-section-general", view).into_any_element()
    }

    fn pick_kind(&mut self, next: &str, cx: &mut Context<Self>) {
        self.picking = false;
        self.set_leaf(&["kind"], Some(next.into()), cx);
        let port = by_kind(next).and_then(|e| e.port);
        if let Some(port) = port
            && self.number_of(&["port"]).unwrap_or(0.0) == 0.0
        {
            self.set_leaf(&["port"], Some(Json::from(port)), cx);
            self.form.stale = true;
        }
        cx.notify();
    }

    fn swatches(&self, cx: &mut Context<Self>) -> AnyElement {
        let chosen = Some(self.text_of(&["color"]))
            .filter(|c| !c.is_empty())
            .unwrap_or("none")
            .to_owned();
        let disabled = self.form.undecodable;
        let dots = COLOURS.map(|name| {
            let checked = chosen == name;
            let label = t(cx, colour_label(name), &[]);
            mark(
                format!("color-{name}"),
                div()
                    .id(name)
                    .role(Role::RadioButton)
                    .aria_toggled(if checked {
                        Toggled::True
                    } else {
                        Toggled::False
                    })
                    .aria_label(label)
                    .tab_index(0)
                    .size(px(18.0))
                    .rounded_full()
                    .border_2()
                    .border_color(if checked {
                        colours::FG.hsla()
                    } else {
                        colours::BORDER.hsla()
                    })
                    .when_some(hue(name), |el, colour| el.bg(colour.hsla()))
                    .when(!disabled, |el| {
                        el.on_click(cx.listener(move |this, _, _, cx| {
                            this.set_leaf(&["color"], Some(name.into()), cx);
                        }))
                    }),
            )
        });
        div()
            .flex()
            .items_center()
            .gap(px(lengths::S_1))
            .children(dots)
            .into_any_element()
    }

    fn mode_toggle(&self, uri: bool, disabled: bool, cx: &mut Context<Self>) -> AnyElement {
        let item = |value: &'static str, label: String| ToggleItem {
            value: value.into(),
            label: label.into(),
            icon: None,
        };
        let items = vec![
            item("fields", t(cx, studio::COMMON_FIELDS_LABEL, &[])),
            item(
                "uri",
                t(cx, studio::PROJECT_CONNECTION_DIALOG_MODE_URI_LABEL, &[]),
            ),
        ];
        let this = cx.entity().downgrade();
        let selected = vec![if uri { "uri" } else { "fields" }.into()];
        let mut group = toggle_group("mode", items, selected);
        if !disabled {
            group = group.on_change(move |values, _, cx| {
                if let Some(value) = values.first() {
                    let value = value.to_string();
                    this.update(cx, |this, cx| {
                        this.set_leaf(&["mode"], Some(value.into()), cx);
                    })
                    .ok();
                }
            });
        }
        field(t(cx, common::MODE_LABEL, &[]))
            .child(div().flex().child(group))
            .into_any_element()
    }

    /// A labelled input of one leaf, with the server's problem under it.
    fn text_field(
        &self,
        testid: &str,
        label: Message,
        input: &gpui::Entity<gpui_component::input::InputState>,
        pointer: &str,
        cx: &Context<Self>,
    ) -> AnyElement {
        let label = t(cx, label, &[]);
        let error = self.pointer_error(pointer);
        let mut view = field(label.clone()).child(
            form_input(testid.to_owned(), input)
                .label(label)
                .disabled(self.form.undecodable)
                .invalid(error.is_some()),
        );
        if let Some(error) = error {
            view = view.error(error.to_owned());
        }
        view.into_any_element()
    }

    fn network_fields(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let host = self.text_field(
            "connection-host",
            studio::PROJECT_CONNECTION_DIALOG_HOST_LABEL,
            &self.inputs.host,
            "/host",
            cx,
        );
        let port_label = t(cx, common::PORT_LABEL, &[]);
        let mut port = field(port_label.clone()).child(
            number_stepper("connection-port", &self.inputs.port)
                .label(port_label)
                .disabled(self.form.undecodable)
                .invalid(self.pointer_error("/port").is_some()),
        );
        if let Some(error) = self.pointer_error("/port") {
            port = port.error(error.to_owned());
        }
        let database = self.text_field(
            "connection-database",
            studio::PROJECT_CONNECTION_DIALOG_DATABASE_LABEL,
            &self.inputs.database,
            "/database",
            cx,
        );
        let username = self.text_field(
            "connection-username",
            common::USER_LABEL,
            &self.inputs.username,
            "/username",
            cx,
        );
        let label = t(cx, studio::PROJECT_CONNECTION_DIALOG_PASSWORD_LABEL, &[]);
        let password = self.secret_field(SecretKind::Password, label, cx);
        div()
            .flex()
            .flex_col()
            .gap(px(lengths::S_3))
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(lengths::S_2))
                    .child(div().flex_1().child(host))
                    .child(div().w(px(120.0)).child(port)),
            )
            .child(database)
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(lengths::S_2))
                    .child(div().flex_1().child(username))
                    .child(div().flex_1().child(password)),
            )
            .into_any_element()
    }

    fn secret_field(&self, kind: SecretKind, label: String, cx: &mut Context<Self>) -> AnyElement {
        let field_state = self.secret_ref(kind);
        let testid = match kind {
            SecretKind::Password => "connection-password",
            SecretKind::Uri => "connection-uri",
        };
        let saved = self.saved_secret(kind);
        let fetchable =
            !saved || self.connection_id(cx).is_some() || field_state.typed(cx).is_some();
        let reveal_label = t(
            cx,
            if fetchable {
                common::SECRET_SHOW_LABEL
            } else {
                common::SECRET_NOT_REVEALABLE_TOOLTIP
            },
            &[],
        );
        let toggle = cx.listener(move |this, _: &(), window, cx| {
            this.toggle_secret(kind, window, cx);
        });
        let input = secret_input(testid, &field_state.input, reveal_label)
            .label(label.clone())
            .visible(field_state.visible)
            .revealable(fetchable)
            .readonly(field_state.revealed)
            .disabled(self.form.undecodable || !self.storage_available(cx))
            .on_toggle(move |window, cx| toggle(&(), window, cx));
        let mut view = field(label).child(input);
        if let Some(error) = &field_state.error {
            view = view.child(failure("connection-secret-reveal-error", error.clone()));
        }
        let pointer = match kind {
            SecretKind::Password => "/password",
            SecretKind::Uri => "/uri",
        };
        if let Some(error) = self.pointer_error(pointer) {
            view = view.error(error.to_owned());
        }
        view.into_any_element()
    }

    fn database_file(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let label = t(
            cx,
            studio::PROJECT_CONNECTION_DIALOG_DATABASE_FILE_LABEL,
            &[],
        );
        let browse = cx.listener(|this, _: &(), window, cx| this.browse(window, cx));
        let mut view = field(label.clone()).child(
            div()
                .flex()
                .items_center()
                .gap(px(lengths::S_1))
                .child(
                    div().flex_1().min_w_0().child(
                        form_input("connection-database", &self.inputs.database)
                            .label(label)
                            .disabled(self.form.undecodable)
                            .invalid(self.pointer_error("/database").is_some()),
                    ),
                )
                .child(
                    action_button("connection-browse")
                        .label(t(cx, studio::COMMON_BROWSE_LABEL, &[]))
                        .variant(ButtonVariant::Dialog)
                        .size(ButtonSize::KiraLg)
                        .disabled(self.form.undecodable)
                        .on_press(move |window, cx| browse(&(), window, cx)),
                ),
        );
        if let Some(error) = self.pointer_error("/database") {
            view = view.error(error.to_owned());
        }
        view.into_any_element()
    }

    fn browse(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let filter = |name: String, extensions: &[&str]| FileFilter {
            name,
            extensions: extensions.iter().map(|&e| e.to_owned()).collect(),
        };
        let args = FilesChooseOpenArgs {
            filters: vec![
                filter(
                    t(
                        cx,
                        studio::PROJECT_CONNECTION_DIALOG_SQLITE_FILTER_LABEL,
                        &[],
                    ),
                    &["sqlite", "sqlite3", "db", "db3"],
                ),
                filter(t(cx, studio::COMMON_ALL_FILES_LABEL, &[]), &["*"]),
            ],
            title: t(
                cx,
                studio::PROJECT_CONNECTION_DIALOG_DATABASE_PICKER_TITLE,
                &[],
            ),
        };
        let call = client::call(FILES_SERVICE_CHOOSE_OPEN, (args,), cx);
        cx.spawn_in(window, async move |this, cx| {
            let result = call.wait().await;
            this.update(cx, |this, cx| match result {
                Ok(chosen) => {
                    if let Some(file) = chosen.file.filter(|_| !chosen.canceled) {
                        this.set_leaf(&["database"], Some(file.path.into()), cx);
                        this.form.stale = true;
                    }
                }
                Err(error) => {
                    this.lifecycle.fail(error);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    fn advanced(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let kind = self.text_of(&["kind"]).to_owned();
        let mut view = div()
            .flex()
            .flex_col()
            .gap(px(lengths::S_3))
            .child(self.check(
                "connection-readonly",
                common::STATE_READ_ONLY_STATUS,
                studio::PROJECT_CONNECTION_DIALOG_READ_ONLY_DESCRIPTION,
                &["read_only"],
                cx,
            ));
        if matches!(
            kind.as_str(),
            "postgres" | "mysql" | "mariadb" | "clickhouse" | "sqlite"
        ) {
            view = view.child(self.check(
                "connection-auto-explain",
                studio::PROJECT_CONNECTION_DIALOG_AUTO_EXPLAIN_LABEL,
                studio::PROJECT_CONNECTION_DIALOG_AUTO_EXPLAIN_DESCRIPTION,
                &["auto_explain"],
                cx,
            ));
        }
        // Only kinds whose plan has a row estimate get a threshold.
        if matches!(
            kind.as_str(),
            "postgres" | "mysql" | "mariadb" | "clickhouse"
        ) {
            view = view.child(self.threshold(&kind, cx));
        }
        let label = t(cx, studio::PROJECT_CONNECTION_DIALOG_THROTTLE_LABEL, &[]);
        let value = self.number_of(&["throttle_per_sec"]).unwrap_or(0.0);
        let error = if value != 0.0 && !(THROTTLE_RANGE.0..=THROTTLE_RANGE.1).contains(&value) {
            Some(t(
                cx,
                studio::PROJECT_CONNECTION_DIALOG_THROTTLE_RANGE_STATUS,
                &[
                    ("min", THROTTLE_RANGE.0.to_string().into()),
                    ("max", THROTTLE_RANGE.1.to_string().into()),
                ],
            ))
        } else {
            self.pointer_error("/throttle_per_sec").map(str::to_owned)
        };
        let throttle = field(label.clone()).child(
            div().w(px(120.0)).child(
                number_stepper("connection-throttle", &self.inputs.throttle)
                    .label(label)
                    .disabled(self.form.undecodable)
                    .invalid(error.is_some()),
            ),
        );
        let throttle = match error {
            Some(error) => throttle.child(failure("connection-throttle-error", error)),
            None => throttle.child(note(
                "connection-throttle-description",
                t(
                    cx,
                    studio::PROJECT_CONNECTION_DIALOG_THROTTLE_DESCRIPTION,
                    &[],
                ),
            )),
        };
        mark("connection-section-advanced", view.child(throttle)).into_any_element()
    }

    /// A checkbox of one boolean leaf, with what it does.
    fn check(
        &self,
        testid: &'static str,
        label: Message,
        description: Message,
        path: &'static [&'static str],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let this = cx.entity().downgrade();
        div()
            .flex()
            .flex_col()
            .gap(px(lengths::S_1))
            .child(
                form_checkbox(testid, t(cx, label, &[]))
                    .checked(self.flag_of(path))
                    .disabled(self.form.undecodable)
                    .on_change(move |on, _, cx| {
                        this.update(cx, |this, cx| this.set_leaf(path, Some(on.into()), cx))
                            .ok();
                    }),
            )
            .child(
                div()
                    .text_color(colours::FG_SUBTLE.hsla())
                    .child(text(t(cx, description, &[]))),
            )
            .into_any_element()
    }

    fn threshold(&self, kind: &str, cx: &mut Context<Self>) -> AnyElement {
        let locale = system_locale();
        let default = SettingsStore::get(cx).advanced.expensive_query_rows;
        let set = self.number_of(&["explain_threshold_rows"]);
        let out_of_range = set.is_some_and(|v| {
            v.fract() != 0.0 || !(THRESHOLD_RANGE.0..=THRESHOLD_RANGE.1).contains(&v)
        });
        let error = if out_of_range {
            Some(t(
                cx,
                studio::SETTINGS_RANGE_PLAIN_STATUS,
                &[
                    ("min", count(&locale, 1_000).into()),
                    ("max", count(&locale, 1_000_000_000).into()),
                ],
            ))
        } else {
            self.pointer_error("/explain_threshold_rows")
                .map(str::to_owned)
        };
        let label = t(cx, studio::SETTINGS_ADVANCED_EXPENSIVE_ROWS_LABEL, &[]);
        let reset = cx.listener(|this, _: &(), _, cx| {
            this.set_leaf(&["explain_threshold_rows"], None, cx);
            this.form.stale = true;
        });
        let mut view = field(label.clone()).child(
            div()
                .flex()
                .items_center()
                .gap(px(lengths::S_1))
                .child(
                    div().w(px(200.0)).child(
                        number_stepper("connection-explain-threshold", &self.inputs.threshold)
                            .label(label)
                            .disabled(self.form.undecodable)
                            .invalid(error.is_some()),
                    ),
                )
                .child(
                    action_button("connection-explain-threshold-reset")
                        .name(t(cx, common::ACTION_RESET_TO_DEFAULT_LABEL, &[]))
                        .icon("discard")
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::KiraIcon)
                        .disabled(set.is_none() || self.form.undecodable)
                        .on_press(move |window, cx| reset(&(), window, cx)),
                ),
        );
        view = match error {
            Some(error) => view.child(failure("connection-explain-threshold-error", error)),
            None => {
                let engine = if kind == "clickhouse" {
                    studio::PROJECT_CONNECTION_DIALOG_EXPLAIN_THRESHOLD_CLICKHOUSE_BODY
                } else {
                    studio::PROJECT_CONNECTION_DIALOG_EXPLAIN_THRESHOLD_SCAN_BODY
                };
                view.child(note(
                    "connection-explain-threshold-description",
                    t(
                        cx,
                        studio::PROJECT_CONNECTION_DIALOG_EXPLAIN_THRESHOLD_DESCRIPTION,
                        &[("default", count(&locale, default).into())],
                    ),
                ))
                .child(note(
                    "connection-explain-threshold-engine",
                    t(cx, engine, &[]),
                ))
            }
        };
        view.into_any_element()
    }

    fn preconnect(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let label = t(cx, studio::PROJECT_CONNECTION_DIALOG_PRECONNECT_LABEL, &[]);
        let has_command = !self.text_of(&["preconnect", "command"]).is_empty();
        let mut command = field(label.clone())
            .child(
                form_textarea("connection-preconnect", &self.inputs.command)
                    .label(label)
                    .disabled(self.form.undecodable)
                    .invalid(self.pointer_error("/preconnect").is_some()),
            )
            .description(t(
                cx,
                studio::PROJECT_CONNECTION_DIALOG_PRECONNECT_DESCRIPTION,
                &[],
            ));
        if has_command {
            command = command.child(mark(
                "connection-preconnect-warning",
                div().text_color(colours::WARN.hsla()).child(text(t(
                    cx,
                    studio::PROJECT_CONNECTION_DIALOG_PRECONNECT_WARNING_BODY,
                    &[],
                ))),
            ));
        }
        if let Some(error) = self.pointer_error("/preconnect") {
            command = command.error(error.to_owned());
        }
        let mut view = div().flex().flex_col().gap(px(lengths::S_3)).child(command);
        if has_command {
            view = view.child(self.check(
                "connection-preconnect-sidecar",
                studio::PROJECT_CONNECTION_DIALOG_SIDECAR_LABEL,
                studio::PROJECT_CONNECTION_DIALOG_SIDECAR_DESCRIPTION,
                &["preconnect", "sidecar"],
                cx,
            ));
            let value = self.number_of(&["preconnect", "delay_sec"]).unwrap_or(0.0);
            let out = value.fract() != 0.0 || !(0.0..=DELAY_MAX).contains(&value);
            let label = t(
                cx,
                studio::PROJECT_CONNECTION_DIALOG_PRECONNECT_DELAY_LABEL,
                &[],
            );
            let mut delay = field(label.clone()).child(
                div().w(px(120.0)).child(
                    number_stepper("connection-preconnect-delay", &self.inputs.delay)
                        .label(label)
                        .disabled(self.form.undecodable)
                        .invalid(out),
                ),
            );
            delay = if out {
                delay.child(failure(
                    "connection-preconnect-delay-error",
                    t(
                        cx,
                        studio::PROJECT_CONNECTION_DIALOG_PRECONNECT_DELAY_RANGE_STATUS,
                        &[("min", "0".into()), ("max", "300".into())],
                    ),
                ))
            } else {
                delay.description(t(
                    cx,
                    studio::PROJECT_CONNECTION_DIALOG_PRECONNECT_DELAY_DESCRIPTION,
                    &[],
                ))
            };
            view = view.child(delay);
        }
        mark("connection-section-preconnect", view).into_any_element()
    }
}
