//! The slices of the app, one line each.
//! A slice adds its tab kinds, commands, boot steps and views.

use std::rc::Rc;

use kira_core::slices::Slice;

pub(crate) fn all() -> Vec<Rc<dyn Slice>> {
    vec![]
}
