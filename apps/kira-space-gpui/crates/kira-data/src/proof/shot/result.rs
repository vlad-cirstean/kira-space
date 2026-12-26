//! A step's result, one drawing per view. Only what is inside the box is measured and drawn.

use std::collections::HashSet;
use std::rc::Rc;

use gpui::{Hsla, Image, ImageFormat};
use kira_grid::{ColumnKind, RowSource as _, Selection};
use kira_i18n::Arg;
use kira_i18n::format;
use kira_i18n::messages::catalog::studio;
use kira_studio::document::{self, Kind};
use kira_studio::pending::{Pending, RowIndex};
use kira_ui::scale::HAIRLINE;
use kira_ui::style::TextSize;
use kira_ui::tokens::{colours, lengths};
use kira_ui::{IconSize, Space};
use kira_wire::proof::ViewState;

use super::super::step::{DocsOpen, INVALID};
use super::super::{page, saved};
use super::canvas::Rect;
use super::frame::{Pen, Step, side};
use super::prose;
use super::words::expand_tabs;
use crate::doc_list;
use crate::grid::source::{Meta, PageSource, column_order};

pub(super) fn draw(pen: &mut Pen, at: Rect, step: &Step) {
    let data = &step.detail.data;
    let saved = &step.saved;
    let invalid = |pen: &mut Pen| {
        let words = pen.words.t(INVALID, &[]);
        pen.state(at, "warning", &words);
    };
    match step.detail.view.as_str() {
        "markdown" => match data["text"].as_str() {
            Some(text) => prose::draw(pen, at, text, saved.result_scroll_top as f32),
            None => invalid(pen),
        },
        "image" => image(pen, at, data),
        "document" => match page::documents(data) {
            Some(page) => {
                let docs = doc_list::docs_of(&page);
                documents(
                    pen,
                    at,
                    &docs,
                    saved,
                    &step.docs.clone().unwrap_or_default(),
                );
            }
            None => invalid(pen),
        },
        "keyvalue" => match page::entries(data) {
            Some(entries) => key_values(pen, at, &entries, saved),
            None => invalid(pen),
        },
        _ => match page::table(data) {
            Some(table) => grid(pen, at, table, saved),
            None => invalid(pen),
        },
    }
}

