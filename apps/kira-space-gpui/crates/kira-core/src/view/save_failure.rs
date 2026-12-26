//! A refused save of a stored file.

use gpui::{App, Context, Window};
use kira_i18n::messages::catalog::common;
use kira_ui::controls::{SaveError, save_error};

use crate::text::t;

/// The refusal, offering to read the file again or write over it when the file moved on.
/// `refetch` gets whether the edits stay.
pub fn save_failure<V: 'static>(
    prefix: &'static str,
    error: Option<String>,
    conflict: bool,
    refetch: fn(&mut V, bool, &mut Window, &mut Context<V>),
    cx: &mut Context<V>,
) -> Option<SaveError> {
    let mut bar = save_error(prefix, error?);
    if conflict {
        let view = cx.weak_entity();
        let act = |keep: bool| {
            let view = view.clone();
            move |window: &mut Window, cx: &mut App| {
                view.update(cx, |this, cx| refetch(this, keep, window, cx))
                    .ok();
            }
        };
        bar = bar.conflict(
            t(cx, common::ACTION_REFRESH_LABEL, &[]),
            act(false),
            t(cx, common::ACTION_OVERWRITE_LABEL, &[]),
            act(true),
        );
    }
    Some(bar)
}
