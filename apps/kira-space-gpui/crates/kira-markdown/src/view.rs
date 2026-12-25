//! A document: prose through the library's text view, diagrams between, one scroll pane.

use kira_ui::ThumbsOf as _;
use std::ops::Range;
use std::sync::Arc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, AppContext as _, Bounds, Context, ElementId, Entity, EventEmitter, FontWeight,
    HighlightStyle, ImageSource, InteractiveElement as _, IntoElement, Overflow,
    ParentElement as _, Pixels, Render, Role, ScrollHandle, SharedString,
    StatefulInteractiveElement as _, StyleRefinement, Styled as _, Subscription, Window, div, px,
    rems, transparent_black,
};
use gpui_component::text::{TextView, TextViewState, TextViewStyle};
use gpui_component::tooltip::Tooltip;
use kira_core::text::t;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::studio;
use kira_ui::mark::{RECORDING, mark, unseen};
use kira_ui::tokens::{colours, lengths};

use crate::diagram::{Diagram, DiagramReady};
use crate::source::{self, Block};
use crate::stated;
use crate::{Fit, Flavour};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkdownEvent {
    /// Every diagram has drawn or failed, so a scroll position can be restored.
    Ready,
    /// The user scrolled; `Markdown::scroll` holds the offset.
    Scrolled,
}

enum Shown {
    Prose(SharedString),
    Document {
        state: Entity<TextViewState>,
        plain: SharedString,
        headings: Vec<(String, Range<usize>)>,
    },
    Diagram(Entity<Diagram>),
}

/// Ids are `<prefix>-markdown` and those of `Diagram`.
pub struct Markdown {
    prefix: SharedString,
    description: SharedString,
    flavour: Flavour,
    fit: Fit,
    flush: bool,
    /// `None` until the first `set_text`.
    text: Option<SharedString>,
    blocks: Vec<Shown>,
    scroll: ScrollHandle,
    waiting: usize,
    ready: Vec<Subscription>,
}

impl EventEmitter<MarkdownEvent> for Markdown {}

impl Markdown {
    /// Shows nothing until `set_text`.
    pub fn new(
        prefix: impl Into<SharedString>,
        description: impl Into<SharedString>,
        flavour: Flavour,
        fit: Fit,
    ) -> Self {
        Self {
            prefix: prefix.into(),
            description: description.into(),
            flavour,
            fit,
            flush: false,
            text: None,
            blocks: Vec::new(),
            scroll: ScrollHandle::new(),
            waiting: 0,
            ready: Vec::new(),
        }
    }

    /// Drops the padding around the document, for one that sits in a box of its own.
    #[must_use]
    pub fn flush(mut self) -> Self {
        self.flush = true;
        self
    }

    pub fn scroll(&self) -> &ScrollHandle {
        &self.scroll
    }

    pub fn set_text(
        &mut self,
        text: impl Into<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = text.into();
        if self.text.as_ref() == Some(&text) {
            return;
        }
        self.text = Some(text.clone());
        self.ready.clear();
        self.waiting = 0;
        self.blocks = source::blocks(&text, self.flavour)
            .into_iter()
            .map(|block| match block {
                Block::Prose(text) => Shown::Prose(text.into()),
                Block::Document { text, headings } => Shown::Document {
                    // The recording build asks where links and headings were painted.
                    state: cx.new(|cx| TextViewState::markdown(&text, cx).hit_testable(RECORDING)),
                    plain: text.into(),
                    headings,
                },
                Block::Mermaid(source) => {
                    let (prefix, description) = (self.prefix.clone(), self.description.clone());
                    let diagram = cx.new(|cx| {
                        Diagram::new(prefix, source, description, Fit::Content, window, cx)
                    });
                    self.waiting += 1;
                    self.ready
                        .push(cx.subscribe(&diagram, |this, _, _: &DiagramReady, cx| {
                            this.waiting = this.waiting.saturating_sub(1);
                            if this.waiting == 0 {
                                cx.emit(MarkdownEvent::Ready);
                            }
                        }));
                    Shown::Diagram(diagram)
                }
            })
            .collect();
        if self.waiting == 0 {
            cx.emit(MarkdownEvent::Ready);
        }
        cx.notify();
    }

    /// Brings the heading of `anchor` to the top of the pane.
    fn reveal(&mut self, anchor: &str, cx: &mut Context<Self>) {
        let found = self.blocks.iter().find_map(|block| match block {
            Shown::Document {
                state, headings, ..
            } => headings
                .iter()
                .find(|(slug, _)| slug == anchor)
                .map(|(_, at)| (state.clone(), at.clone())),
            _ => None,
        });
        let Some((state, source)) = found else {
            return;
        };
        state.update(cx, |state, cx| {
            if let Some(range) = state.rendered_text().range_for_source(source) {
                state.reveal_range(range.start..range.start, cx).ok();
            }
        });
    }

    /// Scrolls the pane until a line the view asked for, out of sight, is at its top.
    fn scroll_to(&mut self, line: Bounds<Pixels>, cx: &mut Context<Self>) {
        let mut offset = self.scroll.offset();
        offset.y -= line.top() - self.scroll.bounds().top() - px(lengths::S_4);
        let lowest = -self.scroll.max_offset().y;
        offset.y = offset.y.max(lowest).min(px(0.0));
        self.scroll.set_offset(offset);
        cx.emit(MarkdownEvent::Scrolled);
        cx.notify();
    }