fn grid(pen: &mut Pen, at: Rect, table: kira_studio::page::TabularPage, saved: &ViewState) {
    let table = Rc::new(table);
    let order = column_order(&table, &[]);
    let source = PageSource::new(
        Rc::new(RowIndex::new(table, None)),
        order,
        Pending::default(),
        Meta {
            unsorted: true,
            ..Meta::default()
        },
        Default::default(),
    );
    let metrics = kira_grid::metrics();
    let (row, gutter) = (metrics.row as f32, metrics.gutter as f32);
    let head = row + HAIRLINE;
    let widths: Vec<f32> = source
        .columns()
        .iter()
        .zip(kira_grid::natural_widths(&source))
        .map(|(column, natural)| {
            let set = saved.column_widths.get(column.key.as_ref());
            set.copied().unwrap_or(natural) as f32
        })
        .collect();
    let rows = source.row_count();
    let selection = saved
        .selection
        .as_ref()
        .and_then(|s| saved::selection_restored(s, rows, widths.len()))
        .unwrap_or(Selection::None);
    let left = saved.result_scroll_left as f32;
    let top = saved.result_scroll_top as f32;
    let (small, tiny) = (
        f32::from(TextSize::Sm.size()),
        f32::from(TextSize::Xs.size()),
    );
    let line = colours::GRID_LINE.hsla();
    let body = Rect::new(at.x, at.y + head, at.w, at.h - head);
    let cells = |x: f32, w: f32| x + w > at.x + gutter && x < at.right();

    pen.canvas.rect(
        Rect::new(at.x, at.y, at.w, head),
        colours::BG_ELEVATED.hsla(),
    );
    let mut x = at.x + gutter - left;
    let font = pen.mono(small);
    pen.canvas.rect(
        Rect::new(at.x + gutter - HAIRLINE, at.y, HAIRLINE, head),
        line,
    );
    pen.clipped(Rect::new(at.x + gutter, at.y, at.w - gutter, head), |pen| {
        for (column, &w) in source.columns().iter().zip(&widths) {
            if cells(x, w) {
                let spot = (x + lengths::S_4, at.y, row);
                pen.measure.line(
                    &mut pen.canvas,
                    spot,
                    &column.title,
                    font,
                    colours::FG.hsla(),
                    w - 2.0 * lengths::S_4,
                );
                pen.canvas
                    .rect(Rect::new(x + w - HAIRLINE, at.y, HAIRLINE, head), line);
            }
            x += w;
        }
    });
    pen.canvas
        .rect(Rect::new(at.x, at.y + row, at.w, HAIRLINE), line);

    let first = (top / row).floor().max(0.0) as u64;
    let shown = ((body.h / row).ceil() as u64).saturating_add(1);
    for index in first..rows.min(first + shown) {
        let y = body.y + index as f32 * row - top;
        pen.clipped(
            Rect::new(at.x + gutter, body.y, at.w - gutter, body.h),
            |pen| {
                let mut x = at.x + gutter - left;
                for (column, &w) in widths.iter().enumerate() {
                    if cells(x, w) {
                        let cell = Rect::new(x, y, w, row);
                        let pos = kira_grid::Pos { row: index, column };
                        let selected = selection.contains(pos);
                        if selected {
                            pen.canvas.rect(cell, colours::SELECT.hsla());
                        }
                        grid_cell(pen, cell, &source, pos);
                        ruled(pen, cell, line);
                        if selection.head() == Some(pos) {
                            // Inside the cell's own rules.
                            let inner = Rect::new(
                                cell.x + HAIRLINE,
                                cell.y + HAIRLINE,
                                cell.w - 2.0 * HAIRLINE,
                                cell.h - 2.0 * HAIRLINE,
                            );
                            pen.canvas.outline(inner, 0.0, colours::FOCUS.hsla());
                        }
                    }
                    x += w;
                }
            },
        );
        pen.clipped(Rect::new(at.x, body.y, gutter, body.h), |pen| {
            let cell = Rect::new(at.x, y, gutter, row);
            pen.canvas.rect(cell, colours::BG_ELEVATED.hsla());
            ruled(pen, cell, line);
            let number = source.gutter(index);
            let font = pen.font(tiny);
            let x = cell.right() - HAIRLINE - lengths::S_4 - pen.measure.width(&number, font);
            pen.line((x, y, row), &number, font, colours::FG_SUBTLE.hsla());
        });
    }
    if rows == 0 {
        let words = pen.words.t(studio::COMMON_NO_ROWS_EMPTY, &[]);
        pen.state(body, "table", &words);
    }
}

/// The closed box a ruled grid draws around a cell.
fn ruled(pen: &mut Pen, at: Rect, line: Hsla) {
    for side in [
        Rect::new(at.x, at.y, at.w, HAIRLINE),
        Rect::new(at.x, at.bottom() - HAIRLINE, at.w, HAIRLINE),
        Rect::new(at.x, at.y, HAIRLINE, at.h),
        Rect::new(at.right() - HAIRLINE, at.y, HAIRLINE, at.h),
    ] {
        pen.canvas.rect(side, line);
    }
}

fn grid_cell(pen: &mut Pen, cell: Rect, source: &PageSource, at: kira_grid::Pos) {
    let value = source.cell(at.row, at.column);
    let kind = source.kind(at.column);
    let colour = if value.null {
        colours::FG_SUBTLE
    } else {
        kind.ink()
    };
    let shown = if value.null {
        "NULL".to_owned()
    } else {
        expand_tabs(&kira_grid::drawn(&value.text))
    };
    let mut font = pen.mono(pen.size);
    font.italic = value.null;
    let room = cell.w - 2.0 * lengths::S_4;
    let shown = pen.measure.cut(&shown, font, room);
    let x = if kind == ColumnKind::Number {
        cell.right() - lengths::S_4 - pen.measure.width(&shown, font)
    } else {
        cell.x + HAIRLINE + lengths::S_4
    };
    pen.line((x, cell.y, cell.h), &shown, font, colour.hsla());
}

