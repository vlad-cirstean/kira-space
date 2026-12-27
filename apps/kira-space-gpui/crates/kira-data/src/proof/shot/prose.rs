//! A Markdown step: the blocks the window draws, at its sizes and scroll.

use gpui::FontWeight;
use markdown::mdast::Node;
use markdown::{ParseOptions, to_mdast};
use resvg::usvg;

use kira_markdown::{Block, DiagramFailure};
use kira_ui::Space;
use kira_ui::scale::{BODY_LINE, HAIRLINE, PARAGRAPH_REMS};
use kira_ui::scale::{PROSE_INDENT_EMS, PROSE_QUOTE_BAR_W};
use kira_ui::tokens::colours;

use super::canvas::{Font, Rect};
use super::frame::Pen;
use super::words::expand_tabs;

/// A link draws as its own words: the pane marks none.
fn inline(node: &Node, out: &mut String) {
    match node {
        Node::Text(t) => out.push_str(&t.value.replace('\n', " ")),
        Node::InlineCode(code) => out.push_str(&code.value),
        Node::Break(_) => out.push('\n'),
        _ => {
            for child in node.children().into_iter().flatten() {
                inline(child, out);
            }
        }
    }
}

/// One block's words.
fn words(node: &Node) -> String {
    let mut out = String::new();
    inline(node, &mut out);
    expand_tabs(&out)
}

/// Where the next block goes, inside the pane `clip`.
struct Flow {
    clip: Rect,
    y: f32,
    /// The space the next node of this block leaves; the last one leaves none.
    owed: f32,
}

fn gap(pen: &Pen) -> f32 {
    pen.size * PARAGRAPH_REMS
}

fn paragraph(pen: &mut Pen, flow: &mut Flow, (x, width): (f32, f32), text: &str, font: Font) {
    let height = font.size * BODY_LINE;
    flow.y += pen.wrapped(
        flow.clip,
        (x, flow.y, width),
        text,
        &[],
        (font, height, colours::FG.hsla()),
    );
}

fn node(pen: &mut Pen, flow: &mut Flow, (x, width): (f32, f32), at: &Node) {
    if flow.y >= flow.clip.bottom() {
        return;
    }
    flow.y += std::mem::take(&mut flow.owed);
    let body = pen.font(pen.size);
    let pad = f32::from(Space::S4.px());
    match at {
        Node::Heading(heading) => {
            let scale = kira_markdown::heading_scale(heading.depth);
            let font = Font {
                weight: FontWeight::BOLD,
                ..pen.font(pen.size * scale)
            };
            paragraph(pen, flow, (x, width), &words(at), font);
        }
        Node::Paragraph(_) => paragraph(pen, flow, (x, width), &words(at), body),
        Node::Code(code) => {
            let text = expand_tabs(&code.value);
            let font = pen.mono(pen.size);
            let height = font.size * BODY_LINE;
            let lines: usize = text
                .split('\n')
                .map(|line| pen.measure.wrap(line, font, width - 2.0 * pad).len())
                .sum();
            let all = lines as f32 * height + 2.0 * pad;
            pen.canvas.round(
                Rect::new(x, flow.y, width, all),
                kira_ui::tokens::lengths::RADIUS_SM,
                colours::BG_INPUT.hsla(),
            );
            pen.wrapped(
                flow.clip,
                (x + pad, flow.y + pad, width - 2.0 * pad),
                &text,
                &[],
                (font, height, colours::FG.hsla()),
            );
            flow.y += all;
        }
        Node::List(list) => {
            let indent = pen.size * PROSE_INDENT_EMS;
            for (index, item) in list.children.iter().enumerate() {
                let marker = match list.start {
                    Some(start) => format!("{}.", start as usize + index),
                    None => "•".to_owned(),
                };
                let height = pen.size * BODY_LINE;
                if flow.y + height > flow.clip.y && flow.y < flow.clip.bottom() {
                    pen.line((x, flow.y, height), &marker, body, colours::FG.hsla());
                }
                for child in item.children().into_iter().flatten() {
                    node(pen, flow, (x + indent, width - indent), child);
                }
            }
        }
        Node::Blockquote(quote) => {
            let top = flow.y;
            for child in &quote.children {
                node(pen, flow, (x + pad, width - pad), child);
            }
            pen.canvas.rect(
                Rect::new(x, top, PROSE_QUOTE_BAR_W, flow.y - top),
                colours::BORDER.hsla(),
            );
        }
        Node::ThematicBreak(_) => {
            pen.canvas.rect(
                Rect::new(x, flow.y, width, HAIRLINE),
                colours::BORDER.hsla(),
            );
            flow.y += HAIRLINE;
        }
        Node::Table(_) => table(pen, flow, x, at),
        _ => {
            for child in at.children().into_iter().flatten() {
                node(pen, flow, (x, width), child);
            }
            return;
        }
    }
    flow.owed = gap(pen);
}

