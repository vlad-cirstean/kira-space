//! The commit list: graph, message, author and date of each display row.

use gpui_component::v_flex;
use kira_ui::ThumbsOf as _;
use kira_ui::controls::clipped;
use kira_ui::controls::{Badge, Face, FaceKind, Faced as _, pointer_press};
use kira_ui::list::row_action;
use kira_ui::scale::Space;
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, HighlightStyle, InteractiveElement as _, IntoElement as _,
    MouseButton, Overflow, ParentElement as _, Pixels, Role, SharedString, Size,
    StatefulInteractiveElement as _, Styled as _, TextRun, Window, div,
    prelude::FluentBuilder as _, px, size,
};
use gpui_component::v_virtual_list;
use kira_core::clock::Clock;
use kira_core::settings::SettingsStore;
use kira_git_state::graph::geometry::graph_column_width;
use kira_git_state::graph::{RowKind, row_slice};
use kira_git_state::search::SearchScope;
use kira_git_state::store::{CommitStore, DecorationRef};
use kira_graph::{Colors, graph_cell};
use kira_i18n::format;
use kira_ui::icon::icon;
use kira_ui::mark::{mark, text};
use kira_ui::scale::{GRAPH_MIN_COLUMN, GRAPH_MIN_MESSAGE, HAIRLINE};
use kira_ui::style::search_match;
use kira_ui::tokens::{colours, lengths};
use kira_wire::gitrpc::ChangeRequestRecord;

use crate::badges::{ref_badges, row_label};
use crate::view::{Cursor, RepoGraphView};

const CELL_PADDING: f32 = lengths::S_4;

/// The row geometry, which scales with the git graph font size.
#[derive(Clone, Copy)]
pub(crate) struct RowMetrics {
    pub(crate) font: f32,
    /// A badge's words, one hairline under a row's.
    pub(crate) badge_font: f32,
    /// The badge line.
    pub(crate) line: f32,
    /// A row with one line, and one with a badge line over it.
    pub(crate) compact: f32,
    pub(crate) tall: f32,
}

pub(crate) fn row_metrics(cx: &App) -> RowMetrics {
    let chosen = SettingsStore::get(cx).git.graph_font_size;
    let font = if chosen > 0 {
        chosen as f32
    } else {
        kira_ui::style::font_size()
    };
    let line = font + lengths::S_3;
    let compact = f32::from(kira_ui::style::row_height()).max(line + lengths::S_1);
    RowMetrics {
        font,
        badge_font: font - HAIRLINE,
        line,
        compact,
        tall: compact + line,
    }
}

pub(crate) fn lane_colors() -> Colors {
    Colors {
        lanes: [
            colours::LANE_0,
            colours::LANE_1,
            colours::LANE_2,
            colours::LANE_3,
            colours::LANE_4,
            colours::LANE_5,
            colours::LANE_6,
            colours::LANE_7,
        ]
        .map(|c| c.hsla().into()),
        info: colours::INFO.hsla().into(),
    }
}

/// The drawn widths: graph never shrinks; author, then date, give way so the message keeps room.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Fit {
    pub(crate) graph: f32,
    pub(crate) author: f32,
    pub(crate) date: f32,
    pub(crate) message: f32,
}

/// `compact`, with the detail pane open, drops author and date: the pane states them.
pub(crate) fn fit_columns(
    graph: f32,
    author: f32,
    date: f32,
    date_floor: f32,
    available: f32,
    compact: bool,
) -> Fit {
    if compact {
        return Fit {
            graph,
            author: 0.0,
            date: 0.0,
            message: (available - graph).max(0.0),
        };
    }
    let date = date.max(date_floor);
    let mut excess = graph + author + date + GRAPH_MIN_MESSAGE - available;
    let from_author = excess.min(author - GRAPH_MIN_COLUMN).max(0.0);
    excess -= from_author;
    let from_date = excess.min(date - date_floor).max(0.0);
    let (author, date) = (author - from_author, date - from_date);
    Fit {
        graph,
        author,
        date,
        message: (available - graph - author - date).max(0.0),
    }
}

