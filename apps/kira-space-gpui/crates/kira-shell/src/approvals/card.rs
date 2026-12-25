//! One item's card: what it targets, what it does, the kind's body, the risks and the asker.

use kira_ui::overlay::DelayedTooltip as _;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, FontWeight, InteractiveElement as _, IntoElement as _,
    ParentElement as _, SharedString, Styled as _, Window, div, prelude::FluentBuilder as _, px,
};
use kira_core::approvals::{ApprovalKind, Risk, Tone, Verdict, WherePart};
use kira_core::clock::Clock;
use kira_core::slices::Contributions;
use kira_core::text::t;
use kira_core::view::approval::{boxed, detail_row, tone_colour};
use kira_core::view::hue;
use kira_i18n::format;
use kira_i18n::messages::catalog::{common, workbench};
use kira_ui::controls::{
    Badge, BadgeVariant, ButtonSize, ButtonVariant, DATA_FONT, TINT, action_button, badge, tint,
};
use kira_ui::icon::icon;
use kira_ui::mark::{mark, selectable, text};
use kira_ui::overlay::tooltip::tooltip;
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::tokens::{Colour, colours, lengths};
use kira_wire::approvals::Item;

use super::exec::glyph;
use super::{Approvals, seconds_left};

/// The border of a hue chip, against its 15% fill.
const EDGE: f32 = 0.5;

pub(super) fn kind_of(item: &Item, cx: &App) -> Option<Rc<dyn ApprovalKind>> {
    cx.global::<Contributions>()
        .approval_kinds
        .get(item.kind.as_str())
        .cloned()
}

/// Who asked: the kind's words, else where the request came from.
pub(super) fn requester(item: &Item, cx: &App) -> String {
    if let Some(words) = kind_of(item, cx).and_then(|kind| kind.requester(item, cx)) {
        return words.to_string();
    }
    let o = &item.origin;
    [&o.client, &o.cwd, &o.task, &o.step, &o.source]
        .into_iter()
        .filter(|part| !part.is_empty())
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(" · ")
}

/// The status colour of a verdict's hue.
fn hue_colour(name: &str) -> Option<Colour> {
    Some(match name {
        "explain" => colours::STATUS_BLUE,
        "read" => colours::STATUS_GREEN,
        "write" => colours::STATUS_AMBER,
        "schema" => colours::STATUS_PURPLE,
        "delete" => colours::STATUS_RED,
        _ => return None,
    })
}

/// A badge in a tone, with its tip.
fn pill(
    testid: SharedString,
    pill: Badge,
    hue: Option<Colour>,
    tip: Option<SharedString>,
) -> AnyElement {
    let pill = match hue {
        Some(colour) => pill
            .variant(BadgeVariant::Chip)
            .fill(tint(colour, TINT))
            .ink(colour.hsla())
            .edge(tint(colour, EDGE)),
        None => pill,
    };
    let mut wrap = div().id(testid).flex().child(pill.large());
    if let Some(tip) = tip {
        wrap = wrap.delayed_tooltip(tooltip(tip, None));
    }
    wrap.into_any_element()
}

/// A tone's badge; `Caution` is Kira's own read-only check, filled orange.
fn toned(testid: SharedString, icon: &'static str, label: SharedString, tone: Tone) -> Badge {
    badge(testid).icon(icon).label(label).variant(match tone {
        Tone::Ok => BadgeVariant::Ok,
        Tone::Warn => BadgeVariant::Warn,
        Tone::Error => BadgeVariant::Error,
        Tone::Neutral | Tone::Caution => BadgeVariant::Default,
    })
}

fn where_part(part: WherePart) -> AnyElement {
    let words = if part.chip {
        let mut chip = badge("approval-target-chip")
            .label(part.text)
            .data_font(part.data);
        if let Some(colour) = part.color.as_deref().and_then(hue::hue) {
            chip = chip.variant(BadgeVariant::Chip).fill(tint(colour, TINT));
        }
        chip.into_any_element()
    } else {
        let mut words = div().min_w_0().child(text(part.text));
        if part.data {
            words = words.font_family("JetBrains Mono");
        }
        words.into_any_element()
    };
    let mut marked = mark("approval-target-part", div().flex().min_w_0().child(words));
    if let Some(label) = part.label {
        marked = marked.data("part", label);
    }
    marked.into_any_element()
}

