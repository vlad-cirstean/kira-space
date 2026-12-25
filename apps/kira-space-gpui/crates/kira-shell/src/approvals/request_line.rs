//! A request line in reader-distinct parts: origin and path coloured on one line, then one query
//! pair per line. The text is the raw URL (no parsing, no decoding), so kept references land.

use super::kinds::KEPT_ALPHA;
use kira_ui::controls::tint;
use kira_ui::overlay::DelayedTooltip as _;
use std::ops::Range;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, FontWeight, HighlightStyle, InteractiveElement as _, IntoElement as _,
    ParentElement as _, Styled as _, div, px,
};
use kira_core::view::method::method_colour;
use kira_studio::api::reference::spans;
use kira_studio::api::url;
use kira_ui::mark::{mark, text};
use kira_ui::overlay::tooltip::tooltip;
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::tokens::{Colour, colours, lengths};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Scheme,
    Host,
    Port,
    Path,
    Var,
    Sep,
    Key,
    Value,
    Hash,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Self::Scheme => "scheme",
            Self::Host => "host",
            Self::Port => "port",
            Self::Path => "path",
            Self::Var => "var",
            Self::Sep => "sep",
            Self::Key => "key",
            Self::Value => "value",
            Self::Hash => "hash",
        }
    }

    fn colour(self) -> Colour {
        match self {
            Self::Scheme | Self::Host | Self::Port | Self::Path => colours::FG,
            Self::Var => colours::VAR_RESOLVED,
            Self::Sep => colours::SYNTAX_META,
            Self::Key => colours::SYNTAX_PROPERTY,
            Self::Value => colours::SYNTAX_STRING,
            Self::Hash => colours::FG_MUTED,
        }
    }
}

#[derive(Clone)]
struct Token {
    kind: Kind,
    /// Bytes of the URL.
    range: Range<usize>,
}

struct Pair {
    lead: Vec<Token>,
    value: Vec<Token>,
    value_range: Range<usize>,
}

struct Line {
    origin: Vec<Token>,
    segments: Vec<Vec<Token>>,
    pairs: Vec<Pair>,
    hash: Option<Token>,
}

/// `{{name}}` references become `Var` tokens inside any part.
fn with_vars(url: &str, range: Range<usize>, kind: Kind) -> Vec<Token> {
    let from = range.start;
    spans(&url[range])
        .into_iter()
        .filter(|span| !span.range.is_empty())
        .map(|span| Token {
            kind: if span.reference.is_some() {
                Kind::Var
            } else {
                kind
            },
            range: from + span.range.start..from + span.range.end,
        })
        .collect()
}

/// The last `:` of the authority after any userinfo that is not inside a reference.
fn port_at(authority: &str) -> Option<usize> {
    let at = authority.rfind(':')?;
    let inside = authority.rfind('@').is_some_and(|user| at < user)
        || authority[at..].contains("}}")
        || authority[at..].contains(']');
    (!inside).then_some(at)
}

fn tokenize(url: &str) -> Line {
    let (base, query, hash) = url::split(url);
    let auth_from = base.find("://").map_or(0, |at| at + 3);
    let auth_to = base[auth_from..]
        .find('/')
        .map_or(base.len(), |at| auth_from + at);
    let port = port_at(&base[auth_from..auth_to]).map(|at| auth_from + at);

    let mut origin = Vec::new();
    if auth_from > 0 {
        origin.push(Token {
            kind: Kind::Scheme,
            range: 0..auth_from,
        });
    }
    origin.extend(with_vars(
        url,
        auth_from..port.unwrap_or(auth_to),
        Kind::Host,
    ));
    if let Some(port) = port {
        origin.push(Token {
            kind: Kind::Port,
            range: port..auth_to,
        });
    }

    let mut segments = Vec::new();
    let mut at = auth_to;
    while at < base.len() {
        let end = base[at + 1..]
            .find('/')
            .map_or(base.len(), |next| at + 1 + next);
        segments.push(with_vars(url, at..end, Kind::Path));
        at = end;
    }

    let mut pairs = Vec::new();
    if url[base.len()..].starts_with('?') {
        let mut next = base.len() + 1;
        for (index, raw) in query.split('&').enumerate() {
            let from = next;
            next += raw.len() + 1;
            if raw.is_empty() {
                continue;
            }
            let sep = |at: usize| Token {
                kind: Kind::Sep,
                range: at..at + 1,
            };
            let eq = raw.find('=').map(|at| from + at);
            // The separator before the pair: `?` for the first, else `&`.
            let mut lead = vec![sep(if index == 0 { base.len() } else { from - 1 })];
            lead.extend(with_vars(
                url,
                from..eq.unwrap_or(from + raw.len()),
                Kind::Key,
            ));
            lead.extend(eq.map(sep));
            let value_range = eq.map_or(from + raw.len(), |eq| eq + 1)..from + raw.len();
            pairs.push(Pair {
                lead,
                value: with_vars(url, value_range.clone(), Kind::Value),
                value_range,
            });
        }
    }

    let hash = (!hash.is_empty() || url.ends_with('#')).then(|| Token {
        kind: Kind::Hash,
        range: url.len() - hash.len() - 1..url.len(),
    });
    Line {
        origin,
        segments,
        pairs,
        hash,
    }
}

