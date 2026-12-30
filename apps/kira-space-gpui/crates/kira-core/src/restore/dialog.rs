//! The dialog that offers what a restart cut: a presentation of [`Row`]s. The host owns the data,
//! the calls and the placement.

use kira_ui::forms::error_block;
use kira_ui::scale::RESTORE_UNDER_LABEL;
use kira_ui::scale::Space;
use std::collections::{HashMap, HashSet};

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _, Styled as _,
    Window, div, px,
};
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, workbench};
use kira_ui::controls::{
    ButtonSize, ButtonVariant, action_button, badge, clipped_tip, error_alert, glyph_line_sm,
    muted_sm, muted_sm_of, sized, spinner_line,
};
use kira_ui::forms::section_heading;
use kira_ui::layout::{column, data_line, row};
use kira_ui::scale;
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::{
    mark::{mark, text},
    overlay::DialogSize,
    tokens::{colours, lengths},
};

use super::{Row, RowState};
use crate::dialogs::confirm::Tone;
use crate::text::t;
use crate::view::choice::view_checkbox;
use crate::view::dialog_host::{framed, submit_footer_without_chip, submits};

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
    /// Whether the host's layer is on top; `None` where no host holds one.
    pub top: Option<bool>,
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
    let ready_to_submit = chosen > 0 && !sheet.pending;
    let submit = move |this: &mut V, _: &mut Window, cx: &mut Context<V>| {
        if ready_to_submit {
            this.confirm(confirmed.clone(), cx);
        }
    };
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
    if let Some(top) = sheet.top {
        out = out.top(top);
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
    let out = submit_footer_without_chip(
        out,
        ("restore-submit", label, Tone::Primary),
        chosen > 0,
        sheet.pending,
        submit.clone(),
        cx,
    );
    submits(out, submit, cx).into_any_element()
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
    row(Space::S2)
        .justify_between()
        .child(mark("restore-selection", muted_sm(words)))
        .child(
            row(Space::S1)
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
    let ready = row.state == RowState::Ready;
    let lead = if ready {
        let id = row.id.clone();
        view_checkbox(
            "restore-row-toggle",
            row.label.clone(),
            view.picks().checked(&row.id),
            cx,
            move |this: &mut V, on, _, cx| {
                if on {
                    this.picks_mut().excluded.remove(&id);
                } else {
                    this.picks_mut().excluded.insert(id.clone());
                }
                cx.notify();
            },
        )
        .into_any_element()
    } else {
        spinner_line(row.label.clone()).into_any_element()
    };
    let mut head = kira_ui::row(Space::S3)
        .min_h(px(scale::RESTORE_HEAD_H))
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
        head = head.child(muted_sm(words).ml_auto());
    }
    let detail = |part: &str, words: &str| {
        let id = format!("restore-row-{part}:{}", row.id);
        muted_sm_of(clipped_tip(id, words.to_owned())).min_w_0()
    };
    let body = column(Space::S1)
        .w_full()
        .pad_x(Space::S5)
        .pad_y(Space::S4)
        .child(head)
        .when(!row.detail.is_empty() || !row.folder.is_empty(), |d| {
            let mut line = data_line(Space::S5).pl(px(if ready {
                RESTORE_UNDER_LABEL
            } else {
                scale::RESTORE_UNDER_SPINNER
            }));
            if !row.detail.is_empty() {
                line = line.child(detail("detail", &row.detail));
            }
            if !row.folder.is_empty() {
                let folder = detail("folder", &row.folder).pl(Space::S1.px());
                line = line.child(glyph_line_sm("folder", folder, colours::FG_MUTED).min_w_0());
            }
            d.child(line)
        })
        .children(row.members.iter().map(|(id, name, error)| {
            let line = muted_sm(name.clone())
                .ml(px(RESTORE_UNDER_LABEL + lengths::S_5))
                .when(!error.is_empty(), |d| d.child(failure(error)));
            mark("restore-member", line).data("id", id.clone())
        }))
        .when(!row.error.is_empty(), |d| {
            d.child(mark("restore-row-error", failure(&row.error)))
        })
        .when_some(row.choice.clone().filter(|_| ready), |d, choice| {
            let id = row.id.clone();
            let checked = view.picks().checked(&row.id);
            d.child(
                div()
                    .pl(px(RESTORE_UNDER_LABEL))
                    .pt(px(lengths::S_3))
                    .child(
                        view_checkbox(
                            "restore-option-toggle",
                            choice.label,
                            checked && view.picks().choice_on(row),
                            cx,
                            move |this: &mut V, on, _, cx| {
                                this.picks_mut().choices.insert(id.clone(), on);
                                cx.notify();
                            },
                        )
                        .secondary()
                        .disabled(!checked || choice.required),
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
    error_block(words.to_owned())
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
    let list = open.then(|| {
        column(Space::S2)
            .pt(Space::S2.px())
            .pl(px(scale::RESTORE_GONE_INDENT))
            .children(rows.iter().map(|row| {
                let mut line = column(Space::S0)
                    .child(sized(TextSize::Sm, row.label.clone()))
                    .child(muted_sm(row.reason.clone()));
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
