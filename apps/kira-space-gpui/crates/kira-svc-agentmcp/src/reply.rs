//! The reply shape of the state tool: a summary line, one item per change and what to do next.

use rmcp::model::{CallToolResult, ContentBlock};
use serde::Serialize;

/// How one change of a state call stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Done,
    /// The user must answer.
    Pending,
    /// Kira is on it.
    Waiting,
    Denied,
    Failed,
    Invalid,
}

impl Status {
    const ORDER: [Self; 6] = [
        Self::Done,
        Self::Pending,
        Self::Waiting,
        Self::Denied,
        Self::Failed,
        Self::Invalid,
    ];

    const fn word(self) -> &'static str {
        match self {
            Self::Done => "done",
            Self::Pending => "pending",
            Self::Waiting => "waiting",
            Self::Denied => "denied",
            Self::Failed => "failed",
            Self::Invalid => "invalid",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Item {
    pub id: String,
    pub status: Status,
    pub message: String,
    /// One example call, set on an invalid item.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub fix: String,
}

impl Item {
    pub fn new(id: impl Into<String>, status: Status, message: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            status,
            message: message.into(),
            fix: String::new(),
        }
    }
}

#[derive(Debug, Serialize)]
pub(crate) struct Reply {
    summary: String,
    items: Vec<Item>,
    next: String,
}

impl Reply {
    pub(crate) fn new(items: Vec<Item>, next: impl Into<String>) -> Self {
        let summary: Vec<String> = Status::ORDER
            .into_iter()
            .filter_map(|status| {
                let count = items.iter().filter(|item| item.status == status).count();
                (count > 0).then(|| format!("{count} {}", status.word()))
            })
            .collect();
        Self {
            summary: summary.join(", "),
            items,
            next: next.into(),
        }
    }

    fn text(&self) -> String {
        let mut out = self.summary.clone();
        for item in &self.items {
            let line = format!("\n{} {}: {}", item.id, item.status.word(), item.message);
            out.push_str(&line);
            if !item.fix.is_empty() {
                out.push_str(" Fix: ");
                out.push_str(&item.fix);
            }
        }
        if !self.next.is_empty() {
            out.push_str("\nnext: ");
            out.push_str(&self.next);
        }
        out
    }

    /// The reply as a tool result: text for the agent, the JSON as structured content.
    pub(crate) fn result(&self, extra: Vec<ContentBlock>) -> CallToolResult {
        let mut content = vec![ContentBlock::text(self.text())];
        content.extend(extra);
        let mut result = CallToolResult::success(content);
        result.structured_content = serde_json::to_value(self).ok();
        result
    }
}
