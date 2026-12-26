//! The Privacy tab: the file's masking rules and what they change for the agent.

use kira_ui::Fit;
use kira_ui::IconSize;
use kira_ui::Side;
use kira_ui::Space;
use kira_ui::column;
use kira_ui::controls::close_button;
use kira_ui::controls::colour_dot;
use kira_ui::controls::data_text;
use kira_ui::controls::hint;
use kira_ui::controls::{note_of, sized};
use kira_ui::overlay::DelayedTooltip as _;
use kira_ui::row;
use kira_ui::ruled;
use kira_ui::scale::{BODY_LINE, PICKER_GLYPH};
use std::rc::Rc;

use gpui::prelude::InteractiveElement as _;
use gpui::{
    AnyElement, AppContext as _, Context, Entity, IntoElement, ParentElement as _, SharedString,
    Styled as _, Subscription, Window, div, relative,
};
use gpui_component::input::{InputEvent, InputState};
use kira_core::behaviour::action::{AsyncAction, held};
use kira_core::dialogs::confirm::Question;
use kira_core::dialogs::context_menu::{Entry, MenuItem};
use kira_core::text::t;
use kira_core::view::confirm::ask_view;
use kira_core::view::overlays::open_menu;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, studio};
use kira_query::client;
use kira_studio::connections::is_file_kind;
use kira_studio::connections::mcp::maskable;
use kira_studio::mask::review::applies;
use kira_studio::mask::{MaskKind, MaskingRule, visible};
use kira_ui::controls::{
    AlertVariant, BadgeVariant, ButtonSize, ButtonVariant, Tone, action_button, alert, badge,
    detail_section, disclosure, empty_state, error_alert,
};
use kira_ui::forms::{form_checkbox, form_input};
use kira_ui::icon;
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_wire::Json;
use kira_wire::bridge::{MASK_RULES_SERVICE_REGENERATE_KEY, MaskRulesRegenerateKeyArgs};

use crate::file_dialog::FileDialog;
use crate::file_form::failure;
use crate::mask_review::ReviewView;
use crate::paint::{colours, mark, text};
use kira_ui::overlay::tooltip;

fn explanation(kind: MaskKind) -> Message {
    match kind {
        MaskKind::Name => studio::PROJECT_CONNECTION_DIALOG_MASK_KIND_NAME_DESCRIPTION,
        MaskKind::Email => studio::PROJECT_CONNECTION_DIALOG_MASK_KIND_EMAIL_DESCRIPTION,
        MaskKind::Text => studio::PROJECT_CONNECTION_DIALOG_MASK_KIND_TEXT_DESCRIPTION,
        MaskKind::Number => studio::PROJECT_CONNECTION_DIALOG_MASK_KIND_NUMBER_DESCRIPTION,
        MaskKind::Date => studio::PROJECT_CONNECTION_DIALOG_MASK_KIND_DATE_DESCRIPTION,
        MaskKind::Redact => studio::PROJECT_CONNECTION_DIALOG_MASK_KIND_REDACT_DESCRIPTION,
    }
}

/// What keeping part of the value means; the other kinds have nothing to keep.
fn keep_label(kind: MaskKind) -> Option<Message> {
    Some(match kind {
        MaskKind::Name => studio::PROJECT_CONNECTION_DIALOG_KEEP_INITIALS_LABEL,
        MaskKind::Email => studio::PROJECT_CONNECTION_DIALOG_KEEP_DOMAIN_LABEL,
        MaskKind::Date => studio::PROJECT_CONNECTION_DIALOG_KEEP_YEAR_LABEL,
        _ => return None,
    })
}