/// As wide as its content, one line a cell.
fn table(pen: &mut Pen, flow: &mut Flow, x: f32, at: &Node) {
    let (pad_x, pad_y) = (f32::from(Space::S4.px()), f32::from(Space::S2.px()));
    let height = pen.size * BODY_LINE + 2.0 * pad_y + HAIRLINE;
    let rows: Vec<Vec<String>> = at
        .children()
        .into_iter()
        .flatten()
        .map(|row| row.children().into_iter().flatten().map(words).collect())
        .collect();
    let font = |pen: &Pen, row: usize| Font {
        weight: if row == 0 {
            FontWeight::BOLD
        } else {
            FontWeight::NORMAL
        },
        ..pen.font(pen.size)
    };
    let mut widths: Vec<f32> = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        let face = font(pen, index);
        for (column, cell) in row.iter().enumerate() {
            let wide = pen.measure.width(cell, face) + 2.0 * pad_x + HAIRLINE;
            match widths.get_mut(column) {
                Some(width) => *width = width.max(wide),
                None => widths.push(wide),
            }
        }
    }
    let all: f32 = widths.iter().sum();
    for (index, row) in rows.iter().enumerate() {
        if flow.y + height > flow.clip.y && flow.y < flow.clip.bottom() {
            let face = font(pen, index);
            let mut left = x;
            for (cell, width) in row.iter().zip(&widths) {
                pen.line(
                    (left + pad_x, flow.y, height),
                    cell,
                    face,
                    colours::FG.hsla(),
                );
                left += width;
            }
            // Every cell is boxed: the row's top and bottom, then each column's edge.
            let line = colours::BORDER.hsla();
            for y in [flow.y, flow.y + height] {
                pen.canvas.rect(Rect::new(x, y, all, HAIRLINE), line);
            }
            let mut edge = x;
            for width in [0.0].iter().chain(&widths) {
                edge += width;
                pen.canvas
                    .rect(Rect::new(edge, flow.y, HAIRLINE, height), line);
            }
        }
        flow.y += height;
    }
}

fn diagram(pen: &mut Pen, flow: &mut Flow, (x, width): (f32, f32), source: &str) {
    let pad = f32::from(Space::S4.px());
    let drawn = kira_markdown::diagram_svg(source).and_then(|svg| {
        kira_markdown::refuse_references(&svg).map_err(DiagramFailure::Invalid)?;
        Ok(svg)
    });
    let size = drawn.as_ref().ok().and_then(|svg| {
        let tree = usvg::Tree::from_str(svg, &usvg::Options::default()).ok()?;
        Some((tree.size().width(), tree.size().height()))
    });
    flow.y += pad;
    match (drawn, size) {
        (Ok(svg), Some((w, h))) if w > 0.0 => {
            let fit = width.min(w) / w;
            let at = Rect::new(x, flow.y, w * fit, h * fit);
            pen.canvas.picture(at, "image/svg+xml", svg.as_bytes());
            flow.y += at.h;
        }
        _ => {
            let text = expand_tabs(source);
            let font = pen.mono(pen.size);
            paragraph(pen, flow, (x, width), &text, font);
        }
    }
    flow.y += pad;
}

fn markdown(pen: &mut Pen, flow: &mut Flow, at: (f32, f32), text: &str) {
    if let Ok(tree) = to_mdast(text, &ParseOptions::gfm()) {
        node(pen, flow, at, &tree);
    }
}

pub(super) fn draw(pen: &mut Pen, clip: Rect, text: &str, scroll: f32) {
    let pad = f32::from(Space::S5.px());
    let at = (clip.x + pad, clip.w - 2.0 * pad);
    let mut flow = Flow {
        clip,
        y: clip.y + pad - scroll,
        owed: 0.0,
    };
    let part = f32::from(Space::S4.px());
    let blocks: Vec<Block> = kira_markdown::proof_blocks(text);
    for block in blocks {
        if flow.y >= clip.bottom() {
            break;
        }
        match block {
            Block::Prose(text) | Block::Table(text) | Block::Document { text, .. } => {
                markdown(pen, &mut flow, at, &text);
                flow.y += part;
                flow.owed = 0.0;
            }
            Block::Mermaid(source) => diagram(pen, &mut flow, at, &source),
        }
    }
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;
    use kira_i18n::Translator;
    use kira_i18n::format::system_locale;

    use super::super::canvas::Canvas;
    use super::super::words::Measure;
    use super::*;

    // A tab widens into several bytes, so a range measured before it lands inside a later letter.
    #[gpui::test]
    fn a_tab_before_an_address_draws(cx: &mut TestAppContext) {
        let (system, svg) = cx.update(|cx| (cx.text_system().clone(), cx.svg_renderer()));
        let mut pen = Pen {
            canvas: Canvas::new(400.0, 200.0),
            measure: Measure::new(system),
            words: Translator::new(system_locale()),
            size: 13.0,
            svg,
        };
        let clip = Rect::new(0.0, 0.0, 400.0, 200.0);
        draw(&mut pen, clip, "a\tсм. http://host/x", 0.0);
        assert!(pen.canvas.finish().contains("http://host/x"));
    }
}
