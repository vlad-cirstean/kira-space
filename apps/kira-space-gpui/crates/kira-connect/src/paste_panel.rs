//! A box to paste a block of credentials into, and what was read from it. The text lives only here;
//! a password is drawn only when asked for.

use std::rc::Rc;
use std::time::Duration;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    MouseButton, ParentElement as _, Render, SharedString, Styled as _, Subscription, Window, div,
    px, relative,
};
use gpui_component::input::{InputEvent, Paste as PasteAction, Textarea, TextareaState};
use kira_core::text::t;
use kira_i18n::Arg;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::connections::paste::{Candidate, Field, Label, Paste, Value, parse};
use kira_ui::controls::{
    AlertVariant, BadgeVariant, ButtonSize, ButtonVariant, action_button, alert, badge,
};
use kira_ui::forms::{ToggleItem, toggle_group};
use kira_ui::mark::{mark, text};
use kira_ui::style::KiraStyle as _;
use kira_ui::style::TextSize;
use kira_ui::timer::Debounce;
use kira_ui::tokens::{colours, lengths};

/// How long typed text rests before it is read; a paste is read at once.
const PARSE_DELAY: Duration = Duration::from_millis(250);
const BULLETS: &str = "••••••••";
/// The fields an update of credentials takes.
const ALLOWED: [Field; 2] = [Field::Username, Field::Password];

/// The username and password chosen, once.
pub(crate) type Apply = Rc<dyn Fn(Option<String>, Option<String>, &mut App)>;

fn field_label(field: Field) -> Message {
    match field {
        Field::Host => studio::PROJECT_CONNECTION_DIALOG_HOST_LABEL,
        Field::Port => common::PORT_LABEL,
        Field::Database => studio::PROJECT_CONNECTION_DIALOG_DATABASE_LABEL,
        Field::Username => common::USER_LABEL,
        Field::Password => studio::PROJECT_CONNECTION_DIALOG_PASSWORD_LABEL,
        Field::Region => studio::PROJECT_CONNECTION_DIALOG_REGION_LABEL,
        Field::Profile => studio::PROJECT_CREDENTIAL_PASTE_FIELD_AWS_PROFILE_LABEL,
        Field::AuthSource => studio::PROJECT_CREDENTIAL_PASTE_FIELD_AUTH_SOURCE_LABEL,
    }
}

fn field_id(field: Field) -> &'static str {
    match field {
        Field::Host => "host",
        Field::Port => "port",
        Field::Database => "database",
        Field::Username => "username",
        Field::Password => "password",
        Field::Region => "region",
        Field::Profile => "profile",
        Field::AuthSource => "authSource",
    }
}

fn written(label: Label<'_>, cx: &App) -> String {
    match label {
        Label::Written(text) => text.to_owned(),
        Label::Named(message) => t(cx, message, &[]),
    }
}

fn shown(field: Field, candidate: &Candidate, reveal: bool) -> &str {
    match &candidate.value {
        Value::Plain(text) if field != Field::Password => text,
        Value::Plain(text) if reveal => text,
        Value::Hidden(secret) if reveal => secret.expose(),
        _ => BULLETS,
    }
}

pub(crate) struct PastePanel {
    kind: String,
    input: Entity<TextareaState>,
    show_text: bool,
    show_password: bool,
    read: Option<Paste>,
    /// The chosen candidate of each field that has been picked.
    picks: Vec<(Field, usize)>,
    /// The next change is a paste.
    pasted: bool,
    wait: Debounce<Self>,
    apply: Apply,
    _subscription: Subscription,
}

