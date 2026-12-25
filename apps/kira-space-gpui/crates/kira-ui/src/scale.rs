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
    /// The spacing steps, `--kira-s-*`: 2, 4, 6, 8, 12 and 16, and none.
    Space {
        S0 = 0.0,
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
        /// The limits of a `list_box`: the web's `max-h-48`, `max-h-56` and `max-h-105`.
        ListSm = 192.0,
        ListMd = 224.0,
        ListLg = 420.0,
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
        W2 = 8.0,
        W6 = 24.0,
        W10 = 40.0,
        W11 = 44.0,
        W12 = 48.0,
        W14 = 56.0,
        W16 = 64.0,
        W18 = 72.0,
        W20 = 80.0,
        W24 = 96.0,
        W28 = 112.0,
        W30 = 120.0,
        W36 = 144.0,
        W40 = 160.0,
        W48 = 192.0,
        W50 = 200.0,
        W56 = 224.0,
        W60 = 240.0,
        W72 = 288.0,
        W80 = 320.0,
        W96 = 384.0,
        W120 = 480.0,
    }
);

/// The line of a wrapping title or help text, as a share of its font size.
pub(crate) const SNUG_LINE: f32 = 1.375;

/// Side padding of a card drawn as a field or a choice.
pub const CARD_PAD_X: f32 = 10.0;

/// A one-pixel rule.
pub const HAIRLINE: f32 = 1.0;

