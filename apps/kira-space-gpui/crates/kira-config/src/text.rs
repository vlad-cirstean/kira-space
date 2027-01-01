//! A prose file (Markdown): UTF-8 text of at most `max` bytes, no further schema.

use crate::Problem;
use crate::problem::Message;
use crate::schema::Decode;

pub fn decode(max: usize) -> impl Decode<String> {
    move |_: &str, text: &[u8]| -> Result<String, Problem> {
        if text.len() > max {
            return Err(Message::TextTooLarge { limit: max }.problem());
        }
        match std::str::from_utf8(text) {
            Ok(text) => Ok(text.to_owned()),
            Err(error) => {
                let mut problem = Message::TextEncoding.problem();
                let breaks = text[..error.valid_up_to()]
                    .iter()
                    .filter(|&&b| b == b'\n')
                    .count();
                problem.line = i64::try_from(breaks + 1).unwrap_or(i64::MAX);
                Err(problem)
            }
        }
    }
}