/// The narrowest the date column draws: any absolute date has the width of this one.
pub(crate) fn date_floor(window: &Window, cx: &App) -> f32 {
    // 2024-12-30 22:48 UTC.
    let sample = format::absolute_utc(1_735_598_880);
    kira_ui::mark::painted(&sample);
    let run = TextRun {
        len: sample.len(),
        font: window.text_style().font(),
        color: colours::FG.hsla(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let size = px(row_metrics(cx).font);
    let shaped = window
        .text_system()
        .shape_line(sample.into(), size, &[run], None);
    (f32::from(shaped.width) + 2.0 * CELL_PADDING)
        .ceil()
        .max(GRAPH_MIN_COLUMN)
}

pub(crate) fn graph_width(stored: f32, lanes: u32, auto: bool) -> f32 {
    let floor = if lanes == 0 {
        GRAPH_MIN_COLUMN
    } else {
        graph_column_width(lanes).max(GRAPH_MIN_COLUMN)
    };
    if auto { floor } else { stored.max(floor) }
}

impl RepoGraphView {
    /// The height of every display row, rebuilt when the plan or the decorations changed.
    pub(crate) fn row_sizes(&mut self, cx: &mut Context<Self>) -> Rc<Vec<Size<Pixels>>> {
        let session = self.session.read(cx);
        let graph = session.graph.read(cx);
        let plan = graph.order().plan();
        let requests = session.change_requests.read(cx);
        let key = (
            graph.generation() + requests.generation(),
            plan.revision(),
            plan.len(),
            graph.store().len(),
            row_metrics(cx).line as u32,
        );
        if self.sizes.0 != key {
            let RowMetrics { compact, tall, .. } = row_metrics(cx);
            let store = graph.store();
            let mut sizes = vec![size(px(0.0), px(compact)); plan.len() as usize];
            // Only the badged rows are looked up: a walk over every row blocks a long history.
            let heads = requests.head_shas().filter_map(|sha| store.row_of_sha(sha));
            let badged = store.decorated_rows().chain(heads);
            for row in badged.filter_map(|row| plan.display_row_of(row)) {
                sizes[row as usize].height = px(tall);
            }
            self.sizes = (key, Rc::new(sizes));
        }
        self.sizes.1.clone()
    }

    pub(crate) fn commit_list(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let sizes = self.row_sizes(cx);
        let rows = sizes.len();
        let mut list = v_virtual_list(
            cx.entity(),
            "commit-rows",
            sizes,
            |this, range: Range<usize>, _, cx| {
                this.note_top(range.start as u32, cx);
                range.map(|row| this.commit_row(row as u32, cx)).collect()
            },
        )
        // Rows are full width, so no measuring pass: it would shape row 0 unpainted. That switch
        // drops the list's own scrolling, which the two lines below restore.
        .with_scroll_handle(&self.scroll)
        .track_scroll(&self.scroll);
        list.style().overflow.y = Some(Overflow::Scroll);
        let viewport = mark(
            "grid-viewport",
            div()
                .flex_1()
                .min_h_0()
                .relative()
                .child(list.thumbs_of(&*self.scroll)),
        )
        .scroll(self.scroll.base_handle())
        .data("pane", "top");
        mark("grid-host", v_flex().flex_1().min_h_0().child(viewport))
            .data("rowcount", rows.to_string())
            .into_any_element()
    }

    fn date_text(&self, seconds: i64, cx: &Context<Self>) -> String {
        if SettingsStore::get(cx).appearance.date_format == "absolute" {
            format::absolute_utc(seconds)
        } else {
            format::age_compact(&self.translator, seconds, Clock::now(cx).as_millisecond())
        }
    }

    fn commit_row(&mut self, row: u32, cx: &mut Context<Self>) -> AnyElement {
        let session = self.session.read(cx);
        let graph = session.graph.read(cx);
        let (store, plan) = (graph.store(), graph.order().plan());
        if row >= plan.len() {
            return div().into_any_element();
        }
        let entry = plan.entry(row);
        let metrics = row_metrics(cx);
        let RowMetrics { compact, tall, .. } = metrics;
        let fit = self.fit;
        let slice = row_slice(graph.layout(), store, plan, row, true);
        let collapsed = entry.kind == RowKind::Collapsed;
        let decorations: Vec<DecorationRef> = if collapsed {
            Vec::new()
        } else {
            store.decorations(entry.store_row).to_vec()
        };
        let requests: Vec<ChangeRequestRecord> = if collapsed {
            Vec::new()
        } else {
            let found = session.change_requests.read(cx);
            found
                .headed_at(&store.sha(entry.store_row))
                .unwrap_or_default()
                .to_vec()
        };
        let height = if decorations.is_empty() && requests.is_empty() {
            compact
        } else {
            tall
        };
        let selected = !collapsed && self.selection.row() == Some(entry.store_row);
        let graph_cell = graph_cell(
            slice,
            row,
            fit.graph,
            height,
            height - compact / 2.0,
            lane_colors(),
        );

        let (message, author, date, label) = if collapsed {
            let group = graph.order().tips().get(entry.group as usize);
            let message = collapsed_text(entry.hidden_count, group.map(|tip| tip.label.as_str()));
            let cell = mark(
                "graph-collapsed-row",
                kira_ui::row(Space::S2)
                    .italic()
                    .text_color(colours::FG_MUTED.hsla())
                    .child(icon("chevron-right"))
                    .child(clipped(message.clone())),
            )
            .data("group-key", plan.group_key(row).to_owned());
            (
                cell.into_any_element(),
                String::new(),
                String::new(),
                message,
            )
        } else {
            self.commit_message(store, entry.store_row, &decorations, &requests, cx)
        };

        let cell = |kind: &'static str, width: f32| {
            move |child: AnyElement| {
                mark(
                    "grid-cell",
                    v_flex()
                        .w(px(width))
                        .flex_none()
                        .h_full()
                        .justify_center()
                        .overflow_hidden()
                        .when(kind != "graph", |el| el.px(px(CELL_PADDING)))
                        // Text cells hug their content, as the web's inner wrapper does.
                        .when(kind == "message" || kind == "date", |el| el.items_start())
                        .child(child),
                )
                .data("kind", kind)
            }
        };
        let muted = |content: String| {
            div()
                .min_w_0()
                .line_height(px(metrics.line))
                .text_color(colours::FG_MUTED.hsla())
                .child(clipped(content))
                .into_any_element()
        };
        let painted = if collapsed {
            Cursor::Group(plan.group_key(row).to_owned())
        } else {
            Cursor::Commit(store.sha(entry.store_row))
        };
        let (pressed, menued) = (painted.clone(), painted.clone());
        let pointed = cx.listener(move |this, _: &(), window, cx| {
            this.pointer_click(&painted, window, cx);
        });
        let body = div()
            .id(("commit-row", row as usize))
            .role(Role::Row)
            .aria_selected(selected)
            .aria_label(SharedString::from(label.clone()))
            .flex()
            .text_size(px(metrics.font))
            .w_full()
            .h(px(height))
            .face(Face::new(FaceKind::Row).selected(selected))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, _| this.pressed = Some(pressed.clone())),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                    this.pointer_menu(&menued, event.position, window, cx);
                }),
            )
            .child(cell("graph", fit.graph)(graph_cell.into_any_element()))
            .child(cell("message", fit.message)(inner_cell(message)))
            .when(!self.view.detail_open, |el| {
                el.child(cell("author", fit.author)(muted(author)))
                    .child(cell("date", fit.date)(inner_cell(muted(date))))
            });
        let body = pointer_press(body, move |_, window, cx| pointed(&(), window, cx));
        mark("grid-row", body)
            .data("row", row.to_string())
            .data(
                "sha",
                if collapsed {
                    String::new()
                } else {
                    store.sha(entry.store_row)
                },
            )
            .flag("selected", selected)
            .data("name", SharedString::from(label))
            .into_any_element()
    }

    /// The change request badge opens the request and leaves the row unselected.
    fn request_slot(&self, number: i64, badge: Badge, cx: &Context<Self>) -> AnyElement {
        let view = cx.weak_entity();
        let badge = badge.on_press(move |_, cx| {
            cx.stop_propagation();
            view.update(cx, |this, cx| this.open_change_request(number, cx))
                .ok();
        });
        row_action(badge).into_any_element()
    }

    /// A branch badge carries its own menu in place of the row's.
    fn ref_slot(
        &self,
        painted: Cursor,
        decoration: &DecorationRef,
        badge: AnyElement,
        cx: &Context<Self>,
    ) -> AnyElement {
        let (name, remote) = match decoration {
            DecorationRef::Branch { name, .. } => (name.clone(), false),
            DecorationRef::RemoteBranch { name } => (name.clone(), true),
            _ => return badge,
        };
        div()
            .flex()
            .min_w_0()
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                    this.ref_menu_at(&painted, &name, remote, event.position, window, cx);
                    cx.stop_propagation();
                }),
            )
            .child(badge)
            .into_any_element()
    }

    /// The parts of a subject the open search matches; a search of ref names marks none.
    fn subject_matches(&self, subject: &str, cx: &App) -> Vec<(Range<usize>, HighlightStyle)> {
        let search = self.session.read(cx).search.read(cx);
        let pattern = search
            .pattern()
            .filter(|_| search.query().scope != SearchScope::Refs);
        let style = HighlightStyle {
            background_color: Some(search_match()),
            ..HighlightStyle::default()
        };
        let ranges = pattern.map(|p| p.ranges(subject)).unwrap_or_default();
        ranges.into_iter().map(|range| (range, style)).collect()
    }

    /// Message cell, author, date and spoken label of a commit row.
    fn commit_message(
        &self,
        store: &CommitStore,
        row: u32,
        decorations: &[DecorationRef],
        requests: &[ChangeRequestRecord],
        cx: &Context<Self>,
    ) -> (AnyElement, String, String, String) {
        let subject = store.subject(row).to_owned();
        let identity = store.author(row);
        let author = identity.name.to_owned();
        let date = self.date_text(i64::from(identity.timestamp), cx);
        let label = row_label(&subject, &author, &date, decorations, cx);
        let stash = decorations
            .iter()
            .any(|d| matches!(d, DecorationRef::Stash { .. }));
        let metrics = row_metrics(cx);
        let marked = self.subject_matches(&subject, cx);
        let mut line = div()
            .min_w_0()
            .h(px(metrics.line))
            .line_height(px(metrics.line))
            .truncate()
            .child(text(subject).highlights(marked).mark_highlights("match"));
        if stash {
            line = line.italic();
        }
        let mut cell = v_flex().min_w_0();
        if let Some(badges) = ref_badges(
            decorations,
            requests,
            metrics,
            |d, badge| self.ref_slot(Cursor::Commit(store.sha(row)), d, badge, cx),
            |number, badge| self.request_slot(number, badge, cx),
            cx,
        ) {
            cell = cell.child(badges);
        }
        let cell = cell.child(mark("message-subject", line));
        (cell.into_any_element(), author, date, label)
    }
}

/// The box the web puts around a text cell's content.
fn inner_cell(child: AnyElement) -> AnyElement {
    v_flex()
        .min_w_0()
        .max_w_full()
        .child(child)
        .into_any_element()
}

/// The web text of a contracted branch; it has no catalog entry.
fn collapsed_text(hidden: u32, label: Option<&str>) -> String {
    let commits = if hidden == 1 { "commit" } else { "commits" };
    match label {
        None => format!("{hidden} more {commits}"),
        Some(label) => format!("{hidden} more {commits} on {label}"),
    }
}