    fn view(&self, view: TextView, cx: &mut Context<Self>) -> AnyElement {
        let view = view
            .selectable(true)
            .style(prose())
            // No document loads anything: images are source text, and this covers the rest.
            .image_source(|_| ImageSource::Custom(Arc::new(|_, _| None)));
        match self.flavour {
            Flavour::Proof => view.link(|_, _| None).on_link_click(|_, _, _, _| {}),
            Flavour::Reading => {
                let this = cx.entity().downgrade();
                view.on_link_click(move |url, _, _, cx| {
                    if let Some(anchor) = url.strip_prefix('#') {
                        this.update(cx, |this, cx| this.reveal(anchor, cx)).ok();
                    }
                })
                .link_tooltip(|url, window, cx| {
                    let url = url.clone();
                    Tooltip::element(move |_, _| kira_ui::mark::text(url.clone())).build(window, cx)
                })
            }
        }
        .into_any_element()
    }
}

/// The web's `.kira-prose`: headings scaled from the body size, tables as wide as their content
/// with bold heads, code on the field colour.
fn prose() -> TextViewStyle {
    let mut table = StyleRefinement::default();
    table.overflow.x = Some(Overflow::Scroll);
    table.corner_radii.top_left = Some(px(0.0).into());
    table.corner_radii.top_right = Some(px(0.0).into());
    table.corner_radii.bottom_left = Some(px(0.0).into());
    table.corner_radii.bottom_right = Some(px(0.0).into());
    let head = StyleRefinement::default()
        .bg(transparent_black())
        .text_color(colours::FG.hsla())
        .font_weight(FontWeight::BOLD);
    let cell = StyleRefinement::default()
        .px(px(lengths::S_2))
        .py(px(lengths::S_1))
        .whitespace_nowrap();
    let code = StyleRefinement::default()
        .bg(colours::BG_INPUT.hsla())
        .p(px(lengths::S_2))
        .rounded(px(lengths::RADIUS_SM));
    TextViewStyle::default()
        .paragraph_gap(rems(0.5))
        .heading_font_size(|level, body| {
            let scale = match level {
                1 => 1.6,
                2 => 1.4,
                3 => 1.2,
                4 => 1.05,
                _ => 1.0,
            };
            body * scale
        })
        .table(table)
        .table_head(head)
        .table_cell(cell)
        .code_block(code)
        .inline_code(HighlightStyle {
            background_color: Some(colours::BG_INPUT.hsla()),
            ..Default::default()
        })
}

/// A text view records no text, so a recording build also states it, unseen, with `extra`.
fn block_box(view: AnyElement, text: &str, extra: Option<AnyElement>) -> AnyElement {
    let block = div().relative().w_full().flex_none().child(view);
    if !RECORDING {
        return block.into_any_element();
    }
    let said = div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .overflow_hidden()
        .text_color(unseen())
        .child(kira_ui::mark::text(
            source::plain(text).trim_end().to_owned(),
        ));
    block.child(said).children(extra).into_any_element()
}

impl Render for Markdown {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let blocks: Vec<AnyElement> = self
            .blocks
            .iter()
            .enumerate()
            .map(|(at, block)| match block {
                Shown::Prose(text) => {
                    let id = ElementId::NamedInteger(self.prefix.clone(), at as u64);
                    let view = self.view(TextView::markdown(id, text.clone()), cx);
                    block_box(
                        view,
                        text,
                        RECORDING.then(|| stated::tables(text)).flatten(),
                    )
                }
                Shown::Document { state, plain, .. } => {
                    let this = cx.entity().downgrade();
                    let view = TextView::new(state).on_reveal(move |line, _, cx| {
                        this.update(cx, |this, cx| this.scroll_to(line, cx)).ok();
                    });
                    let view = self.view(view, cx);
                    let spots =
                        RECORDING.then(|| stated::placed(state.clone(), stated::anchors(plain)));
                    block_box(view, plain, spots)
                }
                Shown::Diagram(diagram) => div()
                    .w_full()
                    .flex_none()
                    .child(diagram.clone())
                    .into_any_element(),
            })
            .collect();
        let params = [("description", Arg::from(self.description.to_string()))];
        let label = t(cx, studio::PROOF_MARKDOWN_REGION_ARIA, &params);
        let pane = div()
            .id(SharedString::from(format!("{}-pane", self.prefix)))
            .flex()
            .flex_col()
            .w_full()
            .gap(px(lengths::S_4))
            .when(!self.flush, |el| el.p(px(lengths::S_4)))
            .bg(colours::BG.hsla())
            .text_color(colours::FG.hsla())
            .track_scroll(&self.scroll)
            .on_scroll(cx.listener(|_, _, _, cx| cx.emit(MarkdownEvent::Scrolled)))
            .map(|el| match self.fit {
                Fit::Pane => el.h_full().min_h_0().overflow_y_scroll(),
                Fit::Content => el,
            })
            .children(blocks);
        mark(
            format!("{}-markdown", self.prefix),
            pane.thumbs_of(&self.scroll),
        )
        .role(Role::Region, label)
        .scroll(&self.scroll)
    }
}

#[cfg(test)]
mod tests;
