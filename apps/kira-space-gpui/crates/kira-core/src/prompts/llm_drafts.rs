//! Unsaved prompt edits and the hashes they started from. Settings keeps one Save, so edits wait
//! here until the footer Save sends them as one batch.

use std::collections::BTreeMap;

use kira_wire::llmprompts::{Change, Problem, PromptView};

struct Draft {
    text: String,
    /// Hash of the effective text the draft started from; the server refuses a stale one.
    base_hash: String,
}

#[derive(Default)]
pub struct LlmPromptDrafts {
    drafts: BTreeMap<String, Draft>,
    problems: BTreeMap<String, Vec<Problem>>,
}

impl LlmPromptDrafts {
    pub fn dirty(&self) -> bool {
        !self.drafts.is_empty()
    }

    pub fn valid(&self) -> bool {
        self.problems.values().all(Vec::is_empty)
    }

    pub fn draft_for(&self, id: &str) -> Option<&str> {
        self.drafts.get(id).map(|d| d.text.as_str())
    }

    /// The text the editor shows: the draft, else the saved text.
    pub fn text_of<'a>(&'a self, view: &'a PromptView) -> &'a str {
        self.draft_for(&view.id).unwrap_or(&view.text)
    }

    /// Text equal to the saved text drops the draft.
    pub fn set_text(&mut self, view: &PromptView, text: String) {
        if text == view.text {
            self.discard_one(&view.id);
            return;
        }
        let base_hash = self
            .drafts
            .get(&view.id)
            .map_or_else(|| view.hash.clone(), |d| d.base_hash.clone());
        self.drafts
            .insert(view.id.clone(), Draft { text, base_hash });
    }

    pub fn set_problems(&mut self, id: &str, list: Vec<Problem>) {
        if list.is_empty() && !self.problems.contains_key(id) {
            return;
        }
        self.problems.insert(id.to_owned(), list);
    }

    pub fn discard_one(&mut self, id: &str) {
        self.drafts.remove(id);
        self.problems.remove(id);
    }

    pub fn discard(&mut self) {
        self.drafts.clear();
        self.problems.clear();
    }

    /// Every draft as one batch. The drafts stay until [`LlmPromptDrafts::discard`] after the
    /// batch is saved.
    pub fn changes(&self) -> Vec<Change> {
        self.drafts
            .iter()
            .map(|(id, d)| Change {
                id: id.clone(),
                text: d.text.clone(),
                base_hash: d.base_hash.clone(),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(id: &str, text: &str, hash: &str) -> PromptView {
        PromptView {
            id: id.into(),
            text: text.into(),
            hash: hash.into(),
            ..PromptView::default()
        }
    }

    #[test]
    fn a_draft_keeps_its_first_hash_and_equal_text_drops_it() {
        let mut drafts = LlmPromptDrafts::default();
        let v = view("p", "saved", "h1");
        drafts.set_text(&v, "a".into());
        let newer = view("p", "saved", "h2");
        drafts.set_text(&newer, "b".into());
        assert_eq!(drafts.changes()[0].base_hash, "h1");
        assert_eq!(drafts.text_of(&newer), "b");
        drafts.set_text(&newer, "saved".into());
        assert!(!drafts.dirty());
    }
}
