//! Per-tab worktree edit sessions. They exist only in edit mode and are never persisted, so a
//! restored window opens read only.

use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditConflict {
    Changed,
    Gone,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileEditSession {
    /// Hash of the on-disk bytes the buffer was last synced with.
    pub base_hash: String,
    /// Editor version id of the saved text; the buffer is clean when it matches.
    pub saved_version_id: u64,
    pub dirty: bool,
    pub conflict: Option<EditConflict>,
}

#[derive(Default)]
pub struct FileEdit {
    sessions: BTreeMap<String, FileEditSession>,
    /// Bumped by [`FileEdit::discard_drafts`]; each mounted editor whose draft is in `discarded`
    /// reads the disk text again when it changes.
    pub discard_gen: u64,
    /// The tabs the last [`FileEdit::discard_drafts`] ended.
    pub discarded: Vec<String>,
}

impl FileEdit {
    pub fn begin(&mut self, tab_id: &str, base_hash: String, version_id: u64) {
        self.sessions.insert(
            tab_id.to_owned(),
            FileEditSession {
                base_hash,
                saved_version_id: version_id,
                dirty: false,
                conflict: None,
            },
        );
    }

    /// A successful save, or a reload of the disk text into a clean buffer.
    pub fn mark_saved(&mut self, tab_id: &str, hash: String, version_id: u64) {
        if let Some(s) = self.sessions.get_mut(tab_id) {
            s.base_hash = hash;
            s.saved_version_id = version_id;
            s.dirty = false;
            s.conflict = None;
        }
    }

    pub fn set_dirty(&mut self, tab_id: &str, dirty: bool) {
        if let Some(s) = self.sessions.get_mut(tab_id) {
            s.dirty = dirty;
        }
    }

    pub fn set_conflict(&mut self, tab_id: &str, conflict: Option<EditConflict>) {
        if let Some(s) = self.sessions.get_mut(tab_id) {
            s.conflict = conflict;
        }
    }

    pub fn end(&mut self, tab_id: &str) {
        self.sessions.remove(tab_id);
    }

    pub fn session(&self, tab_id: &str) -> Option<&FileEditSession> {
        self.sessions.get(tab_id)
    }

    pub fn is_editing(&self, tab_id: &str) -> bool {
        self.sessions.contains_key(tab_id)
    }

    pub fn is_dirty(&self, tab_id: &str) -> bool {
        self.sessions.get(tab_id).is_some_and(|s| s.dirty)
    }

    /// Sessions with unsaved edits: what a window close or a quit would discard.
    pub fn dirty_count(&self) -> usize {
        self.sessions.values().filter(|s| s.dirty).count()
    }

    /// Ends the draft of every dirty tab whose view is not mounted and returns those ids, so the
    /// caller drops their cached models; mounted views follow `discard_gen`.
    pub fn discard_drafts(&mut self, has_live_editor: impl Fn(&str) -> bool) -> Vec<String> {
        let ended: Vec<String> = self
            .sessions
            .iter()
            .filter(|(id, s)| s.dirty && !has_live_editor(id))
            .map(|(id, _)| id.clone())
            .collect();
        for id in &ended {
            self.sessions.remove(id);
        }
        self.discarded.clone_from(&ended);
        self.discard_gen += 1;
        ended
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discard_ends_only_dirty_unmounted_drafts_and_bumps_the_generation() {
        let mut edit = FileEdit::default();
        for id in ["a", "b", "c"] {
            edit.begin(id, "h".into(), 1);
        }
        edit.set_dirty("a", true);
        edit.set_dirty("b", true);
        assert_eq!(edit.dirty_count(), 2);
        let ended = edit.discard_drafts(|id| id == "b");
        assert_eq!(ended, ["a"]);
        assert!(edit.is_editing("b") && edit.is_editing("c") && !edit.is_editing("a"));
        assert_eq!(edit.discard_gen, 1);
    }
}
