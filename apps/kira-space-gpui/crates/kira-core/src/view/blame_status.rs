//! The status bar item of the caret line's blame: author and age, the subject in its card.

use gpui::{Context, Entity, IntoElement, ParentElement as _, Render, Styled as _, Subscription};
use gpui::{Window, div, px};
use kira_i18n::messages::catalog::{common, space};
use kira_i18n::{Translator, format};
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button};
use kira_ui::mark::text;
use kira_ui::overlay::tooltip_card;
use kira_ui::scale::BLAME_STATUS_MAX_W;

use crate::clock::Clock;
use crate::text::t;
use crate::work::blame::{BlameLine, BlameStatus, blame_status, clamp_subject};

pub struct BlameStatusItem {
    status: Entity<BlameStatus>,
    translator: Translator,
    _changed: Subscription,
}

impl BlameStatusItem {
    pub fn new(window_key: &str, cx: &mut Context<Self>) -> Self {
        let status = blame_status(window_key, cx);
        let changed = cx.observe(&status, |_, _, cx| cx.notify());
        Self {
            status,
            translator: Translator::new(Clock::locale(cx).clone()),
            _changed: changed,
        }
    }
}

impl Render for BlameStatusItem {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // No commit, no item: neither an unblamed line nor an uncommitted one shows.
        let status = self.status.read(cx);
        let BlameLine::Resolved {
            sha,
            author,
            author_time_seconds,
            summary,
            ..
        } = status.status.clone()
        else {
            return div().into_any_element();
        };
        let can_reveal = status.can_reveal();
        let now = Clock::now(cx).as_millisecond();
        let age = format::age_compact(&self.translator, author_time_seconds, now);
        let shown = t(
            cx,
            common::COMMA_PAIR_LABEL,
            &[("first", author.as_str().into()), ("second", age.into())],
        );
        let mut subject = clamp_subject(&summary);
        if subject.is_empty() {
            subject = t(cx, space::REPO_BLAME_NO_MESSAGE_LABEL, &[]);
        }
        let when = format::relative(&self.translator, author_time_seconds * 1000, now);
        let aria = t(
            cx,
            space::REPO_BLAME_STATUS_ARIA,
            &[
                ("author", author.as_str().into()),
                ("when", when.into()),
                ("subject", subject.as_str().into()),
            ],
        );
        let mut card = tooltip_card(subject)
            .row(t(cx, common::FIELD_AUTHOR_LABEL, &[]), author)
            .row(
                t(cx, common::FIELD_DATE_LABEL, &[]),
                format::absolute_utc(author_time_seconds),
            );
        if can_reveal {
            card = card.hint(t(cx, space::REPO_BLAME_REVEAL_HINT, &[]));
        }
        let held = self.status.clone();
        action_button("blame-status")
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::Status)
            .icon("git-commit")
            .content(
                div()
                    .max_w(px(BLAME_STATUS_MAX_W))
                    .truncate()
                    .child(text(shown)),
            )
            .name(aria)
            .tooltip(card)
            .disabled(!can_reveal)
            .on_press(move |_, cx| {
                // Called outside the store's own update: a reveal may reach it again.
                let reveal = held.read(cx).reveal_handle();
                if let Some(reveal) = reveal {
                    reveal(&sha, cx);
                }
            })
            .into_any_element()
    }
}
