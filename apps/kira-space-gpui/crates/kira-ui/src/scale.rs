//! The named scales: every length a screen may pick, and the only place in the GPUI app that may
//! write one as a number. Token steps come from `tokens.css` through the generated `lengths`.

use gpui::{Pixels, px};

use crate::tokens::lengths;

macro_rules! scale {
    ($(#[$doc:meta])* $name:ident { $($(#[$step:meta])* $variant:ident = $value:expr,)+ }) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, Eq, PartialEq)]
        pub enum $name {
            $($(#[$step])* $variant,)+
        }

        impl $name {
            pub fn px(self) -> Pixels {
                px(match self {
                    $(Self::$variant => $value,)+
                })
            }
        }
    };
}

scale!(
    /// The spacing steps, `--kira-s-*`: 2, 4, 6, 8, 12 and 16.
    Space {
        S1 = lengths::S_1,
        S2 = lengths::S_2,
        S3 = lengths::S_3,
        S4 = lengths::S_4,
        S5 = lengths::S_5,
        S6 = lengths::S_6,
    }
);

scale!(
    /// The heights of controls, rows and bars.
    Height {
        ControlSm = lengths::CONTROL_H_SM,
        Control = lengths::CONTROL_H,
        ControlLg = lengths::CONTROL_H_LG,
        /// Drawn inside a control or a bar: checkbox box, toolbar separator, tab rail.
        Inline = lengths::CONTROL_INLINE_H,
        Status = lengths::STATUSBAR_H,
        Row = lengths::ROW_HEIGHT,
        Bar = lengths::BAR_H,
        TitleBar = lengths::TITLEBAR_H,
        TabBar = lengths::TABBAR_H,
        BoardRow = lengths::BOARD_ROW_H,
    }
);

scale!(
    /// The corner radii.
    Radius {
        Sm = lengths::RADIUS_SM,
        Md = lengths::RADIUS,
        /// Larger than any box, so the ends are round.
        Full = 9999.0,
    }
);

scale!(
    /// The sizes of the web's `CodiconIcon`.
    IconSize {
        Xs = 12.0,
        Sm = 13.0,
        Md = 16.0,
        Lg = 24.0,
    }
);

scale!(
    /// Fixed widths: the web's default `w-<step>` classes, four pixels a step.
    Width {
        W24 = 96.0,
        W40 = 160.0,
        W50 = 200.0,
        W56 = 224.0,
        W60 = 240.0,
        W72 = 288.0,
        W80 = 320.0,
    }
);

/// The line of a title that wraps, as a share of its font size.
pub(crate) const SNUG_LINE: f32 = 1.375;

/// A one-pixel rule.
pub const HAIRLINE: f32 = 1.0;

/// The widest a tooltip's attribute layout grows.
pub(crate) const TOOLTIP_ATTRIBUTE_MAX_W: f32 = 360.0;

/// A picker drawn open in a page: the web's `max-w-105` column, and room for a short list.
pub(crate) const INLINE_PICKER_MAX_W: f32 = 420.0;
pub(crate) const INLINE_PICKER_H: f32 = 160.0;

#[cfg(test)]
mod tests {
    use gpui::px;

    use super::Width;

    #[test]
    fn a_width_is_four_pixels_a_step() {
        let widths = [
            (Width::W24, 24.),
            (Width::W40, 40.),
            (Width::W50, 50.),
            (Width::W56, 56.),
            (Width::W60, 60.),
            (Width::W72, 72.),
            (Width::W80, 80.),
        ];
        for (width, step) in widths {
            assert_eq!(width.px(), px(step * 4.));
        }
    }
}
