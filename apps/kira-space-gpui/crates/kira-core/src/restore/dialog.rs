//! The dialog that offers what a restart cut: a presentation of [`Row`]s. The host owns the data,
//! the calls and the placement.

use kira_ui::scale::IconSize;
use kira_ui::scale::LEADING_NORMAL;
use kira_ui::scale::RESTORE_UNDER_LABEL;
use std::collections::{HashMap, HashSet};

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _, Styled as _,
    div, px,
};
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, workbench};
use kira_ui::controls::{
    ButtonSize, ButtonVariant, DATA_FONT, SpinnerIcon, action_button, badge, error_alert, spinner,
};
use kira_ui::forms::{form_checkbox, section_heading};
use kira_ui::scale;
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::{
    icon::icon,
    mark::{mark, text},
    overlay::DialogSize,
    tokens::{colours, lengths},
};

use super::{Row, RowState};
use crate::text::t;
use crate::view::dialog_host::framed;

/// What the person picked in the dialog.
#[derive(Default)]
pub struct Picks {
    /// Ids the person unchecked, so late rows start checked.
    excluded: HashSet<String>,
    /// Second choices the person set.
    choices: HashMap<String, bool>,
    show_unavailable: bool,
}

impl Picks {
    pub fn checked(&self, id: &str) -> bool {
        !self.excluded.contains(id)
    }

    fn choice_on(&self, row: &Row) -> bool {
        row.choice.as_ref().is_some_and(|choice| {
            choice.required || self.choices.get(&row.id).copied().unwrap_or(choice.default)
        })
    }
}

/// What the person confirmed: the chosen ready rows, and those of them with their option on.
#[derive(Clone)]
pub struct Confirmed {
    pub ids: Vec<String>,
    pub options: Vec<String>,
}

pub struct Sheet<'a> {
    pub title: String,
    pub description: String,
    /// The footer button that dismisses; none where the X already does.
    pub dismiss_label: Option<String>,
    pub dismissing: bool,
    pub rows: &'a [Row],
    pub pending: bool,
    /// The app offered it by itself, at its start.
    pub unasked: bool,
    pub call_error: &'a str,
}

/// [`RestoreDialog::picks`] and [`RestoreDialog::picks_mut`] over the field at `$($picks)+`.
#[macro_export]
macro_rules! picks_field {
    ($($picks:ident).+) => {
        fn picks(&self) -> &$crate::restore::Picks {
            &self.$($picks).+
        }

        fn picks_mut(&mut self) -> &mut $crate::restore::Picks {
            &mut self.$($picks).+
        }
    };
}

pub trait RestoreDialog: Sized + 'static {
    fn picks(&self) -> &Picks;
    fn picks_mut(&mut self) -> &mut Picks;
    fn confirm(&mut self, choice: Confirmed, cx: &mut Context<Self>);
    /// The X and Escape.
    fn close(&mut self, cx: &mut Context<Self>);
    /// The footer button of [`Sheet::dismiss_label`].
    fn dismiss(&mut self, cx: &mut Context<Self>) {
        self.close(cx);
    }
}

