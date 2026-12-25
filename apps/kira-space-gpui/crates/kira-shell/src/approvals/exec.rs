//! The exec card's payload, its outside notes and its response filter.

use gpui::{AnyElement, App, IntoElement as _, ParentElement as _, SharedString, Styled as _, div};
use kira_core::approvals::Tone;
use kira_core::text::t;
use kira_core::view::approval::{boxed, detail_row, tone_colour};
use kira_i18n::messages::catalog::studio;
use kira_ui::controls::data_text;
use kira_ui::icon::icon;
use kira_ui::mark::{mark, text};
use kira_ui::scale::Space;
use kira_ui::style::KiraStyle as _;
use kira_ui::tokens::{colours, lengths};
use serde::Deserialize;

#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub(super) struct Token {
    pub(super) text: String,
    pub(super) join: bool,
    pub(super) wrap: bool,
    pub(super) kind: String,
}

#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub(super) struct Value {
    pub(super) parts: Vec<Token>,
    pub(super) note: String,
    pub(super) tone: String,
}

#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub(super) struct Field {
    pub(super) field: String,
    pub(super) label: String,
    pub(super) group: String,
    pub(super) shape: String,
    pub(super) values: Vec<Value>,
}

/// The command as the backend parsed it.
#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub(super) struct View {
    pub(super) fields: Vec<Field>,
    pub(super) tokens: Vec<Token>,
    pub(super) raw: String,
}

/// What one flag of an outside command does.
#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub(super) struct Note {
    pub(super) flag: String,
    pub(super) text: String,
    pub(super) tone: String,
    /// The flag as written, to mark its raw line.
    pub(super) arg: String,
}

/// The jq filter and the kept names the call carries.
#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub(super) struct Filter {
    pub(super) select: String,
    pub(super) keeps: Option<Vec<String>>,
}

/// The tone a payload names, and how bad it is.
pub(super) fn tone(name: &str) -> (Tone, u8) {
    match name {
        "ok" => (Tone::Ok, 1),
        "warn" => (Tone::Warn, 2),
        "error" => (Tone::Error, 3),
        _ => (Tone::Neutral, 0),
    }
}

pub(super) fn glyph(tone: Tone) -> &'static str {
    match tone {
        Tone::Ok => "pass",
        Tone::Warn | Tone::Caution => "warning",
        Tone::Error => "error",
        Tone::Neutral => "info",
    }
}

fn toned(value: &str, note_tone: &str) -> gpui::Div {
    let line = div().min_w_0().child(text(value.to_owned()));
    match tone(note_tone).0 {
        Tone::Neutral => line.text_color(colours::FG_MUTED.hsla()),
        found => line.text_color(tone_colour(found).hsla()),
    }
}

/// The consequence notes of an outside command.
pub(super) fn notes(notes: &[&Note], cx: &App) -> Option<AnyElement> {
    (!notes.is_empty()).then(|| {
        let lines = notes.iter().map(|note| {
            let line = div()
                .flex()
                .gap_by(Space::S2)
                .child(icon(glyph(tone(&note.tone).0)).size(lengths::T_MD))
                .child(
                    div()
                        .flex_none()
                        .font_data()
                        .text_color(colours::SYNTAX_NAME.hsla())
                        .child(text(note.flag.clone())),
                )
                .child(toned(&note.text, &note.tone));
            mark("exec-approval-note", line).role(gpui::Role::Paragraph, note.text.clone())
        });
        let row = detail_row(
            t(cx, studio::DB_MCP_APPROVAL_EXEC_NOTES_LABEL, &[]),
            kira_ui::column(Space::S0).children(lines),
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
        let value = data_text(value);
        detail_row(label.into(), mark(testid, value)).into_any_element()
    };
    let mut column = div();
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
    Some(boxed(format!("{prefix}-approval-box-select"), column))
}