fn sample(kind: MaskKind) -> Message {
    match kind {
        MaskKind::Name => studio::PROJECT_CONNECTION_DIALOG_PRIVACY_SAMPLE_NAME_EXAMPLE,
        MaskKind::Email => studio::PROJECT_CONNECTION_DIALOG_PRIVACY_SAMPLE_EMAIL_EXAMPLE,
        MaskKind::Text => studio::PROJECT_CONNECTION_DIALOG_PRIVACY_SAMPLE_TEXT_EXAMPLE,
        MaskKind::Number => studio::PROJECT_CONNECTION_DIALOG_PRIVACY_SAMPLE_NUMBER_EXAMPLE,
        MaskKind::Date => studio::PROJECT_CONNECTION_DIALOG_PRIVACY_SAMPLE_DATE_EXAMPLE,
        MaskKind::Redact => studio::PROJECT_CONNECTION_DIALOG_PRIVACY_SAMPLE_REDACT_EXAMPLE,
    }
}

/// A sample value and what the agent sees of it; no key involved.
fn example(
    kind: MaskKind,
    keep_hint: bool,
    correlate: bool,
    cx: &Context<FileDialog>,
) -> (String, String) {
    let input = t(cx, sample(kind), &[]);
    let shown = visible(
        MaskingRule {
            kind,
            keep_hint,
            correlate: false,
        },
        &input,
    );
    let output = if kind != MaskKind::Number && correlate {
        t(
            cx,
            studio::PROJECT_CONNECTION_DIALOG_PRIVACY_SAMPLE_TAGGED_EXAMPLE,
            &[("masked", shown.into())],
        )
    } else {
        shown
    };
    (input, output)
}

type KindPick = Rc<dyn Fn(&mut FileDialog, MaskKind, &mut Context<FileDialog>)>;

/// A button opening the six kinds; `pick` runs with the chosen one.
pub(crate) fn kind_button(
    testid: &str,
    key: String,
    label: String,
    select: bool,
    pick: KindPick,
    disabled: bool,
    cx: &mut Context<FileDialog>,
) -> AnyElement {
    let this = cx.entity().downgrade();
    let face = row(Space::S2)
        .child(text(label.clone()))
        // A select face matches the web's picker icon, a plain button keeps the button's glyph.
        .child(if select {
            icon("chevron-down")
                .size(PICKER_GLYPH)
                .ink(colours::FG_MUTED.hsla())
        } else {
            icon("chevron-down")
        });
    let (variant, size) = if select {
        (ButtonVariant::Field, ButtonSize::KiraLg)
    } else {
        (ButtonVariant::Dialog, ButtonSize::Kira)
    };
    action_button(testid.to_owned())
        .focus_key(key)
        .name(label)
        .content(face)
        .variant(variant)
        .size(size)
        .disabled(disabled)
        .on_press_at(move |drawn, window, cx| {
            let items = MaskKind::LISTED
                .map(|kind| {
                    let (this, pick) = (this.clone(), pick.clone());
                    MenuItem::Item {
                        entry: Entry {
                            id: kind.name().into(),
                            test_id: Some(format!("mask-kind-menu-{}", kind.name()).into()),
                            label: t(cx, kind.label(), &[]).into(),
                            ..Entry::default()
                        },
                        danger: false,
                        shortcut: None,
                        run: Rc::new(move |cx| {
                            this.update(cx, |this, cx| pick(this, kind, cx)).ok();
                        }),
                    }
                })
                .to_vec();
            open_menu(window, drawn.bottom_left(), items, cx);
        })
        .into_any_element()
}

/// The view state of the tab; the rules themselves live in the file draft.
pub(crate) struct PrivacyView {
    column: Entity<InputState>,
    kind: MaskKind,
    duplicate: Option<String>,
    key_open: bool,
    limits_open: bool,
    regenerate: AsyncAction,
    pub(crate) review: ReviewView,
}

impl PrivacyView {
    pub(crate) fn new(
        subscriptions: &mut Vec<Subscription>,
        window: &mut Window,
        cx: &mut Context<FileDialog>,
    ) -> Self {
        let placeholder = t(
            cx,
            studio::PROJECT_CONNECTION_DIALOG_COLUMN_PLACEHOLDER,
            &[],
        );
        let column = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        subscriptions.push(cx.subscribe_in(
            &column,
            window,
            |this, _, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    this.privacy.duplicate = None;
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => this.add_typed_rule(window, cx),
                _ => {}
            },
        ));
        Self {
            column,
            kind: MaskKind::Redact,
            duplicate: None,
            key_open: false,
            limits_open: false,
            regenerate: AsyncAction::default(),
            review: ReviewView::new(subscriptions, window, cx),
        }
    }
}