impl PastePanel {
    pub(crate) fn new(
        kind: String,
        apply: Apply,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| TextareaState::new(window, cx));
        let subscription = cx.subscribe(&input, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                if std::mem::take(&mut this.pasted) {
                    this.parse_now(cx);
                } else {
                    this.wait.call(cx, Self::parse_now);
                }
                cx.notify();
            }
        });
        input.update(cx, |input, cx| input.focus(window, cx));
        Self {
            kind,
            input,
            show_text: false,
            show_password: false,
            read: None,
            picks: Vec::new(),
            pasted: false,
            wait: Debounce::new(PARSE_DELAY),
            apply,
            _subscription: subscription,
        }
    }

    fn parse_now(&mut self, cx: &mut Context<Self>) {
        self.picks.clear();
        self.reread(cx);
    }

    fn reread(&mut self, cx: &mut Context<Self>) {
        let value = self.input.read(cx).value();
        self.read = (!value.is_empty()).then(|| parse(&value, &self.kind));
        cx.notify();
    }

    fn pick(&self, field: Field, count: usize) -> usize {
        self.picks
            .iter()
            .find(|(held, _)| *held == field)
            .map_or(0, |(_, at)| *at)
            .min(count.saturating_sub(1))
    }

    fn rows(&self) -> Vec<(Field, &[Candidate])> {
        let Some(read) = &self.read else {
            return Vec::new();
        };
        ALLOWED
            .iter()
            .map(|&field| (field, read.candidates(field)))
            .filter(|(_, list)| !list.is_empty())
            .collect()
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        let mut values = [None, None];
        for (slot, field) in values.iter_mut().zip(ALLOWED) {
            let count = self.read.as_ref().map_or(0, |r| r.candidates(field).len());
            let at = self.pick(field, count);
            let Some(read) = &mut self.read else { return };
            let chosen = read
                .fields
                .iter_mut()
                .find(|(held, _)| *held == field)
                .and_then(|(_, list)| list.get_mut(at));
            *slot = chosen.map(|candidate| match &mut candidate.value {
                Value::Plain(text) => text.clone(),
                Value::Hidden(secret) => secret.take(),
            });
        }
        self.show_password = false;
        // The password was taken out; a retry reads the text again, keeping the choices.
        self.reread(cx);
        let [username, password] = values;
        let apply = self.apply.clone();
        cx.defer(move |cx| apply(username, password, cx));
    }

    fn password_eye(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let toggle = cx.listener(|this, _: &(), _, cx| {
            this.show_password = !this.show_password;
            cx.notify();
        });
        action_button("paste-credentials-toggle-password")
            .name(t(
                cx,
                if self.show_password {
                    studio::PROJECT_CONNECTION_DIALOG_HIDE_PASSWORD_LABEL
                } else {
                    studio::PROJECT_CONNECTION_DIALOG_SHOW_PASSWORD_LABEL
                },
                &[],
            ))
            .icon(if self.show_password {
                "eye-closed"
            } else {
                "eye"
            })
            .variant(ButtonVariant::Ghost)
            .size(ButtonSize::KiraIcon)
            .on_press(move |window, cx| toggle(&(), window, cx))
    }

    fn input_box(&self, cx: &mut Context<Self>) -> AnyElement {
        let value = self.input.read(cx).value();
        let focus = self.input.read(cx).presentation().focus_handle().clone();
        let hidden = !self.show_text && !value.is_empty();
        let bullets: Vec<String> = if hidden {
            // The input still shapes its text under the cover. A no-op outside spec builds, which
            // keep it out of every mark.
            kira_ui::mark::painted(&value);
            value
                .split('\n')
                .map(|line| "•".repeat(line.chars().count()))
                .collect()
        } else {
            Vec::new()
        };
        // Drawn here, not by the input: the mark over it must be the one that records the words.
        let example = value
            .is_empty()
            .then(|| t(cx, studio::PROJECT_CREDENTIAL_PASTE_INPUT_EXAMPLE, &[]));
        let marked_value: SharedString = if hidden {
            bullets.join("\n").into()
        } else {
            value
        };
        let area = div()
            .relative()
            .h(px(112.0))
            .border_1()
            .radius_sm()
            .border_color(colours::BORDER.hsla())
            .capture_action(cx.listener(|this, _: &PasteAction, _, _| this.pasted = true))
            // The input is shorter than the box: a press anywhere in it still types there.
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.input.update(cx, |input, cx| input.focus(window, cx));
                    window.prevent_default();
                }),
            )
            .child(
                Textarea::new(&self.input)
                    .text_size(TextSize::Md.size())
                    .appearance(false)
                    .h(relative(1.0)),
            )
            .child(kira_ui::mark::field_text(&self.input))
            .when_some(example, |el, example| {
                let lines = example
                    .split('\n')
                    .map(|line| div().child(text(line.to_owned())));
                el.child(
                    div()
                        .absolute()
                        .inset_0()
                        .overflow_hidden()
                        .px(px(lengths::S_3))
                        .py(px(lengths::S_2))
                        .text_color(colours::FG_MUTED.hsla())
                        .children(lines.collect::<Vec<_>>()),
                )
            })
            // Covers the typed text; it takes no click, so the input under it keeps the caret.
            .when(hidden, |el| {
                el.child(
                    div()
                        .absolute()
                        .inset_0()
                        .overflow_hidden()
                        .px(px(lengths::S_3))
                        .py(px(lengths::S_2))
                        .bg(colours::BG_INPUT.hsla())
                        .children(bullets.into_iter().map(|line| div().child(text(line)))),
                )
            });
        mark("paste-credentials-input", area)
            .text_input(marked_value)
            .masked(hidden)
            .focus(&focus)
            .into_any_element()
    }

    fn found(&self, cx: &mut Context<Self>) -> AnyElement {
        let rows = self.rows();
        let mut view = div().flex().flex_col().gap(px(lengths::S_2));
        for (field, list) in rows {
            let at = self.pick(field, list.len());
            let chosen = &list[at];
            let mut row = div().flex().items_center().gap(px(lengths::S_2)).child(
                div()
                    .w(px(120.0))
                    .text_color(colours::FG_MUTED.hsla())
                    .child(text(t(cx, field_label(field), &[]))),
            );
            if list.len() > 1 {
                let items = list
                    .iter()
                    .enumerate()
                    .map(|(index, candidate)| ToggleItem {
                        value: index.to_string().into(),
                        label: format!(
                            "{} ({})",
                            shown(field, candidate, self.show_password),
                            written(candidate.label(), cx)
                        )
                        .into(),
                        icon: None,
                    })
                    .collect();
                let this = cx.entity().downgrade();
                row = row.child(
                    toggle_group(
                        format!("paste-credentials-pick-{}", field_id(field)),
                        items,
                        vec![at.to_string().into()],
                    )
                    .on_change(move |values, _, cx| {
                        let Some(index) = values.first().and_then(|v| v.parse().ok()) else {
                            return;
                        };
                        this.update(cx, |this, cx| {
                            this.picks.retain(|(held, _)| *held != field);
                            this.picks.push((field, index));
                            cx.notify();
                        })
                        .ok();
                    }),
                );
            } else {
                row = row
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(text(shown(field, chosen, self.show_password).to_owned())),
                    )
                    .child(
                        div()
                            .text_color(colours::FG_MUTED.hsla())
                            .child(text(written(chosen.label(), cx))),
                    );
            }
            if chosen.guessed {
                row = row.child(
                    badge(format!("paste-credentials-guessed-{}", field_id(field)))
                        .variant(BadgeVariant::Warn)
                        .label(t(cx, studio::PROJECT_CREDENTIAL_PASTE_GUESSED_LABEL, &[])),
                );
            }
            if field == Field::Password {
                row = row.child(self.password_eye(cx));
            }
            view = view.child(mark(
                format!("paste-credentials-row-{}", field_id(field)),
                row,
            ));
        }
        view.into_any_element()
    }

    /// What the text held besides the fields taken, and what could not be used.
    fn remarks(&self, read: &Paste, cx: &App) -> Vec<AnyElement> {
        let muted = || div().text_color(colours::FG_MUTED.hsla());
        let mut out = Vec::new();
        let also: Vec<String> = read
            .fields
            .iter()
            .filter(|(field, _)| !ALLOWED.contains(field))
            .map(|(field, _)| t(cx, field_label(*field), &[]).to_lowercase())
            .collect();
        if !also.is_empty() {
            let hint = t(
                cx,
                studio::PROJECT_CREDENTIAL_PASTE_ALSO_FOUND_HINT,
                &[("fields", also.join(", ").into())],
            );
            out.push(
                mark("paste-credentials-also-found", muted().child(text(hint))).into_any_element(),
            );
        }
        if !read.notes.is_empty() || read.unrecognised > 0 {
            let mut notes = muted()
                .flex()
                .flex_col()
                .children(read.notes.iter().map(|note| {
                    let line =
                        format!("{}: {}", written(note.label(), cx), t(cx, note.reason, &[]));
                    div().child(text(line))
                }));
            if read.unrecognised > 0 {
                let count = i64::try_from(read.unrecognised).unwrap_or(i64::MAX);
                let line = t(
                    cx,
                    studio::PROJECT_CREDENTIAL_PASTE_UNRECOGNISED_BODY,
                    &[("count", Arg::Count(count))],
                );
                notes = notes.child(div().child(text(line)));
            }
            out.push(mark("paste-credentials-notes", notes).into_any_element());
        }
        out
    }
}

