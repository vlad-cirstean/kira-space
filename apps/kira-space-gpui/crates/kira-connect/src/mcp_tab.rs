//! The MCP tab: what an AI client may do on this connection. A missing key takes its default.

use gpui::{
    AnyElement, Context, Div, IntoElement, ParentElement as _, SharedString, Styled as _, div,
};
use kira_core::settings::SettingsStore;
use kira_core::text::t;
use kira_i18n::format::{count, system_locale};
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::connections::THROTTLED_TIMEOUT_S;
use kira_studio::connections::mcp::{
    Enforcement, RowCheck, TIMEOUT_DEFAULT, TIMEOUT_MAX, access_summary, browsable, enforcement,
    explains, has_write_console, row_check, timeout_enforcement,
};
use kira_ui::KiraStyle as _;
use kira_ui::Space;
use kira_ui::TextSize;
use kira_ui::Width;
use kira_ui::controls::{InlineKind, hint, hint_of, inline_state, muted_label_noted};
use kira_ui::forms::{
    ToggleItem, ToggleSize, ToggleVariant, field, field_legend, form_checkbox, form_textarea,
    number_stepper, pair_wrapping, toggle_group,
};
use kira_wire::Json;

use crate::file_dialog::FileDialog;
use crate::file_form::{failure, note};
use crate::paint::{colours, mark, text};

const MODE: [&str; 3] = ["deny", "allow", "prompt"];

fn mode_label(mode: &str) -> Message {
    match mode {
        "allow" => studio::PROJECT_CONNECTION_DIALOG_MCP_ALLOW_LABEL,
        "prompt" => studio::PROJECT_CONNECTION_DIALOG_MCP_PROMPT_LABEL,
        _ => common::ACTION_DENY_LABEL,
    }
}

/// One joined control: a toggle per value, `<testid>-<value>`, the chosen one filled.
fn choice(
    testid: &str,
    items: Vec<(&'static str, String)>,
    current: &str,
    disabled: bool,
    pick: fn(&mut FileDialog, &'static [&'static str], &str, &mut Context<FileDialog>),
    path: &'static [&'static str],
    cx: &mut Context<FileDialog>,
) -> Div {
    let held = items
        .iter()
        .filter(|_| disabled)
        .map(|(value, _)| SharedString::new_static(value))
        .collect::<Vec<_>>();
    let items = items
        .into_iter()
        .map(|(value, label)| ToggleItem {
            value: SharedString::new_static(value),
            label: label.into(),
            icon: None,
        })
        .collect();
    let this = cx.entity().downgrade();
    // The group takes its own id: the row around it already has `testid`.
    let group = toggle_group(
        format!("{testid}-group"),
        items,
        vec![current.to_owned().into()],
    )
    .item_prefix(testid.to_owned())
    .variant(ToggleVariant::Outline)
    .size(ToggleSize::KiraLg)
    .disabled_values(held)
    .on_change(move |values, _, cx| {
        // The chosen toggle pressed again leaves it chosen.
        if let Some(value) = values.first() {
            this.update(cx, |this, cx| pick(this, path, value, cx)).ok();
        }
    });
    div().flex().child(group)
}

impl FileDialog {
    fn mcp_on(&self) -> bool {
        self.flag_of(&["mcp", "enabled"]) && !self.form.undecodable
    }

    /// `mcp.<key>` as text, or the default the file leaves out.
    fn mode_of(&self, path: &[&str], fallback: &'static str) -> String {
        let value = self.text_of(path);
        if value.is_empty() {
            fallback.to_owned()
        } else {
            value.to_owned()
        }
    }

    pub(crate) fn auto_explain(&self) -> bool {
        self.optional_flag(&["mcp", "auto_explain"]).unwrap_or(true)
    }

    pub(crate) fn timeout_value(&self) -> f64 {
        self.number_of(&["mcp", "statement_timeout_sec"])
            .unwrap_or(TIMEOUT_DEFAULT)
    }

