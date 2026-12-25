//! Two recorded responses side by side: status, headers that differ and the bodies.

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Window, div, px,
    relative,
};
use kira_core::clock::Clock;
use kira_core::text::t;
use kira_core::view::query_state::{QueryState, QueryVariant, query_failed, query_state};
use kira_core::view::relative::RelativeTime;
use kira_editor::{DiffView, EditorLanguage};
use kira_i18n::format::display_value;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, studio};
use kira_i18n::{Arg, Translator, format};
use kira_query::client::{self, CallError};
use kira_studio::environments::matrix::history_at;
use kira_ui::Height;
use kira_ui::IconSize;
use kira_ui::ScrollThumbs as _;
use kira_ui::Space;
use kira_ui::Width;
use kira_ui::controls::{AlertVariant, alert, disclosure};
use kira_ui::mark::{mark, text};
use kira_ui::overlay::DialogSize;
use kira_ui::scale::{BODY_LINE, STATUS_CELL_W};
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::table::{Cell, ColumnWidth, Table, TableRow, table, table_column, table_row};
use kira_ui::tokens::colours;
use kira_wire::bridge::{RESPONSE_HISTORY_SERVICE_GET, ResponseHistoryIdArgs};
use kira_wire::model::{ResponseHistoryEntry, ResponseHistorySnapshot};

use super::dialogs::{Frame, show};
use super::response::pretty;
use super::status::status_chip;
use crate::request::pressed;

pub(super) fn open_compare(key: &str, ids: [String; 2], window: &mut Window, cx: &mut App) {
    show(
        key,
        |frame, window, cx| CompareDialog::new(frame, ids, window, cx),
        window,
        cx,
    );
}

/// The older response first.
struct Loaded {
    before: ResponseHistorySnapshot,
    after: ResponseHistorySnapshot,
    times: [Entity<RelativeTime>; 2],
    /// `None` unless both bodies were kept.
    diff: Option<Entity<DiffView>>,
    /// Both bodies share a format, so both are shown pretty-printed.
    formatted: bool,
}

struct CompareDialog {
    frame: Frame,
    loaded: Option<Result<Box<Loaded>, CallError>>,
    ids: [String; 2],
    unchanged_open: bool,
}

struct HeaderRow {
    name: String,
    before: Option<String>,
    after: Option<String>,
}

impl HeaderRow {
    fn status(&self) -> (Message, gpui::Hsla) {
        match (&self.before, &self.after) {
            (None, _) => (common::ADDED_STATUS, colours::OK.hsla()),
            (_, None) => (common::REMOVED_STATUS, colours::ERROR.hsla()),
            (a, b) if a == b => (common::DIFF_UNCHANGED_ROW_STATUS, colours::FG_MUTED.hsla()),
            _ => (common::CHANGED_STATUS, colours::WARN.hsla()),
        }
    }
}

/// The headers of both sides by name, ignoring case and server order; a repeated name counts once.
fn header_rows(
    before: &ResponseHistorySnapshot,
    after: &ResponseHistorySnapshot,
) -> Vec<HeaderRow> {
    let mut rows: Vec<HeaderRow> = Vec::new();
    let sides = [&before.response.headers, &after.response.headers];
    for (side, headers) in sides.into_iter().enumerate() {
        for header in headers {
            let at = rows
                .iter()
                .position(|r| r.name.eq_ignore_ascii_case(&header.name));
            let at = at.unwrap_or_else(|| {
                rows.push(HeaderRow {
                    name: header.name.clone(),
                    before: None,
                    after: None,
                });
                rows.len() - 1
            });
            let slot = if side == 0 {
                &mut rows[at].before
            } else {
                &mut rows[at].after
            };
            slot.get_or_insert_with(|| header.value.clone());
        }
    }
    rows
}

fn load(
    mut before: ResponseHistorySnapshot,
    mut after: ResponseHistorySnapshot,
    cx: &mut App,
) -> Loaded {
    // Fixed-width UTC timestamps order as text.
    if before.entry.sent_at > after.entry.sent_at {
        std::mem::swap(&mut before, &mut after);
    }
    let times = [&before, &after].map(|s| {
        let at = history_at(&s.entry.sent_at);
        cx.new(|cx| RelativeTime::new(at, cx))
    });
    let mut texts = [before.response.body.clone(), after.response.body.clone()];
    let mut language = EditorLanguage::Text;
    let mut formatted = false;
    if let (Some(a), Some(b)) = (pretty(&texts[0]), pretty(&texts[1]))
        && a.0 == b.0
    {
        language = a.0;
        texts = [a.1, b.1];
        formatted = true;
    }
    let diff = (before.body_stored && after.body_stored).then(|| {
        let [a, b] = texts;
        cx.new(|cx| {
            // The web's Monaco falls back to inline under 900 px, which the dialog always is.
            let mut view = DiffView::new(a, b, language, cx);
            view.set_inline(true, cx);
            view
        })
    });
    Loaded {
        before,
        after,
        times,
        diff,
        formatted,
    }
}

