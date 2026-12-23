//! A long list shown `step` rows at a time, with a count of the rows still hidden.

use kira_ui::picker::Capped;

pub struct CappedList(Capped);

impl CappedList {
    pub fn new(step: usize) -> Self {
        Self(Capped::new(step))
    }

    pub fn visible<'a, T>(&self, rows: &'a [T]) -> &'a [T] {
        &rows[..rows.len().min(self.0.cap)]
    }

    pub fn hidden(&self, rows: usize) -> usize {
        self.0.hidden(rows)
    }

    pub fn show_more(&mut self) {
        self.0.show_more();
    }

    pub fn reset(&mut self) {
        self.0.reset();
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
