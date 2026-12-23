//! The words of a rebase act: its menu label, its button label and its tooltip.

use gpui::App;
use kira_ade_state::board::rebase::{Act, ActKind, Tip};
use kira_core::text::t;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, space};

pub(super) fn label(act: &Act, cx: &App) -> String {
    let message = match act.id {
        "change-base" => space::ADE_REBASE_CHANGE_BASE_LABEL,
        "queue" => space::ADE_REBASE_QUEUE_AFTER_LABEL,
        "rebase-retry" => space::ADE_REBASE_RETRY_ONTO_LABEL,
        _ => space::ADE_REBASE_ONTO_LABEL,
    };
    t(cx, message, &[("base", Arg::Text(act.base.clone()))])
}

pub(super) fn short_label(act: &Act, cx: &App) -> String {
    let message = match act.kind {
        ActKind::ChangeBase { .. } => space::ADE_REBASE_CHANGE_BASE_LABEL,
        _ if act.id == "queue" => space::ADE_REBASE_QUEUE_AFTER_SHORT_LABEL,
        ActKind::Rebase { retry: true, .. } => space::ADE_REBASE_RETRY_LABEL,
        _ => common::REBASE_LABEL,
    };
    t(cx, message, &[])
}

pub(super) fn tip(act: &Act, cx: &App) -> String {
    let text = |name: &'static str, value: &str| (name, Arg::Text(value.to_string()));
    match &act.tip {
        Tip::BaseMissing { base } => t(
            cx,
            space::ADE_REBASE_BASE_MISSING_TOOLTIP,
            &[text("base", base)],
        ),
        Tip::Onto { branch, base } => t(
            cx,
            space::ADE_REBASE_ONTO_TOOLTIP,
            &[text("branch", branch), text("base", base)],
        ),
        Tip::SharesFile { base, file } => t(
            cx,
            space::ADE_REBASE_SHARES_FILE_TOOLTIP,
            &[text("base", base), text("file", file)],
        ),
        Tip::ConflictWith { base, files } => t(
            cx,
            space::ADE_REBASE_CONFLICT_WITH_TOOLTIP,
            &[text("base", base), text("files", &files.join(", "))],
        ),
        Tip::ChangeBase { branch, base } => t(
            cx,
            space::ADE_REBASE_CHANGE_BASE_TOOLTIP,
            &[text("branch", branch), text("base", base)],
        ),
        Tip::ChangeBaseDraft { base } => t(
            cx,
            space::ADE_REBASE_CHANGE_BASE_DRAFT_TOOLTIP,
            &[text("base", base)],
        ),
    }
}
