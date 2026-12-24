//! One value of an exec field, drawn by its shape, in the theme's syntax colours.

use gpui::prelude::FluentBuilder as _;
use gpui::{AnyElement, FontWeight, IntoElement as _, ParentElement as _, Styled as _, div, px};
use kira_core::view::method::method_colour;
use kira_ui::controls::{BadgeVariant, badge};
use kira_ui::icon::icon;
use kira_ui::mark::{mark, text};
use kira_ui::tokens::{Colour, colours, lengths};

use super::exec::{Token, Value};
use super::exec_glyphs::kind_icon;

const NUMBERED: [&str; 3] = ["pullRequest", "issue", "number"];

fn colour(kind: &str) -> Colour {
    match kind {
        "verb" => colours::SYNTAX_KEYWORD,
        "path" => colours::SYNTAX_FUNCTION,
        "flag" => colours::SYNTAX_ATTRIBUTE,
        "value" | "body" => colours::SYNTAX_STRING,
        "var" => colours::VAR_RESOLVED,
        "masked" => colours::FG_MUTED,
        "sep" => colours::SYNTAX_META,
        "number" => colours::SYNTAX_NUMBER,
        _ => colours::FG,
    }
}

/// One token, with the space before it unless it joins the previous one.
fn token(token: &Token, first: bool) -> AnyElement {
    let words = if first || token.join {
        token.text.clone()
    } else {
        format!(" {}", token.text)
    };
    let el = div()
        .min_w_0()
        .text_color(colour(&token.kind).hsla())
        .when(matches!(token.kind.as_str(), "bin" | "verb"), |el| {
            el.font_weight(FontWeight::SEMIBOLD)
        })
        .child(text(words));
    mark("exec-token", el)
        .data("token", token.kind.clone())
        .into_any_element()
}

pub(super) fn tokens(tokens: &[Token]) -> gpui::Div {
    div()
        .flex()
        .flex_wrap()
        .min_w_0()
        .font_family("JetBrains Mono")
        .children(tokens.iter().enumerate().map(|(at, t)| token(t, at == 0)))
}

fn joined(tokens: &[Token]) -> String {
    let mut out = String::new();
    for (at, t) in tokens.iter().enumerate() {
        if at > 0 && !t.join {
            out.push(' ');
        }
        out.push_str(&t.text);
    }
    out
}

/// The parts cut at separator tokens: `segments[i]` and `segments[i + 1]` sit around `seps[i]`.
fn split(parts: &[Token]) -> (Vec<&[Token]>, Vec<&str>) {
    let segments = parts.split(|t| t.kind == "sep").collect();
    let seps = parts
        .iter()
        .filter(|t| t.kind == "sep")
        .map(|t| t.text.as_str())
        .collect();
    (segments, seps)
}

fn line() -> gpui::Div {
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .min_w_0()
        .gap(px(lengths::S_2))
        .font_family("JetBrains Mono")
}

fn arrow() -> AnyElement {
    icon("arrow-right").size(12.0).into_any_element()
}

fn shaped(shape: &'static str, el: gpui::Div) -> AnyElement {
    mark("exec-value", el)
        .data("shape", shape)
        .into_any_element()
}

fn chip(testid: &'static str) -> kira_ui::controls::Badge {
    badge(testid)
        .variant(BadgeVariant::Chip)
        .fill(colours::BG_INPUT.hsla())
        .data_font(true)
}

fn mount(value: &Value) -> Option<AnyElement> {
    let (segments, _) = split(&value.parts);
    let [source, target, rest @ ..] = segments.as_slice() else {
        return None;
    };
    let ro = rest.first().is_some_and(|mode| joined(mode) == "ro");
    let mode = badge("exec-mount-mode")
        .variant(if ro {
            BadgeVariant::Ok
        } else {
            BadgeVariant::Warn
        })
        .icon(if ro { "lock" } else { "unlock" })
        .label(if ro { "ro" } else { "rw" });
    let el = line()
        .child(tokens(source))
        .child(arrow())
        .child(tokens(target))
        .child(mode);
    Some(shaped("mount", el))
}

