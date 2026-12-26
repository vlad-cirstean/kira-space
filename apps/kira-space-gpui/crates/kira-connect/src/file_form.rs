//! The file dialog's frame and its form tabs.

use kira_ui::Height;
use kira_ui::Space;
use kira_ui::Width;
use kira_ui::controls::Tone;
use kira_ui::controls::field_help;
use kira_ui::controls::reset_button;
use kira_ui::controls::toned;
use kira_ui::layout::spacer;
use kira_ui::scale::config_yaml_height;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, IntoElement, ParentElement as _, Styled as _, Window, div, px,
};
use kira_core::settings::SettingsStore;
use kira_core::shortcuts::{ShortcutId, chord};
use kira_core::text::t;
use kira_core::view::dialog_host::{framed, submits};
use kira_core::view::query_state::{QueryState, QueryVariant, query_failed, query_state};
use kira_core::view::swatch::swatch_row;
use kira_i18n::format::{count, system_locale};
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, shared, studio};
use kira_query::client;
use kira_query::key::Prefix;
use kira_studio::connections::{
    EXPLAIN_THRESHOLD_RANGE, PRECONNECT_DELAY_MAX_S, THROTTLE_RANGE, mcp,
};
use kira_ui::controls::{
    BadgeVariant, ButtonSize, ButtonVariant, action_button, badge, error_alert, save_error,
};
use kira_ui::forms::{
    ToggleItem, ToggleSize, ToggleSpec, ToggleVariant, error_text, field, form_checkbox,
    form_input, form_textarea, number_stepper, pair_wrapping, secret_input, toggle_button,
    toggle_group,
};
use kira_ui::mark::mark;
use kira_ui::overlay::DialogSize;
use kira_ui::scale::Extent;
use kira_ui::style::KiraStyle as _;
use kira_wire::Json;
use kira_wire::bridge::CONNECTION_CONFIG_SERVICE_FILE;

use crate::dialogs::guarded;
use crate::engines::{Pick, by_kind, choose_sqlite, database_row, engine_grid, is_aws, is_file};
use crate::file_dialog::{FileDialog, Section};
use crate::file_secrets::SecretKind;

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

pub(crate) fn note(testid: &str, body: String) -> impl IntoElement {
    mark(testid.to_owned(), kira_ui::controls::hint(body))
}

