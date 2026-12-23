//! A list shown with writes applied before the backend answers. A failed write is taken back; a
//! confirmed one stays. Writes in flight at once take back one by one.

pub type Patch<T> = Box<dyn Fn(&mut Vec<T>)>;

/// Names one applied write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ticket(u64);

pub struct OptimisticList<T> {
    confirmed: Vec<T>,
    pending: Vec<(Ticket, Patch<T>)>,
    shown: Vec<T>,
    next: u64,
}

impl<T: Clone> Default for OptimisticList<T> {
    fn default() -> Self {
        Self::new(Vec::new())
    }
}

impl<T: Clone> OptimisticList<T> {
    pub fn new(rows: Vec<T>) -> Self {
        Self {
            shown: rows.clone(),
            confirmed: rows,
            pending: Vec::new(),
            next: 0,
        }
    }

    pub fn rows(&self) -> &[T] {
        &self.shown
    }

    /// The backend's list: writes still in flight stay applied on top of it.
    pub fn confirm_rows(&mut self, rows: Vec<T>) {
        self.confirmed = rows;
        self.replay();
    }

    pub fn apply(&mut self, patch: impl Fn(&mut Vec<T>) + 'static) -> Ticket {
        self.next += 1;
        let ticket = Ticket(self.next);
        patch(&mut self.shown);
        self.pending.push((ticket, Box::new(patch)));
        ticket
    }

    /// The write succeeded: its change joins the confirmed list.
    pub fn settle(&mut self, ticket: Ticket) {
        if let Some(at) = self.pending.iter().position(|(t, _)| *t == ticket) {
            let (_, patch) = self.pending.remove(at);
            patch(&mut self.confirmed);
            self.replay();
        }
    }

    /// The write failed: its change goes, the others stay.
    pub fn roll_back(&mut self, ticket: Ticket) {
        self.pending.retain(|(t, _)| *t != ticket);
        self.replay();
    }

    fn replay(&mut self) {
        self.shown.clone_from(&self.confirmed);
        for (_, patch) in &self.pending {
            patch(&mut self.shown);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::OptimisticList;

    #[test]
    fn a_failed_write_goes_and_the_others_stay() {
        let mut list = OptimisticList::new(vec![1, 2, 3]);
        let remove_one = list.apply(|rows| rows.retain(|r| *r != 1));
        let add_four = list.apply(|rows| rows.push(4));
        assert_eq!(list.rows(), [2, 3, 4]);
        list.roll_back(remove_one);
        assert_eq!(list.rows(), [1, 2, 3, 4]);
        list.settle(add_four);
        // A refresh without the write in it: the settled change was folded in already.
        list.confirm_rows(vec![1, 2, 3, 4]);
        assert_eq!(list.rows(), [1, 2, 3, 4]);
    }

    #[test]
    fn a_new_backend_list_keeps_writes_in_flight() {
        let mut list = OptimisticList::new(vec![1]);
        list.apply(|rows| rows.push(2));
        list.confirm_rows(vec![1, 9]);
        assert_eq!(list.rows(), [1, 9, 2]);
    }
}
