//! What one command does: a field per concern, its notes beside it, and the exact command.

use kira_ui::column;
use kira_ui::controls::data_text;
use kira_ui::controls::inked;
use kira_ui::grow;
use kira_ui::scale;
use kira_ui::scale::Height;
use kira_ui::scale::IconSize;
use kira_ui::scale::Space;
use kira_ui::style::{KiraStyle as _, TextSize};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, ClipboardItem, Context, IntoElement, ParentElement as _, Pixels,
    Render, SharedString, Styled as _, TextRun, Window, canvas, div, point, px,
};
use kira_core::approvals::Tone;
use kira_core::text::t;
use kira_core::view::approval::tone_colour;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, studio};
use kira_ui::controls::disclosure;
use kira_ui::controls::{BadgeVariant, badge};
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button};
use kira_ui::icon::icon;
use kira_ui::mark::{mark, text};
use kira_ui::overlay::popover::point_popover;
use kira_ui::tokens::{colours, lengths};

use super::exec::{self, Field, Note, Token, View};
use super::exec_glyphs::{action_icon, field_icon};
use super::exec_value::{tokens, value};

const FOLD_AFTER: usize = 6;

type Bounded = Rc<RefCell<HashMap<String, Bounds<Pixels>>>>;

pub(super) struct ExecCard {
    /// Start of every mark: a review shows the same card under its own.
    pub(super) prefix: &'static str,
    outside: bool,
    effect: String,
    view: View,
    raw: String,
    notes: Vec<Note>,
    expanded: HashSet<String>,
    raw_open: bool,
    narrow: bool,
    /// The widest caption, measured as the card draws.
    caption_w: f32,
    note_open: Option<String>,
    triggers: Bounded,
}

/// The worst tone of a field's values.
fn worst(field: &Field) -> (Tone, &str) {
    field
        .values
        .iter()
        .max_by_key(|v| exec::tone(&v.tone).1)
        .map_or((Tone::Neutral, "neutral"), |v| {
            let (found, rank) = exec::tone(&v.tone);
            (found, if rank == 0 { "neutral" } else { &v.tone })
        })
}

fn words_of(field: &Field) -> Vec<String> {
    field
        .values
        .first()
        .map(|v| v.parts.iter().map(|p| p.text.clone()).collect())
        .unwrap_or_default()
}

fn pill_label(group: &str) -> Message {
    match group {
        "target" => common::FIELD_SCOPE_LABEL,
        "effect" => studio::SETTINGS_EXEC_RULE_EFFECTS_LABEL,
        "environment" => studio::DB_MCP_APPROVAL_EXEC_RUNTIME_LABEL,
        "storage" => studio::DB_MCP_APPROVAL_EXEC_STORAGE_LABEL,
        "output" => studio::DB_MCP_APPROVAL_EXEC_DISPLAY_LABEL,
        _ => studio::DB_MCP_APPROVAL_EXEC_OPTIONS_LABEL,
    }
}

