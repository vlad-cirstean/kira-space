//! The dialog: one item at a time, its requester's group beside it, and a footer that stays put.
//! Two-key chords only (Mod+Enter approves, Mod+Backspace denies): a key typed for another surface
//! never answers.

use gpui::{
    AnyElement, App, Context, IntoElement as _, ParentElement as _, Styled as _, Window, div, px,
};
use kira_core::shortcuts::{ShortcutId, chord};
use kira_core::text::t;
use kira_core::view::hue;
use kira_i18n::messages::catalog::{common, workbench};
use kira_ui::controls::{BadgeVariant, ButtonSize, ButtonVariant, action_button, badge};
use kira_ui::mark::mark;
use kira_ui::overlay::tooltip::tooltip_card;
use kira_ui::overlay::{DialogSize, dialog};
use kira_ui::panel::{TabSpec, tabs};
use kira_ui::tokens::lengths;
use kira_wire::approvals::Item;

use super::Approvals;
use super::card::{kind_of, requester};
use crate::prompts::chorded;

/// Who an item belongs to: its agent session, else its task, else client and folder.
fn group_key(item: &Item) -> String {
    let o = &item.origin;
    if !o.session.is_empty() {
        format!("session:{}", o.session)
    } else if !o.task.is_empty() {
        format!("task:{}", o.task)
    } else {
        format!("client:{}|{}", o.client, o.cwd)
    }
}

/// Items by requester, oldest first inside a group and between groups.
fn grouped(mine: &[Item]) -> Vec<(String, Vec<&Item>)> {
    let mut groups: Vec<(String, Vec<&Item>)> = Vec::new();
    for item in mine {
        let key = group_key(item);
        match groups.iter_mut().find(|(k, _)| *k == key) {
            Some((_, items)) => items.push(item),
            None => groups.push((key, vec![item])),
        }
    }
    groups
}

/// The label of the first required input still blank.
fn blank_input(item: &Item, this: &Approvals, cx: &App) -> Option<String> {
    let view = this.view.read(cx);
    kind_of(item, cx)?
        .required_inputs(item, cx)
        .into_iter()
        .find(|(name, _)| !view.has_input(&item.id, name))
        .map(|(_, label)| label.to_string())
}

impl Approvals {
    /// Kind code on the item and nothing typed still blank.
    fn approvable(&self, item: &Item, cx: &App) -> bool {
        kind_of(item, cx).is_some() && !self.view.read(cx).is_broken(&item.id)
    }

    pub(super) fn dialog(
        &mut self,
        mine: &[Item],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let groups = grouped(mine);
        let focus = self.view.read(cx).focus_id.clone();
        let focused = mine.iter().find(|item| Some(&item.id) == focus.as_ref());
        let at = focused
            .map(group_key)
            .into_iter()
            .chain(self.group.clone())
            .find_map(|key| groups.iter().position(|(k, _)| *k == key))
            .unwrap_or(0);
        let (key, items) = &groups[at];
        self.group = Some(key.clone());
        let current = focused.unwrap_or(items[0]);

        let me = cx.weak_entity();
        let mut view = dialog(
            "approvals-dialog",
            t(cx, workbench::APPROVALS_DIALOG_TITLE, &[]),
            t(cx, common::ACTION_CLOSE_LABEL, &[]),
        )
        .header_testid("approvals-header")
        .header_hue(
            hue::resolved(&current.target.color).to_owned(),
            hue::band(&current.target.color).map(|(rest, _)| rest.hsla()),
        )
        .footer_testid("approvals-footer")
        .size(DialogSize::Xxl)
        .fixed_height(true)
        .flush_ends()
        .prompt(true)
        .top(self.top)
        .on_close(move |_, cx| {
            me.update(cx, |this, cx| this.minimise(cx)).ok();
        });

        if items.len() > 1 {
            let position = items.iter().position(|i| i.id == current.id).unwrap_or(0) + 1;
            let words = t(
                cx,
                common::OF_TOTAL_LABEL,
                &[("value", position.into()), ("total", items.len().into())],
            );
            view = view.description(
                div().flex().child(
                    badge("approvals-position")
                        .variant(BadgeVariant::Count)
                        .label(words),
                ),
            );
        }
        if groups.len() > 1 {
            view = view.body(self.requesters(&groups, key, cx));
        }
        let card = self.card(current, window, cx);
        view = view.body(card).footer(self.footer(current, items, cx));

        let (me, current) = (cx.weak_entity(), current.clone());
        chorded(div().absolute().inset_0(), move |approve, _, cx| {
            me.update(cx, |this, cx| {
                let allowed = !this.view.read(cx).is_answering(&current.id)
                    && (!approve
                        || this.approvable(&current, cx)
                            && blank_input(&current, this, cx).is_none());
                if allowed {
                    this.answer(vec![current.id.clone()], approve, cx);
                }
            })
            .ok();
        })
        .child(view)
        .into_any_element()
    }

