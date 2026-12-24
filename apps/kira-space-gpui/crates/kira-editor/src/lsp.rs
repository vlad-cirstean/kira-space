//! The library's completion and hover protocol over a language's plain sources.

use std::ops::Range;
use std::rc::Rc;

use anyhow::Result;
use gpui::{App, Task, Window};
use gpui_component::input::{CompletionProvider, HoverProvider, Rope, RopeExt as _};
use lsp_types::{
    CompletionContext, CompletionItem, CompletionItemKind, CompletionList, CompletionResponse,
    CompletionTextEdit, CompletionTriggerKind, HoverContents, MarkupContent, MarkupKind, TextEdit,
};

use crate::{Completion, CompletionKind, CompletionSource, Hover, HoverSource};

/// Characters that open the menu, besides those of a word.
const TRIGGERS: [char; 3] = ['.', '$', '{'];

pub(crate) struct Completer(pub Rc<dyn CompletionSource>);

impl CompletionProvider for Completer {
    fn completions(
        &self,
        text: &Rope,
        offset: usize,
        context: CompletionContext,
        _: &mut Window,
        _: &mut App,
    ) -> Task<Result<CompletionResponse>> {
        let explicit = context.trigger_kind == CompletionTriggerKind::INVOKED;
        let found = self.0.complete(&text.to_string(), offset, explicit);
        let (items, incomplete) = found.map_or_else(Default::default, |found| {
            let text_of = text.to_string();
            let typed = text_of.get(found.from..offset).unwrap_or_default();
            let options = narrow(found.options, typed);
            let items = options
                .into_iter()
                .enumerate()
                .map(|(at, option)| item(text, found.from..offset, at, option))
                .collect();
            (items, found.incomplete)
        });
        Task::ready(Ok(CompletionResponse::List(CompletionList {
            is_incomplete: incomplete,
            items,
        })))
    }

    fn is_completion_trigger(&self, _: usize, new_text: &str, _: &mut App) -> bool {
        new_text
            .chars()
            .next_back()
            .is_some_and(|c| c.is_alphanumeric() || c == '_' || TRIGGERS.contains(&c))
    }
}

/// What `typed` keeps, as Monaco does: the label holds its characters in order from the same
/// first one. Prefix matches come first, then the higher boost, then the source's order.
fn narrow(options: Vec<Completion>, typed: &str) -> Vec<Completion> {
    let typed = typed.to_lowercase();
    let mut kept: Vec<(bool, Completion)> = options
        .into_iter()
        .filter_map(|option| {
            let label = option.label.to_lowercase();
            let mut rest = label.chars();
            let anchored = typed.chars().next() == label.chars().next() || typed.is_empty();
            let holds = typed.chars().all(|c| rest.any(|have| have == c));
            (anchored && holds).then(|| (!label.starts_with(&typed), option))
        })
        .collect();
    kept.sort_by_key(|(weak, option)| (*weak, std::cmp::Reverse(option.boost)));
    kept.into_iter().map(|(_, option)| option).collect()
}

fn kind(kind: CompletionKind) -> CompletionItemKind {
    match kind {
        CompletionKind::Variable => CompletionItemKind::VARIABLE,
        CompletionKind::Method => CompletionItemKind::METHOD,
        CompletionKind::Function => CompletionItemKind::FUNCTION,
        CompletionKind::Class => CompletionItemKind::CLASS,
        CompletionKind::Keyword => CompletionItemKind::KEYWORD,
        CompletionKind::Property => CompletionItemKind::PROPERTY,
    }
}

/// `at` keeps the source's order. A snippet's text after `$0` goes in as a second edit, so the
/// caret stays at `$0`.
fn item(text: &Rope, replace: Range<usize>, at: usize, option: Completion) -> CompletionItem {
    let span = |range: Range<usize>| {
        lsp_types::Range::new(
            text.offset_to_position(range.start),
            text.offset_to_position(range.end),
        )
    };
    // The library's menu paints these, and no mark records them.
    kira_ui::mark::painted_wrapping(&option.label);
    if let Some(detail) = &option.detail {
        kira_ui::mark::painted_wrapping(detail);
    }
    let end = replace.end;
    let insert = option.insert.unwrap_or_else(|| option.label.clone());
    let (insert, after) = match insert.split_once("$0") {
        Some((before, after)) if option.snippet => (before.to_owned(), after.to_owned()),
        _ => (insert, String::new()),
    };
    CompletionItem {
        label: option.label,
        kind: option.kind.map(kind),
        detail: option.detail,
        sort_text: Some(format!("{at:06}")),
        text_edit: Some(CompletionTextEdit::Edit(TextEdit::new(
            span(replace),
            insert,
        ))),
        additional_text_edits: (!after.is_empty())
            .then(|| vec![TextEdit::new(span(end..end), after)]),
        ..CompletionItem::default()
    }
}

pub(crate) struct Hoverer(pub Rc<dyn HoverSource>);

impl HoverProvider for Hoverer {
    fn hover(
        &self,
        text: &Rope,
        offset: usize,
        _: &mut Window,
        _: &mut App,
    ) -> Task<Result<Option<lsp_types::Hover>>> {
        let found = self.0.hover(&text.to_string(), offset);
        Task::ready(Ok(found.map(|hover| lsp_types::Hover {
            range: Some(lsp_types::Range::new(
                text.offset_to_position(hover.range.start),
                text.offset_to_position(hover.range.end),
            )),
            contents: HoverContents::Markup(MarkupContent {
                kind: MarkupKind::Markdown,
                value: markdown(&hover),
            }),
        })))
    }
}

/// A fenced block no line of `text` can close.
fn fenced(text: &str) -> String {
    let longest = text
        .split(|c| c != '`')
        .map(str::len)
        .max()
        .unwrap_or_default();
    let fence = "`".repeat((longest + 1).max(3));
    format!("{fence}\n{text}\n{fence}")
}

/// What [`markdown`] shows, for the card's mark.
pub(crate) fn plain(markdown: &str) -> String {
    let mut fence = None;
    let mut lines = Vec::new();
    for line in markdown.lines() {
        match fence {
            Some(open) if line == open => fence = None,
            Some(_) => lines.push(line.to_owned()),
            None if line.starts_with("```") => fence = Some(line),
            None if line.is_empty() => {}
            None => {
                let mut chars = line.chars();
                let unescaped = std::iter::from_fn(|| match chars.next()? {
                    '\\' => chars.next(),
                    c => Some(c),
                });
                lines.push(unescaped.collect());
            }
        }
    }
    lines.join("\n")
}

/// The card's lines as markdown that shows them literally: they may hold database content.
fn markdown(hover: &Hover) -> String {
    let mut out = String::new();
    if let Some(title) = hover.lines.first() {
        for c in title.chars() {
            if c.is_ascii_punctuation() {
                out.push('\\');
            }
            out.push(if c == '\n' { ' ' } else { c });
        }
    }
    for block in [
        hover.lines.get(1..).map(|rest| rest.join("\n")),
        hover.value.clone(),
    ]
    .into_iter()
    .flatten()
    .filter(|block| !block.is_empty())
    {
        out.push_str("\n\n");
        out.push_str(&fenced(&block));
    }
    out
}
