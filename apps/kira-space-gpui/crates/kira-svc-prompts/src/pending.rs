//! Items waiting for an answer, first in first out, each under its id.

/// Plain data: its owner holds the lock. Removing gets and deletes, so one answer wins.
#[derive(Debug)]
pub struct Pending<T> {
    items: Vec<(String, T)>,
}

impl<T> Default for Pending<T> {
    fn default() -> Self {
        Self { items: Vec::new() }
    }
}

impl<T> Pending<T> {
    /// Queues `item` last. An id already waiting keeps its place and gets the new item; the old
    /// one is returned.
    pub fn add(&mut self, id: impl Into<String>, item: T) -> Option<T> {
        let id = id.into();
        match self.get_mut(&id) {
            Some(held) => Some(std::mem::replace(held, item)),
            None => {
                self.items.push((id, item));
                None
            }
        }
    }

    pub fn remove(&mut self, id: &str) -> Option<T> {
        let at = self.items.iter().position(|(held, _)| held == id)?;
        Some(self.items.remove(at).1)
    }

    pub fn get(&self, id: &str) -> Option<&T> {
        self.items
            .iter()
            .find(|(held, _)| held == id)
            .map(|(_, item)| item)
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut T> {
        self.items
            .iter_mut()
            .find(|(held, _)| held == id)
            .map(|(_, item)| item)
    }

    /// The items in queue order.
    pub fn values(&self) -> impl Iterator<Item = &T> {
        self.items.iter().map(|(_, item)| item)
    }

    pub(crate) fn entries(&self) -> impl Iterator<Item = (&str, &T)> {
        self.items.iter().map(|(id, item)| (id.as_str(), item))
    }

    /// A copy in queue order, so the owner can remove while it goes through it.
    pub fn snapshot(&self) -> Vec<T>
    where
        T: Clone,
    {
        self.values().cloned().collect()
    }

    /// Empties the queue and gives every item in queue order.
    pub fn clear(&mut self) -> Vec<T> {
        self.items.drain(..).map(|(_, item)| item).collect()
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}