    fn requesters(
        &self,
        groups: &[(String, Vec<&Item>)],
        shown: &str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let specs = groups
            .iter()
            .map(|(key, items)| {
                let mut who = requester(items[0], cx);
                if who.is_empty() {
                    who = t(cx, common::ORIGIN_AGENT_LABEL, &[]);
                }
                TabSpec::new(key.clone(), format!("{who} {}", items.len()))
                    .testid(format!("approvals-session-{key}"))
            })
            .collect();
        let firsts: Vec<(String, String)> = groups
            .iter()
            .map(|(key, items)| (key.clone(), items[0].id.clone()))
            .collect();
        let me = cx.weak_entity();
        let strip =
            tabs("approvals-sessions", specs, shown.to_owned()).on_select(move |key, _, cx| {
                if let Some((_, first)) = firsts.iter().find(|(k, _)| k == key) {
                    me.update(cx, |this, cx| this.open(Some(first), cx)).ok();
                }
            });
        div()
            .flex()
            .pt(px(lengths::S_4))
            .child(strip)
            .into_any_element()
    }

    fn footer(&self, current: &Item, group: &[&Item], cx: &mut Context<Self>) -> AnyElement {
        let option =
            kind_of(current, cx).and_then(|kind| kind.footer_option(current, &self.view, cx));
        let view = self.view.read(cx);
        let busy = view.is_answering(&current.id);
        let all_busy = group.iter().any(|item| view.is_answering(&item.id));
        let words = kind_of(current, cx).and_then(|kind| kind.labels(current, cx));
        let approve_words = words.as_ref().map(|(approve, _)| approve.clone());
        let deny_words = words.map(|(_, deny)| deny);
        let mut row = div().flex().flex_1().items_center().gap(px(lengths::S_3));
        if group.len() > 1 {
            let ids: Vec<String> = group.iter().map(|item| item.id.clone()).collect();
            let me = cx.weak_entity();
            let label = t(
                cx,
                workbench::APPROVALS_DENY_ALL_LABEL,
                &[("count", group.len().into())],
            );
            // Only the shown item can be approved, by its own click; Deny is safe in bulk.
            row = row.child(
                action_button("approvals-deny-all")
                    .label(label)
                    .variant(ButtonVariant::DialogDeny)
                    .size(ButtonSize::Kira)
                    .pending(all_busy)
                    .on_press(move |_, cx| {
                        let ids = ids.clone();
                        me.update(cx, |this, cx| this.answer(ids, false, cx)).ok();
                    }),
            );
        }
        let (me, id) = (cx.weak_entity(), current.id.clone());
        let deny = action_button(format!("approval-deny-{}", current.id))
            .label(deny_words.unwrap_or_else(|| t(cx, common::ACTION_DENY_LABEL, &[]).into()))
            .shortcut(chord(ShortcutId::PromptDeny, cx))
            .variant(ButtonVariant::DialogDeny)
            .size(ButtonSize::KiraLg)
            .pending(busy)
            .on_press(move |_, cx| {
                let id = id.clone();
                me.update(cx, |this, cx| this.answer(vec![id], false, cx))
                    .ok();
            });
        let mut buttons = div().flex().gap(px(lengths::S_2)).child(deny);
        if self.approvable(current, cx) {
            let blank = blank_input(current, self, cx);
            let (me, id) = (cx.weak_entity(), current.id.clone());
            let mut approve = action_button(format!("approval-approve-{}", current.id))
                .label(
                    approve_words
                        .unwrap_or_else(|| t(cx, common::ACTION_APPROVE_LABEL, &[]).into()),
                )
                .shortcut(chord(ShortcutId::FormSubmit, cx))
                .chip_mark("approval-chord-approve-shortcut")
                .variant(ButtonVariant::DialogApprove)
                .size(ButtonSize::KiraLg)
                .pending(busy)
                .disabled(blank.is_some())
                .on_press(move |_, cx| {
                    let id = id.clone();
                    me.update(cx, |this, cx| this.answer(vec![id], true, cx))
                        .ok();
                });
            if let Some(label) = blank {
                let tip = t(
                    cx,
                    workbench::APPROVALS_INPUT_REQUIRED_TOOLTIP,
                    &[("label", label.into())],
                );
                approve = approve.tooltip(tooltip_card(tip));
            }
            buttons = buttons.child(approve);
        }
        let actions = div()
            .flex()
            .items_center()
            .gap(px(lengths::S_3))
            .children(option)
            .child(buttons);
        row = row
            .child(div().flex_1())
            .child(mark("approval-actions", actions));
        mark("approval-footer", row).into_any_element()
    }
}
