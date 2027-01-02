//! What the committed and the working file tables share.

use kira_wire::gitreview::LineRange;
use rusqlite::Row;

use crate::records::ContentKind;

pub(crate) trait Kept: Sized + Send + 'static {
    const FILES: &'static str;
    const FILE: &'static str;
    const RANGES: &'static str;
    const FILE_RANGES: &'static str;
    const DELETE: &'static str;

    /// A row of [`Kept::FILES`] or [`Kept::FILE`], without its ranges.
    fn read(row: &Row<'_>) -> rusqlite::Result<Self>;
    fn path(&self) -> &str;
    /// What the content is and its uncompressed length.
    fn stored(&self) -> (ContentKind, i64);
    fn set_ranges(&mut self, ranges: Vec<LineRange>);
}

/// [`Kept`] of a record whose fields are named as its columns.
macro_rules! kept {
    (
        $record:ident,
        [$files:ident, $file:ident, $ranges:ident, $file_ranges:ident, $delete:ident],
        [$($column:ident),+ $(,)?]
    ) => {
        impl $crate::store::kept::Kept for $record {
            const FILES: &'static str = $crate::sql::$files;
            const FILE: &'static str = $crate::sql::$file;
            const RANGES: &'static str = $crate::sql::$ranges;
            const FILE_RANGES: &'static str = $crate::sql::$file_ranges;
            const DELETE: &'static str = $crate::sql::$delete;

            fn read(row: &rusqlite::Row<'_>) -> rusqlite::Result<Self> {
                Ok(Self {
                    $($column: row.get(stringify!($column))?,)+
                    ranges: Vec::new(),
                })
            }

            fn path(&self) -> &str {
                &self.path
            }

            fn stored(&self) -> ($crate::records::ContentKind, i64) {
                (self.content_kind, self.content_bytes)
            }

            fn set_ranges(&mut self, ranges: Vec<kira_wire::gitreview::LineRange>) {
                self.ranges = ranges;
            }
        }
    };
}

pub(super) use kept;
