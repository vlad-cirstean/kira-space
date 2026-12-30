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
        /// A single-line row: the Appearance density's.
        Row = f32::from(crate::style::row_height()),
        Bar = lengths::BAR_H,
        TitleBar = lengths::TITLEBAR_H,
        TabBar = lengths::TABBAR_H,
        BoardRow = lengths::BOARD_ROW_H,
        /// The limits of a `list_box`: the web's `max-h-24`, `max-h-48`, `max-h-56`, `max-h-64`
        /// and `max-h-105`.
        ListShort = 96.0,
        ListSm = 192.0,
        ListMd = 224.0,
        ListTall = 256.0,
        ListLg = 420.0,
        /// A hover card holding a long text.
        HoverCard = 360.0,
        /// The refs popover: the web's `max-h-[min(520px,…)]`.
        ListXl = 520.0,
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
        W5 = 20.0,
        W6 = 24.0,
        W8 = 32.0,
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
        W32 = 128.0,
        W35 = 140.0,
        W36 = 144.0,
        W40 = 160.0,
        W48 = 192.0,
        W50 = 200.0,
        W55 = 220.0,
        W56 = 224.0,
        W60 = 240.0,
        W70 = 280.0,
        W72 = 288.0,
        W75 = 300.0,
        W80 = 320.0,
        W90 = 360.0,
        W96 = 384.0,
        W100 = 400.0,
        W105 = 420.0,
        W120 = 480.0,
        W224 = 896.0,
    }
);

