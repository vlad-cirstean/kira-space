//! One Mermaid diagram: drawn off the UI thread, or the parser's message above the source.

use kira_ui::ScrollThumbs as _;
use kira_ui::scale::Space;
use kira_ui::style::KiraStyle as _;
use std::sync::Arc;

use gpui::{
    AnyElement, AppContext as _, Context, Entity, EventEmitter, ImageSource,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, RenderImage, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, SvgSize, Task, Window, div, img,
    px,
};
use kira_core::text::t;
use kira_editor::{Editor, EditorLanguage, EditorOptions};
use kira_i18n::Arg;
use kira_i18n::messages::catalog::studio;
use kira_ui::controls::empty_state;
use kira_ui::mark::{RECORDING, mark};

use crate::Fit;
use crate::render::{self, Failure};
use crate::stated::Shapes;

const MAX_ERROR_CHARS: usize = 500;
/// The source of a failed diagram takes this height inside a `Fit::Content` document.
const SOURCE_HEIGHT: f32 = 192.0;

/// Drawn or failed: what the diagram shows is final.
pub struct DiagramReady;

enum State {
    Loading,
    /// The picture, the screen scale it was rastered for, and what a recording build states.
    Drawn(Arc<RenderImage>, f32, Shapes),
    Failed {
        message: SharedString,
        source: Entity<Editor>,
    },
}

/// Ids are `<prefix>-diagram`, `-diagram-error` and `-diagram-source`.
pub struct Diagram {
    prefix: SharedString,
    description: SharedString,
    /// The header keyword: the first line that is not blank or a `%%` comment.
    kind: SharedString,
    fit: Fit,
    state: State,
    _draw: Task<()>,
}

impl EventEmitter<DiagramReady> for Diagram {}

impl Diagram {
    pub fn new(
        prefix: impl Into<SharedString>,
        source: impl Into<SharedString>,
        description: impl Into<SharedString>,
        fit: Fit,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let source: SharedString = source.into();
        let kind = source
            .lines()
            .map(str::trim)
            .find(|line| !line.is_empty() && !line.starts_with("%%"))
            .and_then(|line| line.split(|c: char| c.is_whitespace() || c == ';').next())
            .unwrap_or_default()
            .to_owned()
            .into();
        let svgs = cx.svg_renderer();
        // GPUI draws an SVG at twice the size asked for.
        let rastered = window.scale_factor();
        let scale = SvgSize::ScaleFactor(rastered / 2.0);
        let text = source.clone();
        let task = cx.background_spawn(async move {
            let svg = render::svg(&text)?;
            let tree = svgs
                .parse_svg(svg.as_bytes())
                .map_err(|e| Failure::Invalid(e.into()))?;
            let shapes = match RECORDING {
                true => Shapes::read(&svg),
                false => Shapes::default(),
            };
            svgs.render_parsed(&tree, scale)
                .map(|image| (image, shapes))
                .map_err(|e| Failure::Invalid(e.into()))
        });
        let _draw = cx.spawn_in(window, async move |this, cx| {
            let drawn = task.await;
            this.update_in(cx, |this, window, cx| {
                this.state = match drawn {
                    Ok((image, shapes)) => State::Drawn(image, rastered, shapes),
                    Err(failure) => failed(failure, &source, window, cx),
                };
                cx.emit(DiagramReady);
                cx.notify();
            })
            .ok();
        });
        Self {
            prefix: prefix.into(),
            description: description.into(),
            kind,
            fit,
            state: State::Loading,
            _draw,
        }
    }
}

fn failed(
    failure: Failure,
    source: &SharedString,
    window: &mut Window,
    cx: &mut Context<Diagram>,
) -> State {
    let message = match failure {
        Failure::TooLarge => t(cx, studio::PROOF_DIAGRAM_TOO_LARGE_BODY, &[]).into(),
        Failure::Invalid(error) => format!("{error:#}")
            .chars()
            .take(MAX_ERROR_CHARS)
            .collect::<String>()
            .into(),
    };
    let options = EditorOptions {
        language: EditorLanguage::Text,
        label: t(cx, studio::PROOF_DIAGRAM_SOURCE_LABEL, &[]).into(),
        readonly: true,
        flush: true,
        soft_wrap: true,
        auto_close: false,
    };
    State::Failed {
        message,
        source: Editor::new(options, source.clone(), window, cx),
    }
}

impl Render for Diagram {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let prefix = &self.prefix;
        let region = |cx: &Context<Self>| {
            let params = [("description", Arg::from(self.description.to_string()))];
            SharedString::from(t(cx, studio::PROOF_DIAGRAM_REGION_ARIA, &params))
        };
        let body: AnyElement = match &self.state {
            State::Loading => div().into_any_element(),
            State::Drawn(image, scale, shapes) => {
                let size = image.size(0);
                let picture = img(ImageSource::Render(image.clone()))
                    .flex_none()
                    .w(px(i32::from(size.width) as f32 / scale))
                    .h(px(i32::from(size.height) as f32 / scale));
                let scroller = div()
                    .id(SharedString::from(format!("{prefix}-diagram-scroll")))
                    .flex()
                    .w_full()
                    .pad_y(Space::S4)
                    .overflow_x_scroll()
                    .child(mark(
                        "diagram-svg",
                        div()
                            .relative()
                            .flex_none()
                            .child(picture)
                            .children(RECORDING.then(|| shapes.element())),
                    ))
                    .thumbs();
                mark(format!("{prefix}-diagram"), scroller)
                    .role(Role::Figure, region(cx))
                    .data("diagram-type", self.kind.clone())
                    .into_any_element()
            }
            State::Failed { message, source } => {
                let holder = div().w_full().child(source.clone());
                let holder = match self.fit {
                    Fit::Content => holder.h(px(SOURCE_HEIGHT)),
                    Fit::Pane => holder.flex_1().min_h_0(),
                };
                let label = t(cx, studio::PROOF_DIAGRAM_SOURCE_LABEL, &[]);
                let column = div()
                    .flex()
                    .flex_col()
                    .w_full()
                    .child(
                        empty_state(t(cx, studio::PROOF_DIAGRAM_INVALID_TITLE, &[]))
                            .icon("warning")
                            .description(message.clone()),
                    )
                    .child(
                        mark(format!("{prefix}-diagram-source"), holder).role(Role::Group, label),
                    );
                mark(format!("{prefix}-diagram-error"), column).into_any_element()
            }
        };
        let el = div().flex().flex_col().w_full().child(body);
        match self.fit {
            Fit::Pane => el.h_full().min_h_0(),
            Fit::Content => el,
        }
    }
}
