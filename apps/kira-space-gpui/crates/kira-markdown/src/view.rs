//! A document: prose through the library's text view, diagrams between, one scroll pane.

use std::sync::Arc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, AppContext as _, Context, ElementId, Entity, EventEmitter, ImageSource,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, Role, ScrollHandle,
    SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Window, div, px,
};
use gpui_component::text::TextView;
use gpui_component::tooltip::Tooltip;
use kira_core::text::t;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::studio;
use kira_ui::mark::mark;
use kira_ui::tokens::{colours, lengths};

use crate::diagram::{Diagram, DiagramReady};
use crate::source::{self, Block};
use crate::{Fit, Flavour};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkdownEvent {
    /// Every diagram has drawn or failed, so a scroll position can be restored.
    Ready,
    /// The user scrolled; `Markdown::scroll` holds the offset.
    Scrolled,
}

enum Shown {
    Prose {
        text: SharedString,
        slug: Option<String>,
    },
    Diagram(Entity<Diagram>),
}

/// Ids are `<prefix>-markdown` and those of `Diagram`.
pub struct Markdown {
    prefix: SharedString,
    description: SharedString,
    flavour: Flavour,
    fit: Fit,
    text: SharedString,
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
            text: SharedString::default(),
            blocks: Vec::new(),
            scroll: ScrollHandle::new(),
            waiting: 0,
            ready: Vec::new(),
        }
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
        if text == self.text {
            return;
        }
        self.text = text;
        self.ready.clear();
        self.waiting = 0;
        self.blocks = source::blocks(&self.text, self.flavour)
            .into_iter()
            .map(|block| match block {
                Block::Prose { text, slug } => Shown::Prose {
                    text: text.into(),
                    slug,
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

    fn reveal(&mut self, anchor: &str, cx: &mut Context<Self>) {
        let at = self.blocks.iter().position(
            |block| matches!(block, Shown::Prose { slug: Some(slug), .. } if slug == anchor),
        );
        if let Some(at) = at {
            self.scroll.scroll_to_top_of_item(at);
            cx.emit(MarkdownEvent::Scrolled);
            cx.notify();
        }
    }

    fn prose(&self, at: usize, text: &SharedString, cx: &mut Context<Self>) -> AnyElement {
        let id = ElementId::NamedInteger(self.prefix.clone(), at as u64);
        let view = TextView::markdown(id, text.clone())
            .selectable(true)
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
                .link_tooltip(|url, window, cx| Tooltip::new(url.clone()).build(window, cx))
            }
        }
        .into_any_element()
    }
}

impl Render for Markdown {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let blocks: Vec<AnyElement> = self
            .blocks
            .iter()
            .enumerate()
            .map(|(at, block)| match block {
                Shown::Prose { text, .. } => {
                    let view = self.prose(at, text, cx);
                    div().w_full().flex_none().child(view).into_any_element()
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
            .p(px(lengths::S_4))
            .bg(colours::BG.hsla())
            .text_color(colours::FG.hsla())
            .track_scroll(&self.scroll)
            .on_scroll(cx.listener(|_, _, _, cx| cx.emit(MarkdownEvent::Scrolled)))
            .map(|el| match self.fit {
                Fit::Pane => el.h_full().min_h_0().overflow_y_scroll(),
                Fit::Content => el,
            })
            .children(blocks);
        mark(format!("{}-markdown", self.prefix), pane)
            .role(Role::Region, label)
            .scroll(&self.scroll)
    }
}