fn risk_line(risk: Risk, at: usize) -> AnyElement {
    let testid: SharedString = risk.testid.unwrap_or_else(|| "approval-risk".into());
    let mut line = div()
        .id(("approval-risk", at))
        .flex()
        .items_center()
        .gap(px(lengths::S_2))
        .text_color(tone_colour(risk.tone).hsla())
        .child(icon(glyph(risk.tone)).size(13.0))
        .child(text(risk.text.clone()));
    if let Some(tip) = risk.tooltip {
        line = line.delayed_tooltip(tooltip(tip, None));
    }
    let said = risk.text.clone();
    let mut marked = mark(testid, line).data("tone", risk.tone.name());
    if let Some(limit) = risk.limit {
        marked = marked.data("limit", limit);
    }
    mark("approval-signal", div().child(marked))
        .role(gpui::Role::ListItem, said)
        .into_any_element()
}

fn asked_by(who: String, cx: &App) -> AnyElement {
    let label = t(cx, workbench::APPROVALS_ASKED_BY_LABEL, &[]);
    let row = detail_row(label, mark("approval-origin", div().child(text(who))));
    mark("approval-details", row).into_any_element()
}

impl Approvals {
    pub(super) fn card(
        &mut self,
        item: &Item,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let kind = kind_of(item, cx);
        let body = self.bodies.entry(item.id.clone()).or_default();
        if let Some(kind) = &kind
            && (body.content.is_none() || body.payload != item.payload)
        {
            body.payload.clone_from(&item.payload);
            body.content = Some(kind.content(item, &self.view, window, cx));
            body.details = kind.details(item, window, cx);
        }
        let (content, details) = (body.content.clone(), body.details.clone());

        let mut card = div()
            .flex()
            .flex_col()
            .gap(px(lengths::S_5))
            .py(px(lengths::S_5))
            .child(self.target(item, kind.as_deref(), cx))
            .child(self.verdict_line(item, kind.as_deref(), cx));

        if let (Some(kind), Some(content)) = (&kind, content) {
            let framed = if kind.sections() {
                let frame = div().flex().flex_col().gap(px(lengths::S_4)).min_w_0();
                mark("approval-body", frame.child(content))
                    .data("sections", "true")
                    .into_any_element()
            } else {
                boxed("approval-body", div().child(content))
            };
            card = card.child(framed);
        }

        let risks = self.risks(item, kind.as_deref(), cx);
        if !risks.is_empty() {
            let lines = risks
                .into_iter()
                .enumerate()
                .map(|(at, risk)| risk_line(risk, at));
            card = card.child(mark(
                "approval-signals",
                div()
                    .flex()
                    .flex_col()
                    .gap(px(lengths::S_2))
                    .children(lines),
            ));
        }

        let who = requester(item, cx);
        let who = (!who.is_empty()).then(|| asked_by(who, cx));
        if kind.is_none() {
            card = card.children(who);
        } else {
            let open = self.details.as_deref() == Some(item.id.as_str());
            let (me, id) = (cx.weak_entity(), item.id.clone());
            let toggle = action_button("approval-details-toggle")
                .icon(if open {
                    "chevron-down"
                } else {
                    "chevron-right"
                })
                .label(t(cx, common::DETAILS_TITLE, &[]))
                .variant(ButtonVariant::LinkMeta)
                .size(ButtonSize::Status)
                .on_press(move |_, cx| {
                    let id = id.clone();
                    me.update(cx, |this, cx| {
                        this.details = (this.details.as_deref() != Some(&id)).then_some(id);
                        cx.notify();
                    })
                    .ok();
                });
            let mut section = div().flex().flex_col().items_start().child(toggle);
            if open {
                let body = div()
                    .flex()
                    .flex_col()
                    .gap(px(lengths::S_2))
                    .pt(px(lengths::S_4))
                    .pl(px(16.0))
                    .w_full()
                    .children(details)
                    .children(who);
                section = section.child(body);
            }
            card = card.child(mark("approval-details-section", section));
        }

        mark(format!("approval-item-{}", item.id), card)
            .data("kind", item.kind.clone())
            .into_any_element()
    }

    fn target(
        &self,
        item: &Item,
        kind: Option<&dyn ApprovalKind>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let parts = match kind {
            Some(kind) => kind.where_parts(item, cx),
            None => [&item.target.kind, &item.target.location]
                .into_iter()
                .filter(|part| !part.is_empty())
                .map(|part| WherePart {
                    text: part.clone().into(),
                    ..WherePart::default()
                })
                .collect(),
        };
        let glyph = kind.and_then(|kind| kind.target_icon(item));
        let mut row = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_x(px(lengths::S_4))
            .children(
                glyph.map(|glyph| mark("approval-target-icon", div().flex_none().child(glyph))),
            )
            .child(mark(
                "approval-target-name",
                div()
                    .min_w_0()
                    .text_scale(TextSize::Lg)
                    .font_weight(FontWeight::MEDIUM)
                    .when(kind.is_some_and(|kind| kind.target_data()), |el| {
                        el.font_family(DATA_FONT)
                    })
                    .child(selectable(
                        "approval-target-name-text",
                        item.target.name.clone(),
                    )),
            ));
        if !parts.is_empty() {
            let kinds = div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_x(px(lengths::S_3))
                .text_color(colours::FG_MUTED.hsla())
                .children(parts.into_iter().map(where_part));
            row = row.child(mark("approval-target-kind", kinds));
        }
        mark("approval-target", row).into_any_element()
    }