pub(crate) fn failure(testid: &str, body: String) -> impl IntoElement {
    mark(testid.to_owned(), div().children(error_text([body])))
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
        let tabbed = self.detail(cx).is_some_and(|detail| detail.editable);
        let tabs = tabbed.then(|| self.tabs(window, cx));
        let body = self.body_view(cx);
        let view = framed("connection-file-dialog", title, cx);
        let mut view = guarded(view, Self::close, cx)
            .size(DialogSize::Xxl)
            .fixed_height(true)
            .dirty(self.draft.dirty())
            .top(self.top)
            .close_testid("connection-file-close")
            .keep_on_outside_click()
            .body(div().flex().flex_col().gap_by(Space::S3).child(body));
        if let Some(tabs) = tabs {
            view = view.pinned(tabs);
        }
        let (left, right) = self.footer_view(cx);
        for item in left {
            view = view.footer(item);
        }
        view = view.footer(spacer());
        for item in right {
            view = view.footer(item);
        }
        submits(view, |this: &mut Self, _, cx| this.save(cx), cx).or_save_chord()
    }

    fn body_view(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let mut body = div().flex().flex_col().gap_by(Space::S3);
        let Some(detail) = self.detail(cx) else {
            let retry = |_: &mut Window, cx: &mut App| {
                client::invalidate(&Prefix::method(CONNECTION_CONFIG_SERVICE_FILE), cx);
            };
            let state = match self.load_error(cx) {
                Some(error) => query_failed(error, retry),
                None => QueryState::Loading,
            };
            return query_state(QueryVariant::Inline, state, cx)
                .error_testid("connection-file-error")
                .element();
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
        if file_problem.is_some() {
            let words = t(cx, common::CONFIG_FORM_UNREADABLE_STATUS, &[]);
            let mut problem = error_alert("config-file-problem", Some(words));
            if editable && !yaml {
                problem = problem.action(self.show_yaml("config-file-problem-show-yaml", cx));
            }
            body = body.children(problem);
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
            body =
                body.children(error_alert("connection-file-problem", Some(message)).action(show));
        }
        if yaml {
            let height = config_yaml_height(self.detail(cx).map_or("", |d| &d.text));
            body = body.child(mark(
                "connection-file-text",
                div().h(px(height)).child(self.editor.clone()),
            ));
        } else if self.form.loaded {
            body = body.child(match self.section {
                Section::Advanced => self.advanced(cx),
                Section::Preconnect => self.preconnect(cx),
                Section::Mcp => self.mcp(cx),
                Section::Privacy => self.privacy(cx),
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
        // The web's tab bar is its own strip between the header and the body, which it does not
        // scroll with.
        let mut bar = div()
            .flex()
            .items_center()
            .gap_by(Space::S1)
            .pt(Space::S5.px() - Space::S3.px())
            .pb(Space::S3.px());
        for section in Section::ALL {
            let label = match section {
                Section::General => t(cx, studio::PROJECT_CONNECTION_DIALOG_TAB_GENERAL_LABEL, &[]),
                Section::Advanced => t(cx, common::ADVANCED_LABEL, &[]),
                Section::Preconnect => t(
                    cx,
                    studio::PROJECT_CONNECTION_DIALOG_TAB_PRECONNECT_LABEL,
                    &[],
                ),
                Section::Mcp => t(cx, common::MCP_LABEL, &[]),
                Section::Privacy => t(cx, studio::PROJECT_CONNECTION_DIALOG_TAB_PRIVACY_LABEL, &[]),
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
                size: ToggleSize::Kira,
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

    fn footer_view(&self, cx: &mut Context<Self>) -> (Vec<AnyElement>, Vec<AnyElement>) {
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
        let asks = this.clone();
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
                .on_press(move |window, cx| {
                    asks.update(cx, |this, cx| this.ask_delete(window, cx)).ok();
                })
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
        let actions = vec![
            button("connection-file-discard", common::ACTION_DISCARD_LABEL, cx)
                .disabled(!dirty)
                .on_press(press(Self::discard))
                .into_any_element(),
            button("connection-file-save", common::ACTION_SAVE_LABEL, cx)
                .variant(ButtonVariant::DialogPrimary)
                .shortcut(chord(ShortcutId::FormSubmit, cx))
                .disabled(!self.can_save(cx))
                .pending(self.saving())
                .on_press(press(Self::save))
                .into_any_element(),
        ];
        (items, actions)
    }

    fn general(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let kind = self.text_of(&["kind"]).to_owned();
        let mut view = div().flex().flex_col().gap_by(Space::S5);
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
                .gap_by(Space::S4)
                .child(div().flex_1().child(name))
                .child(
                    field(t(cx, common::FIELD_COLOUR_LABEL, &[])).child(
                        div()
                            .flex()
                            .items_center()
                            .tall(Height::Control)
                            .child(self.swatches(cx)),
                    ),
                ),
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
                    .variant(ButtonVariant::Toolbar)
                    .size(ButtonSize::Kira)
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
                    .gap_by(Space::S4)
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
        let shows_secret = SecretKind::ALL.iter().any(|&kind| self.has_secret(kind));
        if shows_secret && !self.storage_available(cx) {
            view = view.child(note(
                "connection-secret-storage-off",
                t(cx, studio::CONNECTIONS_FILE_SECRETS_STORAGE_OFF_HINT, &[]),
            ));
        }
        mark("connection-section-general", view).into_any_element()
    }

    /// Whether the General tab draws this secret's field.
    pub(crate) fn has_secret(&self, kind: SecretKind) -> bool {
        let engine = self.text_of(&["kind"]);
        let uri_mode = self.text_of(&["mode"]) == "uri";
        match kind {
            SecretKind::Uri => uri_mode,
            SecretKind::Password => !uri_mode && !is_aws(engine) && !is_file(engine),
        }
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
        let chosen = self.text_of(&["color"]);
        let disabled = self.form.undecodable;
        let form = cx.entity().downgrade();
        let pick = move |name: &'static str, _: &mut Window, cx: &mut App| {
            if !disabled {
                form.update(cx, |this, cx| {
                    this.set_leaf(&["color"], Some(name.into()), cx);
                })
                .ok();
            }
        };
        swatch_row("connection-colour", chosen, pick, cx)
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
        let mut group = toggle_group("mode", items, selected)
            .variant(ToggleVariant::Outline)
            .size(ToggleSize::KiraLg);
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
                .font_data()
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
            .gap_by(Space::S5)
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap_by(Space::S4)
                    .child(div().flex_1().child(host))
                    .child(div().wide(Width::W24).child(port)),
            )
            .child(database)
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap_by(Space::S4)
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
            !saved || self.connection_id(cx).is_some() || self.typed(kind, cx).is_some();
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
            .font_data()
            .visible(field_state.visible)
            .revealable(fetchable)
            .readonly(self.revealed.get(&kind).is_some())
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
        let mut view = field(label.clone()).child(database_row(
            form_input("connection-database", &self.inputs.database)
                .label(label)
                .font_data()
                .disabled(self.form.undecodable)
                .invalid(self.pointer_error("/database").is_some()),
            action_button("connection-browse")
                .label(t(cx, studio::COMMON_BROWSE_LABEL, &[]))
                .variant(ButtonVariant::Dialog)
                .size(ButtonSize::KiraLg)
                .disabled(self.form.undecodable)
                .on_press(move |window, cx| browse(&(), window, cx)),
        ));
        if let Some(error) = self.pointer_error("/database") {
            view = view.error(error.to_owned());
        }
        view.into_any_element()
    }

    fn browse(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        choose_sqlite(window, cx, |this, chosen, _, cx| match chosen {
            Ok(path) => {
                this.set_leaf(&["database"], Some(path.into()), cx);
                this.form.stale = true;
            }
            Err(error) => {
                this.lifecycle.fail(error);
                cx.notify();
            }
        });
    }

    fn advanced(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let kind = self.text_of(&["kind"]).to_owned();
        let mut view = div().flex().flex_col().gap_by(Space::S5).child(self.check(
            "connection-readonly",
            common::STATE_READ_ONLY_STATUS,
            studio::PROJECT_CONNECTION_DIALOG_READ_ONLY_DESCRIPTION,
            &["read_only"],
            cx,
        ));
        if mcp::explains(&kind) {
            view = view.child(self.check(
                "connection-auto-explain",
                studio::PROJECT_CONNECTION_DIALOG_AUTO_EXPLAIN_LABEL,
                studio::PROJECT_CONNECTION_DIALOG_AUTO_EXPLAIN_DESCRIPTION,
                &["auto_explain"],
                cx,
            ));
        }
        // Only kinds whose plan has a row estimate get a threshold.
        if mcp::estimates_rows(&kind) {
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
            div().wide(Width::W24).child(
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
    pub(crate) fn check(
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
            .child(
                form_checkbox(testid, t(cx, label, &[]))
                    .field_label()
                    .checked(self.flag_of(path))
                    .disabled(self.form.undecodable)
                    .on_change(move |on, _, cx| {
                        this.update(cx, |this, cx| this.set_leaf(path, Some(on.into()), cx))
                            .ok();
                    }),
            )
            .child(field_help(t(cx, description, &[])).pl(Space::S6.px() + Space::S2.px()))
            .into_any_element()
    }

    fn threshold(&self, kind: &str, cx: &mut Context<Self>) -> AnyElement {
        let locale = system_locale();
        let default = SettingsStore::get(cx).advanced.expensive_query_rows;
        let set = self.number_of(&["explain_threshold_rows"]);
        let out_of_range = set.is_some_and(|v| {
            v.fract() != 0.0
                || !(EXPLAIN_THRESHOLD_RANGE.0..=EXPLAIN_THRESHOLD_RANGE.1).contains(&v)
        });
        let error = if out_of_range {
            Some(t(
                cx,
                studio::SETTINGS_RANGE_PLAIN_STATUS,
                &[
                    (
                        "min",
                        count(&locale, EXPLAIN_THRESHOLD_RANGE.0 as i64).into(),
                    ),
                    (
                        "max",
                        count(&locale, EXPLAIN_THRESHOLD_RANGE.1 as i64).into(),
                    ),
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
                .gap_by(Space::S1)
                .child(
                    div().wide(Width::W40).child(
                        number_stepper("connection-explain-threshold", &self.inputs.threshold)
                            .label(label)
                            .disabled(self.form.undecodable)
                            .invalid(error.is_some()),
                    ),
                )
                .child(
                    reset_button(
                        "connection-explain-threshold-reset",
                        t(cx, common::ACTION_RESET_TO_DEFAULT_LABEL, &[]),
                        set.is_none() || self.form.undecodable,
                    )
                    .variant(ButtonVariant::Ghost)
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
                pair_wrapping(
                    &self.inputs.command,
                    form_textarea("connection-preconnect", &self.inputs.command)
                        .label(label)
                        .font_data()
                        .fill()
                        .disabled(self.form.undecodable)
                        .invalid(self.pointer_error("/preconnect").is_some()),
                )
                .flex()
                .flex_col()
                .h(Extent::H32.px()),
            )
            .description(t(
                cx,
                studio::PROJECT_CONNECTION_DIALOG_PRECONNECT_DESCRIPTION,
                &[],
            ));
        if has_command {
            command = command.child(mark(
                "connection-preconnect-warning",
                toned(
                    Tone::Warn,
                    t(
                        cx,
                        studio::PROJECT_CONNECTION_DIALOG_PRECONNECT_WARNING_BODY,
                        &[],
                    ),
                ),
            ));
        }
        if let Some(error) = self.pointer_error("/preconnect") {
            command = command.error(error.to_owned());
        }
        let mut view = div().flex().flex_col().gap_by(Space::S5).child(command);
        if has_command {
            view = view.child(self.check(
                "connection-preconnect-sidecar",
                studio::PROJECT_CONNECTION_DIALOG_SIDECAR_LABEL,
                studio::PROJECT_CONNECTION_DIALOG_SIDECAR_DESCRIPTION,
                &["preconnect", "sidecar"],
                cx,
            ));
            let value = self.number_of(&["preconnect", "delay_sec"]).unwrap_or(0.0);
            let out = value.fract() != 0.0 || !(0.0..=PRECONNECT_DELAY_MAX_S).contains(&value);
            let label = t(
                cx,
                studio::PROJECT_CONNECTION_DIALOG_PRECONNECT_DELAY_LABEL,
                &[],
            );
            let mut delay = field(label.clone()).child(
                div().wide(Width::W24).child(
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
