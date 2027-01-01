//! The bounded output.

use std::collections::VecDeque;

use super::Event;

pub(super) const CAPACITY: usize = 1024;

pub(super) struct Sink {
    queue: VecDeque<Event>,
    capacity: usize,
    /// A rescan is owed and covers every event until it is queued.
    owed: bool,
    closed: bool,
}

impl Sink {
    pub(super) fn new(capacity: usize) -> Self {
        Self {
            queue: VecDeque::new(),
            capacity,
            owed: false,
            closed: false,
        }
    }

    pub(super) fn offer(&mut self, event: Event) {
        if self.closed || self.owed {
            return;
        }
        if self.queue.len() < self.capacity {
            self.queue.push_back(event);
        } else {
            self.owed = true;
        }
    }

    pub(super) fn take(&mut self) -> Option<Event> {
        let event = self.queue.pop_front()?;
        if self.owed && !self.closed && self.queue.len() < self.capacity {
            self.queue.push_back(Event::rescan());
            self.owed = false;
        }
        Some(event)
    }

    pub(super) fn close(&mut self) {
        self.closed = true;
    }

    pub(super) fn closed(&self) -> bool {
        self.closed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(path: &str) -> Event {
        Event {
            path: path.into(),
            ..Event::default()
        }
    }

    #[test]
    fn overflow_delivers_one_rescan() {
        let mut sink = Sink::new(2);
        for path in ["a", "b", "c", "d"] {
            sink.offer(at(path));
        }
        assert_eq!(sink.take(), Some(at("a")));
        assert_eq!(sink.take(), Some(at("b")));
        sink.offer(at("e"));
        let rest: Vec<_> = std::iter::from_fn(|| sink.take()).collect();
        assert_eq!(rest, [Event::rescan(), at("e")]);
    }

    #[test]
    fn an_owed_rescan_absorbs_later_events() {
        let mut sink = Sink::new(1);
        sink.offer(at("a"));
        sink.offer(at("b"));
        sink.offer(Event::rescan());
        sink.offer(at("c"));
        assert_eq!(sink.take(), Some(at("a")));
        assert_eq!(sink.take(), Some(Event::rescan()));
        assert_eq!(sink.take(), None);
    }
}