    fn verdict_line(
        &self,
        item: &Item,
        kind: Option<&dyn ApprovalKind>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let verdict = kind
            .and_then(|kind| kind.verdict(item, cx))
            .unwrap_or_else(|| Verdict {
                label: kind.map_or_else(
                    || item.operation.class.clone().into(),
                    |kind| kind.operation(item, cx),
                ),
                tone: match item.operation.tone.as_str() {
                    "caution" => Tone::Warn,
                    "danger" => Tone::Error,
                    _ => Tone::Neutral,
                },
                icon: "circle-filled",
                ..Verdict::default()
            });
        let hue = verdict.hue.and_then(hue_colour);
        let mut row = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(lengths::S_2))
            .child({
                let id: SharedString = "approval-operation".into();
                let mut shown = toned(id.clone(), verdict.icon, verdict.label, verdict.tone)
                    .medium()
                    .attr("hue", verdict.hue.unwrap_or_default());
                if verdict.lock {
                    shown = shown.child(mark("approval-operation-lock", icon("lock").size(12.0)));
                }
                let caution = (verdict.tone == Tone::Caution).then_some(colours::STATUS_ORANGE);
                pill(id, shown, hue.or(caution), verdict.tooltip.clone())
            })
            .children(verdict.facts.into_iter().map(|fact| {
                let testid = fact.testid.unwrap_or_else(|| "approval-fact".into());
                let shown = toned(testid.clone(), fact.icon, fact.text, fact.tone)
                    .attr("tone", fact.tone.name());
                let caution = (fact.tone == Tone::Caution).then_some(colours::STATUS_ORANGE);
                pill(testid, shown, caution, fact.tooltip)
            }));
        if let Some(left) = seconds_left(item.expires_at, Clock::now(cx).as_millisecond()) {
            let words = if left == 0 {
                t(cx, common::EXPIRED_STATUS, &[])
            } else {
                let time = format::elapsed(left as f64 * 1000.0);
                t(cx, common::LEFT_STATUS, &[("time", time.into())])
            };
            row = row.child(div().flex_1()).child(mark(
                "approval-countdown",
                div()
                    .flex_none()
                    .text_color(colours::FG_SUBTLE.hsla())
                    .child(text(words)),
            ));
        }
        mark("approval-line", row).into_any_element()
    }

    fn risks(
        &self,
        item: &Item,
        kind: Option<&dyn ApprovalKind>,
        cx: &mut Context<Self>,
    ) -> Vec<Risk> {
        let risk = |text: String, tone, testid: &'static str| Risk {
            text: text.into(),
            tone,
            testid: Some(testid.into()),
            tooltip: None,
            limit: None,
        };
        let mut out = Vec::new();
        if !item.agent_note.is_empty() {
            let note = item.agent_note.clone();
            let words = t(
                cx,
                workbench::APPROVALS_RISK_AGENT_CONFIRM_STATUS,
                &[("note", note.into())],
            );
            out.push(risk(words, Tone::Warn, "approval-agent-confirm"));
        }
        if item.reason == "confirm" {
            let words = t(cx, workbench::APPROVALS_RISK_AGENT_REQUESTED_STATUS, &[]);
            out.push(risk(words, Tone::Neutral, "approval-agent-requested"));
        }
        match kind {
            Some(kind) => out.extend(kind.risks(item, cx)),
            None => {
                let words = t(cx, workbench::APPROVALS_RISK_UNSUPPORTED_STATUS, &[]);
                out.push(risk(words, Tone::Warn, "approval-unsupported"));
            }
        }
        let view = self.view.read(cx);
        let error = view.error_of(&item.id).map(str::to_owned);
        if view.is_broken(&item.id) {
            let words = t(cx, workbench::APPROVALS_RISK_UNREADABLE_STATUS, &[]);
            let mut line = risk(words, Tone::Error, "approval-unreadable");
            let tip = t(cx, workbench::APPROVALS_RISK_UNREADABLE_TOOLTIP, &[]);
            line.tooltip = Some(tip.into());
            out.push(line);
        }
        if let Some(error) = error {
            out.push(risk(error, Tone::Error, "approval-error"));
        }
        out
    }
}