pub fn restore_dialog<V: RestoreDialog>(
    view: &V,
    sheet: Sheet<'_>,
    cx: &mut Context<V>,
) -> AnyElement {
    let listed: Vec<&Row> = sheet
        .rows
        .iter()
        .filter(|row| row.state != RowState::Unavailable)
        .collect();
    let gone: Vec<&Row> = sheet
        .rows
        .iter()
        .filter(|row| row.state == RowState::Unavailable)
        .collect();
    let ready: Vec<String> = listed
        .iter()
        .filter(|row| row.state == RowState::Ready)
        .map(|row| row.id.clone())
        .collect();
    let picks = view.picks();
    let ids: Vec<String> = ready
        .iter()
        .filter(|id| picks.checked(id))
        .cloned()
        .collect();
    let chosen = ids.len();
    let options = listed
        .iter()
        .filter(|row| ids.contains(&row.id) && picks.choice_on(row))
        .map(|row| row.id.clone())
        .collect();
    let confirmed = Confirmed { ids, options };

    let close = cx.listener(|this: &mut V, (), _, cx| this.close(cx));
    let submit = cx.listener(move |this: &mut V, (), _, cx| this.confirm(confirmed.clone(), cx));
    let count = i64::try_from(chosen).unwrap_or(i64::MAX);
    let label = t(
        cx,
        workbench::RESTORE_SUBMIT_LABEL,
        &[("count", Arg::Count(count))],
    );
    let mut out = framed("restore-dialog", sheet.title, cx)
        .close_testid("restore-close")
        .size(DialogSize::Lg)
        .ring_close(sheet.unasked)
        .on_close(move |w, cx| close(&(), w, cx))
        .description(text(sheet.description));
    if !ready.is_empty() {
        out = out.body(selection_bar(&ready, chosen, cx));
    }
    for section in sections(view, &listed, cx) {
        out = out.body(section);
    }
    if !gone.is_empty() {
        out = out.body(unavailable(view, &gone, cx));
    }
    let call_error = (!sheet.call_error.is_empty()).then(|| sheet.call_error.to_owned());
    for words in error_alert("restore-call-error", call_error) {
        out = out.body(words);
    }
    if let Some(words) = sheet.dismiss_label {
        let dismiss = cx.listener(|this: &mut V, (), _, cx| this.dismiss(cx));
        out = out.footer(
            action_button("restore-dismiss")
                .label(words)
                .variant(ButtonVariant::Dialog)
                .size(ButtonSize::KiraLg)
                .pending(sheet.dismissing)
                .on_press(move |w, cx| dismiss(&(), w, cx)),
        );
    }
    out.footer(
        action_button("restore-submit")
            .label(label)
            .variant(ButtonVariant::DialogPrimary)
            .size(ButtonSize::KiraLg)
            .pending(sheet.pending)
            .disabled(chosen == 0)
            .on_press(move |w, cx| submit(&(), w, cx)),
    )
    .into_any_element()
}

fn selection_bar<V: RestoreDialog>(
    ready: &[String],
    chosen: usize,
    cx: &mut Context<V>,
) -> AnyElement {
    let count = |n: usize| Arg::Count(i64::try_from(n).unwrap_or(i64::MAX));
    let words = t(
        cx,
        workbench::RESTORE_SELECTION_STATUS,
        &[("selected", count(chosen)), ("total", count(ready.len()))],
    );
    let all = cx.listener(|this: &mut V, (), _, cx| {
        this.picks_mut().excluded.clear();
        cx.notify();
    });
    let ids = ready.to_vec();
    let none = cx.listener(move |this: &mut V, (), _, cx| {
        this.picks_mut().excluded = ids.iter().cloned().collect();
        cx.notify();
    });
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(lengths::S_2))
        .child(
            div()
                .text_scale(TextSize::Sm)
                .line_height(gpui::relative(LEADING_NORMAL))
                .text_color(colours::FG_MUTED.hsla())
                .child(mark("restore-selection", div().child(text(words)))),
        )
        .child(
            div()
                .flex()
                .gap(px(lengths::S_1))
                .child(
                    action_button("restore-select-all")
                        .icon("check-all")
                        .label(t(cx, common::ACTION_SELECT_ALL_LABEL, &[]))
                        .variant(ButtonVariant::Toolbar)
                        .size(ButtonSize::Kira)
                        .disabled(chosen == ready.len())
                        .on_press(move |w, cx| all(&(), w, cx)),
                )
                .child(
                    action_button("restore-select-none")
                        .icon("clear-all")
                        .label(t(cx, common::ACTION_SELECT_NONE_LABEL, &[]))
                        .variant(ButtonVariant::Toolbar)
                        .size(ButtonSize::Kira)
                        .disabled(chosen == 0)
                        .on_press(move |w, cx| none(&(), w, cx)),
                ),
        )
        .into_any_element()
}

