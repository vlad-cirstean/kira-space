//! The check of one file's text against what its readers expect.

use crate::Problem;

/// Parses and validates one file.
pub trait Decode<T>: Send + Sync {
    fn decode(&self, file: &str, text: &[u8]) -> Result<T, Problem>;
}

impl<T, F> Decode<T> for F
where
    F: Fn(&str, &[u8]) -> Result<T, Problem> + Send + Sync,
{
    fn decode(&self, file: &str, text: &[u8]) -> Result<T, Problem> {
        self(file, text)
    }
}
