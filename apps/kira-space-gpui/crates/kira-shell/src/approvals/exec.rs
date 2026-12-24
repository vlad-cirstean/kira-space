//! What an exec card says beside its command: the typed fields and their notes, an outside
//! command's notes, and the response filter. Approve must not sit beside less than this.

use gpui::{
    AnyElement, App, IntoElement as _, ParentElement as _, SharedString, Styled as _, div, px,
};
use kira_core::approvals::Tone;
use kira_core::text::t;
use kira_i18n::messages::catalog::studio;
use kira_ui::mark::{mark, text};
use kira_ui::tokens::{colours, lengths};
use serde::Deserialize;

use super::card::{detail_row, tone_colour};

#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub(super) struct Token {
    text: String,
    join: bool,
}

#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub(super) struct Value {
    parts: Vec<Token>,
    note: String,
    tone: String,
}

#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub(super) struct Field {
    field: String,
    label: String,
    values: Vec<Value>,
}

/// The command as the backend parsed it.
#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub(super) struct View {
    pub(super) fields: Vec<Field>,
    pub(super) raw: String,
}

/// What one flag of an outside command does.
#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub(super) struct Note {
    pub(super) flag: String,
    pub(super) text: String,
    pub(super) tone: String,
}

/// The jq filter and the kept names the call carries.
#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub(super) struct Filter {
    pub(super) select: String,
    pub(super) keeps: Option<Vec<String>>,
}

fn tone(name: &str) -> (Tone, u8) {
    match name {
        "ok" => (Tone::Ok, 1),
        "warn" => (Tone::Warn, 2),
        "error" => (Tone::Error, 3),
        _ => (Tone::Neutral, 0),
    }
}

fn name_of(tone: Tone) -> &'static str {
    match tone {
        Tone::Ok => "ok",
        Tone::Warn | Tone::Caution => "warn",
        Tone::Error => "error",
        Tone::Neutral => "neutral",
    }
}

fn words(parts: &[Token]) -> String {
    let mut out = String::new();
    for (at, token) in parts.iter().enumerate() {
        if at > 0 && !token.join {
            out.push(' ');
        }
        out.push_str(&token.text);
    }
    out
}

fn toned(value: &str, note_tone: &str) -> gpui::Div {
    let line = div().min_w_0().child(text(value.to_owned()));
    match tone(note_tone).0 {
        Tone::Neutral => line.text_color(colours::FG_MUTED.hsla()),
        found => line.text_color(tone_colour(found).hsla()),
    }
}

fn field(prefix: &str, field: &Field) -> AnyElement {
    let worst = field
        .values
        .iter()
        .map(|value| tone(&value.tone))
        .max_by_key(|(_, rank)| *rank)
        .map_or(Tone::Neutral, |(tone, _)| tone);
    let lines = field.values.iter().map(|value| {
        let mut line = div().flex().flex_wrap().gap(px(lengths::S_4));
        if !value.parts.is_empty() {
            let shown = div().min_w_0().font_family("JetBrains Mono");
            line = line.child(shown.child(text(words(&value.parts))));
        }
        if !value.note.is_empty() {
            let note = mark(
                format!("{prefix}-field-note"),
                toned(&value.note, &value.tone),
            );
            line = line.child(note.data("tone", name_of(tone(&value.tone).0)));
        }
        line
    });
    let row = detail_row(field.label.clone(), div().flex().flex_col().children(lines));
    mark(format!("{prefix}-field-{}", field.field), row)
        .data("field", field.field.clone())
        .data("tone", name_of(worst))
        .into_any_element()
}

pub(super) fn fields(prefix: &str, fields: &[Field]) -> Option<AnyElement> {
    (!fields.is_empty()).then(|| {
        let rows = fields.iter().map(|one| field(prefix, one));
        let column = div().flex().flex_col().gap(px(lengths::S_1)).children(rows);
        mark(format!("{prefix}-fields"), column).into_any_element()
    })
}

/// The consequence notes of an outside command.
pub(super) fn notes(notes: &[Note], cx: &App) -> Option<AnyElement> {
    (!notes.is_empty()).then(|| {
        let lines = notes.iter().map(|note| {
            div()
                .flex()
                .gap(px(lengths::S_2))
                .child(
                    div()
                        .flex_none()
                        .font_family("JetBrains Mono")
                        .child(text(note.flag.clone())),
                )
                .child(toned(&note.text, &note.tone))
        });
        let row = detail_row(
            t(cx, studio::DB_MCP_APPROVAL_EXEC_NOTES_LABEL, &[]),
            div().flex().flex_col().children(lines),
        );
        mark("exec-approval-notes", row).into_any_element()
    })
}

/// The response filter as approved: what is kept, and what of the answer is selected.
pub(super) fn filter(prefix: &str, filter: &Filter, cx: &App) -> Option<AnyElement> {
    let keeps = filter.keeps.as_deref().unwrap_or_default().join(", ");
    if keeps.is_empty() && filter.select.is_empty() {
        return None;
    }
    let row = |testid: String, label: SharedString, value: String| {
        let value = div().font_family("JetBrains Mono").child(text(value));
        mark(testid, detail_row(label.into(), value)).into_any_element()
    };
    let mut column = div()
        .flex()
        .flex_col()
        .gap(px(lengths::S_1))
        .p(px(lengths::S_3))
        .border_1()
        .border_color(colours::BORDER.hsla())
        .rounded(px(lengths::S_1));
    if !keeps.is_empty() {
        let label = t(cx, studio::DB_MCP_APPROVAL_FILTER_KEEP_LABEL, &[]);
        column = column.child(row(format!("{prefix}-approval-keeps"), label.into(), keeps));
    }
    if !filter.select.is_empty() {
        let label = t(cx, studio::DB_MCP_APPROVAL_FILTER_SELECT_LABEL, &[]);
        column = column.child(row(
            format!("{prefix}-approval-select"),
            label.into(),
            filter.select.clone(),
        ));
    }
    Some(mark(format!("{prefix}-approval-box-select"), column).into_any_element())
}
