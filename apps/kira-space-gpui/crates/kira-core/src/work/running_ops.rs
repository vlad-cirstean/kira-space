//! One row of the status bar's running-ops widget. An app maps its op records onto it.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunningOpItem {
    pub id: String,
    pub label: String,
    pub detail: String,
    /// Epoch milliseconds.
    pub started_at: i64,
    pub can_stop: bool,
}
