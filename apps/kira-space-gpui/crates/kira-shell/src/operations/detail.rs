//! The rows of the list, an expanded one's body, and the panel around them.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, ClickEvent, Context, InteractiveElement as _, IntoElement, MouseButton,
    MouseDownEvent, ParentElement as _, Render, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, list, px, relative,
};
use kira_core::actions::{Actions, RunAction, RunVerb};
use kira_core::clock::Clock;
use kira_core::runs::state_label;
use kira_core::text::t;
use kira_core::view::hue;
use kira_i18n::Arg;
use kira_i18n::format;
use kira_i18n::messages::catalog::{common, space, studio, workbench};
use kira_ui::ThumbsOf as _;
use kira_ui::controls::{
    ButtonSize, ButtonVariant, DATA_FONT, Hue, KeyValueColumns, KeyValueDensity, TINT,
    action_button, key_value_list, named_colour_chip, tint,
};
use kira_ui::forms::section_heading;
use kira_ui::icon::icon;
use kira_ui::log::op_log_code_block;
use kira_ui::mark::{mark, text};
use kira_ui::one_line;
use kira_ui::overlay::menu::context_menu;
use kira_ui::scroll::GUTTER;
use kira_ui::style::{KiraStyle as _, TextSize, revealed};
use kira_ui::tokens::{colours, lengths};
use kira_wire::oplog::Record;

use super::tree::{self, Column};
use super::{Item, OpsPanel, runs, words};

fn status_glyph(status: &str) -> (&'static str, gpui::Hsla) {
    match status {
        "ok" => ("pass", colours::OK.hsla()),
        "error" => ("error", colours::ERROR.hsla()),
        "cancelled" => ("circle-slash", colours::FG_MUTED.hsla()),
        _ => ("loading", colours::FG_MUTED.hsla()),
    }
}

fn heading(column: Column) -> Option<kira_i18n::message::Message> {
    Some(match column {
        Column::Status => common::FIELD_STATUS_LABEL,
        Column::Time => common::FIELD_TIME_LABEL,
        Column::Source => common::FIELD_SOURCE_LABEL,
        Column::Subject => common::FIELD_SUBJECT_LABEL,
        Column::Kind => common::FIELD_KIND_LABEL,
        Column::Duration => common::FIELD_DURATION_LABEL,
        Column::Rows => common::FIELD_ROWS_LABEL,
        Column::Command => common::FIELD_COMMAND_LABEL,
    })
}

fn muted_value(value: String) -> gpui::Div {
    div()
        .flex_none()
        .text_color(colours::FG_MUTED.hsla())
        .child(text(value))
}

/// A cell of `column`'s track.
fn cell(column: Column) -> gpui::Div {
    let cell = div().overflow_hidden().whitespace_nowrap();
    let cell = if column == Column::Command {
        cell.flex_1().min_w_0()
    } else {
        cell.flex_none().w(px(column.width()))
    };
    if matches!(column, Column::Duration | Column::Rows) {
        cell.flex().justify_end()
    } else {
        cell
    }
}

/// How a copy button reports.
enum Copied<'a> {
    /// On the row of this id, which shows the check.
    OnRow(&'a str),
    /// Elsewhere, by this announcement.
    Said(kira_i18n::message::Message),
}

impl OpsPanel {
    fn source_cell(&self, record: &Record, via: bool, cx: &mut Context<Self>) -> AnyElement {
        let parent = via
            .then(|| self.record_in_log(&record.parent_id, cx))
            .flatten()
            .map(|kind| {
                t(
                    cx,
                    space::OPERATIONS_VIA_LABEL,
                    &[("tool", Arg::from(kind))],
                )
            });
        let source = words::source(record, cx);
        div()
            .flex()
            .gap(px(lengths::S_1))
            .child(
                div()
                    .flex_none()
                    .px(px(lengths::S_2))
                    .radius_sm()
                    .bg(colours::BG_ELEVATED.hsla())
                    .text_scale(TextSize::Sm)
                    .text_color(colours::FG_MUTED.hsla())
                    .child(text(words::module_name(&record.module, cx))),
            )
            .child(mark("op-source-cell", div().child(text(source))))
            .children(parent.map(|words| {
                div()
                    .text_color(colours::FG_MUTED.hsla())
                    .child(text(words))
            }))
            .into_any_element()
    }

