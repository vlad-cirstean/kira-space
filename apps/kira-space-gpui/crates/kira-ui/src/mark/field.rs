use gpui::{
    AnyElement, Bounds, Entity, IntoElement, Styled as _, TextAlign, canvas, point, px, size,
};
use gpui_base::input::{InputBaseState, InputModeKind};

use super::record::{self, Font, TextNode};
use crate::style::EDITOR_LINE;
use crate::tokens::{colours, lengths};

/// Records what `state`'s input draws, which it paints itself: its value or placeholder. Goes
/// after the input, in whose text style it must stand.
pub(crate) fn field_text<M: InputModeKind>(state: &Entity<InputBaseState<M>>) -> AnyElement {
    let state = state.clone();
    canvas(
        |_, _, _| {},
        move |_, (), window, cx| {
            let state = state.read(cx);
            let Some(area) = state.text_bounds() else {
                return;
            };
            let presentation = state.presentation();
            let value = state.value();
            let (shown, colour) = if value.is_empty() {
                (presentation.placeholder().to_string(), colours::FG_MUTED)
            } else if presentation.is_masked() {
                ("\u{2022}".repeat(value.chars().count()), colours::FG)
            } else {
                (value.to_string(), colours::FG)
            };
            if shown.is_empty() {
                return;
            }
            let style = window.text_style();
            let font_size = px(lengths::T_MD);
            let mut width = px(0.0);
            let mut lines = 0.0_f32;
            for line in shown.split('\n') {
                let run = style.to_run(line.len());
                let shaped = window.text_system().shape_line(
                    line.to_owned().into(),
                    font_size,
                    &[run],
                    None,
                );
                width = width.max(shaped.width());
                lines += 1.0;
            }
            let view = state.input_bounds();
            let left = area.origin.x.max(view.origin.x);
            let right = (area.origin.x + width).min(view.right());
            let height = if lines > 1.0 || presentation.is_multi_line() {
                px(EDITOR_LINE) * lines
            } else {
                area.size.height
            };
            let bounds = Bounds::new(
                point(left, area.origin.y),
                size((right - left).max(px(0.0)), height),
            );
            let clip = window.content_mask().bounds.intersect(&bounds);
            let mut colour = colour.hsla();
            colour.a *= record::opacity();
            record::text(TextNode {
                runs: vec![(0..shown.len(), colour, None)],
                text: shown,
                bounds,
                clip: (!clip.is_empty()).then_some(clip),
                truncated: area.origin.x + width > view.right(),
                echo: false,
                shown: None,
                field: true,
                font: Some(Font {
                    size: font_size,
                    weight: style.font_weight.0,
                    family: style.font_family,
                }),
                ink: Some((left, bounds.size.width)),
                align: TextAlign::Left,
            });
        },
    )
    .absolute()
    .size_0()
    .into_any_element()
}
