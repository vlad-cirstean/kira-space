//! The web git graph's rows in a virtual list, painting only what is on screen.
//! Usage: graph <dump.bin> [--bench]; `scripts/dump.ts` writes the dumps.

mod data;
mod paint;

use std::cell::Cell;
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    App, AppContext as _, Context, Entity, IntoElement, ParentElement, Render, SharedString,
    Styled, UniformListScrollHandle, Window, canvas, div, px, uniform_list,
};
use harness::{
    Tokens,
    hook::{self, Node},
};

use crate::data::{Graph, Kind};
use crate::paint::Colors;

const AUTHOR_W: f32 = 160.0;
const DATE_W: f32 = 130.0;

struct GraphView {
    graph: Rc<Graph>,
    colors: Rc<Colors>,
    scroll: UniformListScrollHandle,
    row_height: f32,
    painted: Rc<Cell<u64>>,
}

impl GraphView {
    fn row(&self, index: usize, cx: &App) -> gpui::Div {
        let tokens = cx.global::<Tokens>();
        let (fg, muted) = (tokens.color("fg"), tokens.color("fg-muted"));
        let row = &self.graph.rows[index];
        let mut edges = Vec::new();
        self.graph.edges_in(index, &mut edges);
        let count = edges.len();
        self.painted.set(self.painted.get() + 1);

        let height = self.row_height;
        let width = paint::column_width(self.graph.lanes);
        let (graph, colors) = (self.graph.clone(), self.colors.clone());
        let column = canvas(
            |_, _, _| {},
            move |bounds, (), window, _| {
                paint::row(
                    window,
                    &colors,
                    &graph.rows[index],
                    index as u32,
                    &edges,
                    bounds.origin,
                    height,
                );
            },
        )
        .w(px(width))
        .h_full()
        .flex_none();
        let text = |text: SharedString| div().overflow_hidden().whitespace_nowrap().child(text);
        let mut el = div()
            .relative()
            .w_full()
            .h(px(height))
            .flex()
            .items_center();
        if hook::enabled() {
            let kind = match row.kind {
                Kind::Commit => "commit",
                Kind::Merge => "merge",
                Kind::Stash => "stash",
            };
            let attrs = [
                ("lane", row.lane.to_string()),
                ("color", row.color.to_string()),
                ("kind", kind.to_owned()),
                ("head", row.head.to_string()),
                ("segments", count.to_string()),
            ];
            let node = Node {
                text: row.subject.clone(),
                color: fg,
                font_size: px(tokens.px("t-md")),
                attrs: attrs.map(|(k, v)| (k.into(), v.into())).into(),
                ..Default::default()
            };
            el = hook::mark(el, format!("graph-row:{index}"), node);
        }
        el.child(column)
            .child(text(row.subject.clone()).flex_1().min_w_0().text_ellipsis())
            .child(
                text(row.author.clone())
                    .w(px(AUTHOR_W))
                    .flex_none()
                    .text_color(muted),
            )
            .child(
                text(row.date.clone())
                    .w(px(DATE_W))
                    .flex_none()
                    .text_color(muted),
            )
    }
}

impl Render for GraphView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = cx.global::<Tokens>();
        let list = uniform_list(
            "graph",
            self.graph.rows.len(),
            cx.processor(|this, range: Range<usize>, _, cx| {
                range.map(|i| this.row(i, cx)).collect::<Vec<_>>()
            }),
        )
        .track_scroll(&self.scroll)
        .size_full();
        // Marked before the child: the mark's box starts where the next child would.
        let viewport = hook::mark(div().relative(), "graph-list", Node::default())
            .flex_1()
            .min_h_0()
            .child(list);
        hook::frame(
            div()
                .size_full()
                .flex()
                .flex_col()
                .bg(tokens.color("bg"))
                .text_color(tokens.color("fg"))
                .text_size(px(tokens.px("t-md"))),
        )
        .child(viewport)
    }
}

#[cfg(feature = "bench")]
mod bench {
    use gpui::{App, Entity, Pixels, ScrollHandle, Window, px};
    use harness::bench::Subject;

    use super::GraphView;

    struct List(Entity<GraphView>);

    impl Subject for List {
        fn rows(&self, cx: &App) -> usize {
            self.0.read(cx).graph.rows.len()
        }

        fn row_height(&self, cx: &App) -> Pixels {
            px(self.0.read(cx).row_height)
        }

        fn scroll(&self, cx: &App) -> ScrollHandle {
            self.0.read(cx).scroll.0.borrow().base_handle.clone()
        }

        fn painted(&self, cx: &App) -> u64 {
            self.0.read(cx).painted.get()
        }
    }

    pub(crate) fn run(view: Entity<GraphView>, window: &mut Window, cx: &mut App) {
        harness::bench::run(List(view), window, cx);
    }
}

fn start_bench(view: Entity<GraphView>, window: &mut Window, cx: &mut App) {
    #[cfg(feature = "bench")]
    bench::run(view, window, cx);
    #[cfg(not(feature = "bench"))]
    {
        let _ = (view, window, cx);
        eprintln!("graph: build with --features bench to measure");
        std::process::exit(2);
    }
}

fn fail(message: String) -> ! {
    eprintln!("graph: {message}");
    std::process::exit(2)
}

fn main() {
    let mut path = None;
    let mut measure = false;
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--bench" => measure = true,
            _ if path.is_none() => path = Some(arg),
            _ => fail("usage: graph <dump.bin> [--bench]".to_owned()),
        }
    }
    let Some(path) = path else {
        fail("usage: graph <dump.bin> [--bench]".to_owned())
    };
    let graph = std::fs::read(&path)
        .map_err(anyhow::Error::from)
        .and_then(|file| Graph::parse(&file))
        .unwrap_or_else(|e| fail(format!("{path}: {e:#}")));

    harness::run("graph", move |window, cx| {
        let tokens = cx.global::<Tokens>();
        let colors = Colors {
            lanes: std::array::from_fn(|i| tokens.color(&format!("lane-{i}"))),
            info: tokens.color("info"),
        };
        let row_height = tokens.px("row-height");
        let view = cx.new(|_| GraphView {
            graph: Rc::new(graph),
            colors: Rc::new(colors),
            scroll: UniformListScrollHandle::new(),
            row_height,
            painted: Rc::default(),
        });
        if measure {
            start_bench(view.clone(), window, cx);
        }
        view
    });
}
