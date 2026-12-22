//! GPUI Mermaid spike: merman draws the SVG, GPUI rasterises it in colour.
//!
//! `mermaid [--theme default|alt] [--zoom N] [--out DIR] FILE..` — `.svg` files are taken as
//! drawings. Left and right change file, `=` and `-` zoom.

mod render;
mod sanitize;
mod theme;

use std::path::PathBuf;
use std::sync::Arc;

use gpui::{
    AppContext as _, Context, FocusHandle, ImageSource, InteractiveElement as _, IntoElement,
    KeyDownEvent, ParentElement as _, ParsedSvg, Render, RenderImage, SharedString,
    StatefulInteractiveElement as _, Styled as _, SvgSize, Window, div, img, px,
};
use gpui_component::ActiveTheme as _;
use harness::{
    Tokens,
    hook::{self, Node},
};

struct Args {
    names: &'static theme::Names,
    zoom: f32,
    out: Option<PathBuf>,
    files: Vec<PathBuf>,
}

fn usage(message: &str) -> ! {
    eprintln!("mermaid: {message}");
    std::process::exit(2)
}

fn parse_args() -> Args {
    let mut args = Args {
        names: &theme::DEFAULT,
        zoom: 1.0,
        out: None,
        files: Vec::new(),
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--theme" => {
                args.names = match it.next().as_deref() {
                    Some("default") => &theme::DEFAULT,
                    Some("alt") => &theme::ALT,
                    _ => usage("--theme wants default or alt"),
                }
            }
            "--zoom" => {
                args.zoom = it
                    .next()
                    .and_then(|v| v.parse().ok())
                    .unwrap_or_else(|| usage("--zoom wants a number"))
            }
            "--out" => args.out = it.next().map(PathBuf::from),
            _ => args.files.push(arg.into()),
        }
    }
    if args.files.is_empty() {
        usage("no diagram file");
    }
    args
}

enum Shown {
    Loading,
    Drawn {
        tree: Arc<ParsedSvg>,
        image: Arc<RenderImage>,
    },
    Failed {
        message: SharedString,
        source: SharedString,
    },
}

struct View {
    args: Args,
    index: usize,
    zoom: f32,
    shown: Shown,
    focus: FocusHandle,
}

impl View {
    fn name(&self) -> String {
        self.args.files[self.index]
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    fn load(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.shown = Shown::Loading;
        cx.notify();
        let path = self.args.files[self.index].clone();
        let out = self.args.out.clone().map(|dir| dir.join(self.name()));
        let config = theme::site_config(cx.global::<Tokens>(), self.args.names);
        let svgs = cx.svg_renderer();
        let scale = self.zoom * window.scale_factor();
        let index = self.index;
        let task = cx.background_spawn(async move {
            let source =
                std::fs::read_to_string(&path).map_err(|e| (e.to_string(), String::new()))?;
            let raw = path.extension().is_some_and(|e| e == "svg");
            let fail = |e: String| (e, source.clone());
            let svg = render::svg(&source, config, raw).map_err(|e| fail(format!("{e:#}")))?;
            if let Some(out) = out {
                std::fs::write(out.with_extension("out.svg"), &svg)
                    .map_err(|e| fail(e.to_string()))?;
            }
            let tree = svgs
                .parse_svg(svg.as_bytes())
                .map_err(|e| fail(e.to_string()))?;
            let image = svgs
                .render_parsed(&tree, SvgSize::ScaleFactor(scale / 2.0))
                .map_err(|e| fail(e.to_string()))?;
            Ok::<_, (String, String)>((Arc::new(tree), image))
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            this.update(cx, |view: &mut Self, cx| {
                if view.index != index {
                    return;
                }
                view.shown = match result {
                    Ok((tree, image)) => Shown::Drawn { tree, image },
                    Err((message, source)) => Shown::Failed {
                        message: message.chars().take(500).collect::<String>().into(),
                        source: source.into(),
                    },
                };
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Rasterises the parsed tree again, so a zoomed diagram stays sharp.
    fn set_zoom(&mut self, zoom: f32, window: &mut Window, cx: &mut Context<Self>) {
        self.zoom = zoom.clamp(0.25, 8.0);
        if let Shown::Drawn { tree, image } = &mut self.shown {
            let size = SvgSize::ScaleFactor(self.zoom * window.scale_factor() / 2.0);
            match cx.svg_renderer().render_parsed(tree, size) {
                Ok(next) => *image = next,
                Err(e) => eprintln!("mermaid: zoom: {e}"),
            }
        }
        cx.notify();
    }

    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.args.files.len();
        match event.keystroke.key.as_str() {
            "right" => self.index = (self.index + 1) % count,
            "left" => self.index = (self.index + count - 1) % count,
            "=" => return self.set_zoom(self.zoom * 2.0, window, cx),
            "-" => return self.set_zoom(self.zoom / 2.0, window, cx),
            _ => return,
        }
        self.load(window, cx);
    }
}

impl Render for View {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let scale = window.scale_factor();
        let name = self.name();
        let background = cx.global::<Tokens>().color(self.args.names.background);
        let body = match &self.shown {
            Shown::Loading => div().child("Drawing…"),
            Shown::Drawn { image, .. } => {
                let pixels = image.size(0);
                let (w, h) = (i32::from(pixels.width), i32::from(pixels.height));
                let node = Node {
                    text: name.into(),
                    attrs: vec![
                        ("pixelWidth".into(), w.to_string().into()),
                        ("pixelHeight".into(), h.to_string().into()),
                    ],
                    ..Default::default()
                };
                let picture = img(ImageSource::Render(image.clone()))
                    .w(px(w as f32 / scale))
                    .h(px(h as f32 / scale));
                hook::mark(div().relative().flex_none(), "diagram", node).child(picture)
            }
            Shown::Failed { message, source } => div()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    hook::mark(
                        div().relative().text_color(cx.theme().danger),
                        "error",
                        Node {
                            text: message.clone(),
                            ..Default::default()
                        },
                    )
                    .child(message.clone()),
                )
                .child(
                    div()
                        .font_family(cx.theme().mono_font_family.clone())
                        .child(source.clone()),
                ),
        };
        hook::frame(div())
            .id("diagram-scroll")
            .size_full()
            .overflow_scroll()
            .bg(background)
            .text_color(cx.theme().foreground)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key_down))
            .flex()
            .items_start()
            .child(body)
    }
}

fn main() {
    let args = parse_args();
    harness::run("kira mermaid", move |window, cx| {
        cx.new(|cx| {
            let focus = cx.focus_handle();
            focus.focus(window, cx);
            let mut view = View {
                zoom: args.zoom,
                args,
                index: 0,
                shown: Shown::Loading,
                focus,
            };
            view.load(window, cx);
            view
        })
    });
}
