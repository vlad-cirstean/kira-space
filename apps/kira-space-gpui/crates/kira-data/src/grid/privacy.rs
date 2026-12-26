//! Mask preview: the connection's rules, the shown text and the header's "sensitive" submenu.

use kira_core::view::dialog_host::run_later;
use kira_query::error::error_text;
use std::collections::HashMap;
use std::rc::Rc;

use gpui::{Context, Task, Window};
use kira_core::dialogs::context_menu::{Entry, MenuItem, RadioOption, RadioRow};
use kira_i18n::messages::catalog::{common, studio};
use kira_query::client;
use kira_studio::mask::{self, MaskKind, MaskingRule};
use kira_wire::bridge::{
    MASK_RULES_SERVICE_CORRELATION_KEY, MASK_RULES_SERVICE_DELETE, MASK_RULES_SERVICE_LIST,
    MASK_RULES_SERVICE_UPSERT, MaskRulesChangedEvent, MaskRulesDeleteArgs, MaskRulesListArgs,
    MaskRulesUpsertArgs,
};
use kira_wire::model::{self, MaskRule, MaskRuleFields};

use super::DataView;
use crate::find;
use crate::view::say;

/// Rules fold by column name over every table, the strictest winning.
#[derive(Default)]
pub(crate) struct Masks {
    by_column: HashMap<String, MaskingRule>,
    key: Option<Vec<u8>>,
}

impl Masks {
    fn new(rules: &[MaskRule], key: Option<Vec<u8>>) -> Self {
        let mut by_column: HashMap<String, MaskingRule> = HashMap::new();
        for rule in rules {
            let bare = MaskingRule {
                kind: MaskKind::parse(&rule.kind.0),
                keep_hint: rule.keep_hint,
                correlate: rule.correlate,
            };
            by_column
                .entry(rule.column_name.to_lowercase())
                .and_modify(|held| *held = held.stricter(bare))
                .or_insert(bare);
        }
        Self { by_column, key }
    }

    pub(crate) fn covers(&self, column: &str) -> bool {
        self.by_column.contains_key(&column.to_lowercase())
    }

    /// The text to show for `value`, `None` when the column has no rule.
    pub(crate) fn apply(&self, column: &str, value: &str) -> Option<String> {
        let rule = *self.by_column.get(&column.to_lowercase())?;
        Some(mask::apply(rule, self.key.as_deref(), value))
    }
}

#[derive(Default)]
pub(crate) struct Privacy {
    rules: Vec<MaskRule>,
    /// `Some` while the preview is on.
    pub(crate) masks: Option<Rc<Masks>>,
    /// The key being fetched to turn the preview on, or to renew its masks.
    loading: Option<Task<()>>,
}

impl Privacy {
    pub(crate) fn has_rules(&self) -> bool {
        !self.rules.is_empty()
    }

    pub(crate) fn on(&self) -> bool {
        self.masks.is_some()
    }
}

fn bytes(hex: &str) -> Option<Vec<u8>> {
    let (pairs, _) = hex.as_bytes().as_chunks::<2>();
    let parsed: Option<Vec<u8>> = pairs
        .iter()
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok())
        .collect();
    parsed.filter(|key| !key.is_empty())
}