/// The checkbox, or the spinner of a row that starts alone, with what the row would start.
fn draw_row<V: RestoreDialog>(
    view: &V,
    index: usize,
    row: &Row,
    cx: &mut Context<V>,
) -> AnyElement {
    let muted = colours::FG_MUTED.hsla();
    let ready = row.state == RowState::Ready;
    let lead = if ready {
        let id = row.id.clone();
        let toggle = cx.listener(move |this: &mut V, on: &bool, _, cx| {
            if *on {
                this.picks_mut().excluded.remove(&id);
            } else {
                this.picks_mut().excluded.insert(id.clone());
            }
            cx.notify();
        });
        form_checkbox("restore-row-toggle", row.label.clone())
            .checked(view.picks().checked(&row.id))
            .on_change(move |on, w, cx| toggle(&on, w, cx))
            .into_any_element()
    } else {
        div()
            .flex()
            .items_center()
            .gap(px(lengths::S_4))
            .medium()
            .text_color(muted)
            .child(spinner(13.0, SpinnerIcon::Loading, None))
            .child(text(row.label.clone()))
            .into_any_element()
    };
    let mut head = div()
        .flex()
        .items_center()
        .min_h(px(scale::RESTORE_HEAD_H))
        .gap(px(lengths::S_3))
        .child(lead)
        .children(
            row.badges
                .iter()
                .map(|words| badge("restore-badge").child(text(words.clone()))),
        );
    let aside = if row.state == RowState::Waiting {
        Some(row.reason.clone())
    } else {
        row.toggle_label.clone()
    };
    if let Some(words) = aside {
        head = head.child(
            div()
                .ml_auto()
                .text_scale(TextSize::Sm)
                .text_color(muted)
                .child(text(words)),
        );
    }
    let detail = |words: &str| {
        div()
            .truncate()
            .text_scale(TextSize::Sm)
            .text_color(muted)
            .child(text(words.to_owned()))
    };
    let body = div()
        .flex()
        .flex_col()
        .w_full()
        .gap(px(lengths::S_1))
        .px(px(lengths::S_5))
        .py(px(lengths::S_4))
        .line_height(gpui::relative(LEADING_NORMAL))
        .child(head)
        .when(!row.detail.is_empty() || !row.folder.is_empty(), |d| {
            let mut line = div()
                .flex()
                .items_center()
                .gap(px(lengths::S_5))
                .min_w_0()
                .pl(px(if ready {
                    RESTORE_UNDER_LABEL
                } else {
                    scale::RESTORE_UNDER_SPINNER
                }))
                .font_family(DATA_FONT);
            if !row.detail.is_empty() {
                line = line.child(detail(&row.detail));
            }
            if !row.folder.is_empty() {
                line = line.child(
                    div()
                        .flex()
                        .items_center()
                        .min_w_0()
                        .gap(px(lengths::S_2))
                        .text_color(muted)
                        .child(icon("folder").sized(IconSize::Xs))
                        .child(detail(&row.folder)),
                );
            }
            d.child(line)
        })
        .children(row.members.iter().map(|(id, name, error)| {
            let line = div()
                .ml(px(RESTORE_UNDER_LABEL + lengths::S_5))
                .text_scale(TextSize::Sm)
                .text_color(muted)
                .child(text(name.clone()))
                .when(!error.is_empty(), |d| d.child(failure(error)));
            mark("restore-member", line).data("id", id.clone())
        }))
        .when(!row.error.is_empty(), |d| {
            d.child(mark("restore-row-error", failure(&row.error)))
        })
        .when_some(row.choice.clone().filter(|_| ready), |d, choice| {
            let id = row.id.clone();
            let set = cx.listener(move |this: &mut V, on: &bool, _, cx| {
                this.picks_mut().choices.insert(id.clone(), *on);
                cx.notify();
            });
            let checked = view.picks().checked(&row.id);
            d.child(
                div()
                    .pl(px(RESTORE_UNDER_LABEL))
                    .pt(px(lengths::S_3))
                    .child(
                        form_checkbox("restore-option-toggle", choice.label)
                            .secondary()
                            .checked(checked && view.picks().choice_on(row))
                            .disabled(!checked || choice.required)
                            .on_change(move |on, w, cx| set(&on, w, cx)),
                    ),
            )
        });
    // An id per row keeps the two checkboxes' focus apart.
    let body = div().id(("restore-row", index)).child(body);
    let availability = match row.state {
        RowState::Ready => "ready",
        RowState::Waiting => "waiting",
        RowState::Unavailable => "unavailable",
    };
    mark("restore-row", body)
        .data("id", row.id.clone())
        .data("status", row.status.clone())
        .data("availability", availability)
        .into_any_element()
}

