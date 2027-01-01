//! A draft edited field by field, checked the way its file is.

use kira_wire::configfs::{Edit, FormResult};
use serde::Serialize;

use crate::Problem;
use crate::problem::Message;
use crate::schema::Decode;
use crate::yaml::{EditError, edit_yaml};

/// `text` after `edits` with its decoded value. With no edits the text is unchanged. References
/// stay as written: nothing here resolves them.
pub fn form<T: Serialize>(
    decode: &dyn Decode<T>,
    name: &str,
    text: &str,
    edits: &[Edit],
) -> FormResult {
    let failed = |text: String, problem: Problem| FormResult {
        text,
        problem: Some(problem),
        ..FormResult::default()
    };
    let edited = if edits.is_empty() {
        text.to_owned()
    } else {
        match edit_yaml(text, edits) {
            Ok(edited) => edited,
            Err(error) => {
                let problem = match decode.decode(name, text.as_bytes()) {
                    Err(problem) => problem,
                    Ok(_) => edit_problem(&error, edits),
                };
                return failed(text.to_owned(), problem);
            }
        }
    };
    match decode.decode(name, edited.as_bytes()) {
        Err(problem) => failed(edited, problem),
        Ok(value) => match serde_json::to_value(&value) {
            Ok(value) => FormResult {
                text: edited,
                value,
                problem: None,
            },
            Err(error) => failed(
                edited,
                Message::Syntax {
                    detail: &error.to_string(),
                }
                .problem(),
            ),
        },
    }
}

fn edit_problem(error: &EditError, edits: &[Edit]) -> Problem {
    if matches!(error, EditError::NotMapping) {
        let field = edits.first().map_or_else(String::new, |e| e.path.join("."));
        return Message::Type {
            field: &field,
            want: "mapping",
        }
        .problem();
    }
    Message::Syntax {
        detail: &error.to_string(),
    }
    .problem()
}