/// A line of a section in the text colour.
fn line(testid: &'static str, body: String) -> impl IntoElement {
    mark(testid, sized(TextSize::Sm, body))
}

/// A value shown in the data font.
fn data(body: impl Into<SharedString>) -> gpui::Div {
    data_text(body)
}

impl FileDialog {
    pub(crate) fn rules(&self) -> Vec<Json> {
        self.leaf_of(&["masks"])
            .and_then(Json::as_array)
            .cloned()
            .unwrap_or_default()
    }

    fn set_rules(&mut self, rules: Vec<Json>, cx: &mut Context<Self>) {
        self.set_leaf(&["masks"], Some(Json::Array(rules)), cx);
    }

    fn has_rule(&self, column: &str) -> bool {
        let name = column.trim().to_lowercase();
        self.rules().iter().any(|rule| {
            rule["column"]
                .as_str()
                .is_some_and(|c| c.to_lowercase() == name)
        })
    }

    pub(crate) fn add_rule(&mut self, column: &str, kind: MaskKind, cx: &mut Context<Self>) {
        if self.form.undecodable || self.has_rule(column) {
            return;
        }
        let mut rule = Json::default();
        rule["column"] = column.into();
        rule["kind"] = kind.name().into();
        if !kind.correlates() {
            rule["correlate"] = false.into();
        }
        let mut rules = self.rules();
        rules.push(rule);
        self.set_rules(rules, cx);
    }

    fn add_typed_rule(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let column = self.privacy.column.read(cx).value().trim().to_owned();
        if column.is_empty() {
            return;
        }
        if self.has_rule(&column) {
            self.privacy.duplicate = Some(column);
            cx.notify();
            return;
        }
        self.add_rule(&column, self.privacy.kind, cx);
        self.privacy.kind = MaskKind::Redact;
        self.privacy
            .column
            .update(cx, |input, cx| input.set_value("", window, cx));
        cx.notify();
    }

    fn edit_rule(&mut self, index: usize, cx: &mut Context<Self>, change: impl FnOnce(&mut Json)) {
        let mut rules = self.rules();
        if let Some(rule) = rules.get_mut(index) {
            change(rule);
            self.set_rules(rules, cx);
        }
    }

    /// `keep_hint` and `correlate` default to true, which leaves the key out.
    fn set_option(&mut self, index: usize, key: &str, on: bool, cx: &mut Context<Self>) {
        self.edit_rule(index, cx, |rule| {
            if let Some(map) = rule.as_object_mut() {
                if on {
                    map.remove(key);
                } else {
                    map.insert(key.to_owned(), false.into());
                }
            }
        });
    }

    pub(crate) fn privacy(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let kind = self.text_of(&["kind"]).to_owned();
        let rules = self.rules();
        let mut view = column(Space::S5)
            // Web's body leading: GPUI's default is looser and drops the review below the fold.
            .line_height(relative(BODY_LINE))
            .children(self.held_note(cx));
        // A kind without masking shows the file's leftover rules only, to remove them.
        let masks = maskable(&kind);
        if masks {
            view = view.child(self.overview(&kind, rules.len(), cx));
        }
        let description = if kind == "mongodb" {
            t(
                cx,
                studio::PROJECT_CONNECTION_DIALOG_PRIVACY_RULES_DOCUMENT_DESCRIPTION,
                &[("example", "address.street".into())],
            )
        } else {
            t(
                cx,
                studio::PROJECT_CONNECTION_DIALOG_PRIVACY_RULES_DESCRIPTION,
                &[],
            )
        };
        let mut block = column(Space::S4);
        if masks {
            block = block.child(hint(description));
        }
        block = block.child(self.rule_list(&rules, masks, cx));
        if masks && !rules.is_empty() {
            block = block.child(self.key_section(&kind, cx));
        }
        let title = t(
            cx,
            studio::PROJECT_CONNECTION_DIALOG_PRIVACY_RULES_TITLE,
            &[],
        );
        view = view.child(detail_section(None, title, None, block));
        if masks {
            view = view.child(self.mask_review(&kind, cx));
            view = view.child(self.limits(cx));
        }
        // Last: it must not push the review below the fold.
        view = view.children(self.unrestricted_note(cx));
        mark("connection-section-privacy", view).into_any_element()
    }