fn failure(words: &str) -> gpui::Div {
    div()
        .text_scale(TextSize::Sm)
        .text_color(colours::ERROR.hsla())
        .child(text(words.to_owned()))
}

/// Ready and waiting rows under their group headings.
fn sections<V: RestoreDialog>(view: &V, listed: &[&Row], cx: &mut Context<V>) -> Vec<AnyElement> {
    let mut index = 0;
    listed
        .chunk_by(|a, b| a.group == b.group)
        .map(|chunk| {
            let group = chunk[0].group.clone();
            let mut section = div()
                .flex()
                .flex_col()
                .children((!group.is_empty()).then(|| section_heading(group.clone())));
            for row in chunk {
                section = section.child(draw_row(view, index, row, cx));
                index += 1;
            }
            if group.is_empty() {
                return section.into_any_element();
            }
            mark("restore-group", section)
                .data("group", group)
                .into_any_element()
        })
        .collect()
}

fn unavailable<V: RestoreDialog>(view: &V, rows: &[&Row], cx: &mut Context<V>) -> AnyElement {
    let count = i64::try_from(rows.len()).unwrap_or(i64::MAX);
    let title = t(
        cx,
        workbench::RESTORE_UNAVAILABLE_TITLE,
        &[("count", Arg::Count(count))],
    );
    let open = view.picks().show_unavailable;
    let toggle = cx.listener(|this: &mut V, (), _, cx| {
        this.picks_mut().show_unavailable = !this.picks_mut().show_unavailable;
        cx.notify();
    });
    let muted = colours::FG_MUTED.hsla();
    let list = open.then(|| {
        div()
            .flex()
            .flex_col()
            .gap(px(lengths::S_2))
            .pt(px(lengths::S_2))
            .pl(px(scale::RESTORE_GONE_INDENT))
            .text_scale(TextSize::Sm)
            .line_height(gpui::relative(LEADING_NORMAL))
            .children(rows.iter().map(|row| {
                let mut line = div()
                    .flex()
                    .flex_col()
                    .child(text(row.label.clone()))
                    .child(div().text_color(muted).child(text(row.reason.clone())));
                if !row.error.is_empty() {
                    let failure = failure(&row.error);
                    line = line.child(mark("restore-row-error", failure));
                }
                mark("restore-row", line)
                    .data("id", row.id.clone())
                    .data("status", row.status.clone())
                    .data("availability", "unavailable")
            }))
    });
    let head = action_button("restore-unavailable-toggle")
        .icon(if open {
            "chevron-down"
        } else {
            "chevron-right"
        })
        .label(title)
        .variant(ButtonVariant::Toolbar)
        .size(ButtonSize::Kira)
        .align_start()
        .on_press(move |w, cx| toggle(&(), w, cx));
    mark(
        "restore-unavailable",
        div().flex().flex_col().child(head).children(list),
    )
    .into_any_element()
}