    /// The parent's kind, listed or not.
    fn record_in_log(&self, id: &str, cx: &Context<Self>) -> Option<String> {
        let log = self.log.as_ref()?.read(cx);
        log.records
            .iter()
            .find(|r| r.id == id)
            .map(|r| r.kind.clone())
    }

    fn subject_cell(&self, record: &Record, cx: &Context<Self>) -> AnyElement {
        if !words::is_db(record) {
            let words = if record.subject.is_empty() {
                record.repo_name.clone()
            } else {
                record.subject.clone()
            };
            return text(words).into_any_element();
        }
        let id = record.connection_id.as_deref().unwrap_or_default();
        let Some(connection) = self.connections.read(cx).record(id) else {
            let name = format::display_value(Some(&record.subject));
            return mark("op-connection-cell", div().child(text(name))).into_any_element();
        };
        let hue = Hue::from_name(hue::resolved(&connection.color));
        let name = format::display_value(Some(&connection.name));
        div()
            .flex()
            .child(named_colour_chip("op-connection-cell", hue, name).data_font(false))
            .into_any_element()
    }

    fn command_cell(&self, record: &Record, depth: usize, cx: &Context<Self>) -> AnyElement {
        let waiting = self
            .run_of(record, cx)
            .filter(|run| run.state == "waiting")
            .map(|run| t(cx, state_label(&run.state), &[]));
        let note = waiting.or_else(|| {
            (record.status == "running" && record.kind == "preconnect")
                .then(|| self.countdown(record, cx))
                .flatten()
        });
        let mut line = div().flex().items_center().gap(px(lengths::S_1));
        if depth > 0 {
            let indent = f32::from(u8::try_from(depth - 1).unwrap_or(u8::MAX)) * 12.0;
            line = line.pl(px(indent)).child(icon("indent").size(12.0));
        }
        let body = match note {
            Some(note) => mark(
                "op-running-note",
                div().text_color(colours::FG_MUTED.hsla()).child(text(note)),
            )
            .into_any_element(),
            None if record.status == "error" => {
                let error = record.error.as_deref().unwrap_or_default();
                let first = error.split('\n').next().unwrap_or_default().to_owned();
                div()
                    .truncate()
                    .text_color(colours::ERROR.hsla())
                    .child(text(one_line(&first)))
                    .into_any_element()
            }
            None => div()
                .truncate()
                .child(text(one_line(&format::display_value(
                    record.command.as_deref(),
                ))))
                .into_any_element(),
        };
        mark("op-command-cell", line.font_family(DATA_FONT).child(body))
            .font_data()
            .into_any_element()
    }

    /// The preconnect delay counting down, before the command shows.
    fn countdown(&self, record: &Record, cx: &Context<Self>) -> Option<String> {
        let (at, _) = words::started(record, cx);
        let left = at + record.delay_ms? - Clock::now(cx).as_millisecond();
        if left <= 0 {
            return None;
        }
        let shown = format::elapsed(words::float_ms((left + 999) / 1000 * 1000));
        Some(t(
            cx,
            studio::OPERATIONS_PRECONNECT_DELAY_STATUS,
            &[("remaining", shown.into())],
        ))
    }

