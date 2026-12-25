//! Grid geometry. A vertical position is a whole row plus a remainder, so a million rows lose no
//! precision; all lengths are pixels in `f64`.

use std::ops::Range;

/// The narrowest a drag makes a column.
pub const MIN_WIDTH: f64 = 64.0;
/// The narrowest a measured column starts: short values would leave no room for the header.
pub const MIN_INITIAL_WIDTH: f64 = 96.0;
pub const MAX_WIDTH: f64 = 480.0;
/// Past this a long header ellipsizes: a column must stay draggable.
const HEADER_FLOOR_CAP: f64 = 200.0;
/// Both sides of a header cell's padding.
const HEADER_PADDING: f64 = 16.0;
const HEADER_SORT: f64 = 16.0;
const HEADER_KEY: f64 = 20.0;
/// Rows a column's first width is measured from.
pub const SAMPLE_ROWS: u64 = 50;
const CELL_PADDING: f64 = 20.0;

/// The first width of a column: the wider of its header and its sampled cells.
pub fn initial_width(header: f64, cells: impl IntoIterator<Item = f64>) -> f64 {
    let widest = cells.into_iter().fold(header, f64::max);
    (widest + CELL_PADDING)
        .round()
        .clamp(MIN_INITIAL_WIDTH, MAX_WIDTH)
}

/// The narrowest a column is without cropping its header: the name, the sort control and the badge.
pub fn header_floor(name: f64, sortable: bool, key: bool) -> f64 {
    let sort = if sortable { HEADER_SORT } else { 0.0 };
    let badge = if key { HEADER_KEY } else { 0.0 };
    (name + HEADER_PADDING + sort + badge)
        .ceil()
        .clamp(MIN_WIDTH, HEADER_FLOOR_CAP)
}

/// The vertical scroll position.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScrollTop {
    pub row: u64,
    /// How far the first row is scrolled out, below one row height.
    pub offset: f64,
}

impl ScrollTop {
    /// Scrolls by `delta` pixels within `rows` rows in a viewport of `height`.
    #[must_use]
    pub fn scrolled(self, delta: f64, rows: u64, row_height: f64, height: f64) -> Self {
        let offset = self.offset + delta;
        let step = (offset / row_height).floor();
        let row = if step < 0.0 {
            self.row.checked_sub((-step) as u64)
        } else {
            Some(self.row.saturating_add(step as u64))
        };
        match row {
            Some(row) => Self {
                row,
                offset: offset - step * row_height,
            }
            .clamped(rows, row_height, height),
            None => Self::default(),
        }
    }

    /// No further than the position that shows the last row at the bottom edge.
    #[must_use]
    pub fn clamped(self, rows: u64, row_height: f64, height: f64) -> Self {
        let shown = height / row_height;
        let whole = shown.floor();
        let end = if (rows as f64) <= shown {
            Self::default()
        } else {
            let part = height - whole * row_height;
            let row = rows - whole as u64;
            if part > 0.0 {
                Self {
                    row: row - 1,
                    offset: row_height - part,
                }
            } else {
                Self { row, offset: 0.0 }
            }
        };
        if (self.row, self.offset) > (end.row, end.offset) {
            end
        } else {
            self
        }
    }

    /// The smallest scroll that shows `row` whole.
    #[must_use]
    pub fn revealing(self, row: u64, rows: u64, row_height: f64, height: f64) -> Self {
        if row < self.row || (row == self.row && self.offset > 0.0) {
            return Self { row, offset: 0.0 };
        }
        let bottom = (row - self.row + 1) as f64 * row_height - self.offset;
        if bottom <= height {
            self
        } else {
            self.scrolled(bottom - height, rows, row_height, height)
        }
    }

    /// The rows to draw, partly visible ones included.
    pub fn visible(self, rows: u64, row_height: f64, height: f64) -> Range<u64> {
        let shown = ((height + self.offset) / row_height).ceil().max(0.0) as u64;
        self.row.min(rows)..self.row.saturating_add(shown).min(rows)
    }
}

/// The columns that cross `left..left + width`, and where the first one starts.
pub fn visible_columns(widths: &[f64], left: f64, width: f64) -> (Range<usize>, f64) {
    let mut x = 0.0;
    let mut first = 0;
    while first < widths.len() && x + widths[first] <= left {
        x += widths[first];
        first += 1;
    }
    let (mut end, mut right) = (first, x);
    while end < widths.len() && right < left + width {
        right += widths[end];
        end += 1;
    }
    (first..end, x)
}

/// The smallest horizontal scroll that shows `column`; its left edge wins when it is too wide.
pub fn reveal_column(widths: &[f64], column: usize, left: f64, width: f64) -> f64 {
    let start: f64 = widths.iter().take(column).sum();
    let end = start + widths.get(column).copied().unwrap_or_default();
    left.max(end - width).min(start)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_far_row_keeps_its_precision() {
        let top = ScrollTop {
            row: 4_000_000_000,
            offset: 0.0,
        };
        let moved = top.scrolled(0.5, 5_000_000_000, 28.0, 280.0);
        assert_eq!((moved.row, moved.offset), (4_000_000_000, 0.5));
        assert_eq!(
            moved.scrolled(-1.0, 5_000_000_000, 28.0, 280.0).row,
            3_999_999_999
        );
    }

    #[test]
    fn the_end_shows_the_last_row_at_the_bottom() {
        let end = ScrollTop::default().scrolled(1e9, 10, 28.0, 100.0);
        assert_eq!((end.row, end.offset), (6, 12.0));
        assert_eq!(end.visible(10, 28.0, 100.0), 6..10);
        assert_eq!(end.scrolled(-1e9, 10, 28.0, 100.0), ScrollTop::default());
        assert_eq!(end.scrolled(5.0, 3, 28.0, 100.0), ScrollTop::default());
    }

    #[test]
    fn revealing_scrolls_only_as_far_as_needed() {
        let top = ScrollTop::default();
        assert_eq!(top.revealing(2, 100, 28.0, 100.0), top);
        let below = top.revealing(3, 100, 28.0, 100.0);
        assert_eq!((below.row, below.offset), (0, 12.0));
        assert_eq!(below.revealing(0, 100, 28.0, 100.0), top);
        assert_eq!(reveal_column(&[100.0, 100.0, 100.0], 2, 0.0, 150.0), 150.0);
        assert_eq!(
            visible_columns(&[100.0, 100.0, 100.0], 150.0, 100.0),
            (1..3, 100.0)
        );
    }
}