/// The width of `words` as a caption draws them.
fn caption_width(words: String, window: &mut Window) -> f32 {
    let run = TextRun {
        len: words.len(),
        font: window.text_style().font(),
        color: colours::FG_MUTED.hsla(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let size = TextSize::Sm.size();
    let shaped = window
        .text_system()
        .shape_line(words.into(), size, &[run], None);
    f32::from(shaped.width).ceil()
}

/// The caption and icon columns of one row, then its value column. `width` is the widest
/// caption's, so the columns line up and take no more.
fn row(
    width: f32,
    caption: Option<AnyElement>,
    glyph: Option<AnyElement>,
    cell: AnyElement,
) -> gpui::Div {
    let caption = div()
        .flex()
        .justify_end()
        .flex_none()
        .w(px(width))
        .text_scale(TextSize::Sm)
        .text_color(colours::FG_MUTED.hsla())
        .children(caption);
    let glyph = kira_ui::row(Space::S0)
        .justify_center()
        .flex_none()
        .w(px(scale::EXEC_ICON))
        .tall(Height::ControlSm)
        .children(glyph);
    kira_ui::row(Space::S2)
        .items_start()
        .child(caption)
        .child(glyph)
        .child(grow().child(cell))
}

/// The raw view's lines: a new one starts at each token the backend marked `wrap`.
fn raw_lines(all: &[Token]) -> Vec<&[Token]> {
    let mut out = Vec::new();
    let mut from = 0;
    for at in 1..all.len() {
        if all[at].wrap {
            out.push(&all[from..at]);
            from = at;
        }
    }
    if from < all.len() {
        out.push(&all[from..]);
    }
    out
}

impl ExecCard {
    pub(super) fn new(
        outside: bool,
        effect: String,
        view: View,
        raw: String,
        notes: Vec<Note>,
    ) -> Self {
        Self {
            prefix: "exec-approval",
            outside,
            effect,
            view,
            raw,
            notes,
            expanded: HashSet::new(),
            raw_open: false,
            narrow: false,
            caption_w: 0.0,
            note_open: None,
            triggers: Bounded::default(),
        }
    }

    /// The note of one line, or below `scale::NOTES_FIT_W` the button that shows it.
    fn note(&self, key: &str, words: &str, tone: &str, cx: &mut Context<Self>) -> AnyElement {
        let found = exec::tone(tone).0;
        let body = kira_ui::row(Space::S1)
            .items_start()
            .text_color(colours::FG_MUTED.hsla())
            .child(
                icon(exec::glyph(found))
                    .sized(IconSize::Xs)
                    .ink(tone_colour(found).hsla()),
            )
            .child(grow().child(text(words.to_owned())));
        // Kept in the tree when narrow, so a reader of the card still finds the words.
        let body = if self.narrow {
            body.w(px(0.0)).h(px(0.0)).overflow_hidden()
        } else {
            body.flex_none()
                .w(px(scale::EXEC_NOTE_W))
                .ml(px(scale::EXEC_NOTE_GAP))
        };
        let note = mark(format!("{}-field-note", self.prefix), body).data("tone", tone.to_owned());
        if !self.narrow {
            return note.into_any_element();
        }
        let (open, at, key) = (cx.weak_entity(), self.triggers.clone(), key.to_owned());
        let stored = key.clone();
        let button = action_button(format!("{}-note-trigger", self.prefix))
            .focus_key(format!("note-{key}"))
            .icon(exec::glyph(found))
            .name(t(cx, studio::DB_MCP_APPROVAL_EXEC_NOTE_LABEL, &[]))
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::KiraIcon)
            .on_press(move |_, cx| {
                open.update(cx, |card, cx| {
                    card.note_open = Some(key.clone());
                    cx.notify();
                })
                .ok();
            });
        let holder = div()
            .flex_none()
            .ml(Space::S3.px())
            .on_children_prepainted(move |bounds, _, _| {
                if let Some(first) = bounds.first() {
                    at.borrow_mut().insert(stored.clone(), *first);
                }
            })
            .child(button);
        div()
            .flex()
            .flex_none()
            .child(note)
            .child(holder)
            .into_any_element()
    }

    /// Lines without a note leave the notes column free, so every value ends at one edge.
    fn note_space(&self) -> Option<gpui::Div> {
        let noted = !self.notes.is_empty()
            || self
                .view
                .fields
                .iter()
                .any(|f| f.values.iter().any(|v| !v.note.is_empty()));
        (noted && !self.narrow).then(|| {
            div()
                .flex_none()
                .w(px(scale::EXEC_NOTE_W))
                .ml(px(scale::EXEC_NOTE_GAP))
        })
    }

    fn popover(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let key = self.note_open.as_ref()?;
        let found = self.note_text(key)?;
        let at = self.triggers.borrow().get(key).copied()?;
        let close = cx.weak_entity();
        let popover = point_popover(
            format!("{}-note-popover", self.prefix),
            point(at.left(), at.bottom()),
        )
        .on_close(move |_, cx| {
            close
                .update(cx, |card, cx| {
                    card.note_open = None;
                    cx.notify();
                })
                .ok();
        })
        .child(div().pad(Space::S3).child(text(found)));
        Some(popover.into_any_element())
    }

    /// The words behind a note key: `field/<id>/<line>` or `raw/<line>`.
    fn note_text(&self, key: &str) -> Option<String> {
        let mut parts = key.split('/');
        if parts.next()? == "raw" {
            let line: usize = parts.next()?.parse().ok()?;
            let lines = raw_lines(&self.view.tokens);
            return self.attach(&lines).0.get(&line).map(|n| n.text.clone());
        }
        let id = parts.next()?;
        let line: usize = parts.next()?.parse().ok()?;
        let field = self.view.fields.iter().find(|f| f.field == id)?;
        let noted = field
            .values
            .iter()
            .filter(|v| !v.parts.is_empty())
            .nth(line);
        noted
            .or_else(|| field.values.iter().find(|v| !v.note.is_empty()))
            .map(|v| v.note.clone())
    }

    fn headline(&self) -> Option<AnyElement> {
        let action = self.view.fields.iter().find(|f| f.group == "action");
        let mut subjects = self.view.fields.iter().filter(|f| f.group == "subject");
        let first = subjects.next();
        if action.is_none() && first.is_none() {
            return None;
        }
        let words = action.map(words_of).unwrap_or_default();
        let mut line = kira_ui::data_line(Space::S4)
            .flex_wrap()
            .gap_y(Space::S1.px());
        if let Some(action) = action {
            let (tone, name) = match self.effect.as_str() {
                "read" => (Tone::Ok, "ok"),
                "destructive" => (Tone::Error, "error"),
                _ => (Tone::Warn, "warn"),
            };
            let picture = icon(action_icon(&words, &self.effect))
                .size(scale::EXEC_ICON)
                .ink(tone_colour(tone).hsla());
            let said = div().medium().child(text(words.join(" ")));
            let said = kira_ui::row(Space::S2)
                .child(picture)
                .child(mark("exec-action-words", said).font_data());
            line = line.child(
                mark(format!("{}-field-action", self.prefix), said)
                    .data("field", action.field.clone())
                    .data("tone", name),
            );
        }
        for field in first.into_iter().chain(subjects) {
            let mut subject = kira_ui::row(Space::S2).flex_wrap();
            if field.shape != "kind" {
                let name = field_icon(&field.field, &field.shape, &words, false);
                subject = subject.child(icon(name).sized(IconSize::Sm));
            }
            let values = field
                .values
                .iter()
                .map(|v| value(v, &field.shape, &field.field));
            let testid = SharedString::from(format!("{}-field-{}", self.prefix, field.field));
            line = line
                .child(mark(testid, subject.children(values)).data("field", field.field.clone()));
        }
        let cell = mark(format!("{}-headline", self.prefix), line).into_any_element();
        // The action's icon sits in the icon column, so the headline starts there.
        let caption = div().flex_none().w(px(self.caption_w));
        let line = div()
            .flex()
            .gap_by(Space::S2)
            .child(caption)
            .child(grow().child(cell));
        Some(line.into_any_element())
    }

    fn caption(&self, words: String) -> AnyElement {
        mark(format!("{}-caption", self.prefix), div().child(text(words))).into_any_element()
    }

    fn valued(&self, field: &Field, verbs: &[String], cx: &mut Context<Self>) -> AnyElement {
        let lines: Vec<_> = field
            .values
            .iter()
            .filter(|v| !v.parts.is_empty())
            .collect();
        let open = self.expanded.contains(&field.field);
        let shown = if open { lines.len() } else { FOLD_AFTER };
        let mut column = column(Space::S1);
        for (at, v) in lines.iter().take(shown).enumerate() {
            let mut line =
                div()
                    .flex()
                    .items_start()
                    .child(div().flex().flex_1().min_w_0().child(value(
                        v,
                        &field.shape,
                        &field.field,
                    )));
            if !v.note.is_empty() {
                let key = format!("field/{}/{at}", field.field);
                line = line.child(self.note(&key, &v.note, &v.tone, cx));
            } else {
                line = line.children(self.note_space());
            }
            column = column.child(mark(format!("{}-line", self.prefix), line));
        }
        if lines.len() > FOLD_AFTER {
            column = column.child(div().flex().child(self.fold(&field.field, open, cx)));
        }
        let testid = SharedString::from(format!("{}-field-{}", self.prefix, field.field));
        let cell = mark(testid, column)
            .data("field", field.field.clone())
            .data("tone", worst(field).1.to_owned());
        let picture = field_icon(&field.field, &field.shape, verbs, false);
        let glyph = icon(picture)
            .sized(IconSize::Sm)
            .ink(tone_colour(worst(field).0).hsla());
        let glyph = mark("field-term-icon", div().child(glyph));
        row(
            self.caption_w,
            Some(self.caption(field.label.clone())),
            Some(glyph.into_any_element()),
            cell.into_any_element(),
        )
        .into_any_element()
    }

    fn fold(&self, field: &str, open: bool, cx: &mut Context<Self>) -> AnyElement {
        let words = if open {
            common::ACTION_SHOW_LESS_LABEL
        } else {
            common::ACTION_SHOW_MORE_LABEL
        };
        let (card, field) = (cx.weak_entity(), field.to_owned());
        action_button(format!("{}-field-toggle", self.prefix))
            .focus_key(format!("fold-{field}"))
            .label(t(cx, words, &[]))
            .variant(ButtonVariant::Link)
            .on_press(move |_, cx| {
                card.update(cx, |card, cx| {
                    if !card.expanded.remove(&field) {
                        card.expanded.insert(field.clone());
                    }
                    cx.notify();
                })
                .ok();
            })
            .into_any_element()
    }

    /// Fields with no value, as pills; a noted pill takes its own line.
    fn pills(
        &self,
        group: &str,
        fields: &[&Field],
        verbs: &[String],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let note_of = |f: &Field| {
            f.values
                .iter()
                .find(|v| !v.note.is_empty())
                .map(|v| v.note.clone())
        };
        let mut lines: Vec<(Vec<&Field>, Option<String>)> = Vec::new();
        for field in fields {
            let note = note_of(field);
            match lines.last_mut() {
                Some((line, None)) if note.is_none() => line.push(field),
                _ => lines.push((vec![field], note)),
            }
        }
        let mut column = column(Space::S1);
        for (line, note) in lines {
            let pills = line.iter().map(|f| {
                let (tone, name) = worst(f);
                let variant = match tone {
                    Tone::Ok => BadgeVariant::Ok,
                    Tone::Warn | Tone::Caution => BadgeVariant::Warn,
                    Tone::Error => BadgeVariant::Error,
                    Tone::Neutral => BadgeVariant::Default,
                };
                badge(format!("{}-field-{}", self.prefix, f.field))
                    .variant(variant)
                    .icon(field_icon(&f.field, &f.shape, verbs, true))
                    .attr("field", f.field.clone())
                    .attr("tone", name.to_owned())
                    .label(f.label.clone())
            });
            let mut row = div().flex().items_start().child(
                div()
                    .flex()
                    .flex_1()
                    .flex_wrap()
                    .min_w_0()
                    .gap_by(Space::S1)
                    .children(pills),
            );
            if let (Some(words), Some(first)) = (note, line.first()) {
                let key = format!("field/{}/0", first.field);
                row = row.child(self.note(&key, &words, worst(first).1, cx));
            } else {
                row = row.children(self.note_space());
            }
            column = column.child(mark(format!("{}-line", self.prefix), row));
        }
        let testid = if group == "misc" {
            format!("{}-options", self.prefix)
        } else {
            format!("{}-pills-{group}", self.prefix)
        };
        let caption = self.caption(t(cx, pill_label(group), &[]));
        let cell = mark(testid, column).into_any_element();
        row(self.caption_w, Some(caption), None, cell).into_any_element()
    }

    fn fields(&self, cx: &mut Context<Self>) -> AnyElement {
        let verbs = self
            .view
            .fields
            .iter()
            .find(|f| f.group == "action")
            .map(words_of)
            .unwrap_or_default();
        let mut column = column(Space::S2).children(self.headline());
        let rest: Vec<&Field> = self
            .view
            .fields
            .iter()
            .filter(|f| f.group != "action" && f.group != "subject")
            .collect();
        let valued = |f: &Field| f.values.iter().any(|v| !v.parts.is_empty());
        let mut at = 0;
        while at < rest.len() {
            if valued(rest[at]) {
                column = column.child(self.valued(rest[at], &verbs, cx));
                at += 1;
                continue;
            }
            let group = rest[at].group.clone();
            let end = rest[at..]
                .iter()
                .position(|f| valued(f) || f.group != group)
                .map_or(rest.len(), |n| at + n);
            column = column.child(self.pills(&group, &rest[at..end], &verbs, cx));
            at = end;
        }
        mark(format!("{}-fields", self.prefix), column).into_any_element()
    }

    /// Each outside note on the raw line holding its flag; the rest stay apart.
    fn attach(&self, lines: &[&[Token]]) -> (HashMap<usize, &Note>, Vec<&Note>) {
        let mut on = HashMap::new();
        let mut rest = Vec::new();
        for note in &self.notes {
            let at = (!note.arg.is_empty()).then(|| {
                lines
                    .iter()
                    .position(|l| l.iter().any(|t| t.kind == "flag" && t.text == note.arg))
            });
            match at.flatten() {
                Some(at) if !on.contains_key(&at) => {
                    on.insert(at, note);
                }
                _ => rest.push(note),
            }
        }
        (on, rest)
    }

    /// The command as shell-script lines, one flag per line.
    fn lines(&self, cx: &mut Context<Self>) -> AnyElement {
        let lines = raw_lines(&self.view.tokens);
        let (on, _) = self.attach(&lines);
        let mut column = column(Space::S0).flex_1().min_w_0();
        for (at, line) in lines.iter().enumerate() {
            let mut command = tokens(line).pl(px(if at == 0 { 0.0 } else { lengths::S_6 }));
            if at + 1 < lines.len() {
                let slash = inked(colours::SYNTAX_META, " \\");
                command = command.child(slash);
            }
            let mut row = div()
                .flex()
                .items_start()
                .child(grow().child(mark(format!("{}-raw-line", self.prefix), command)));
            if let Some(note) = on.get(&at) {
                row = row.child(self.note(&format!("raw/{at}"), &note.text, &note.tone, cx));
            } else {
                row = row.children(self.note_space());
            }
            column = column.child(mark(format!("{}-line", self.prefix), row));
        }
        let copied = self.raw.clone();
        let copy = action_button(format!("{}-raw-copy", self.prefix))
            .icon("copy")
            .name(t(cx, common::COPY_COMMAND_LABEL, &[]))
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::KiraIcon)
            .on_press(move |_, cx: &mut App| {
                cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()));
            });
        let row = kira_ui::row(Space::S3)
            .items_start()
            .child(column)
            .child(copy);
        mark(format!("{}-raw", self.prefix), row).into_any_element()
    }

    fn plain(&self) -> AnyElement {
        let raw = data_text(self.raw.clone());
        mark(format!("{}-raw", self.prefix), raw).into_any_element()
    }

    fn command(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.outside {
            let raw = if self.view.tokens.is_empty() {
                self.plain()
            } else {
                self.lines(cx)
            };
            let lines = raw_lines(&self.view.tokens);
            let rest = self.attach(&lines).1;
            return column(Space::S2)
                .child(raw)
                .children(exec::notes(&rest, cx))
                .into_any_element();
        }
        if self.view.fields.is_empty() && self.view.tokens.is_empty() {
            return self.plain();
        }
        let fields = (!self.view.fields.is_empty()).then(|| self.fields(cx));
        let mut column = column(Space::S2).children(fields);
        if !self.view.tokens.is_empty() {
            let card = cx.weak_entity();
            let mut raw = disclosure(format!("{}-raw-toggle", self.prefix))
                .label(t(cx, studio::DB_MCP_APPROVAL_EXEC_RAW_LABEL, &[]))
                .meta(true)
                .underlined()
                .open(self.raw_open)
                .on_toggle(move |open, _, cx| {
                    card.update(cx, |card, cx| {
                        card.raw_open = open;
                        cx.notify();
                    })
                    .ok();
                });
            if self.raw_open {
                raw = raw.child(self.lines(cx));
            }
            // Under fields it lines up with their values; alone it starts at the left.
            column = column.child(if self.view.fields.is_empty() {
                div().child(raw)
            } else {
                row(self.caption_w, None, None, raw.into_any_element())
            });
        }
        column.into_any_element()
    }
}

impl Render for ExecCard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let card = cx.entity();
        let measure = canvas(
            move |bounds, window, cx| {
                let narrow = bounds.size.width < px(scale::NOTES_FIT_W);
                if card.read(cx).narrow != narrow {
                    let card = card.clone();
                    window.defer(cx, move |_, cx| {
                        card.update(cx, |card, cx| {
                            card.narrow = narrow;
                            card.note_open = None;
                            cx.notify();
                        });
                    });
                }
            },
            |_, (), _, _| {},
        )
        .w_full()
        .h(px(0.0));
        self.caption_w = self
            .view
            .fields
            .iter()
            .filter(|f| f.group != "action" && f.group != "subject")
            .map(|f| {
                let valued = f.values.iter().any(|v| !v.parts.is_empty());
                let words = match valued {
                    true => f.label.clone(),
                    false => t(cx, pill_label(&f.group), &[]),
                };
                caption_width(words, window)
            })
            .fold(0.0, f32::max);
        column(Space::S0)
            .child(measure)
            .child(self.command(cx))
            .children(self.popover(cx))
    }
}
