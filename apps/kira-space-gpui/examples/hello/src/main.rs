use gpui::{
    App, AppContext as _, Context, Entity, IntoElement, ParentElement, Render, Styled, Window, div,
    px,
};
use gpui_component::{
    Sizable,
    button::{Button, ButtonVariants},
    input::{Input, InputState},
};
use harness::Tokens;

const SURFACES: [&str; 5] = ["bg-chrome", "bg-dialog", "bg", "bg-elevated", "bg-input"];
const STATUS: [&str; 4] = ["ok", "info", "warn", "error"];
const SCALE: [&str; 5] = ["t-xs", "t-sm", "t-md", "t-lg", "t-xl"];

struct Hello {
    input: Entity<InputState>,
}

fn swatch(tokens: &Tokens, name: &str) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(
            div()
                .w(px(120.))
                .h(px(56.))
                .rounded(px(tokens.px("radius-sm")))
                .border_1()
                .border_color(tokens.color("border"))
                .bg(tokens.color(name)),
        )
        .child(
            div()
                .text_size(px(tokens.px("t-sm")))
                .text_color(tokens.color("fg-muted"))
                .child(format!("--kira-{name}")),
        )
}

impl Render for Hello {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = cx.global::<Tokens>();
        let fg = tokens.color("fg");
        let muted = tokens.color("fg-muted");
        div()
            .size_full()
            .p_6()
            .flex()
            .flex_col()
            .gap_5()
            .bg(tokens.color("bg"))
            .text_color(fg)
            .child(
                div()
                    .flex()
                    .gap_4()
                    .children(SURFACES.map(|name| swatch(tokens, name))),
            )
            .child(div().flex().gap_4().children(STATUS.map(|name| {
                div()
                    .px_3()
                    .py_1()
                    .rounded(px(tokens.px("radius-sm")))
                    .bg(tokens.color(name))
                    .text_color(tokens.color("bg-chrome"))
                    .child(name)
            })))
            .child(div().flex().flex_col().gap_1().children(SCALE.map(|name| {
                div()
                    .text_size(px(tokens.px(name)))
                    .child(format!("{name} {}px: The quick brown fox", tokens.px(name)))
            })))
            .child(
                div()
                    .font_family("JetBrains Mono")
                    .text_size(px(tokens.px("t-md")))
                    .child("SELECT id, name FROM users WHERE active = 1 ORDER BY id;"),
            )
            .child(
                div()
                    .text_size(px(tokens.px("t-sm")))
                    .text_color(muted)
                    .child("Muted text: caption, row numbers, NULL markers."),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(Button::new("primary").primary().label("Primary"))
                    .child(Button::new("default").label("Default"))
                    .child(div().w(px(280.)).child(Input::new(&self.input).small())),
            )
    }
}

fn main() {
    harness::run("hello", |window, cx: &mut App| {
        let input = cx.new(|cx| InputState::new(window, cx).default_value("Type here"));
        cx.new(|_| Hello { input })
    });
}
