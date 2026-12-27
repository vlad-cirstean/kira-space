//! The slices of the app, one line each.
//! A slice adds its tab kinds, commands, boot steps and views.

pub(crate) mod app_state;

use std::rc::Rc;

use kira_core::slices::Slice;

pub(crate) fn all() -> Vec<Rc<dyn Slice>> {
    vec![
        Rc::new(app_state::AppState),
        Rc::new(kira_shell::ShellSlice),
        Rc::new(kira_connect::ConnectSlice),
        Rc::new(kira_data::DataSlice),
        Rc::new(kira_git::GitSlice),
        Rc::new(kira_ade::AdeSlice),
        Rc::new(kira_ade_task::AdeTaskSlice),
        Rc::new(kira_review_window::ReviewWindowSlice),
        Rc::new(kira_api::ApiSlice),
        Rc::new(kira_ops::OpsSlice),
    ]
}