    /// Drops every rule, leaving MCP off until the user turns it on.
    fn remove_rules(&mut self, cx: &mut Context<Self>) {
        self.set_leaf(&["masks"], None, cx);
        self.set_leaf(&["mcp", "enabled"], Some(false.into()), cx);
    }

    fn overview(&self, kind: &str, rules: usize, cx: &mut Context<Self>) -> AnyElement {
        let summary = if rules > 0 {
            t(
                cx,
                studio::SETTINGS_DB_MCP_MASKED_STATUS,
                &[("count", rules.into())],
            )
        } else {
            t(
                cx,
                studio::PROJECT_CONNECTION_DIALOG_PRIVACY_OVERVIEW_NONE_STATUS,
                &[],
            )
        };
        let mut view = column(Space::S4).child(line("connection-privacy-overview-rules", summary));
        if applies(kind) {
            let message = if self.leaf_of(&["mask_review"]).is_some() {
                studio::PROJECT_CONNECTION_DIALOG_PRIVACY_OVERVIEW_HIDDEN_STATUS
            } else {
                studio::PROJECT_CONNECTION_DIALOG_PRIVACY_OVERVIEW_OPEN_STATUS
            };
            view = view.child(line(
                "connection-privacy-overview-review",
                t(cx, message, &[]),
            ));
        }
        view = view.child(hint(t(
            cx,
            studio::PROJECT_CONNECTION_DIALOG_PRIVACY_OVERVIEW_REAL_BODY,
            &[],
        )));
        if !self.flag_of(&["mcp", "enabled"]) {
            view = view.child(mark(
                "connection-privacy-overview-mcp-off",
                alert(AlertVariant::Info).child(text(t(
                    cx,
                    studio::PROJECT_CONNECTION_DIALOG_PRIVACY_OVERVIEW_MCP_OFF_HINT,
                    &[],
                ))),
            ));
        }
        let title = t(
            cx,
            studio::PROJECT_CONNECTION_DIALOG_PRIVACY_OVERVIEW_TITLE,
            &[],
        );
        detail_section(Some("connection-privacy-overview"), title, None, view)
    }

    fn rule_list(&mut self, rules: &[Json], masks: bool, cx: &mut Context<Self>) -> AnyElement {
        let mut view = column(Space::S4);
        if rules.is_empty() {
            view = view.child(mark(
                "mask-rule-empty",
                empty_state(t(
                    cx,
                    studio::PROJECT_CONNECTION_DIALOG_PRIVACY_RULES_EMPTY_EMPTY,
                    &[],
                ))
                .icon("shield")
                .description(t(
                    cx,
                    studio::PROJECT_CONNECTION_DIALOG_PRIVACY_RULES_EMPTY_EMPTY_HINT,
                    &[(
                        "item",
                        t(cx, studio::GRID_MENU_MARK_SENSITIVE_LABEL, &[]).into(),
                    )],
                )),
            ));
        } else {
            let rows = rules
                .iter()
                .enumerate()
                .map(|(index, rule)| self.rule_row(index, rule, masks, cx))
                .collect::<Vec<_>>();
            view = view.child(mark(
                "mask-rule-list",
                column(Space::S0).id("mask-rules").children(rows),
            ));
        }
        if let Some(error) = self.pointer_error("/masks") {
            view = view.child(failure("mask-rule-error", error.to_owned()));
        }
        if masks {
            return view.child(self.add_row(cx)).into_any_element();
        }
        if !rules.is_empty() {
            let remove = cx.listener(|this, _: &(), _, cx| this.remove_rules(cx));
            view = view.child(
                row(Space::S0).items_stretch().child(
                    action_button("mask-rule-remove-all")
                        .label(t(
                            cx,
                            studio::PROJECT_CONNECTION_DIALOG_PRIVACY_REMOVE_ALL_LABEL,
                            &[],
                        ))
                        .variant(ButtonVariant::Dialog)
                        .size(ButtonSize::KiraLg)
                        .disabled(self.form.undecodable)
                        .on_press(move |window, cx| remove(&(), window, cx)),
                ),
            );
        }
        view.into_any_element()
    }

