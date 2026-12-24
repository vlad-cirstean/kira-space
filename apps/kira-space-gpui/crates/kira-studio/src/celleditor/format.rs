use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, studio};

use crate::beautify::{self, Mode};
use crate::sql::Reason;

/// The closed vocabulary, in the picker's three groups.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CellFormat {
    Text,
    Json,
    Xml,
    Csv,
    Sql,
    Iso8601,
    EpochSeconds,
    EpochMillis,
    Base64,
    Hex,
}

/// Where one group ends and the next begins in the picker.
pub const FORMAT_GROUPS: [&[CellFormat]; 3] = [
    &[
        CellFormat::Text,
        CellFormat::Json,
        CellFormat::Xml,
        CellFormat::Csv,
        CellFormat::Sql,
    ],
    &[
        CellFormat::Iso8601,
        CellFormat::EpochSeconds,
        CellFormat::EpochMillis,
    ],
    &[CellFormat::Base64, CellFormat::Hex],
];

impl CellFormat {
    /// The stored spelling and the `data-format` value.
    pub fn id(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Json => "json",
            Self::Xml => "xml",
            Self::Csv => "csv",
            Self::Sql => "sql",
            Self::Iso8601 => "iso8601",
            Self::EpochSeconds => "epochSeconds",
            Self::EpochMillis => "epochMillis",
            Self::Base64 => "base64",
            Self::Hex => "hex",
        }
    }

    pub fn label(self) -> Message {
        match self {
            Self::Text => common::PLAIN_TEXT_LABEL,
            Self::Json => common::COPY_FORMAT_JSON_LABEL,
            Self::Xml => studio::CELL_EDITOR_FORMAT_XML_LABEL,
            Self::Csv => studio::COPY_FORMAT_CSV_LABEL,
            Self::Sql => studio::CELL_EDITOR_FORMAT_SQL_LABEL,
            Self::Iso8601 => studio::CELL_EDITOR_FORMAT_ISO8601_LABEL,
            Self::EpochSeconds => studio::CELL_EDITOR_FORMAT_EPOCH_SECONDS_LABEL,
            Self::EpochMillis => studio::CELL_EDITOR_FORMAT_EPOCH_MILLIS_LABEL,
            Self::Base64 => studio::CELL_EDITOR_FORMAT_BASE64_LABEL,
            Self::Hex => studio::CELL_EDITOR_FORMAT_HEX_LABEL,
        }
    }

    /// The picker row's and trigger's tooltip.
    pub fn help(self) -> Message {
        match self {
            Self::Text => studio::CELL_EDITOR_FORMAT_TEXT_DESCRIPTION,
            Self::Json => studio::CELL_EDITOR_FORMAT_JSON_DESCRIPTION,
            Self::Xml => studio::CELL_EDITOR_FORMAT_XML_DESCRIPTION,
            Self::Csv => studio::CELL_EDITOR_FORMAT_CSV_DESCRIPTION,
            Self::Sql => studio::CELL_EDITOR_FORMAT_SQL_DESCRIPTION,
            Self::Iso8601 => studio::CELL_EDITOR_FORMAT_ISO8601_DESCRIPTION,
            Self::EpochSeconds => studio::CELL_EDITOR_FORMAT_EPOCH_SECONDS_DESCRIPTION,
            Self::EpochMillis => studio::CELL_EDITOR_FORMAT_EPOCH_MILLIS_DESCRIPTION,
            Self::Base64 => studio::CELL_EDITOR_FORMAT_BASE64_DESCRIPTION,
            Self::Hex => studio::CELL_EDITOR_FORMAT_HEX_DESCRIPTION,
        }
    }

    /// True only where a lossless reformatter exists.
    pub fn can_beautify(self) -> bool {
        matches!(self, Self::Json | Self::Xml)
    }

    pub fn is_timestamp(self) -> bool {
        matches!(self, Self::Iso8601 | Self::EpochSeconds | Self::EpochMillis)
    }

    /// Formats whose pinned detection does not follow the typed text.
    pub fn is_encoded(self) -> bool {
        matches!(self, Self::Hex | Self::Base64) || self.is_timestamp()
    }
}

/// Reformats json and xml; `None` for every other format, which the view never offers.
pub fn beautify_for(format: CellFormat, text: &str, mode: Mode) -> Option<Result<String, Reason>> {
    match format {
        CellFormat::Json => Some(beautify::json(text, mode)),
        CellFormat::Xml => Some(beautify::xml(text, mode)),
        _ => None,
    }
}
