//! A long list shown `step` rows at a time, with a count of the rows still hidden.

pub struct CappedList {
    step: usize,
    cap: usize,
}

impl CappedList {
    pub fn new(step: usize) -> Self {
        Self { step, cap: step }
    }

    pub fn visible<'a, T>(&self, rows: &'a [T]) -> &'a [T] {
        &rows[..rows.len().min(self.cap)]
    }

    pub fn hidden(&self, rows: usize) -> usize {
        rows.saturating_sub(self.cap)
    }

    pub fn show_more(&mut self) {
        self.cap += self.step;
    }

    pub fn reset(&mut self) {
        self.cap = self.step;
    }
}

#[cfg(test)]
mod tests {
    use super::CappedList;

    #[test]
    fn grows_by_step_and_resets() {
        let rows: Vec<u32> = (0..250).collect();
        let mut list = CappedList::new(100);
        assert_eq!(
            (list.visible(&rows).len(), list.hidden(rows.len())),
            (100, 150)
        );
        list.show_more();
        list.show_more();
        assert_eq!(
            (list.visible(&rows).len(), list.hidden(rows.len())),
            (250, 0)
        );
        list.reset();
        assert_eq!(list.visible(&rows).len(), 100);
    }
}
