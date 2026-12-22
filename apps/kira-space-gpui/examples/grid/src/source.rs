use gpui::SharedString;
use serde::Deserialize;

use crate::sidecar::SidecarSource;

/// One painted cell. `Loading` is a row whose page has not arrived.
#[derive(Clone, Debug, PartialEq)]
pub enum Cell {
    Loading,
    Null,
    Text(SharedString),
}

/// Wire `typeClass`: decides alignment and colour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TypeClass {
    Number,
    Boolean,
    Temporal,
    Text,
}

impl TypeClass {
    fn parse(wire: &str) -> Self {
        match wire {
            "number" => Self::Number,
            "boolean" => Self::Boolean,
            "temporal" => Self::Temporal,
            _ => Self::Text,
        }
    }
}

pub struct ColumnInfo {
    pub name: SharedString,
    pub class: TypeClass,
    pub nullable: bool,
    pub primary_key: bool,
}

/// Column as the app's bridge describes it.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ColumnMeta {
    name: String,
    type_class: String,
    nullable: bool,
    is_primary_key: bool,
}

impl From<&ColumnMeta> for ColumnInfo {
    fn from(c: &ColumnMeta) -> Self {
        Self {
            name: c.name.clone().into(),
            class: TypeClass::parse(&c.type_class),
            nullable: c.nullable,
            primary_key: c.is_primary_key,
        }
    }
}

pub enum Source {
    Synthetic(Synthetic),
    Sidecar(SidecarSource),
    Fixture(Fixture),
}

impl Source {
    pub fn row_count(&self) -> usize {
        match self {
            Self::Synthetic(s) => s.rows,
            Self::Sidecar(s) => s.row_count(),
            Self::Fixture(s) => s.rows.len(),
        }
    }

    pub fn columns(&self) -> &[ColumnInfo] {
        match self {
            Self::Synthetic(s) => &s.columns,
            Self::Sidecar(s) => s.columns(),
            Self::Fixture(s) => &s.columns,
        }
    }

    /// Why rows are missing, if the source failed.
    pub fn problem(&self) -> Option<&str> {
        match self {
            Self::Synthetic(_) | Self::Fixture(_) => None,
            Self::Sidecar(s) => s.problem(),
        }
    }

    pub fn cell(&self, row: usize, col: usize) -> Cell {
        match self {
            Self::Synthetic(s) => s.cell(row, col),
            Self::Sidecar(s) => s.cell(row, col),
            Self::Fixture(s) => s.cell(row, col),
        }
    }
}

/// Cells are computed from the row and column index, so memory shows the grid's own cost.
pub struct Synthetic {
    rows: usize,
    columns: Vec<ColumnInfo>,
}

const LONG_TEXT_COLUMN: usize = 5;
const MULTI_LINE_COLUMN: usize = 6;
const NULLABLE_COLUMN: usize = 7;
const WORDS: [&str; 8] = [
    "alpha", "bravo", "charlie", "delta", "echo", "foxtrot", "golf", "hotel",
];

impl Synthetic {
    pub fn new(rows: usize) -> Self {
        use TypeClass::{Boolean, Number, Temporal, Text};
        let col = |name: &str, class, nullable: bool, primary_key: bool| ColumnInfo {
            name: name.to_owned().into(),
            class,
            nullable,
            primary_key,
        };
        let mut columns = vec![
            col("id", Number, false, true),
            col("active", Boolean, false, false),
            col("created_at", Temporal, false, false),
            col("amount", Number, true, false),
            col("label", Text, false, false),
            col("long_text", Text, true, false),
            col("two_lines", Text, true, false),
            col("maybe_null", Text, true, false),
        ];
        for n in 1..=12 {
            let class = if n % 2 == 1 { Number } else { Text };
            columns.push(col(&format!("col{n}"), class, n % 5 == 0, false));
        }
        Self { rows, columns }
    }

    fn cell(&self, row: usize, col: usize) -> Cell {
        if row >= self.rows {
            return Cell::Null;
        }
        let id = row + 1;
        let text = match col {
            0 => id.to_string(),
            1 => (!id.is_multiple_of(3)).to_string(),
            2 => timestamp(id),
            3 => {
                if id.is_multiple_of(13) {
                    return Cell::Null;
                }
                format!("{}.{:02}", id * 7 % 100_000, id * 31 % 100)
            }
            4 => format!("{} {}", WORDS[id % WORDS.len()], id),
            LONG_TEXT_COLUMN => {
                let mut s = String::with_capacity(2_200);
                while s.len() < 2_100 {
                    s.push_str(WORDS[(id + s.len()) % WORDS.len()]);
                    s.push(' ');
                }
                s
            }
            MULTI_LINE_COLUMN => format!("first line {id}\nsecond line {}", id * 3),
            NULLABLE_COLUMN => {
                if id.is_multiple_of(7) {
                    return Cell::Null;
                }
                format!("value {id}")
            }
            n => {
                let k = n - 8 + 1;
                if k.is_multiple_of(5) && id.is_multiple_of(5) {
                    return Cell::Null;
                }
                if k % 2 == 1 {
                    (id * k * 17 % 1_000_000).to_string()
                } else {
                    format!("{}-{}", WORDS[(id + k) % WORDS.len()], id % 1000)
                }
            }
        };
        Cell::Text(text.into())
    }
}

/// One page of the app's own test data (`testdata/*.json`), as the bridge served it.
pub struct Fixture {
    columns: Vec<ColumnInfo>,
    rows: Vec<Vec<Option<SharedString>>>,
}

#[derive(Deserialize)]
struct FixtureFile {
    columns: Vec<ColumnMeta>,
    rows: Vec<Vec<Option<String>>>,
}

impl Fixture {
    pub fn load(path: &str) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
        let file: FixtureFile = serde_json::from_str(&text).map_err(|e| format!("{path}: {e}"))?;
        Ok(Self {
            columns: file.columns.iter().map(ColumnInfo::from).collect(),
            rows: file
                .rows
                .into_iter()
                .map(|row| row.into_iter().map(|v| v.map(Into::into)).collect())
                .collect(),
        })
    }

    fn cell(&self, row: usize, col: usize) -> Cell {
        match self.rows.get(row).and_then(|r| r.get(col)) {
            Some(Some(text)) => Cell::Text(text.clone()),
            _ => Cell::Null,
        }
    }
}

fn timestamp(id: usize) -> String {
    let day = id % 28 + 1;
    let month = id / 28 % 12 + 1;
    let year = 2000 + id / 336 % 30;
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}",
        id % 24,
        id * 7 % 60,
        id * 13 % 60
    )
}
