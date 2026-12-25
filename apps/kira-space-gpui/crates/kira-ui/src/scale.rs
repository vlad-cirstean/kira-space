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
        W20 = 80.0,
        W24 = 96.0,
        W28 = 112.0,
        W35 = 140.0,
        W40 = 160.0,
        W50 = 200.0,
        W55 = 220.0,
        W56 = 224.0,
        W60 = 240.0,
        W70 = 280.0,
        W72 = 288.0,
        W75 = 300.0,
        W80 = 320.0,
        W90 = 360.0,
        W100 = 400.0,
        W120 = 480.0,
        W224 = 896.0,
    }
);

scale!(
    /// Fixed heights of panes and scroll boxes: the web's `h-<step>` and `max-h-<step>`.
    Extent {
        H24 = 96.0,
        H40 = 160.0,
        H48 = 192.0,
        H60 = 240.0,
        H64 = 256.0,
        H70 = 280.0,
        H72 = 288.0,
        H80 = 320.0,
    }
);

scale!(
    /// Status dots and round badges: `size-1.5`, `size-2`, `size-3`.
    Dot {
        Sm = 6.0,
        Md = 8.0,
        Lg = 12.0,
    }
);

scale!(
    /// Fixed line heights: `leading-3.5`, `leading-4`, `leading-[16.5px]`, `leading-4.5`.
    Leading {
        L14 = 14.0,
        L16 = 16.0,
        L16H = 16.5,
        L18 = 18.0,
    }
);

/// The side padding of an inset box of a task's activity: `px-2.5`.
pub const INSET_PAD_X: f32 = 10.0;

/// The day rail left of a plan band: `-left-2.5`, `w-0.5`, `w-0.75` for today.
pub const DAY_RAIL_OUT: f32 = 10.0;
pub const DAY_RAIL_W: f32 = 2.0;
pub const DAY_RAIL_TODAY_W: f32 = 3.0;

/// The number mark of a step and of a sub-step: `size-5.5`, `size-3.5`.
pub const STEP_MARK: f32 = 22.0;
pub const SUB_STEP_MARK: f32 = 14.0;

/// A day's drop slot: `h-8`.
pub const DROP_SLOT_H: f32 = 32.0;

/// The narrowest a dragged list keeps: `min-h-2`.
pub const DRAG_END_H: f32 = 8.0;

/// Two lines of a last reply: `min-h-8`.
pub const SAID_H: f32 = 32.0;

/// A shelf row's cells: `w-6`, `w-16`, and the empty list's `min-h-16`.
pub const SHELF_MARK_W: f32 = 24.0;
pub const SHELF_AGO_W: f32 = 64.0;
pub const SHELF_MIN_H: f32 = 64.0;

/// The leading cells of a board row: the tag `w-5`, its lock box `size-5`, the lead of a row under
/// a repo `pl-[86px]`.
pub const TAG_CELL_W: f32 = 20.0;
pub const LEAD_INDENT: f32 = 86.0;

/// The column of a card's head: `w-6`.
pub const CARD_GRIP_W: f32 = 24.0;

/// The gap between the columns of the links grid: `gap-x-7`, and the foot of its main column:
/// `pb-5.5`.
pub const LINKS_GAP_X: f32 = 28.0;
pub const LINKS_FOOT: f32 = 22.0;

/// The line of the main link's repo rows: `min-h-4`.
pub const LINK_LINE_MIN_H: f32 = 16.0;

/// The inset of a history dot: `mx-[5.5px]`.
pub const HISTORY_DOT_X: f32 = 5.5;

/// How far down the window a plan dialog opens: `top-20`.
pub const DIALOG_TOP: f32 = 80.0;

/// The height a clamped audit statement, a clamped entry and a composer keep, and the time column
/// of an activity line.
pub const STATEMENT_CLAMP: f32 = 34.0;
pub const ENTRY_CLAMP: f32 = 108.0;
pub const COMPOSER_H: f32 = 96.0;
pub const TIME_COL_W: f32 = 96.0;

/// The task panel: narrowest, narrowest page beside it, and the list's first width.
pub const PANEL_MIN_W: f32 = 340.0;
pub const PANEL_MIN_PAGE_W: f32 = 360.0;
pub const PANEL_LIST_W: f32 = 400.0;

/// A jump to today: the room left below, the slack at the top and the room opened above.
pub const JUMP_BELOW: f32 = 30.0;
pub const JUMP_AT_TOP: f32 = 2.0;
pub const JUMP_OPENED: f32 = 60.0;

/// Where a card head's menu opens from its right edge.
pub const CARD_MENU_X: f32 = 48.0;

/// The sessions menu: `w-120` and `max-h-120`.
pub const SESSIONS_MENU_W: f32 = 480.0;
pub const SESSIONS_MENU_MAX_H: f32 = 480.0;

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
