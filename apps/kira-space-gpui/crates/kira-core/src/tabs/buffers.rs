//! What the tab strip and the editor's slice share about file tabs: which hold unsaved edits, and
//! which closed. The slice marks the former and drops its editor and model on [`FileDropped`].

use std::collections::{HashMap, HashSet};

use gpui::{App, AppContext as _, Context, Entity, EventEmitter};

use crate::stores::Shared;

pub struct FileDropped(pub String);

#[derive(Default)]
pub struct FileBuffers {
    dirty: HashSet<String>,
    /// Files a window edits outside its tabs, by id, with that window's key.
    held: HashMap<String, String>,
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

    /// Counts `id`'s unsaved edits for window `key`, where no tab holds the file.
    pub fn hold(&mut self, id: &str, key: &str) {
        self.held.insert(id.to_owned(), key.to_owned());
    }

    /// The unsaved files window `key` holds outside its tabs.
    pub fn held_dirty<'a>(&'a self, key: &'a str) -> impl Iterator<Item = &'a str> {
        self.held
            .iter()
            .filter(move |(id, held)| *held == key && self.dirty.contains(*id))
            .map(|(id, _)| id.as_str())
    }

    pub fn drop_tab(&mut self, tab_id: &str, cx: &mut Context<Self>) {
        self.set_dirty(tab_id, false, cx);
        self.held.remove(tab_id);
        cx.emit(FileDropped(tab_id.to_owned()));
    }
}