/// Fixed lengths of screen boxes, each named for the web class it stands for.
pub const TITLEBAR_INSET_LEFT: f32 = lengths::TITLEBAR_INSET_LEFT;
pub const ICON_BOX: f32 = lengths::ICON_BOX;
/// The app icon of the title bar, and its corner as a share of the side.
pub const APP_ICON: f32 = 16.0;
/// The line box of the app's name in the title bar.
pub const TITLE_LINE: f32 = 18.0;
/// The least widths of the status bar's figures, the web's `5ch` and `9ch`.
pub const METRIC_CPU_W: f32 = 34.7;
pub const METRIC_MEM_W: f32 = 62.45;
/// The gutter column of the row density preview.
pub const PREVIEW_GUTTER_W: f32 = 36.0;
/// Where a waiting restore row's text starts: its spinner is one narrower than a checkbox.
pub const RESTORE_UNDER_SPINNER: f32 = 21.0;
/// The line that names a restore row.
pub const RESTORE_HEAD_H: f32 = 18.0;
/// The indent of the rows that cannot be restored.
pub const RESTORE_GONE_INDENT: f32 = 24.0;
pub const APP_ICON_CORNER: f32 = 0.2237;
/// `leading-normal`.
pub const BODY_LINE: f32 = 1.5;
/// `gap-y-0.75`.
pub const CELL_GAP: f32 = 3.0;
/// `w-1.25`: the grip between two columns.
pub const COLUMN_GRIP: f32 = 5.0;
/// `h-1`: the grip under a box.
pub const ROW_GRIP: f32 = 4.0;
/// `pl-13`: a detail line under its row's glyph.
pub const DETAIL_INDENT: f32 = 52.0;
/// `max-h-28`, `max-h-72`, `max-h-80`: boxes that scroll past their height.
pub const SHORT_MAX_H: f32 = 112.0;
pub const BODY_MAX_H: f32 = 288.0;
/// Also `h-80`, the editor of a prompt.
pub const LIST_MAX_H: f32 = 320.0;
/// `h-64`: the schema of a prompt.
pub const SCHEMA_H: f32 = 256.0;
/// `h-8`: the filter bar over a grid or a document list.
pub const FILTER_BAR_H: f32 = 32.0;
/// `w-10`: the row number column of a list of rows.
pub const NUMBER_GUTTER_W: f32 = 40.0;
/// `w-55`: the timestamp field of the cell editor.
pub const TIMESTAMP_FIELD_W: f32 = 220.0;
/// `h-55`: a document's text where it does not parse, and its editor.
pub const DOCUMENT_BODY_H: f32 = 220.0;
/// `max-h-24`: the changed cells over their diff.
pub const PENDING_LIST_H: f32 = 96.0;
/// `h-60`: a diff or statement preview, and `max-h-60`: a proof summary.
pub const PREVIEW_BOX_H: f32 = 240.0;
/// `max-h-70`: the row of a referenced record.
pub const RECORD_PREVIEW_H: f32 = 280.0;
/// `h-64`: the raw text under a query plan.
pub const RAW_PLAN_H: f32 = 256.0;
/// Where the saved queries menu opens.
pub const SAVED_MENU_X: f32 = 160.0;
pub const SAVED_MENU_Y: f32 = 80.0;
/// `basis-2/5` and `basis-3/5`: a console's editor over its results.
pub const CONSOLE_EDITOR_SHARE: f32 = 0.4;
pub const CONSOLE_RESULTS_SHARE: f32 = 0.6;
/// The lines of a stream cell and of its body.
pub const STREAM_CELL_LINE: f32 = 19.0;
pub const STREAM_BODY_LINE: f32 = 17.5;
/// The grid: a header's sort arrow, a changed row's edge bar and a cell's line.
pub const SORT_ARROW: f32 = 7.0;
pub const CHANGED_BAR_W: f32 = 2.0;
pub const GRID_LINE: f32 = 1.32;
/// The room a diff keeps beside its hover card, its `+`/`-` column and the inset of a fold row.
pub const DIFF_CARD_ROOM: f32 = 216.0;
pub const DIFF_SIGN_W: f32 = 10.0;
pub const DIFF_FOLD_INSET: f32 = 32.0;
/// The editor: the gap before inline blame, after the gutter, and inside the number column.
pub const BLAME_GAP: f32 = 24.0;
pub const GUTTER_GAP: f32 = 10.0;
/// An editor fitted to its lines: a line, and the room its longest keeps at the right.
pub const FITTED_LINE: f32 = 1.5;
pub const FITTED_PAD_RIGHT: f32 = 16.0;
/// What a virtual list draws past its edge.
pub const LIST_OVERDRAW: f32 = 200.0;
/// `size-36`: the pairing code.
pub const QR_SIDE: f32 = 144.0;
/// The review note of an exec request: beside the command from `w-144` on.
pub const NOTES_FIT_W: f32 = 576.0;
pub const EXEC_ICON: f32 = 16.0;
pub const EXEC_NOTE_W: f32 = 224.0;
pub const EXEC_NOTE_GAP: f32 = 24.0;
/// `leading-4.5`: a tab line of a request.
pub const TAB_LINE: f32 = 18.0;
/// The argument table of an exec request.
pub const ARGV_ROW: f32 = 24.0;
pub const ARGV_CHEVRON: f32 = 24.0;
pub const ARGV_CELL_PAD: f32 = 6.0;
/// The id column of the density preview.
pub const DENSITY_ID_W: f32 = 150.0;
/// The nav pane of the prompt picker: its width and the range a drag keeps.
pub const PROMPT_NAV_W: f32 = 260.0;
/// The web select's picker icon: the codicon chevron draws wider than its box says.
pub const PICKER_GLYPH: f32 = 10.0;
/// Window sizes by kind, and how a window keeps on its screen.
pub const WINDOW_W: f32 = 1280.0;
pub const WINDOW_H: f32 = 800.0;
pub const WINDOW_MIN_W: f32 = 1024.0;
pub const WINDOW_MIN_H: f32 = 640.0;
pub const PROOF_W: f32 = 1152.0;
pub const PROOF_H: f32 = 720.0;
pub const POPUP_W: f32 = 560.0;
pub const POPUP_H: f32 = 320.0;
pub const WINDOW_MARGIN: f32 = 40.0;
pub const WINDOW_CASCADE: f32 = 24.0;
pub const WINDOW_TITLE_BAR: f32 = 32.0;
pub const WINDOW_GRIP: f32 = 100.0;