    fn rule_row(
        &self,
        index: usize,
        rule: &Json,
        editable: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let column = rule["column"].as_str().unwrap_or_default().to_owned();
        let kind = MaskKind::parse(rule["kind"].as_str().unwrap_or_default());
        let keep_hint = rule["keep_hint"].as_bool().unwrap_or(true);
        let correlate = rule["correlate"].as_bool().unwrap_or(true);
        let disabled = !editable || self.form.undecodable;
        let table = rule["table"].as_str().unwrap_or_default();
        let mut head = row(Space::S3).child(data(column.clone()).flex_1().min_w_0());
        if !table.is_empty() && table != "*" {
            let why: SharedString = t(
                cx,
                studio::PROJECT_CONNECTION_DIALOG_PRIVACY_TABLE_IGNORED_TOOLTIP,
                &[("table", table.to_owned().into())],
            )
            .into();
            head = head.child(
                div()
                    .id(("mask-rule-ignored", index))
                    .delayed_tooltip(tooltip(why, None))
                    .child(
                        badge("mask-rule-table-ignored")
                            .variant(BadgeVariant::Warn)
                            .label(t(
                                cx,
                                studio::PROJECT_CONNECTION_DIALOG_PRIVACY_TABLE_IGNORED_STATUS,
                                &[],
                            )),
                    ),
            );
        }
        head = head.child(kind_button(
            "mask-rule-kind",
            format!("mask-rule-kind-{index}"),
            t(cx, kind.label(), &[]),
            true,
            Rc::new(move |this, next, cx| {
                this.edit_rule(index, cx, |rule| {
                    rule["kind"] = next.name().into();
                    if next == MaskKind::Number {
                        rule["correlate"] = false.into();
                    }
                });
            }),
            disabled,
            cx,
        ));
        let remove = cx.listener(move |this, _: &(), _, cx| {
            let mut rules = this.rules();
            if index < rules.len() {
                rules.remove(index);
                this.set_rules(rules, cx);
            }
        });
        let remove_one = editable.then(|| {
            close_button(
                "mask-rule-remove",
                t(
                    cx,
                    studio::PROJECT_CONNECTION_DIALOG_REMOVE_RULE_TOOLTIP,
                    &[],
                ),
            )
            .focus_key(format!("mask-rule-remove-{index}"))
            .tone(Tone::Error)
            .disabled(disabled)
            .on_press(move |window, cx| remove(&(), window, cx))
        });
        head = head.children(remove_one);
        let mut options = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_x(Space::S5.px())
            .gap_y(Space::S2.px())
            .text_scale(TextSize::Sm);
        if let Some(label) = keep_label(kind) {
            let this = cx.entity().downgrade();
            options = options.child(
                form_checkbox("mask-rule-keep-hint", t(cx, label, &[]))
                    .field_label()
                    .checked(keep_hint)
                    .disabled(disabled)
                    .on_change(move |on, _, cx| {
                        this.update(cx, |this, cx| this.set_option(index, "keep_hint", on, cx))
                            .ok();
                    }),
            );
        }
        let number = kind == MaskKind::Number;
        let this = cx.entity().downgrade();
        let (input, output) = example(kind, keep_hint, correlate, cx);
        options = options
            .child(
                form_checkbox(
                    "mask-rule-correlate",
                    t(cx, studio::PROJECT_CONNECTION_DIALOG_PRIVACY_TAG_LABEL, &[]),
                )
                .field_label()
                .checked(!number && correlate)
                .disabled(number || disabled)
                .on_change(move |on, _, cx| {
                    this.update(cx, |this, cx| this.set_option(index, "correlate", on, cx))
                        .ok();
                }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .min_w_0()
                    .gap_by(Space::S3)
                    .text_color(colours::FG_SUBTLE.hsla())
                    .child(data(input))
                    .child(icon("arrow-right").sized(IconSize::Xs))
                    .child(text(t(
                        cx,
                        studio::PROJECT_CONNECTION_DIALOG_PRIVACY_AGENT_SEES_LABEL,
                        &[],
                    )))
                    .child(mark(
                        "mask-rule-example",
                        data(output).text_color(colours::FG.hsla()),
                    )),
            );
        let row = ruled(Side::Bottom, Space::S2, None)
            .id(("mask-rule", index))
            .pad_y(Space::S3)
            .child(head)
            .child(options);
        mark("mask-rule", row).into_any_element()
    }

    fn add_row(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let kind = self.privacy.kind;
        let placeholder = t(
            cx,
            studio::PROJECT_CONNECTION_DIALOG_COLUMN_PLACEHOLDER,
            &[],
        );
        let add = cx.listener(|this, _: &(), window, cx| this.add_typed_rule(window, cx));
        let row = row(Space::S4)
            .child(
                form_input("mask-rule-add-column", &self.privacy.column)
                    .font_data()
                    .label(placeholder)
                    .disabled(self.form.undecodable)
                    .fit(Fit::Grow),
            )
            .child(kind_button(
                "mask-rule-add-kind",
                "mask-rule-add-kind".to_owned(),
                t(cx, kind.label(), &[]),
                true,
                Rc::new(|this, next, cx| {
                    this.privacy.kind = next;
                    cx.notify();
                }),
                self.form.undecodable,
                cx,
            ))
            .child(
                action_button("mask-rule-add")
                    .label(t(cx, common::ACTION_ADD_LABEL, &[]))
                    .variant(ButtonVariant::Dialog)
                    .size(ButtonSize::KiraLg)
                    .disabled(self.form.undecodable)
                    .on_press(move |window, cx| add(&(), window, cx)),
            );
        let mut view = column(Space::S4).child(row);
        if let Some(column) = self.privacy.duplicate.clone() {
            view = view.child(failure(
                "mask-rule-duplicate",
                t(
                    cx,
                    studio::PROJECT_CONNECTION_DIALOG_PRIVACY_RULES_DUPLICATE_ERROR,
                    &[("column", column.into())],
                ),
            ));
        }
        let (input, output) = example(kind, true, kind.correlates(), cx);
        view.child(note_of(
            Tone::Muted,
            kira_ui::row(Space::S2)
                .flex_wrap()
                .child(text(t(cx, explanation(kind), &[])))
                .child(data(input))
                .child(icon("arrow-right").sized(IconSize::Xs))
                .child(mark("mask-rule-add-example", data(output))),
        ))
        .into_any_element()
    }

    /// The key behind matching tags. Regenerating applies at once, outside the file draft.
    fn key_section(&mut self, kind: &str, cx: &mut Context<Self>) -> AnyElement {
        let toggle = cx.listener(|this, open: &bool, _, cx| {
            this.privacy.key_open = *open;
            cx.notify();
        });
        let mut view = disclosure("mask-key-section")
            .label(t(
                cx,
                studio::PROJECT_CONNECTION_DIALOG_PRIVACY_KEY_TITLE,
                &[],
            ))
            .open(self.privacy.key_open)
            .on_toggle(move |open, window, cx| toggle(&open, window, cx))
            .child(hint(t(
                cx,
                studio::PROJECT_CONNECTION_DIALOG_PRIVACY_KEY_DESCRIPTION,
                &[],
            )));
        if self.connection_id(cx).is_none() {
            view = view.child(hint(t(
                cx,
                studio::PROJECT_CONNECTION_DIALOG_PRIVACY_SAVE_FIRST_HINT,
                &[],
            )));
        } else {
            let ask = cx.listener(|this, _: &(), window, cx| this.ask_regenerate(window, cx));
            view = view.child(
                row(Space::S0).items_stretch().child(
                    action_button("mask-regenerate-key")
                        .label(t(
                            cx,
                            studio::PROJECT_CONNECTION_DIALOG_REGENERATE_LABEL,
                            &[],
                        ))
                        .variant(ButtonVariant::Dialog)
                        .size(ButtonSize::KiraLg)
                        .pending(self.privacy.regenerate.pending())
                        .on_press(move |window, cx| ask(&(), window, cx)),
                ),
            );
        }
        view = view.children(error_alert(
            "mask-key-error",
            self.privacy.regenerate.error().map(str::to_owned),
        ));
        let fallback = self
            .connections
            .read(cx)
            .secret_storage()
            .is_some_and(|s| s.insecure_fallback);
        if !is_file_kind(kind) && fallback {
            view = view.child(mark(
                "mask-key-credential-note",
                alert(AlertVariant::Warn).child(text(t(
                    cx,
                    studio::PROJECT_CONNECTION_DIALOG_PRIVACY_KEY_FALLBACK_BODY,
                    &[],
                ))),
            ));
        }
        view.into_any_element()
    }

    fn ask_regenerate(&mut self, window: &Window, cx: &mut Context<Self>) {
        let body = t(
            cx,
            studio::PROJECT_CONNECTION_DIALOG_REGENERATE_CONFIRM_BODY,
            &[],
        );
        let question = Question::danger(
            t(
                cx,
                studio::PROJECT_CONNECTION_DIALOG_REGENERATE_CONFIRM_TITLE,
                &[],
            ),
            format!("{body} {}", t(cx, common::CONFIRM_IRREVERSIBLE_BODY, &[])),
            t(cx, studio::COMMON_REGENERATE_LABEL, &[]),
        );
        ask_view(question, window, cx, |this, _, cx| this.regenerate_key(cx));
    }

    fn regenerate_key(&mut self, cx: &mut Context<Self>) {
        let Some(connection_id) = self.connection_id(cx) else {
            return;
        };
        let args = (MaskRulesRegenerateKeyArgs { connection_id },);
        self.privacy.regenerate.run(
            cx,
            |this| &mut this.privacy.regenerate,
            |cx| {
                let call = client::call(MASK_RULES_SERVICE_REGENERATE_KEY, args, cx);
                held(cx, call.wait(), |_, _| {})
            },
            |_, _, _| {},
        );
    }

    /// What masking does and does not cover, out of the way.
    fn limits(&self, cx: &mut Context<Self>) -> AnyElement {
        let toggle = cx.listener(|this, open: &bool, _, cx| {
            this.privacy.limits_open = *open;
            cx.notify();
        });
        let lines = [
            studio::PROJECT_CONNECTION_DIALOG_PRIVACY_LIMITS_MATCH_BODY,
            studio::PROJECT_CONNECTION_DIALOG_PRIVACY_LIMITS_BEST_EFFORT_BODY,
            studio::PROJECT_CONNECTION_DIALOG_PRIVACY_LIMITS_CHECK_BODY,
            studio::PROJECT_CONNECTION_DIALOG_PRIVACY_LIMITS_SCOPE_BODY,
        ]
        .map(|m| {
            let size = f32::from(Space::S2.px());
            let dot = colour_dot(size, Some(colours::FG_SUBTLE))
                .absolute()
                .left(-Space::S4.px())
                .top(Space::S3.px());
            div()
                .relative()
                .ml(Space::S6.px())
                .child(dot)
                .child(hint(t(cx, m, &[])))
        });
        let notes = disclosure("connection-privacy-limits-toggle")
            .label(t(
                cx,
                studio::PROJECT_CONNECTION_DIALOG_PRIVACY_LIMITS_LABEL,
                &[],
            ))
            .open(self.privacy.limits_open)
            .on_toggle(move |open, window, cx| toggle(&open, window, cx))
            .child(mark(
                "connection-privacy-enforce-masking",
                column(Space::S2).children(lines),
            ));
        mark("connection-privacy-limits", div().child(notes)).into_any_element()
    }
}
