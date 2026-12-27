//! Recent picks per picker kind (`ade.branch`, `ade.task`, `palette`), newest first, per device.

use std::collections::BTreeMap;

use gpui::App;

use crate::persisted::Persisted;

/// Same key and JSON as the web.
pub const KEY: &str = "kira.picker.recents";
const KEPT: usize = 10;

pub struct PickerRecents {
    by_key: BTreeMap<String, Vec<String>>,
}

impl PickerRecents {
    pub fn load(cx: &App) -> Self {
        Self {
            by_key: Persisted::read(KEY, cx).unwrap_or_default(),
        }
    }

    /// Reads the map again: every window holds its own copy and another may have picked since.
    pub fn reload(&mut self, cx: &App) {
        *self = Self::load(cx);
    }

    pub fn recent(&self, key: &str) -> &[String] {
        self.by_key.get(key).map_or(&[], Vec::as_slice)
    }

    /// Puts `value` first under `key`, once, and saves.
    pub fn note(&mut self, key: &str, value: &str, cx: &App) {
        // Writing a stale copy would erase what another window added.
        self.reload(cx);
        let list = self.by_key.entry(key.to_owned()).or_default();
        list.retain(|v| v != value);
        list.insert(0, value.to_owned());
        list.truncate(KEPT);
        if let Err(error) = Persisted::write(KEY, &self.by_key, cx) {
            crate::log::warn("pickerRecents", "cannot save", Some(&error));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::rc::Rc;

    use gpui::TestAppContext;

    use super::{KEY, PickerRecents};
    use crate::persisted::{MemoryStorage, Persisted};

    #[gpui::test]
    fn newest_first_without_repeats_and_capped(cx: &mut TestAppContext) {
        cx.update(|cx| {
            cx.set_global(Persisted(Rc::new(MemoryStorage::new(BTreeMap::new()))));
            let mut recents = PickerRecents::load(cx);
            for i in 0..12 {
                recents.note("palette", &format!("v{i}"), cx);
            }
            let mut other = PickerRecents::load(cx);
            other.note("ade.task", "t1", cx);
            recents.note("palette", "v5", cx);
            assert_eq!(
                recents.recent("ade.task"),
                ["t1"],
                "another window's pick stays"
            );
            let list = recents.recent("palette");
            assert_eq!(list.len(), 10);
            assert_eq!(list[0], "v5");
            assert_eq!(list.iter().filter(|v| *v == "v5").count(), 1);
            let stored: Option<BTreeMap<String, Vec<String>>> = Persisted::read(KEY, cx);
            assert_eq!(
                stored.as_ref().and_then(|m| m.get("palette")).map(Vec::len),
                Some(10)
            );
        });
    }
}