/// One token, with the kept references inside it marked.
fn token(url: &str, token: &Token, kept: &[Range<usize>], in_origin: bool) -> AnyElement {
    let Range { start, end } = token.range;
    let words = url[start..end].to_owned();
    let style = HighlightStyle {
        background_color: Some(tint(colours::INFO, KEPT_ALPHA)),
        ..HighlightStyle::default()
    };
    let marks: Vec<_> = kept
        .iter()
        .filter(|range| range.end > start && range.start < end)
        .map(|range| {
            (
                range.start.max(start) - start..range.end.min(end) - start,
                style,
            )
        })
        .collect();
    let semibold = matches!(token.kind, Kind::Scheme | Kind::Host | Kind::Port)
        || (in_origin && token.kind == Kind::Var);
    let mut words = text(words);
    if !marks.is_empty() {
        let ranges = marks.iter().map(|(range, _)| range.clone()).collect();
        words = words.highlights(marks).mark_ranges("match", ranges);
    }
    let el = div()
        .min_w_0()
        .text_color(token.kind.colour().hsla())
        .when(semibold, |el| el.font_weight(FontWeight::SEMIBOLD))
        .child(words);
    mark("api-approval-token", el)
        .data("token", token.kind.name())
        .into_any_element()
}

fn run(url: &str, tokens: &[Token], kept: &[Range<usize>], in_origin: bool) -> gpui::Div {
    div()
        .flex()
        .min_w_0()
        .max_w_full()
        .children(tokens.iter().map(|t| token(url, t, kept, in_origin)))
}

/// `kept` are the byte ranges of `url` that read a saved variable.
pub(super) fn request_line(method: &str, url: &str, kept: &[Range<usize>]) -> gpui::Div {
    let line = tokenize(url);
    let verb = method.to_ascii_uppercase();
    let verb_el = div()
        .mr(px(lengths::S_4))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(method_colour(&verb).hsla())
        .child(text(method.to_owned()));
    let verb_el = mark("api-approval-token", verb_el)
        .data("token", "method")
        .data("method", verb);

    let pairs = line.pairs.iter().enumerate().map(|(index, pair)| {
        let value = (!pair.value.is_empty()).then(|| {
            let whole = url[pair.value_range.clone()].to_owned();
            let cut = div()
                .id(("api-approval-query-value", index))
                .flex()
                .flex_1()
                .min_w_0()
                .truncate()
                .delayed_tooltip(tooltip(whole, None))
                .children(pair.value.iter().map(|t| token(url, t, kept, false)));
            mark("api-approval-query-value", cut)
        });
        let row = div()
            .flex()
            .flex_basis(gpui::relative(1.0))
            .min_w_0()
            .max_w_full()
            .pl(px(lengths::S_6))
            .child(run(url, &pair.lead, kept, false).flex_none())
            .children(value);
        mark("api-approval-query-pair", row)
    });

    div()
        .flex()
        .flex_wrap()
        .items_baseline()
        .min_w_0()
        .font_family("JetBrains Mono")
        .text_scale(TextSize::Md)
        .child(verb_el)
        .child(mark(
            "api-approval-url-origin",
            run(url, &line.origin, kept, true),
        ))
        .children(
            line.segments
                .iter()
                .map(|s| mark("api-approval-url-segment", run(url, s, kept, false))),
        )
        .children(pairs)
        .children(line.hash.iter().map(|t| token(url, t, kept, false)))
}