    fn op_row(&self, item: &Item, columns: &[Column], cx: &mut Context<Self>) -> AnyElement {
        let Some(record) = self.records.get(item.row.at).cloned() else {
            return div().into_any_element();
        };
        let id = record.id.clone();
        let active = self.active.as_deref() == Some(id.as_str());
        let running = record.status == "running";
        let (at, clock) = words::started(&record, cx);
        let mut row = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .px(px(8.0))
            .h(px(18.0))
            .w_full()
            .relative()
            .group("op-row")
            .when(record.status == "error", |d| {
                d.bg(tint(colours::ERROR, TINT))
            })
            .when(active && self.picked, |d| d.bg(colours::SELECT.hsla()));
        for column in columns {
            let body = match column {
                Column::Status => {
                    let (name, tone) = status_glyph(&record.status);
                    let label = t(cx, words::status_label(&record.status), &[]);
                    let glyph = div()
                        .flex_none()
                        .text_color(tone)
                        .child(icon(name).size(13.0).spinning(running));
                    div()
                        .flex()
                        .items_center()
                        .gap(px(lengths::S_1))
                        .child(mark("op-status-icon", glyph).role(Role::Image, label))
                        .children(
                            self.run_of(&record, cx)
                                .and_then(|run| runs::status_note(&run, cx))
                                .or_else(|| words::status_note(&record, cx))
                                .map(|note| mark("op-status-note", div().child(text(note)))),
                        )
                        .into_any_element()
                }
                Column::Time => {
                    let cell = div().font_family(DATA_FONT).child(text(clock.clone()));
                    mark("op-time-cell", cell).into_any_element()
                }
                Column::Source => self.source_cell(&record, item.row.via_parent, cx),
                Column::Subject => self.subject_cell(&record, cx),
                Column::Kind => {
                    let kind = if record.kind == runs::KIND {
                        t(cx, common::MODULE_AUTOMATIONS_LABEL, &[])
                    } else {
                        record.kind.clone()
                    };
                    let cell = div()
                        .font_family(DATA_FONT)
                        .text_color(colours::FG_MUTED.hsla())
                        .child(text(kind));
                    mark("op-kind-cell", cell).font_data().into_any_element()
                }
                Column::Duration if running => {
                    let age = words::float_ms(Clock::now(cx).as_millisecond() - at);
                    let age = div()
                        .font_family(DATA_FONT)
                        .child(text(format::elapsed(age)));
                    mark("op-elapsed", age).into_any_element()
                }
                Column::Duration => {
                    let words =
                        words::millis(record.duration_ms).map(|ms| format::duration(&self.tr, ms));
                    let words = text(format::display_value(words.as_deref()));
                    div().font_family(DATA_FONT).child(words).into_any_element()
                }
                Column::Rows => {
                    let rows = words::is_db(&record).then(|| {
                        format::display_value(record.rows.map(|r| r.to_string()).as_deref())
                    });
                    text(rows.unwrap_or_default()).into_any_element()
                }
                Column::Command => self.command_cell(&record, item.row.depth, cx),
            };
            row = row.child(cell(*column).child(body));
        }
        let mut hover = div()
            .absolute()
            .right(px(4.0))
            .top_0()
            .h_full()
            .flex()
            .items_center()
            .gap(px(2.0));
        if running && record.cancellable {
            let cancel = id.clone();
            let label = if record.category == "exec" {
                words::cancel_label(&record, cx)
            } else {
                t(cx, workbench::OP_LOG_CANCEL_ARIA, &[])
            };
            hover = hover.child(
                action_button("op-cancel")
                    .icon("debug-stop")
                    .name(label)
                    .variant(ButtonVariant::Toolbar)
                    .size(ButtonSize::Inline)
                    .on_press(move |window, cx| {
                        cx.stop_propagation();
                        match cancel.strip_prefix(runs::ID_PREFIX) {
                            Some(run_id) => {
                                let action = RunAction {
                                    run_id: run_id.to_owned(),
                                    verb: RunVerb::Stop,
                                };
                                Actions::run(action, window.window_handle(), cx);
                            }
                            None => kira_core::oplog::cancel(&cancel, cx),
                        }
                    }),
            );
        }
        if let Some(command) = record.command.clone().filter(|c| !c.is_empty()) {
            let button = self.copy_button(
                "op-copy",
                Copied::OnRow(&id),
                command,
                common::COPY_COMMAND_LABEL,
                cx,
            );
            hover = hover.child(revealed(div(), "op-row").child(button));
        }
        let press = id.clone();
        let secondary = id.clone();
        let row = row
            .child(hover)
            .id(SharedString::from(format!("op-row-{id}")))
            .on_click(
                cx.listener(move |this: &mut Self, event: &ClickEvent, window, cx| {
                    // The panel's keys toggle: a keyboard click would toggle back.
                    if event.is_keyboard() {
                        return;
                    }
                    this.select(&press, window, cx);
                    this.toggle(&press, cx);
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this: &mut Self, event: &MouseDownEvent, window, cx| {
                    this.select(&secondary, window, cx);
                    this.open_menu(Some(secondary.clone()), event.position, cx);
                }),
            )
            .when(active, |d| d.track_focus(&self.focus).tab_index(0));
        let row = mark("op-row", row)
            .data("status", record.status.clone())
            .data("op-id", id.clone())
            .data("depth", item.row.depth.to_string())
            .data("tabindex", if active { "0" } else { "-1" })
            .flag("expanded", self.expanded.contains(&id));
        if active {
            row.data("tabstop", "true")
                .focus(&self.focus)
                .into_any_element()
        } else {
            row.into_any_element()
        }
    }

    /// A copy button that says what it copied.
    fn copy_button(
        &self,
        testid: &'static str,
        copied: Copied<'_>,
        value: String,
        label: kira_i18n::message::Message,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (row, done) = match copied {
            Copied::OnRow(id) => (Some(id.to_owned()), None),
            Copied::Said(done) => (None, Some(done)),
        };
        let copied = row.is_some() && self.copied == row;
        let copy = cx.listener(move |this: &mut Self, (), _, cx| {
            if let Some(id) = &row {
                this.copy_command(id.clone(), value.clone(), cx);
            } else if let Some(done) = done {
                this.copy(value.clone(), done, cx);
            }
        });
        action_button(testid)
            .icon(if copied { "check" } else { "copy" })
            .name(t(cx, label, &[]))
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::Inline)
            .on_press(move |w, cx| {
                cx.stop_propagation();
                copy(&(), w, cx);
            })
            .into_any_element()
    }