impl CompareDialog {
    fn new(frame: Frame, ids: [String; 2], window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            frame,
            loaded: None,
            ids,
            unchanged_open: false,
        };
        this.fetch(window, cx);
        this
    }

    fn fetch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.loaded = None;
        cx.notify();
        let calls = self.ids.clone().map(|id| {
            client::call(
                RESPONSE_HISTORY_SERVICE_GET,
                (ResponseHistoryIdArgs { id },),
                cx,
            )
        });
        cx.spawn_in(window, async move |this, cx| {
            let [first, second] = calls;
            let first = first.wait().await;
            let second = second.wait().await;
            this.update(cx, |this, cx| {
                this.loaded = Some(match (first, second) {
                    (Ok(a), Ok(b)) => Ok(Box::new(load(a, b, cx))),
                    (Err(error), _) | (_, Err(error)) => Err(error),
                });
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn summary(&self, loaded: &Loaded, cx: &App) -> AnyElement {
        let translator = Translator::new(Clock::locale(cx).clone());
        let side =
            |testid: &'static str, entry: &ResponseHistoryEntry, at: &Entity<RelativeTime>| {
                let status = format!("{} {}", entry.status, entry.status_text);
                let muted = colours::FG_MUTED.hsla();
                div()
                    .flex()
                    .flex_col()
                    .gap_by(Space::S1)
                    .text_scale(TextSize::Sm)
                    .child(div().text_color(muted).child(at.clone()))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_by(Space::S2)
                            .child(status_chip(testid, entry.status, status, cx))
                            .child(div().text_color(muted).child(text(format::duration(
                                &translator,
                                entry.elapsed_ms as f64,
                            ))))
                            .child(
                                div()
                                    .text_color(muted)
                                    .child(text(format::bytes(entry.body_bytes as f64))),
                            ),
                    )
            };
        mark(
            "http-diff-summary",
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap_by(Space::S4)
                .pad_x(Space::S4)
                .pad_y(Space::S3)
                .child(side(
                    "http-diff-status-a",
                    &loaded.before.entry,
                    &loaded.times[0],
                ))
                .child(
                    div()
                        .text_color(colours::FG_MUTED.hsla())
                        .child(kira_ui::icon("arrow-right").sized(IconSize::Xs)),
                )
                .child(side(
                    "http-diff-status-b",
                    &loaded.after.entry,
                    &loaded.times[1],
                )),
        )
        .into_any_element()
    }

    fn changed_row(row: &HeaderRow, cx: &App) -> TableRow {
        let (status, colour) = row.status();
        table_row([
            Cell::element(
                div()
                    .text_scale(TextSize::Sm)
                    .text_color(colour)
                    .child(text(t(cx, status, &[]))),
            ),
            Cell::element(
                div()
                    .font_data()
                    .text_color(colours::FG_MUTED.hsla())
                    .child(text(row.name.clone())),
            ),
            Cell::data(display_value(row.before.as_deref())),
            Cell::data(display_value(row.after.as_deref())),
        ])
        .testid("http-diff-header-row")
    }

    /// The rows under the fold have no head, so they are not a `table`.
    fn unchanged_row(row: &HeaderRow, cx: &App) -> AnyElement {
        let (status, colour) = row.status();
        let cell = |value: &str| {
            div()
                .flex_1()
                .min_w_0()
                .pad_x(Space::S4)
                .font_data()
                .child(text(value.to_owned()))
        };
        mark(
            "http-diff-header-row-unchanged",
            div()
                .flex()
                .items_center()
                .flex_none()
                .min_h(Height::Row.px())
                .child(
                    div()
                        .flex_none()
                        .w(px(STATUS_CELL_W))
                        .pad_x(Space::S4)
                        .text_scale(TextSize::Sm)
                        .text_color(colour)
                        .child(text(t(cx, status, &[]))),
                )
                .child(
                    div()
                        .flex_none()
                        .wide(Width::W40)
                        .pad_x(Space::S4)
                        .font_data()
                        .text_color(colours::FG_MUTED.hsla())
                        .child(text(row.name.clone())),
                )
                .child(cell(&display_value(row.before.as_deref())))
                .child(cell(&display_value(row.after.as_deref()))),
        )
        .into_any_element()
    }

    fn changed_table<'a>(rows: impl IntoIterator<Item = &'a HeaderRow>, cx: &App) -> Table {
        let value = |message| {
            table_column(t(cx, message, &[]))
                .width(ColumnWidth::Spread)
                .wrap()
        };
        table(
            "http-diff-header-table",
            [
                table_column("").width(ColumnWidth::Fixed(px(STATUS_CELL_W))),
                table_column("").width(ColumnWidth::Fixed(Width::W40.px())),
                value(studio::HTTP_DIFF_BEFORE_LABEL),
                value(studio::HTTP_DIFF_AFTER_LABEL),
            ],
        )
        .rows(rows.into_iter().map(|row| Self::changed_row(row, cx)))
    }

    fn headers(&self, loaded: &Loaded, cx: &mut Context<Self>) -> AnyElement {
        let (changed, unchanged): (Vec<_>, Vec<_>) = header_rows(&loaded.before, &loaded.after)
            .into_iter()
            .partition(|r| r.before != r.after);
        let mut column = div()
            .id("http-diff-headers-scroll")
            .flex()
            .flex_col()
            .flex_none()
            .max_h(px(160.0))
            .pad_x(Space::S4)
            .pad_y(Space::S2)
            .overflow_y_scroll()
            .child(Self::changed_table(&changed, cx));
        if !unchanged.is_empty() {
            let args = [("count", Arg::from(unchanged.len() as i64))];
            let this = cx.weak_entity();
            let mut folded = disclosure("http-diff-unchanged")
                .label(t(cx, studio::HTTP_DIFF_UNCHANGED_STATUS, &args))
                .meta(true)
                .open(self.unchanged_open)
                .on_toggle(move |open, _, cx| {
                    this.update(cx, |this, cx| {
                        this.unchanged_open = open;
                        cx.notify();
                    })
                    .ok();
                });
            if self.unchanged_open {
                folded = folded.children(unchanged.iter().map(|r| Self::unchanged_row(r, cx)));
            }
            column = column.child(folded);
        }
        mark("http-diff-headers", column.thumbs()).into_any_element()
    }

    fn content(&self, loaded: &Loaded, cx: &mut Context<Self>) -> AnyElement {
        let mut column = div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .line_height(relative(BODY_LINE))
            .child(self.summary(loaded, cx))
            .child(self.headers(loaded, cx));
        let note = |testid: &'static str, message: String| {
            mark(
                testid,
                div().child(alert(AlertVariant::Info).child(text(message))),
            )
        };
        match &loaded.diff {
            None => {
                let message = t(cx, studio::HTTP_DIFF_NOT_KEPT_DESCRIPTION, &[]);
                column = column.child(note("http-diff-not-comparable", message));
            }
            Some(diff) => {
                if !loaded.formatted {
                    let message = t(cx, studio::HTTP_DIFF_RAW_BYTES_DESCRIPTION, &[]);
                    column = column.child(note("http-diff-raw-bytes", message));
                }
                column = column.child(mark(
                    "http-diff-merge",
                    div().flex_1().min_h_0().child(diff.clone()),
                ));
            }
        }
        column.into_any_element()
    }
}

impl Render for CompareDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = t(cx, studio::HTTP_DIFF_TITLE, &[]);
        let view = self
            .frame
            .dialog("http-diff-dialog", title, cx)
            .size(DialogSize::Xxl)
            .fixed_height(true)
            .flush_body();
        match self.loaded.take() {
            None => view.body(query_state(QueryVariant::Inline, QueryState::Loading, cx).element()),
            Some(Err(error)) => {
                let failed = query_failed(&error, pressed(cx.weak_entity(), Self::fetch));
                let body = query_state(QueryVariant::Inline, failed, cx)
                    .error_testid("http-diff-error")
                    .element();
                self.loaded = Some(Err(error));
                view.body(body)
            }
            Some(Ok(loaded)) => {
                let body = self.content(&loaded, cx);
                self.loaded = Some(Ok(loaded));
                view.body(body)
            }
        }
    }
}
