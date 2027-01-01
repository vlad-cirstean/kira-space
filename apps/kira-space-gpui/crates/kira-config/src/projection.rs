//! Where the last good value of each file of one folder is kept.

use std::collections::HashMap;

pub type ProjectionError = Box<dyn std::error::Error + Send + Sync>;

pub trait Projection: Send + Sync {
    /// File name to last good JSON.
    fn snapshot(&self) -> Result<HashMap<String, String>, ProjectionError>;

    /// `now` is in milliseconds since the Unix epoch.
    fn record(&self, file: &str, value: &str, now: i64) -> Result<(), ProjectionError>;

    fn forget(&self, file: &str) -> Result<(), ProjectionError>;
}