/// Operations screens: `h-32`, `min-h-48`, `max-h-1/2`, `leading-3.5`.
pub const SCRIPT_EDITOR_H: f32 = 128.0;
pub const LOG_MIN_H: f32 = 192.0;
pub const RUNS_MAX_SHARE: f32 = 0.5;
pub const PARAM_LABEL_LINE: f32 = 14.0;
/// What a script row adds to a two-line row, and to hold its third line (`h-4`).
pub const SCRIPT_ROW_EXTRA: f32 = 14.5;
pub const SCRIPT_ROW_LINE: f32 = 16.0;
/// `max-w-224`: the repository configuration form.
pub const FORM_MAX_W: f32 = 896.0;
/// Docker: `max-w-120` titles, `max-w-105` notes, `max-w-52` exec chips.
pub const TITLE_MAX_W: f32 = 480.0;
pub const NOTE_MAX_W: f32 = 420.0;
pub const EXEC_CHIP_MAX_W: f32 = 208.0;
/// The loading bars of a container detail: `w-1/3`, `w-2/3`, `h-4`.
pub const SKELETON_TITLE_W: f32 = 220.0;
pub const SKELETON_TITLE_H: f32 = lengths::H_MD;
pub const SKELETON_LINE_W: f32 = 420.0;
pub const SKELETON_LINE_H: f32 = 16.0;
/// `h-0.75` usage bar, `h-1.5` status bar, `h-8` and `h-24` sparklines.
pub const USAGE_BAR_H: f32 = 3.0;
pub const SHARE_BAR_H: f32 = 6.0;
pub const SPARK_H: f32 = 32.0;
pub const SPARK_TALL_H: f32 = 96.0;
/// The least width of a column of the overview cards and of the container detail.
pub const SECTION_MIN_W: f32 = 220.0;
/// Half of the web overview's two column breakpoint of 768 px, less the gap.
pub const DETAIL_COLUMN_MIN: f32 = 378.0;
/// `w-65`: the name and image column of the container table.
pub const CONTAINER_NAME_W: f32 = 260.0;
pub const CONTAINER_ROW_H: f32 = 30.0;
/// Docker panel rows: the indent of a compose group.
pub const GROUP_INDENT: f32 = 14.0;
/// The filter box of the container log.
pub const LOG_SEARCH_W: f32 = 235.0;
/// A Markdown diagram's source before it is drawn (`h-48`); more than any label of it is wide.
pub const DIAGRAM_SOURCE_H: f32 = 192.0;
pub const DIAGRAM_LABEL_ROOM: f32 = 600.0;
/// The gap between two Markdown paragraphs, in rem (`space-y-2`).
pub const PARAGRAPH_REMS: f32 = 0.5;

/// `max-h-32`, `max-h-40`, `max-h-50`, `max-h-56`, `max-h-105`: the caps of boxes that scroll.
pub const MAX_H_32: f32 = 128.0;
pub const MAX_H_40: f32 = 160.0;
pub const MAX_H_50: f32 = 200.0;
pub const MAX_H_56: f32 = 224.0;
pub const MAX_H_105: f32 = 420.0;
/// `h-60`, `w-105`, `min-w-16`, `min-w-5`, `min-h-9`, `pl-8`.
pub const H_60: f32 = 240.0;
pub const W_105: f32 = 420.0;
pub const MIN_W_16: f32 = 64.0;
pub const MIN_W_5: f32 = 20.0;
pub const MIN_H_9: f32 = 36.0;
pub const PL_8: f32 = 32.0;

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
            (Width::W2, 2.),
            (Width::W6, 6.),
            (Width::W10, 10.),
            (Width::W11, 11.),
            (Width::W12, 12.),
            (Width::W14, 14.),
            (Width::W16, 16.),
            (Width::W18, 18.),
            (Width::W2, 2.),
            (Width::W6, 6.),
            (Width::W10, 10.),
            (Width::W12, 12.),
            (Width::W14, 14.),
            (Width::W16, 16.),
            (Width::W18, 18.),
            (Width::W24, 24.),
            (Width::W28, 28.),
            (Width::W30, 30.),
            (Width::W36, 36.),
            (Width::W40, 40.),
            (Width::W48, 48.),
            (Width::W50, 50.),
            (Width::W56, 56.),
            (Width::W60, 60.),
            (Width::W72, 72.),
            (Width::W80, 80.),
            (Width::W96, 96.),
            (Width::W96, 96.),
            (Width::W120, 120.),
        ];
        for (width, step) in widths {
            assert_eq!(width.px(), px(step * 4.));
        }
    }
}