    fn detail(&self, id: &str, cx: &mut Context<Self>) -> AnyElement {
        let Some(record) = self.record(id).cloned() else {
            return div().into_any_element();
        };
        let connections = self.connections.read(cx);
        let clock = Clock::zone(cx);
        let (at, _) = words::started(&record, cx);
        let stamp = format::date_time(Clock::locale(cx), at, &clock).unwrap_or_default();
        let time = format::clock_time(at, &clock).unwrap_or_default();
        let time = t(
            cx,
            common::DOT_PAIR_LABEL,
            &[("first", stamp.into()), ("second", time.into())],
        );
        let duration = words::millis(record.duration_ms).map(|ms| format::duration(&self.tr, ms));
        let mut fields = vec![
            (t(cx, common::FIELD_TIME_LABEL, &[]), time),
            (
                t(cx, common::FIELD_DURATION_LABEL, &[]),
                format::display_value(duration.as_deref()),
            ),
        ];
        let run = self.run_of(&record, cx);
        let code = match &run {
            Some(run) => {
                fields.extend(runs::fields(run, cx));
                vec![t(cx, space::OPERATIONS_FIELD_CWD_LABEL, &[])]
            }
            None => {
                fields.extend(words::fields(&record, connections, cx));
                words::code_labels(cx)
            }
        };
        // Time and duration, then the values that are code.
        let data: Vec<usize> = fields
            .iter()
            .enumerate()
            .filter(|(at, (label, _))| *at < 2 || code.contains(label))
            .map(|(at, _)| at)
            .collect();
        let mut body = div()
            .flex()
            .flex_col()
            .gap(px(lengths::S_3))
            .w_full()
            .py(px(lengths::S_3))
            .pr(px(lengths::S_4))
            .pl(px(52.0))
            .bg(colours::BG_ELEVATED.hsla())
            .text_size(px(11.0))
            .line_height(relative(1.5))
            .child(
                key_value_list(KeyValueDensity::Compact, KeyValueColumns::Auto, fields)
                    .data_rows(data),
            );
        let heading = |words: String, copy: Option<AnyElement>| {
            section_heading(words)
                .px(px(0.0))
                .justify_between()
                .children(copy)
        };
        if let Some(command) = record.command.clone().filter(|c| !c.is_empty()) {
            let language = words::code_language(&record, self.connections.read(cx));
            let highlights = language
                .map(|language| language.highlights(&command, cx))
                .unwrap_or_default();
            let copy = self.copy_button(
                "op-detail-copy-command",
                Copied::Said(workbench::OP_LOG_COPIED_COMMAND_ANNOUNCE),
                command.clone(),
                common::COPY_COMMAND_LABEL,
                cx,
            );
            let code = op_log_code_block("op-detail-command", command).highlights(highlights);
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(lengths::S_1))
                    .child(heading(t(cx, common::FIELD_COMMAND_LABEL, &[]), Some(copy)))
                    .child(code),
            );
        }
        if let Some(error) = record.error.clone().filter(|e| !e.is_empty()) {
            let copy = self.copy_button(
                "op-detail-copy-error",
                Copied::Said(workbench::OP_LOG_COPIED_ERROR_ANNOUNCE),
                error.clone(),
                workbench::OP_LOG_COPY_ERROR_LABEL,
                cx,
            );
            let code = op_log_code_block("op-detail-error", error).error(true);
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(lengths::S_1))
                    .child(heading(
                        t(cx, workbench::OP_LOG_ERROR_STATUS, &[]),
                        Some(copy),
                    ))
                    .child(code),
            );
        }
        for (index, step) in record.steps.iter().enumerate() {
            let (name, tone) = status_glyph(&step.status);
            let exit = step.exit_code.map(|code| {
                let code = [("code", Arg::from(code))];
                t(cx, workbench::OP_LOG_DETAIL_EXIT_LABEL, &code)
            });
            let spent = words::millis(step.duration_ms).map(|ms| format::duration(&self.tr, ms));
            let line = div()
                .flex()
                .items_center()
                .gap(px(lengths::S_3))
                .child(div().text_color(tone).child(icon(name).size(12.0)))
                .font_family(DATA_FONT)
                .child(div().flex_1().truncate().child(text(step.argv.clone())))
                .children(exit.map(muted_value))
                .children(spent.map(muted_value));
            let mut block = div()
                .id(("op-step", index))
                .flex()
                .flex_col()
                .gap(px(lengths::S_1))
                .child(mark("op-detail-line", line));
            if step.status == "error"
                && let Some(stderr) = step.stderr.clone().filter(|s| !s.is_empty())
            {
                block = block.child(op_log_code_block("op-detail-stderr", stderr).error(true));
            }
            body = body.child(block);
        }
        if let Some(run) = run {
            for (line, output) in runs::detail_lines(&run, cx) {
                let mut row = div().font_family(DATA_FONT).child(text(line));
                if output {
                    row = row.text_color(colours::ERROR.hsla());
                }
                body = body.child(mark("op-detail-line", row));
            }
        }
        let extra = if record.command_truncated {
            Some((
                t(cx, studio::OPERATIONS_COMMAND_TRUNCATED_STATUS, &[]),
                colours::ERROR,
            ))
        } else if record.steps_dropped > 0 {
            let count = [("count", Arg::Count(record.steps_dropped))];
            Some((
                t(cx, space::OPERATIONS_STEPS_DROPPED_LABEL, &count),
                colours::FG_MUTED,
            ))
        } else {
            None
        };
        if let Some((words, tone)) = extra {
            let line = div().text_color(tone.hsla()).child(text(words));
            body = body.child(mark("op-detail-line", line));
        }
        let actions = self.actions(id, cx);
        let buttons = actions
            .into_iter()
            .filter(|(row, _)| !row.disabled)
            .map(|(row, action)| {
                let run = cx.listener(move |this: &mut Self, (), window, cx| {
                    this.run(action.clone(), window.window_handle(), cx);
                });
                let mut button = action_button(SharedString::from(format!("op-action-{}", row.id)))
                    .label(row.label.clone())
                    .variant(ButtonVariant::Toolbar)
                    .size(ButtonSize::Status)
                    .on_press(move |w, cx| run(&(), w, cx));
                if let Some(icon) = row.icon.clone() {
                    button = button.icon(icon).icon_size(lengths::T_MD);
                }
                button
            });
        let buttons: Vec<_> = buttons.collect();
        body = body.child(
            div()
                .flex()
                .flex_wrap()
                .gap(px(lengths::S_2))
                .children(buttons),
        );
        let body = div()
            .id(SharedString::from(format!("op-detail-{id}")))
            .child(body);
        mark("op-detail", body)
            .data("op-id", id.to_owned())
            .into_any_element()
    }

    fn item(&mut self, at: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some(item) = self.items.get(at).cloned() else {
            return div().into_any_element();
        };
        let drawn = if item.detail {
            self.detail(&item.id, cx)
        } else {
            let columns = tree::fit(self.width);
            self.op_row(&item, &columns, cx)
        };
        if !self.gutter {
            return drawn;
        }
        div()
            .w_full()
            .pr(px(GUTTER))
            .child(drawn)
            .into_any_element()
    }

    /// What stands where the rows would when there are none.
    fn empty(&self, filtered: bool, cx: &mut Context<Self>) -> AnyElement {
        let (testid, title, hint) = if filtered {
            (
                "ops-no-match",
                workbench::OP_LOG_NO_MATCH_EMPTY,
                workbench::OP_LOG_NO_MATCH_HINT,
            )
        } else {
            (
                "ops-empty",
                workbench::OP_LOG_NONE_EMPTY,
                space::OPERATIONS_EMPTY_HINT,
            )
        };
        let mut body = div()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .flex_1()
            .gap(px(lengths::S_1))
            .child(text(t(cx, title, &[])))
            .child(
                div()
                    .text_color(colours::FG_MUTED.hsla())
                    .child(text(t(cx, hint, &[]))),
            );
        if filtered {
            let reset = cx.listener(|this: &mut Self, (), window, cx| {
                this.filter
                    .update(cx, |input, cx| input.set_value("", window, cx));
                this.edit(cx, |log| log.reset_filters());
            });
            body = body.child(
                action_button("ops-clear-filters")
                    .label(t(cx, workbench::OP_LOG_CLEAR_FILTERS_LABEL, &[]))
                    .variant(ButtonVariant::Link)
                    .size(ButtonSize::Inline)
                    .on_press(move |w, cx| reset(&(), w, cx)),
            );
        }
        mark(testid, body).into_any_element()
    }

    fn menu_layer(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let menu = self.menu.clone()?;
        let entries = match &menu.row {
            Some(id) => self.row_entries(id, cx),
            None => self.facet_entries(cx),
        };
        let close = cx.listener(|this: &mut Self, (), window, cx| this.close_menu(window, cx));
        Some(
            context_menu(menu.at, entries)
                .on_close(move |w, cx| close(&(), w, cx))
                .into_any_element(),
        )
    }
}