fn options() -> [(&'static str, model::MaskKind, kira_i18n::message::Message); 6] {
    use model::MaskKind as Wire;
    [
        ("mask-name", Wire::NAME, common::FIELD_NAME_LABEL),
        ("mask-email", Wire::EMAIL, common::FIELD_EMAIL_LABEL),
        ("mask-text", Wire::TEXT, common::FIELD_TEXT_LABEL),
        ("mask-number", Wire::NUMBER, common::FIELD_NUMBER_LABEL),
        ("mask-date", Wire::DATE, common::FIELD_DATE_LABEL),
        (
            "mask-redact",
            Wire::REDACT,
            studio::PROJECT_CONNECTION_DIALOG_REDACT_LABEL,
        ),
    ]
}

impl DataView {
    /// Reads the connection's rules; `then` runs once they are in.
    pub(super) fn load_rules(
        &mut self,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
    ) {
        let args = MaskRulesListArgs {
            connection_id: self.connection_id.clone(),
        };
        let call = client::call(MASK_RULES_SERVICE_LIST, (args,), cx);
        cx.spawn(async move |this, cx| {
            let reply = call.wait().await;
            this.update(cx, |view, cx| {
                match reply {
                    Ok(rules) => {
                        view.privacy.rules = rules;
                        then(view, cx);
                    }
                    Err(error) => view.privacy_failed(error_text(&error), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// A failed rule call leaves the preview as it is: turning it off would show raw values.
    fn privacy_failed(&mut self, error: String, cx: &mut Context<Self>) {
        self.edit.error = Some(error);
        cx.notify();
    }

    /// The rules changed here or in another window. New masks draw at once, under the held key
    /// unless it was regenerated, then the key is fetched again.
    pub(super) fn rules_changed(&mut self, event: MaskRulesChangedEvent, cx: &mut Context<Self>) {
        if event.connection_id != self.connection_id {
            return;
        }
        self.privacy.rules = event.rules;
        if let Some(held) = &self.privacy.masks {
            let key = held.key.clone().filter(|_| !event.key_regenerated);
            self.privacy.masks = Some(Rc::new(Masks::new(&self.privacy.rules, key)));
            find::rescan(self, cx);
            self.redraw(true, cx);
            self.show_masked(cx);
        }
        cx.notify();
    }

    /// Turns the preview on with the current rules and key.
    fn show_masked(&mut self, cx: &mut Context<Self>) {
        let args = MaskRulesListArgs {
            connection_id: self.connection_id.clone(),
        };
        let call = client::call(MASK_RULES_SERVICE_CORRELATION_KEY, (args,), cx);
        self.privacy.loading = Some(cx.spawn(async move |this, cx| {
            let reply = call.wait().await;
            this.update(cx, |view, cx| {
                view.privacy.loading = None;
                match reply {
                    // A value staged meanwhile must not be hidden behind a mask.
                    Ok(hex) if view.pending.is_empty() => {
                        let masks = Masks::new(&view.privacy.rules, bytes(&hex));
                        view.privacy.masks = Some(Rc::new(masks));
                        view.drop_editor(cx);
                        find::rescan(view, cx);
                        view.redraw(true, cx);
                    }
                    Ok(_) => {}
                    // Without its key the preview cannot be drawn: it turns off and says why.
                    Err(error) => {
                        if view.privacy.masks.take().is_some() {
                            find::rescan(view, cx);
                            view.redraw(true, cx);
                        }
                        view.privacy_failed(error_text(&error), cx);
                    }
                }
            })
            .ok();
        }));
    }

    pub(super) fn toggle_mask_preview(&mut self, cx: &mut Context<Self>) {
        let drawn = self.privacy.masks.take().is_some();
        // A second press before the key arrived takes the first one back.
        let asked = self.privacy.loading.take().is_some();
        if drawn {
            find::rescan(self, cx);
            self.redraw(true, cx);
        } else if !asked && self.pending.is_empty() {
            self.show_masked(cx);
        }
    }

    fn rule_of(&self, column: &str) -> Option<&MaskRule> {
        let lower = column.to_lowercase();
        let mut named = self
            .privacy
            .rules
            .iter()
            .filter(|r| r.column_name.to_lowercase() == lower);
        let first = named.clone().next();
        named.find(|r| r.table_name == "*").or(first)
    }

    fn mark_column(&mut self, column: &str, kind: model::MaskKind, cx: &mut Context<Self>) {
        let existing = self.rule_of(column);
        let fields = MaskRuleFields {
            table_name: existing.map_or_else(|| "*".to_owned(), |r| r.table_name.clone()),
            column_name: column.to_owned(),
            correlate: kind != model::MaskKind::NUMBER && kind != model::MaskKind::DATE,
            kind,
            keep_hint: true,
        };
        let args = MaskRulesUpsertArgs {
            connection_id: self.connection_id.clone(),
            fields,
        };
        let call = client::call(MASK_RULES_SERVICE_UPSERT, (args,), cx);
        cx.spawn(async move |this, cx| {
            let reply = call.wait().await;
            this.update(cx, |view, cx| match reply {
                Ok(_) => view.load_rules(cx, |view, cx| {
                    if view.pending.is_empty() {
                        view.show_masked(cx);
                    } else {
                        let why = say(studio::GRID_MENU_MARKED_SENSITIVE_ERROR, cx);
                        view.edit.error = Some(why.to_string());
                    }
                }),
                Err(error) => view.privacy_failed(error_text(&error), cx),
            })
            .ok();
        })
        .detach();
    }

    fn clear_column(&mut self, column: &str, cx: &mut Context<Self>) {
        let Some(id) = self.rule_of(column).map(|r| r.id.clone()) else {
            return;
        };
        let call = client::call(MASK_RULES_SERVICE_DELETE, (MaskRulesDeleteArgs { id },), cx);
        cx.spawn(async move |this, cx| {
            let reply = call.wait().await;
            this.update(cx, |view, cx| match reply {
                Ok(()) => view.load_rules(cx, |view, cx| {
                    if view.privacy.on() {
                        view.show_masked(cx);
                    }
                }),
                Err(error) => view.privacy_failed(error_text(&error), cx),
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn mask_submenu(
        &self,
        column: &str,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> MenuItem {
        let current = self.rule_of(column).map(|r| r.kind.0.to_string());
        let handle = window.window_handle();
        let view = cx.entity().downgrade();
        let option =
            |id: &'static str, value: Option<model::MaskKind>, label: gpui::SharedString| {
                let (view, column) = (view.clone(), column.to_owned());
                let entry = Entry {
                    id: id.into(),
                    label,
                    ..Entry::default()
                };
                let picked = value.clone();
                RadioRow::Option(Box::new(RadioOption {
                    entry,
                    value: value.map(|kind| kind.0.to_string().into()),
                    rerun: false,
                    run: Rc::new(move |cx| {
                        let (column, picked) = (column.clone(), picked.clone());
                        run_later(view.clone(), handle, cx, move |view, _, cx| match picked {
                            Some(kind) => view.mark_column(&column, kind, cx),
                            None => view.clear_column(&column, cx),
                        });
                    }),
                }))
            };
        let mut rows: Vec<RadioRow> = options()
            .into_iter()
            .map(|(id, kind, label)| option(id, Some(kind), say(label, cx)))
            .collect();
        rows.push(RadioRow::Separator);
        let none = say(studio::GRID_MENU_NOT_SENSITIVE_LABEL, cx);
        rows.push(option("mask-none", None, none));
        MenuItem::Submenu {
            entry: Entry {
                id: "mark-pii".into(),
                label: say(studio::GRID_MENU_MARK_SENSITIVE_LABEL, cx),
                icon: Some("shield".into()),
                ..Entry::default()
            },
            items: vec![MenuItem::Radio {
                id: "mask".into(),
                value: current.map(Into::into),
                items: rows,
            }],
        }
    }
}
