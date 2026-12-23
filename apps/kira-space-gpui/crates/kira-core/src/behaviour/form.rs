//! When a form shows a field's error: after the field's first change or a submit. A failed submit
//! shows every error and names the first invalid field, for the view to focus.

use std::collections::HashSet;
use std::hash::Hash;

pub struct FormErrors<F> {
    touched: HashSet<F>,
    submitted: bool,
}

impl<F> Default for FormErrors<F> {
    fn default() -> Self {
        Self {
            touched: HashSet::new(),
            submitted: false,
        }
    }
}

impl<F: Copy + Eq + Hash> FormErrors<F> {
    /// The field's value changed.
    pub fn touch(&mut self, field: F) {
        self.touched.insert(field);
    }

    /// `error` is what the rule says now; it shows only once the field was touched or a submit ran.
    pub fn visible<'a>(&self, field: F, error: Option<&'a str>) -> Option<&'a str> {
        (self.submitted || self.touched.contains(&field))
            .then_some(error)
            .flatten()
    }

    /// A submit: `invalid` are the fields that fail now, in form order. Returns the first, which a
    /// view opens and focuses; `None` means the form may go.
    pub fn submit(&mut self, invalid: impl IntoIterator<Item = F>) -> Option<F> {
        self.submitted = true;
        invalid.into_iter().next()
    }

    pub fn reset(&mut self) {
        self.submitted = false;
        self.touched.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::FormErrors;

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
    enum Field {
        Name,
        Port,
    }

    #[test]
    fn an_error_waits_for_a_change_or_a_submit() {
        let mut form = FormErrors::<Field>::default();
        assert_eq!(form.visible(Field::Name, Some("required")), None);
        form.touch(Field::Name);
        assert_eq!(
            form.visible(Field::Name, Some("required")),
            Some("required")
        );
        assert_eq!(form.visible(Field::Port, Some("bad")), None);
        assert_eq!(form.submit([Field::Port]), Some(Field::Port));
        assert_eq!(form.visible(Field::Port, Some("bad")), Some("bad"));
        assert_eq!(form.submit([]), None);
        form.reset();
        assert_eq!(form.visible(Field::Name, Some("required")), None);
    }
}