    fn set_mode(&mut self, path: &'static [&'static str], value: &str, cx: &mut Context<Self>) {
        self.set_leaf(path, Some(value.into()), cx);
    }

    /// `inherit` leaves the key out.
    fn set_inheritable(
        &mut self,
        path: &'static [&'static str],
        value: &str,
        cx: &mut Context<Self>,
    ) {
        self.set_leaf(path, (value != "inherit").then(|| value.into()), cx);
    }

    fn set_review(&mut self, path: &'static [&'static str], value: &str, cx: &mut Context<Self>) {
        let Some(&mode) = path.last() else {
            return;
        };
        let mut next = self
            .leaf_of(&["mcp", "review"])
            .and_then(Json::as_object)
            .cloned()
            .unwrap_or_default();
        if value == "inherit" {
            next.remove(mode);
        } else {
            next.insert(mode.to_owned(), value.into());
        }
        let next = (!next.is_empty()).then_some(Json::Object(next));
        self.set_leaf(&["mcp", "review"], next, cx);
    }

    pub(crate) fn mcp(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let kind = self.text_of(&["kind"]).to_owned();
        let enabled = self.mcp_on();
        let mut view = div().flex().flex_col().gap_by(Space::S5);
        view = view.child(self.check(
            "connection-mcp-enabled",
            studio::PROJECT_CONNECTION_DIALOG_MCP_EXPOSE_LABEL,
            studio::PROJECT_CONNECTION_DIALOG_MCP_EXPOSE_DESCRIPTION,
            &["mcp", "enabled"],
            cx,
        ));
        view = view.child(self.mcp_description(enabled, cx));
        view = view.child(self.mcp_auto_explain(&kind, enabled, cx));
        if enabled {
            view = view.children(self.mcp_rows(&kind, cx));
        }
        view = view.child(self.mcp_masked(&kind, enabled, cx));
        view = view.child(self.mcp_classes(&kind, enabled, cx));
        view = view.child(self.mcp_timeout(&kind, enabled, cx));
        view = view.child(self.mcp_tables(&kind, enabled, cx));
        view = view.child(self.mcp_review(&kind, enabled, cx));
        mark("connection-section-mcp", view).into_any_element()
    }

    fn mcp_description(&self, enabled: bool, cx: &mut Context<Self>) -> AnyElement {
        let label = t(cx, common::FIELD_DESCRIPTION_LABEL, &[]);
        let error = self.pointer_error("/mcp/description");
        let mut view = field(label.clone())
            .child(pair_wrapping(
                &self.inputs.description,
                form_textarea("connection-mcp-description", &self.inputs.description)
                    .label(label)
                    .font_data()
                    .disabled(!enabled)
                    .invalid(error.is_some()),
            ))
            .description(t(
                cx,
                studio::PROJECT_CONNECTION_DIALOG_MCP_DESCRIPTION_NOTE_LABEL,
                &[],
            ));
        if let Some(error) = error {
            view = view.error(error.to_owned());
        }
        view.into_any_element()
    }

    fn mcp_auto_explain(&self, kind: &str, enabled: bool, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.entity().downgrade();
        form_checkbox(
            "connection-mcp-auto-explain",
            t(cx, studio::PROJECT_CONNECTION_DIALOG_MCP_PLAN_LABEL, &[]),
        )
        .field_label()
        .checked(self.auto_explain())
        .disabled(!enabled || !explains(kind))
        .on_change(move |on, _, cx| {
            this.update(cx, |this, cx| {
                this.set_leaf(&["mcp", "auto_explain"], Some(on.into()), cx);
            })
            .ok();
        })
        .into_any_element()
    }

    /// What the row check does for this kind and switch.
    fn mcp_rows(&self, kind: &str, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let tab = t(cx, common::ADVANCED_LABEL, &[]);
        match row_check(kind, self.auto_explain()) {
            RowCheck::Off => vec![
                note(
                    "connection-mcp-rows-off",
                    t(cx, studio::PROJECT_CONNECTION_DIALOG_MCP_ROWS_OFF_BODY, &[]),
                )
                .into_any_element(),
            ],
            RowCheck::None => vec![
                inline_state(InlineKind::Empty)
                    .marked("connection-mcp-rows-none")
                    .child(text(t(
                        cx,
                        studio::PROJECT_CONNECTION_DIALOG_MCP_ROWS_NONE_BODY,
                        &[],
                    )))
                    .into_any_element(),
            ],
            RowCheck::Plan => {
                let set = self
                    .number_of(&["explain_threshold_rows"])
                    .filter(|v| *v > 0.0);
                let app = SettingsStore::get(cx).advanced.expensive_query_rows;
                let threshold = count(&system_locale(), set.map_or(app, |v| v as i64));
                let place = if set.is_some() {
                    studio::PROJECT_CONNECTION_DIALOG_MCP_ROWS_WHERE_CONNECTION_BODY
                } else {
                    studio::PROJECT_CONNECTION_DIALOG_MCP_ROWS_WHERE_APP_BODY
                };
                [
                    (
                        "connection-mcp-rows-who",
                        t(
                            cx,
                            studio::PROJECT_CONNECTION_DIALOG_MCP_ROWS_WHO_BODY,
                            &[("threshold", threshold.into())],
                        ),
                    ),
                    (
                        "connection-mcp-rows-where",
                        t(cx, place, &[("tab", tab.into())]),
                    ),
                    (
                        "connection-mcp-rows-hit",
                        t(cx, studio::PROJECT_CONNECTION_DIALOG_MCP_ROWS_HIT_BODY, &[]),
                    ),
                    (
                        "connection-mcp-rows-limits",
                        t(
                            cx,
                            studio::PROJECT_CONNECTION_DIALOG_MCP_ROWS_LIMITS_BODY,
                            &[],
                        ),
                    ),
                ]
                .into_iter()
                .map(|(testid, body)| note(testid, body).into_any_element())
                .collect()
            }
        }
    }

    /// `browse_table`'s permission; an unset value follows read.
    fn mcp_masked(&self, kind: &str, enabled: bool, cx: &mut Context<Self>) -> AnyElement {
        let read = self.mode_of(&["mcp", "read"], "allow");
        let inherit = t(
            cx,
            studio::PROJECT_CONNECTION_DIALOG_MCP_MASKED_INHERIT_OPTION,
            &[("mode", t(cx, mode_label(&read), &[]).into())],
        );
        let mut items = vec![("inherit", inherit)];
        items.extend(MODE.map(|m| (m, t(cx, mode_label(m), &[]))));
        let current = self.mode_of(&["mcp", "masked"], "inherit");
        let supported = browsable(kind);
        let group = choice(
            "connection-mcp-masked",
            items,
            &current,
            !enabled || !supported,
            Self::set_inheritable,
            &["mcp", "masked"],
            cx,
        );
        let label = t(cx, studio::PROJECT_CONNECTION_DIALOG_MCP_MASKED_LABEL, &[]);
        let limit = t(
            cx,
            studio::PROJECT_CONNECTION_DIALOG_MCP_MASKED_NOTE_LABEL,
            &[],
        );
        let heading = muted_label_noted(label, format!("— {limit}"));
        let mut view = div()
            .flex()
            .flex_col()
            .gap_by(Space::S2)
            .child(heading)
            .child(mark("connection-mcp-masked-value", group));
        if !supported {
            view = view.child(note(
                "connection-mcp-masked-na",
                t(
                    cx,
                    studio::PROJECT_CONNECTION_DIALOG_MCP_MASKED_NA_BODY,
                    &[],
                ),
            ));
        } else if enabled {
            let body = [
                studio::PROJECT_CONNECTION_DIALOG_MCP_MASKED_ENFORCE_WHO_BODY,
                studio::PROJECT_CONNECTION_DIALOG_MCP_MASKED_ENFORCE_HIT_BODY,
                studio::PROJECT_CONNECTION_DIALOG_MCP_MASKED_ENFORCE_LIMITS_BODY,
            ]
            .map(|m| t(cx, m, &[]))
            .join(" ");
            view = view.child(note("connection-mcp-masked-enforce", body));
        }
        mark("connection-mcp-masked", view).into_any_element()
    }

    /// One control per statement class, with its limits, then what they add up to.
    fn mcp_classes(&self, kind: &str, enabled: bool, cx: &mut Context<Self>) -> AnyElement {
        let console = has_write_console(kind);
        let by = enforcement(kind);
        let read = self.mode_of(&["mcp", "read"], "allow");
        let write = self.mode_of(&["mcp", "write"], "prompt");
        let ddl = self.mode_of(&["mcp", "ddl"], "deny");
        let open = write != "deny" || ddl != "deny";
        let mut view = div().flex().flex_col().gap_by(Space::S5);
        let classes: [(&str, &'static [&'static str], &str, Message, Message); 3] = [
            (
                "read",
                &["mcp", "read"],
                &read,
                studio::PROJECT_CONNECTION_DIALOG_MCP_READ_LABEL,
                studio::PROJECT_CONNECTION_DIALOG_MCP_READ_NOTE_LABEL,
            ),
            (
                "write",
                &["mcp", "write"],
                &write,
                studio::PROJECT_CONNECTION_DIALOG_MCP_WRITE_LABEL,
                studio::PROJECT_CONNECTION_DIALOG_MCP_WRITE_NOTE_LABEL,
            ),
            (
                "ddl",
                &["mcp", "ddl"],
                &ddl,
                studio::PROJECT_CONNECTION_DIALOG_MCP_DDL_LABEL,
                studio::PROJECT_CONNECTION_DIALOG_MCP_DDL_NOTE_LABEL,
            ),
        ];
        for (class, path, current, label, explain) in classes {
            let items = MODE.map(|m| (m, t(cx, mode_label(m), &[]))).to_vec();
            let disabled = !enabled || (class != "read" && !console);
            let group = choice(
                &format!("connection-mcp-{class}"),
                items,
                current,
                disabled,
                Self::set_mode,
                path,
                cx,
            );
            let mut block = field(t(cx, label, &[]))
                .child(mark(format!("connection-mcp-{class}"), group))
                .child(hint(t(cx, explain, &[])));
            let limit = match (class, by) {
                ("read", Enforcement::App) => Some((
                    "limitApp",
                    studio::PROJECT_CONNECTION_DIALOG_MCP_LIMIT_APP_BODY,
                )),
                ("read", Enforcement::Session) => Some((
                    "readLane",
                    studio::PROJECT_CONNECTION_DIALOG_MCP_READ_LANE_BODY,
                )),
                ("write", _) if console && open => Some((
                    "limitDdl",
                    studio::PROJECT_CONNECTION_DIALOG_MCP_LIMIT_DDL_BODY,
                )),
                _ => None,
            };
            if let Some((name, body)) = limit {
                block = block.child(note(
                    &format!("connection-mcp-note-{name}"),
                    t(cx, body, &[]),
                ));
            }
            if class == "ddl" && console {
                block = block.child(note(
                    "connection-mcp-enforce-ddl",
                    t(
                        cx,
                        studio::PROJECT_CONNECTION_DIALOG_MCP_ENFORCE_DDL_BODY,
                        &[],
                    ),
                ));
            }
            view = view.child(block);
        }
        view = view.child(note(
            "connection-mcp-enforce-modes",
            t(
                cx,
                studio::PROJECT_CONNECTION_DIALOG_MCP_ENFORCE_MODES_BODY,
                &[],
            ),
        ));
        let summary = if enabled {
            access_summary(
                kind,
                self.flag_of(&["read_only"]),
                [("read", &read), ("write", &write), ("ddl", &ddl)],
            )
        } else {
            "none".to_owned()
        };
        view = view.child(self.mcp_access(summary, by, cx));
        if !console {
            view = view.child(note(
                "connection-mcp-note-noWriteConsole",
                t(
                    cx,
                    studio::PROJECT_CONNECTION_DIALOG_MCP_NO_WRITE_CONSOLE_BODY,
                    &[],
                ),
            ));
        }
        view = view.child(hint(t(
            cx,
            studio::PROJECT_CONNECTION_DIALOG_MCP_STRICTEST_DESCRIPTION,
            &[("tab", t(cx, common::ADVANCED_LABEL, &[]).into())],
        )));
        if enabled {
            view = view.children(self.mcp_guards(cx));
        }
        view.into_any_element()
    }

    fn mcp_access(&self, summary: String, by: Enforcement, cx: &mut Context<Self>) -> AnyElement {
        let body = by.message();
        mark(
            "connection-mcp-access",
            div()
                .flex()
                .flex_wrap()
                .gap_by(Space::S1)
                .text_scale(TextSize::Sm)
                .text_color(colours::FG_SUBTLE.hsla())
                .child(text(t(cx, common::MCP_ACCESS_LABEL, &[])))
                .child(mark(
                    "connection-mcp-access-summary",
                    div().child(text(format!("{summary}."))),
                ))
                .child(mark(
                    "connection-mcp-access-enforcement",
                    div().child(text(t(cx, body, &[]))),
                )),
        )
        .into_any_element()
    }

    /// The throttle and the exemptions that hold whatever the modes say.
    fn mcp_guards(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let rate = self.number_of(&["throttle_per_sec"]).unwrap_or(0.0);
        let tab = t(cx, common::ADVANCED_LABEL, &[]);
        let lead = if rate > 0.0 {
            t(
                cx,
                studio::PROJECT_CONNECTION_DIALOG_MCP_THROTTLE_BODY,
                &[("rate", rate.to_string().into()), ("tab", tab.into())],
            )
        } else {
            t(
                cx,
                studio::PROJECT_CONNECTION_DIALOG_MCP_THROTTLE_OFF_BODY,
                &[("tab", tab.into())],
            )
        };
        let enforce = t(
            cx,
            studio::PROJECT_CONNECTION_DIALOG_MCP_ENFORCE_THROTTLE_BODY,
            &[],
        );
        let from = lead.len() + 1;
        let line = format!("{lead} {enforce}");
        let throttle = from..line.len();
        vec![
            mark(
                "connection-mcp-throttle",
                hint_of(text(line).mark_ranges("connection-mcp-enforce-throttle", vec![throttle])),
            )
            .into_any_element(),
            note(
                "connection-mcp-enforce-exemption",
                t(
                    cx,
                    studio::PROJECT_CONNECTION_DIALOG_MCP_ENFORCE_EXEMPTION_BODY,
                    &[],
                ),
            )
            .into_any_element(),
            note(
                "connection-mcp-enforce-rows",
                t(
                    cx,
                    studio::PROJECT_CONNECTION_DIALOG_MCP_ENFORCE_ROWS_BODY,
                    &[],
                ),
            )
            .into_any_element(),
        ]
    }

    /// Who stops a statement past the timeout, in words.
    fn mcp_timeout_enforcement(&self, kind: &str, cx: &mut Context<Self>) -> String {
        if self.timeout_value() == 0.0 {
            return t(
                cx,
                studio::PROJECT_CONNECTION_DIALOG_MCP_TIMEOUT_OFF_BODY,
                &[],
            );
        }
        let by = timeout_enforcement(kind);
        let modes = |wanted: Enforcement| -> String {
            by.iter()
                .filter(|(_, e)| *e == wanted)
                .map(|(mode, _)| *mode)
                .collect::<Vec<_>>()
                .join(", ")
        };
        let (engine, app) = (modes(Enforcement::Session), modes(Enforcement::App));
        let body = match (engine.is_empty(), app.is_empty()) {
            (true, true) => studio::PROJECT_CONNECTION_DIALOG_MCP_TIMEOUT_NONE_BODY,
            (false, true) => studio::PROJECT_CONNECTION_DIALOG_MCP_TIMEOUT_BY_ENGINE_BODY,
            (true, false) => studio::PROJECT_CONNECTION_DIALOG_MCP_TIMEOUT_BY_APP_BODY,
            (false, false) => studio::PROJECT_CONNECTION_DIALOG_MCP_TIMEOUT_SPLIT_BODY,
        };
        t(cx, body, &[("engine", engine.into()), ("app", app.into())])
    }

    fn mcp_timeout(&self, kind: &str, enabled: bool, cx: &mut Context<Self>) -> AnyElement {
        let value = self.timeout_value();
        let error = if value.fract() != 0.0 || !(0.0..=TIMEOUT_MAX).contains(&value) {
            Some(t(
                cx,
                studio::PROJECT_CONNECTION_DIALOG_MCP_TIMEOUT_RANGE_STATUS,
                &[("max", count(&system_locale(), TIMEOUT_MAX as i64).into())],
            ))
        } else {
            self.pointer_error("/mcp/statement_timeout_sec")
                .map(str::to_owned)
        };
        let label: SharedString = t(
            cx,
            studio::PROJECT_CONNECTION_DIALOG_MCP_TIMEOUT_LABEL_LABEL,
            &[],
        )
        .into();
        let mut view = field(label.clone()).child(
            div().wide(Width::W24).child(
                number_stepper("connection-mcp-timeout", &self.inputs.timeout)
                    .label(label)
                    .disabled(!enabled)
                    .invalid(error.is_some()),
            ),
        );
        if let Some(error) = error {
            return view
                .child(failure("connection-mcp-timeout-error", error))
                .into_any_element();
        }
        let mut enforced = self.mcp_timeout_enforcement(kind, cx);
        if value > 0.0 {
            enforced.push(' ');
            enforced.push_str(&t(
                cx,
                studio::PROJECT_CONNECTION_DIALOG_MCP_TIMEOUT_HIT_BODY,
                &[],
            ));
        }
        view = view
            .child(note(
                "connection-mcp-timeout-description",
                t(
                    cx,
                    studio::PROJECT_CONNECTION_DIALOG_MCP_TIMEOUT_DESCRIPTION_BODY,
                    &[("default", TIMEOUT_DEFAULT.to_string().into())],
                ),
            ))
            .child(note("connection-mcp-timeout-enforcement", enforced));
        let throttled = self.number_of(&["throttle_per_sec"]).unwrap_or(0.0) > 0.0
            && (value == 0.0 || value >= THROTTLED_TIMEOUT_S);
        if throttled {
            view = view.child(note(
                "connection-mcp-timeout-throttle",
                t(
                    cx,
                    studio::PROJECT_CONNECTION_DIALOG_MCP_TIMEOUT_THROTTLE_BODY,
                    &[],
                ),
            ));
        }
        view.into_any_element()
    }

    /// Which `run_query` results Kira holds for the user before the agent gets them.
    fn mcp_review(&self, kind: &str, enabled: bool, cx: &mut Context<Self>) -> AnyElement {
        let console = has_write_console(kind);
        let app_on = SettingsStore::get(cx).db_mcp.preview_responses;
        let inherit = if app_on {
            common::MCP_REVIEW_INHERIT_ON_OPTION
        } else {
            common::MCP_REVIEW_INHERIT_OFF_OPTION
        };
        let mut view = div().flex().flex_col().gap_by(Space::S6).child(hint(t(
            cx,
            studio::PROJECT_CONNECTION_DIALOG_MCP_REVIEW_NOTE_LABEL,
            &[],
        )));
        let modes: [(&str, &'static [&'static str], Message); 4] = [
            (
                "read",
                &["mcp", "review", "read"],
                studio::PROJECT_CONNECTION_DIALOG_MCP_READ_LABEL,
            ),
            (
                "write",
                &["mcp", "review", "write"],
                studio::PROJECT_CONNECTION_DIALOG_MCP_WRITE_LABEL,
            ),
            (
                "ddl",
                &["mcp", "review", "ddl"],
                studio::PROJECT_CONNECTION_DIALOG_MCP_DDL_LABEL,
            ),
            (
                "masked",
                &["mcp", "review", "masked"],
                studio::PROJECT_CONNECTION_DIALOG_MCP_MASKED_LABEL,
            ),
        ];
        for (mode, path, label) in modes {
            let off = match mode {
                "masked" => !browsable(kind),
                "read" => false,
                _ => !console,
            };
            let items = vec![
                ("inherit", t(cx, inherit, &[])),
                ("review", t(cx, common::MCP_REVIEW_ALWAYS_OPTION, &[])),
                ("send", t(cx, common::MCP_REVIEW_NEVER_OPTION, &[])),
            ];
            let current = self.mode_of(path, "inherit");
            let group = choice(
                &format!("connection-mcp-review-{mode}"),
                items,
                &current,
                !enabled || off,
                Self::set_review,
                path,
                cx,
            );
            view = view.child(
                field(t(cx, label, &[]))
                    .child(mark(format!("connection-mcp-review-{mode}"), group)),
            );
        }
        view = view.child(hint(t(
            cx,
            studio::PROJECT_CONNECTION_DIALOG_MCP_REVIEW_DESCRIPTION,
            &[],
        )));
        if enabled {
            let body = [
                studio::PROJECT_CONNECTION_DIALOG_MCP_REVIEW_ENFORCE_WHO_BODY,
                studio::PROJECT_CONNECTION_DIALOG_MCP_REVIEW_ENFORCE_DENY_BODY,
                studio::PROJECT_CONNECTION_DIALOG_MCP_REVIEW_ENFORCE_MEMORY_BODY,
                studio::PROJECT_CONNECTION_DIALOG_MCP_REVIEW_ENFORCE_LIMITS_BODY,
                studio::PROJECT_CONNECTION_DIALOG_MCP_REVIEW_ENFORCE_SCOPE_BODY,
            ]
            .map(|m| t(cx, m, &[]))
            .join(" ");
            view = view.child(note("connection-mcp-review-enforce", body));
        }
        let legend = t(cx, studio::PROJECT_CONNECTION_DIALOG_MCP_REVIEW_LABEL, &[]);
        div()
            .flex()
            .flex_col()
            .child(field_legend(legend))
            .child(view)
            .into_any_element()
    }
}