impl Render for OpsPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let placeholder = t(cx, common::ACTION_FILTER_LABEL, &[]);
        kira_ui::forms::sync_placeholder(&self.filter, placeholder.into(), window, cx);
        self.arrange(cx);
        let toolbar = self.toolbar(window, cx);
        let (hydrated, filtered) = self.log.as_ref().map_or((false, false), |log| {
            let log = log.read(cx);
            (
                log.hydrated,
                !log.filter_text.trim().is_empty()
                    || log.status_filter != Default::default()
                    || !log.facet_values.is_empty(),
            )
        });
        let entity = cx.entity();
        let body = if !hydrated {
            mark("ops-loading", div().flex_1()).into_any_element()
        } else if self.items.is_empty() {
            self.empty(filtered, cx)
        } else {
            let columns = tree::fit(self.width);
            let mut head = div()
                .flex()
                .flex_none()
                .gap(px(8.0))
                .px(px(8.0))
                .h(px(18.0))
                .items_center()
                .bg(colours::BG_ELEVATED.hsla())
                .text_scale(TextSize::Sm)
                .text_color(colours::FG_MUTED.hsla());
            for column in &columns {
                let words = heading(*column).map(|m| t(cx, m, &[])).unwrap_or_default();
                let words = mark("ops-head-cell", div().child(text(words)));
                head = head.child(cell(*column).child(words));
            }
            let rows = list(self.list.clone(), move |at, _, cx| {
                entity.update(cx, |this, cx| this.item(at, cx))
            })
            .size_full()
            .thumbs_of(&self.list);
            let label = t(cx, common::MODULE_OPERATIONS_LABEL, &[]);
            let rows = mark("ops-list", div().size_full().child(rows)).role(Role::List, label);
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .child(head)
                .child(mark("virtual-list", div().flex_1().min_h_0().child(rows)))
                .into_any_element()
        };
        let keys = cx.listener(Self::keys);
        let measured = cx.entity();
        let panel = div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .text_size(px(12.0))
            .on_children_prepainted(move |bounds, _, cx| {
                let width = bounds
                    .iter()
                    .map(|b| f32::from(b.size.width))
                    .fold(0.0, f32::max);
                measured.update(cx, |this: &mut Self, cx| {
                    if (this.width - width).abs() > 0.5 {
                        this.width = width;
                        cx.notify();
                    }
                    let gutter = this.list.max_offset_for_scrollbar().y > px(0.0);
                    if this.gutter != gutter {
                        this.gutter = gutter;
                        // Narrower rows may wrap to other heights.
                        this.list.remeasure();
                        cx.notify();
                    }
                });
            })
            .child(toolbar)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .on_key_down(keys)
                    .child(body),
            )
            .children(self.menu_layer(cx));
        mark("operations-panel", panel)
    }
}