fn key_values(pen: &mut Pen, at: Rect, entries: &[(String, String)], saved: &ViewState) {
    let key_w = f32::from(kira_ui::Width::W50.px());
    let pad = f32::from(Space::S4.px());
    let pad_y = f32::from(Space::S2.px());
    let font = pen.font(pen.size);
    let height = pen.size * kira_ui::scale::BODY_LINE;
    let chosen = saved.selected_row.and_then(|row| usize::try_from(row).ok());
    let mut y = at.y - saved.result_scroll_top as f32;
    for (index, (field, value)) in entries.iter().enumerate() {
        if y >= at.bottom() {
            break;
        }
        let value = expand_tabs(value);
        let width = at.w - key_w - 2.0 * pad;
        let lines: usize = value
            .split('\n')
            .map(|line| pen.measure.wrap(line, font, width).len())
            .sum();
        let all = lines as f32 * height + 2.0 * pad_y + HAIRLINE;
        if y + all > at.y {
            if chosen == Some(index) {
                pen.canvas
                    .rect(Rect::new(at.x, y, at.w, all), colours::SELECT.hsla());
            }
            pen.measure.line(
                &mut pen.canvas,
                (at.x + pad, y + pad_y, height),
                field,
                font,
                colours::FG_MUTED.hsla(),
                key_w - 2.0 * pad,
            );
            pen.wrapped(
                at,
                (at.x + key_w + pad, y + pad_y, width),
                &value,
                &[],
                (font, height, colours::FG.hsla()),
            );
            pen.canvas.rect(
                Rect::new(at.x, y + all - HAIRLINE, at.w, HAIRLINE),
                colours::BORDER.hsla(),
            );
        }
        y += all;
    }
}

fn documents(pen: &mut Pen, at: Rect, docs: &[doc_list::Doc], saved: &ViewState, open: &DocsOpen) {
    if docs.is_empty() {
        let words = pen.words.t(studio::COMMON_NO_ROWS_EMPTY, &[]);
        pen.state(at, "table", &words);
        return;
    }
    let (head, line) = (lengths::CONTROL_H_LG, lengths::CONTROL_H_SM);
    let pad = f32::from(Space::S4.px());
    let inset = Rect::new(at.x + pad, at.y, at.w - 2.0 * pad, at.h);
    let mono = pen.mono(f32::from(TextSize::Sm.size()));
    let chosen = saved.selected_row.and_then(|row| usize::try_from(row).ok());
    let unfolded = HashSet::new();
    let mut y = at.y + pad - saved.result_scroll_top as f32;
    for (index, doc) in docs.iter().enumerate() {
        if y >= at.bottom() {
            break;
        }
        let shut = open.closed.contains(&doc.id);
        let folded = open.folded.get(&index).unwrap_or(&unfolded);
        let lines = doc
            .root()
            .filter(|_| !shut)
            .map(|root| document::lines(root, folded, true));
        let body = match &lines {
            _ if shut => 0.0,
            Some(lines) => lines.len() as f32 * line + lengths::S_4,
            None => head,
        };
        if y + head + body > at.y {
            let row = Rect::new(inset.x, y, inset.w, head);
            if !shut {
                pen.canvas.rect(row, colours::SELECT.hsla());
            }
            if chosen == Some(index) {
                pen.canvas.outline(row, 0.0, colours::SELECT_EDGE.hsla());
            }
            let mark = side(IconSize::Sm);
            let glyph = Rect::new(row.x + pad, y + (head - mark) / 2.0, mark, mark);
            let twisty = if shut {
                "chevron-right"
            } else {
                "chevron-down"
            };
            pen.canvas.icon(glyph, twisty, colours::FG_MUTED.hsla());
            let gap = f32::from(Space::S3.px());
            let mut x = glyph.right() + gap;
            let font = pen.mono(pen.size);
            x += pen.measure.line(
                &mut pen.canvas,
                (x, y, head),
                &doc.id_label,
                font,
                colours::FG.hsla(),
                f32::from(kira_ui::Width::W56.px()),
            ) + gap;
            let fields = doc.root().map_or(0, |r| r.children.len()) as i64;
            let fields = pen.words.t(
                studio::DOCUMENTS_ROW_FIELD_COUNT_STATUS,
                &[("count", Arg::from(fields))],
            );
            let middle = y + head / 2.0;
            x += pen.badge(x, middle, &fields, false) + gap;
            pen.badge(x, middle, &format::bytes(doc.body.len() as f64), true);
            let tree = Rect::new(inset.x, y + head, inset.w, body);
            pen.canvas.rect(tree, colours::BG_ELEVATED.hsla());
            match &lines {
                _ if shut => {}
                Some(lines) => {
                    let skip = ((at.y - tree.y - lengths::S_2) / line).floor().max(0.0) as usize;
                    for (n, item) in lines.iter().enumerate().skip(skip) {
                        let top = tree.y + lengths::S_2 + n as f32 * line;
                        if top >= at.bottom() {
                            break;
                        }
                        tree_line(pen, (inset, top, line), item);
                    }
                }
                None => {
                    pen.wrapped(
                        at,
                        (tree.x + pad, tree.y, tree.w - 2.0 * pad),
                        &expand_tabs(&doc.body),
                        &[],
                        (mono, line, colours::FG.hsla()),
                    );
                }
            }
        }
        y += head + body;
    }
}

