//! What the tab strip and the editor's slice share about file tabs: which hold unsaved edits, and
//! which closed. The slice marks the former and drops its editor and model on [`FileDropped`].

use std::collections::HashSet;

use gpui::{App, AppContext as _, Context, Entity, EventEmitter};

use crate::stores::Shared;

pub struct FileDropped(pub String);

#[derive(Default)]
pub struct FileBuffers {
    dirty: HashSet<String>,
}

impl EventEmitter<FileDropped> for FileBuffers {}

impl FileBuffers {
    pub fn shared(cx: &mut App) -> Entity<Self> {
        if let Some(held) = Shared::<Self>::try_get(cx) {
            return held;
        }
        let store = cx.new(|_| Self::default());
        Shared::install(store.clone(), cx);
        store
    }

    pub fn is_dirty(&self, tab_id: &str) -> bool {
        self.dirty.contains(tab_id)
    }

    pub fn set_dirty(&mut self, tab_id: &str, dirty: bool, cx: &mut Context<Self>) {
        let changed = if dirty {
            self.dirty.insert(tab_id.to_owned())
        } else {
            self.dirty.remove(tab_id)
        };
        if changed {
            cx.notify();
        }
    }

    pub fn drop_tab(&mut self, tab_id: &str, cx: &mut Context<Self>) {
        self.set_dirty(tab_id, false, cx);
        cx.emit(FileDropped(tab_id.to_owned()));
    }
}