impl Render for PastePanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let toggle = cx.listener(|this, _: &(), _, cx| {
            this.show_text = !this.show_text;
            cx.notify();
        });
        let eye = action_button("paste-credentials-toggle-text")
            .name(t(
                cx,
                if self.show_text {
                    studio::PROJECT_CREDENTIAL_PASTE_HIDE_TEXT_TOOLTIP
                } else {
                    studio::PROJECT_CREDENTIAL_PASTE_SHOW_TEXT_TOOLTIP
                },
                &[],
            ))
            .icon(if self.show_text { "eye-closed" } else { "eye" })
            .variant(ButtonVariant::Ghost)
            .size(ButtonSize::KiraIcon)
            .on_press(move |window, cx| toggle(&(), window, cx));
        let heading = t(cx, studio::PROJECT_CREDENTIAL_PASTE_HEADING_LABEL, &[]);
        let mut view = div()
            .flex()
            .flex_col()
            .gap(px(lengths::S_2))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(text(heading))
                    .child(eye),
            )
            .child(self.input_box(cx));
        let no_rows = self.rows().is_empty();
        if let Some(read) = &self.read {
            if read.too_long {
                view = view.child(mark(
                    "paste-credentials-too-long",
                    alert(AlertVariant::Info).child(text(t(
                        cx,
                        studio::PROJECT_CREDENTIAL_PASTE_TOO_LONG_ERROR,
                        &[],
                    ))),
                ));
            }
            if no_rows && !read.too_long {
                view = view.child(mark(
                    "paste-credentials-empty",
                    div().text_color(colours::FG_MUTED.hsla()).child(text(t(
                        cx,
                        studio::PROJECT_CREDENTIAL_PASTE_EMPTY_EMPTY,
                        &[],
                    ))),
                ));
            }
        }
        view = view.child(self.found(cx));
        if let Some(read) = &self.read {
            view = view.children(self.remarks(read, cx));
        }
        let apply = cx.listener(|this, _: &(), _, cx| this.submit(cx));
        let view = view.child(
            div().flex().justify_end().child(
                action_button("paste-credentials-apply")
                    .label(t(cx, common::ACTION_APPLY_LABEL, &[]))
                    .variant(ButtonVariant::DialogPrimary)
                    .size(ButtonSize::KiraLg)
                    .disabled(no_rows)
                    .on_press(move |window, cx| apply(&(), window, cx)),
            ),
        );
        mark("paste-credentials-panel", view)
    }
}