scale!(
    /// Fixed heights of panes and scroll boxes: the web's `h-<step>` and `max-h-<step>`.
    Extent {
        H24 = 96.0,
        H32 = 128.0,
        H40 = 160.0,
        H45 = 180.0,
        H48 = 192.0,
        H50 = 200.0,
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

/// Three lines of a last reply: `min-h-12`.
pub const SAID_H: f32 = 48.0;

/// A shelf row's cells: `min-w-4.5`, `w-16`, and the empty list's `min-h-16`.
pub const SHELF_MARK_W: f32 = 18.0;
pub const SHELF_AGO_W: f32 = 64.0;
/// The most of a shelf row its facts take, as the web's `max-w-1/4`.
pub const SHELF_FACTS_SHARE: f32 = 0.25;
pub const SHELF_MIN_H: f32 = 64.0;

/// The leading cells of a board row: the tag `w-5`, its lock box `size-5`, the lead of a row under
/// a repo `pl-[86px]`.
pub const TAG_CELL_W: f32 = 20.0;
/// `size-4.5`: the box of a pull request glyph.
pub const PR_GLYPH: f32 = 18.0;

/// The elbow that ties a stacked branch to its parent: `h-4.5`, `w-2` in a plan row and `w-1.5`
/// in a panel row, `-top-1`, `-left-1`, `right-0.5`.
pub const ELBOW_H: f32 = 18.0;
pub const ELBOW_W: f32 = 8.0;
pub const ELBOW_PANEL_W: f32 = 6.0;
pub const ELBOW_OUT: f32 = 4.0;
pub const ELBOW_INSET: f32 = 2.0;
pub const ELBOW_LINE: f32 = 2.0;

/// A picker popover's margin to the window and its surface padding.
pub const POPOVER_EDGE: f32 = 8.0;
pub const POPOVER_PAD: f32 = 12.0;

/// The padding and gap of a popover surface: the web's `p-2.5 gap-2.5`.
pub const SURFACE_PAD: f32 = 10.0;

/// The Add popover: `w-120`.
pub const ADD_POPOVER_W: f32 = 480.0;

/// The line box the web's module start puts its 24 px icon in.
pub const START_MEDIA_H: f32 = 28.5;

/// The stripes of a day off: one pixel in six.
pub const HATCH_LINE: f32 = 1.0;
pub const HATCH_GAP: f32 = 5.0;
pub const LEAD_INDENT: f32 = 86.0;

/// The column of a card's head: `w-6`.
pub const CARD_GRIP_W: f32 = 24.0;

/// The inset of a history dot: `mx-[5.5px]`.
pub const HISTORY_DOT_X: f32 = 5.5;
/// How much of the text colour a day's rule takes over the border: today's, then any other day
/// (the ADE tones `--color-today` and `--color-day-bar`).
pub const TODAY_RULE_SHARE: f32 = 0.35;
pub const DAY_RULE_SHARE: f32 = 0.18;
/// The border's opacity on the rule of a day inside a week.
pub const MIDWEEK_RULE_ALPHA: f32 = 0.5;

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
/// A task pane narrower than this draws its header actions as icons.
pub const TASK_HEADER_COMPACT_W: f32 = 760.0;
/// A sessions pane narrower than this shortens its tabs and menu trigger.
pub const SESSION_BAR_COMPACT_W: f32 = 480.0;
/// The side width from which the estimate words its span beside the units.
pub const TASK_SPANS_MIN_SIDE_W: f32 = 360.0;
/// The part of a task pane its header's status chips may take.
pub const TASK_STATUS_SHARE: f32 = 0.4;
/// What the page keeps and the side takes of the window while neither was dragged.
pub const TASK_LIST_ROOM: f32 = 800.0;
pub const TASK_SIDE_ROOM: f32 = 880.0;
/// The task details beside the sessions: default width and drag range.
pub const TASK_SIDE_W: f32 = 320.0;
pub const TASK_SIDE_MIN_W: f32 = 300.0;
pub const TASK_SIDE_MAX_W: f32 = 480.0;

/// A jump to today: the room left below, the slack at the top and the room opened above.
pub const JUMP_BELOW: f32 = 30.0;
pub const JUMP_AT_TOP: f32 = 2.0;
pub const JUMP_OPENED: f32 = 60.0;

/// Where a card head's menu opens from its right edge.
pub const CARD_MENU_X: f32 = 48.0;

/// The sessions menu: `w-120`, and the filter over `max-h-120` of rows.
pub const SESSIONS_MENU_W: f32 = 340.0;
pub const SESSIONS_MENU_MAX_H: f32 = 516.0;

/// The line of a wrapping title or help text, as a share of its font size.
pub(crate) const SNUG_LINE: f32 = 1.375;

/// Side padding of a card drawn as a field or a choice.
pub const CARD_PAD_X: f32 = 10.0;
/// The narrowest a column of the variables matrix keeps, and the width under which it shows one
/// column at a time.
pub const MATRIX_COLUMN_MIN: f32 = 176.0;
pub const MATRIX_ONE_COLUMN_W: f32 = 760.0;
/// The editor of one message of a gRPC response.
pub const GRPC_DETAIL_H: f32 = 200.0;
/// The request pane over a response: its first height and the range a drag keeps.
pub const REQUEST_PANE_H: f32 = 260.0;
pub const REQUEST_PANE_RANGE: (f32, f32) = (120.0, 800.0);
/// `min-h-9`: a row of the variables popover.
pub const VARIABLE_ROW_MIN_H: f32 = 36.0;

/// Fixed columns of the operations table, and the narrowest its command column gets.
pub const OPS_TIME_W: f32 = 84.0;
pub const OPS_SOURCE_W: f32 = 170.0;
pub const OPS_SUBJECT_W: f32 = 150.0;
pub const OPS_KIND_W: f32 = 110.0;
pub const OPS_COMMAND_MIN_W: f32 = 240.0;
/// The result table of an approval: one character and the padding its first width allows, the
/// range of that width, how far a drag widens a column or heightens a row, and a key's step.
pub const RESULT_ADVANCE: f32 = 7.5;
pub const RESULT_PAD: f32 = 20.0;
pub const RESULT_COLUMN_W: (f32, f32) = (64.0, 360.0);
pub const RESULT_COLUMN_DRAGGED_W: f32 = 1200.0;
pub const RESULT_ROW_MAX_H: f32 = 480.0;
pub const RESULT_KEY_STEP: f32 = 16.0;
/// The advance of one monospaced character at an approval panel's text size.
pub const MONO_ADVANCE: f32 = 8.4;
/// Row heights of the compact and comfortable densities.
pub const DENSITY_ROW_H: (f32, f32) = (22.0, 28.0);
/// The range a drag keeps the prompt list in.
pub const PROMPT_NAV_RANGE: (f32, f32) = (180.0, 480.0);
/// The border of a hue chip against its fill, and the fill behind a saved variable's name.
pub const CHIP_EDGE_ALPHA: f32 = 0.5;
pub const KEPT_ALPHA: f32 = 0.2;

/// The engine mark beside an import row: `size-[15px]`.
pub const ENGINE_ROW_ICON: f32 = 15.0;
/// The engine mark in a connection's tree row.
pub const ENGINE_TREE_ICON: f32 = 13.0;
/// The pasted-text box: `min-h-16`.
pub const PASTE_BOX_H: f32 = 64.0;

/// A one-pixel rule.
pub const HAIRLINE: f32 = 1.0;
/// The rule between two groups of chips on one line.
pub const CHIP_RULE_H: f32 = 10.0;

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
/// `leading-relaxed`: a multi-line field that suggests.
pub const RELAXED_LINE: f32 = 1.625;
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
/// The least height of a config file's YAML editor: the web's `min-h-40`.
pub const CONFIG_YAML_H: f32 = 160.0;

/// The height of that editor over `text`: the web's host grows with the file it opens on, a
/// 18 px line each inside 18 px of padding and border.
#[must_use]
pub fn config_yaml_height(text: &str) -> f32 {
    (text.lines().count() as f32 * 18.0 + 18.0).max(CONFIG_YAML_H)
}
/// Also `h-80`, the editor of a prompt.
pub const LIST_MAX_H: f32 = 320.0;
/// `h-64`: the schema of a prompt.
pub const SCHEMA_H: f32 = 256.0;
/// `w-10`: the row number column of a list of rows.
pub const NUMBER_GUTTER_W: f32 = 40.0;
/// `w-55`: the timestamp field of the cell editor.
pub const TIMESTAMP_FIELD_W: f32 = 220.0;
/// `h-55`: a document's text where it does not parse, and its editor.
pub const DOCUMENT_BODY_H: f32 = 220.0;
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
/// The cell boxes of a stream or key-value row, their rule included.
pub const LIST_CELL_H: f32 = 19.0;
/// A cell of small text: the row number and a message body.
pub const LIST_CELL_SM_H: f32 = 17.5;
/// The grid: a header's sort arrow, a changed row's edge bar and a cell's line.
pub const SORT_ARROW: f32 = 7.0;
pub const CHANGED_BAR_W: f32 = 2.0;
pub const GRID_LINE: f32 = 1.32;
/// The room a diff keeps beside its hover card, its `+`/`-` column and the inset of a fold row.
pub const DIFF_CARD_ROOM: f32 = 216.0;
pub const DIFF_SIGN_W: f32 = 10.0;
/// One lane of the diff's change ruler, Monaco's.
pub const DIFF_RULER_LANE_W: f32 = 15.0;
/// Monaco's completion menu: its width, and the rows it shows before it scrolls.
pub const SUGGEST_W: f32 = 430.0;
pub const SUGGEST_ROWS: usize = 12;
/// Monaco's suggest row: the editor font size times its line height.
pub const SUGGEST_ROW_H: f32 = 18.0;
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

/// Operations screens: `h-32`, `min-h-48`, `max-h-1/2`.
pub const SCRIPT_EDITOR_H: f32 = 128.0;
/// The box an agent-facing description is typed in.
pub const DESCRIPTION_AREA_H: f32 = 96.0;
pub const LOG_MIN_H: f32 = 192.0;
pub const RUNS_MAX_SHARE: f32 = 0.5;
/// What a script row adds to a two-line row, and to hold its third line (`h-4`).
pub const SCRIPT_ROW_EXTRA: f32 = 14.5;
pub const SCRIPT_ROW_LINE: f32 = 16.0;
/// `max-w-224`: the repository configuration form.
pub const FORM_MAX_W: f32 = 896.0;
/// Docker: `max-w-120` titles, `max-w-105` notes.
pub const TITLE_MAX_W: f32 = 480.0;
pub const NOTE_MAX_W: f32 = 420.0;
/// The loading bars of a container detail: `w-1/3`, `w-2/3`, `h-4`.
pub const SKELETON_TITLE_W: f32 = 220.0;
pub const SKELETON_TITLE_H: f32 = lengths::H_MD;
pub const SKELETON_LINE_W: f32 = 420.0;
pub const SKELETON_LINE_H: f32 = 16.0;
/// `h-1` usage bar, `h-1.5` status bar, `h-8` and `h-24` sparklines.
pub const USAGE_BAR_H: f32 = 4.0;
pub const SHARE_BAR_H: f32 = 6.0;
pub const SPARK_H: f32 = 32.0;
pub const SPARK_TALL_H: f32 = 96.0;
/// The least width of a column of the overview cards and of the container detail.
pub const SECTION_MIN_W: f32 = 220.0;
/// Half of the web overview's two column breakpoint of 768 px, less the gap.
pub const DETAIL_COLUMN_MIN: f32 = 378.0;
/// `w-65`: the name and image column of the container table.
pub const CONTAINER_NAME_W: f32 = 260.0;
/// The `fr` tracks of the container table's name, image and ports columns.
pub const CONTAINER_SHARES: [f32; 3] = [1.2, 1.4, 0.8];
pub const CONTAINER_ROW_H: f32 = 30.0;
/// One nesting step: a compose group's rows, a task panel's branch rows.
pub const GROUP_INDENT: f32 = 14.0;
/// One level of stacked branches in the task panel: an elbow and no more.
pub const BRANCH_INDENT: f32 = 12.0;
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

/// A list's indent in a drawn document, in text sizes, and a quote's bar.
pub const PROSE_INDENT_EMS: f32 = 1.5;
pub const PROSE_QUOTE_BAR_W: f32 = 2.0;
/// The most a tab chip takes, and its glyph's side.
pub const CHIP_MAX_W: f32 = 208.0;
pub const TAB_GLYPH: f32 = 13.0;
/// The read-only editor's gutter, in digits of the code face.
pub const GUTTER_DIGITS: f32 = 5.0;

/// A host badge stops here and its name truncates.
pub const HOST_BADGE_MAX_W: f32 = 96.0;

/// Where a restore row's label starts: the checkbox and its gap.
pub const RESTORE_UNDER_LABEL: f32 = 22.0;

/// The web's `leading-normal`.
pub const LEADING_NORMAL: f32 = 1.5;

/// The blame line of the status bar truncates here.
pub const BLAME_STATUS_MAX_W: f32 = 240.0;

/// The line of a run's state label.
pub const RUN_STATE_LINE_H: f32 = 16.5;

/// A spinner beside small text.
pub const SPINNER_SM: f32 = 12.0;

/// A spinner that stands for a row or a panel being read.
pub const SPINNER: f32 = 13.0;

/// How far a picked swatch's ring sits outside it.
pub const SWATCH_RING_INSET: f32 = -4.0;

/// A colour swatch of a picker.
pub const SWATCH: f32 = 16.0;

/// The box of a button inside a tab or a line of text.
pub const DENSE_BOX: f32 = 16.0;

/// The placeholder of a window title still loading.
pub const TITLE_SKELETON_W: f32 = 160.0;
pub const TITLE_SKELETON_H: f32 = 14.0;

/// The most of a window bar its title takes while metadata shares it.
pub const TITLE_SHARE: f32 = 0.5;

/// A ref badge's text truncates here; the full name is its tooltip.
pub const REF_BADGE_MAX_W: f32 = 190.0;

/// The most of the commit detail its message takes, opened.
pub const MESSAGE_SHARE_OPEN: f32 = 0.7;
pub const MESSAGE_SHARE: f32 = 0.2;

/// A list of paths in a dialog scrolls past this.
pub const PATHS_MAX_H: f32 = 160.0;

/// The share of a split cell editor the encoded value takes over its decoded one.
pub const CELL_ENCODED_SHARE: f32 = 7.0 / 12.0;

/// The line a column resize handle draws while hovered or dragged.
pub const RESIZE_LINE: f32 = 2.0;

/// A switch's outer focus ring past its track: 2px of gap and the 1px line.
pub const SWITCH_RING: f32 = 3.0;

/// What an arrow key moves a focused column grip by, the web's `RESIZE_KEY_STEP`.
pub const COLUMN_KEY_STEP: f32 = 10.0;

/// The column of the current-branch dot.
pub const REF_DOT_COLUMN_W: f32 = 10.0;

/// The most of a repository row its hint takes.
pub const REPO_HINT_SHARE: f32 = 5.0 / 12.0;

/// The commit graph's columns: the least of one, the least the message keeps, the most a drag
/// gives one, and one arrow press of its handle.
pub const GRAPH_MIN_COLUMN: f32 = 40.0;
pub const GRAPH_MIN_MESSAGE: f32 = 120.0;
pub const GRAPH_MAX_COLUMN: f32 = 600.0;
pub const GRAPH_KEY_STEP: f32 = 10.0;

/// The commit detail pane beside the graph, at its least and most.
pub const GRAPH_DETAIL_MIN_W: f32 = 240.0;
pub const GRAPH_DETAIL_MAX_W: f32 = 640.0;

/// Below this width the commit detail pane does not stay open with nothing to show.
pub const GRAPH_WIDE_W: f32 = 900.0;

/// Below this width the pane lies over the graph, this wide at most.
pub const GRAPH_OVERLAY_W: f32 = 600.0;
pub const GRAPH_OVERLAY_DETAIL_W: f32 = 320.0;

/// The most of its box a side sheet covers.
pub const SHEET_SHARE: f32 = 0.9;

/// The line of a fetch or push under way truncates here.
pub const REMOTE_LINE_MAX_W: f32 = 260.0;

/// A proof step's query box: its most, and one line of it.
pub const PROOF_QUERY_MAX_H: f32 = 240.0;
pub const PROOF_QUERY_LINE: f32 = 18.0;

/// A number field of the repository settings.
pub const SETTING_FIELD_W: f32 = 96.0;

/// The most of the review pane a list takes while another shares it.
pub const FILES_SHARE: f32 = 0.4;

/// A review commit's header.
pub const REVIEW_HEAD_H: f32 = 44.0;

/// The note under a review commit.
pub const REVIEW_NOTE_H: f32 = 28.0;

/// The object browser's list, until it is dragged.
pub const BROWSE_LIST_W: f64 = 320.0;
pub const BROWSE_LIST_MIN_W: f32 = 220.0;
pub const BROWSE_LIST_MAX_W: f32 = 900.0;

/// The cell editor's dock, at its least and most.
pub const DOCK_MIN_H: f32 = 120.0;
pub const DOCK_MAX_H: f32 = 480.0;

/// `w-52`: a find bar's query field.
pub const FIND_FIELD_W: f32 = 208.0;

/// The field column of a key's value in the console.
pub const CONSOLE_FIELD_W: f32 = 208.0;

/// The field column of a key's value.
pub const KEY_FIELD_W: f32 = 224.0;

/// The fixed columns of a stream's messages.
pub const STREAM_COLUMN_WIDTHS: [f32; 4] = [160.0, 160.0, 140.0, 140.0];

/// A dragged stream column stops here.
pub const STREAM_COLUMN_MIN_W: f32 = 40.0;

/// The fill under a usage line.
pub const SPARK_AREA_ALPHA: f32 = 0.15;

/// A control in the review window's header stops here.
pub const HEADER_PICKER_MAX_W: f32 = 256.0;

/// The review window's file tree, until dragged, and at its least.
pub const REVIEW_TREE_W: f32 = 220.0;
pub const REVIEW_TREE_MIN_W: f32 = 140.0;

/// The review panes, at their least and before a drag.
pub const REVIEW_LEFT_MIN_W: f32 = 180.0;
pub const REVIEW_RIGHT_MIN_W: f32 = 280.0;
pub const REVIEW_LEFT_W: f32 = 260.0;
pub const REVIEW_RIGHT_W: f32 = 380.0;

/// The chrome beside and between the review panes: two gaps and the window's sides.
pub const REVIEW_PANE_CHROME: f32 = 24.0;

/// A removed comment's old lines scroll past this.
pub const REMOVED_MAX_H: f32 = 160.0;
pub const REMOVED_GUTTER_W: f32 = 32.0;

/// The review's summary box.
pub const SUBMIT_BODY_MIN_H: f32 = 96.0;

/// A window's side panels before the person sizes them.
pub const PROJECT_PANEL_W: f32 = 260.0;
pub const OPERATIONS_PANEL_H: f32 = 200.0;
pub const CELL_EDITOR_PANEL_H: f32 = 180.0;
/// The most of its window one file of a multi-file diff takes.
pub const DIFF_EDITOR_SHARE: f32 = 0.6;

/// Status slash.
pub const STATUS_SLASH: f32 = 1.5;

/// The web's `w-105`.
pub const START_W: f32 = 420.0;

/// Radio size.
pub const RADIO_SIZE: f32 = 14.0;

/// Radio dot.
pub const RADIO_DOT: f32 = 6.0;

/// The web switch: `h-3.5 w-6.5`, a `size-2.5` knob moved by `translate-x` inside its edge.
pub const SWITCH_W: f32 = 26.0;

/// Switch h.
pub const SWITCH_H: f32 = 14.0;

/// Switch knob.
pub const SWITCH_KNOB: f32 = 10.0;

/// Width of the label column of a responsive field (`7.5rem` at the default size).
pub const LABEL_COLUMN: f32 = 120.0;

/// The side inset `Textarea` keeps inside its box at `Size::XSmall`, its smallest.
pub const TEXTAREA_INSET: f32 = 4.0;

/// The command palette's box and its glyph.
pub const SEARCH_H: f32 = 32.0;

/// Search glyph.
pub const SEARCH_GLYPH: f32 = 16.0;

/// The web's step button column: as wide as its glyph.
pub const STEPPER_BUTTON_W: f32 = 12.0;

/// How near an edge a drag scrolls, and by how much a frame.
pub const DRAG_EDGE: f32 = 56.;

/// Drag edge step.
pub const DRAG_EDGE_STEP: f32 = 14.;

/// Autocomplete w.
pub const AUTOCOMPLETE_W: f32 = 288.0;

/// Autocomplete max h.
pub const AUTOCOMPLETE_MAX_H: f32 = 224.0;

/// Submenu offset.
pub const SUBMENU_OFFSET: f32 = 2.0;

/// Menu min w.
pub const MENU_MIN_W: f32 = 192.0;

/// The share of the window a dialog may take, as its `max_w` and `max_h`.
pub const MODE_MAX_W_RATIO: f32 = 0.9;

/// Mode max h ratio.
pub const MODE_MAX_H_RATIO: f32 = 0.8;

/// Mode handle.
pub const MODE_HANDLE: f32 = 6.0;

/// Palette w.
pub const PALETTE_W: f32 = 420.0;

/// Palette max h.
pub const PALETTE_MAX_H: f32 = 288.0;

/// Popover w.
pub const POPOVER_W: f32 = 288.0;

/// Popover gap.
pub const POPOVER_GAP: f32 = 4.0;

/// The width the hint of a detailed card wraps at.
pub const HINT_MAX_W: f32 = 280.0;

/// Settings nav w.
pub const SETTINGS_NAV_W: f32 = 176.0;

/// Centre min.
pub const CENTRE_MIN: f32 = 200.0;

/// Main min.
pub const MAIN_MIN: f32 = 80.0;

/// The chrome showing between the panes of a window.
pub const PANE_GAP: f32 = 6.0;

/// The widest a tab grows before its title truncates, as the web's chip.
pub const TAB_MAX_W: f32 = 208.0;

/// Glyph sizes of a chip: its own icon, a file's, and the close button's box.
pub const STRIP_GLYPH: f32 = 13.0;

/// Strip file glyph.
pub const STRIP_FILE_GLYPH: f32 = 14.0;

/// The room the web's scrollbar takes from a scroller that overflows.
pub const SCROLL_GUTTER: f32 = 12.0;

/// Double extra.
pub const DOUBLE_EXTRA: f32 = 16.0;

/// The line of a single-line editor and of a text area, at the default font size.
pub const EDITOR_LINE: f32 = 16.0;

/// One depth of indent; depth 0 lines up with the panel header.
pub const TREE_INDENT: f32 = 14.0;

/// Tree indent base.
pub const TREE_INDENT_BASE: f32 = 6.0;

/// Tree twisty.
pub const TREE_TWISTY: f32 = 14.0;

/// Tree chevron.
pub const TREE_CHEVRON: f32 = 13.0;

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
            (Width::W32, 32.),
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