fn port(value: &Value) -> Option<AnyElement> {
    let (mut segments, seps) = split(&value.parts);
    let protocol = (seps.last() == Some(&"/"))
        .then(|| segments.pop())
        .flatten();
    let (ip, host, container) = match *segments.as_slice() {
        [container] => (None, None, container),
        [host, container] => (None, Some(host), container),
        [ip, host, container] => (Some(ip), Some(host), container),
        _ => return None,
    };
    let mut el = line();
    if let Some(ip) = ip.filter(|ip| !ip.is_empty()) {
        el = el.child(tokens(ip)).child(text("·"));
    }
    if let Some(host) = host {
        el = el.child(tokens(host)).child(arrow());
    }
    el = el.child(tokens(container));
    if let Some(protocol) = protocol {
        el = el.child(
            badge("exec-port-protocol")
                .data_font(true)
                .label(joined(protocol)),
        );
    }
    Some(shaped("port", el))
}

fn pair(value: &Value) -> Option<AnyElement> {
    let (segments, seps) = split(&value.parts);
    let [key, val] = segments.as_slice() else {
        return None;
    };
    if seps.first() != Some(&"=") {
        return None;
    }
    let el = chip("exec-kv-chip")
        .child(
            div()
                .text_color(colours::SYNTAX_ATTRIBUTE.hsla())
                .child(text(joined(key))),
        )
        .child(
            div()
                .text_color(colours::SYNTAX_META.hsla())
                .child(text("=")),
        )
        .child(tokens(val));
    Some(shaped("kv", div().flex().child(el)))
}

fn kinds(value: &Value) -> AnyElement {
    let (segments, seps) = split(&value.parts);
    let slash = seps.iter().position(|s| *s == "/");
    let words = slash.map_or(segments.len(), |at| at + 1);
    let chips = segments.iter().take(words).map(|segment| {
        let word = joined(segment);
        chip("exec-kind-chip").icon(kind_icon(&word)).child(
            div()
                .text_color(colours::SYNTAX_KEYWORD.hsla())
                .child(text(word)),
        )
    });
    let mut el = line().children(chips);
    if let Some(name) = slash.and_then(|at| segments.get(at + 1)) {
        el = el.child(tokens(name));
    }
    shaped("kind", el)
}

/// A single short word that is not a path, body or command.
fn single(value: &Value) -> Option<&Token> {
    let [only] = value.parts.as_slice() else {
        return None;
    };
    let long = only.text.chars().count() > 32 || only.text.contains(char::is_whitespace);
    (!long && !matches!(only.kind.as_str(), "path" | "body" | "cmd")).then_some(only)
}

pub(super) fn value(value: &Value, shape: &str, field: &str) -> AnyElement {
    let shaped = match shape {
        "mount" => mount(value),
        "port" => port(value),
        "kv" => pair(value),
        "kind" => Some(kinds(value)),
        _ => None,
    };
    if let Some(shaped) = shaped {
        return shaped;
    }
    let Some(only) = single(value) else {
        return tokens(&value.parts).into_any_element();
    };
    if field == "method" {
        let words = div()
            .text_color(method_colour(&only.text).hsla())
            .child(text(only.text.clone()));
        let pill = chip("exec-chip").attr("token", "method").child(words);
        return div().flex().child(pill).into_any_element();
    }
    if only.kind == "number" && NUMBERED.contains(&field) {
        let hash = div().text_color(colours::FG_MUTED.hsla()).child(text("#"));
        return line()
            .gap_0()
            .child(hash)
            .child(token(only, true))
            .into_any_element();
    }
    let words = div()
        .text_color(colour(&only.kind).hsla())
        .child(text(only.text.clone()));
    let pill = chip("exec-chip")
        .attr("token", only.kind.clone())
        .child(words);
    div().flex().min_w_0().child(pill).into_any_element()
}