fn tree_line(pen: &mut Pen, (inset, top, height): (Rect, f32, f32), item: &document::Line) {
    let node = item.node;
    let font = pen.mono(f32::from(TextSize::Sm.size()));
    let twisty = lengths::CONTROL_INLINE_H;
    let gap = f32::from(Space::S1.px());
    let mut x = inset.x + f32::from(Space::S3.px()) + twisty * item.depth as f32;
    if item.expandable {
        let name = if item.expanded {
            "chevron-down"
        } else {
            "chevron-right"
        };
        let glyph = Rect::new(
            x + (twisty - side(IconSize::Sm)) / 2.0,
            top + (height - side(IconSize::Sm)) / 2.0,
            side(IconSize::Sm),
            side(IconSize::Sm),
        );
        pen.canvas.icon(glyph, name, colours::FG_MUTED.hsla());
    }
    x += twisty + gap;
    if !node.key.is_empty() {
        let key = format!("{}:", node.key);
        x += pen.line((x, top, height), &key, font, colours::SYNTAX_NAME.hsla()) + gap;
    }
    let (words, ink) = if node.kind == Kind::Scalar {
        (node.text.clone(), doc_list::token_colour(node.token).hsla())
    } else {
        let words = doc_list::summary_with(node, |noun, count| {
            pen.words.t(noun, &[("count", Arg::from(count))])
        });
        (words, colours::FG_MUTED.hsla())
    };
    let room = inset.right() - x;
    pen.measure
        .line(&mut pen.canvas, (x, top, height), &words, font, ink, room);
}

/// Whether these bytes draw, as a step's picture may not.
fn decodes(pen: &Pen, format: ImageFormat, bytes: &[u8]) -> bool {
    Image::from_bytes(format, bytes.to_vec())
        .to_image_data(pen.svg.clone())
        .is_ok()
}

/// The step's picture as the window fits it: whole, centred, never scaled up.
fn image(pen: &mut Pen, at: Rect, data: &serde_json::Value) {
    let mime = match data["format"].as_str() {
        Some("png") => Some(("image/png", ImageFormat::Png)),
        Some("jpeg") => Some(("image/jpeg", ImageFormat::Jpeg)),
        Some("webp") => Some(("image/webp", ImageFormat::Webp)),
        Some("svg") => Some(("image/svg+xml", ImageFormat::Svg)),
        _ => None,
    };
    let bytes = data["base64"].as_str().and_then(|text| {
        use base64::Engine as _;
        base64::engine::general_purpose::STANDARD.decode(text).ok()
    });
    let size = |name: &str| data[name].as_f64().unwrap_or_default() as f32;
    let (w, h) = (size("width"), size("height"));
    match (mime, bytes) {
        (Some((mime, format)), Some(bytes))
            if w > 0.0 && h > 0.0 && decodes(pen, format, &bytes) =>
        {
            // Never larger than it is.
            let fit = (at.w.min(w) / w).min(at.h.min(h) / h);
            let (w, h) = (w * fit, h * fit);
            let spot = Rect::new(at.x + (at.w - w) / 2.0, at.y + (at.h - h) / 2.0, w, h);
            pen.canvas.picture(spot, mime, &bytes);
        }
        _ => {
            let words = pen.words.t(studio::PROOF_IMAGE_INVALID_TITLE, &[]);
            pen.state(at, "warning", &words);
        }
    }
}
