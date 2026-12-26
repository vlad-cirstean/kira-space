//! The prefilter a new ref name passes before git sees it.

use kira_i18n::message::Message;
use kira_i18n::messages::catalog::git as dialog;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefNameError {
    Empty,
    /// git would read it as an option.
    LeadingDash,
    /// check-ref-format resolves `@{…}` instead of validating it.
    ReflogShorthand,
}

pub fn validate_ref_name(name: &str) -> Result<(), RefNameError> {
    if name.is_empty() {
        Err(RefNameError::Empty)
    } else if name.starts_with('-') {
        Err(RefNameError::LeadingDash)
    } else if name.contains("@{") {
        Err(RefNameError::ReflogShorthand)
    } else {
        Ok(())
    }
}

impl RefNameError {
    /// The error's text; the reflog one takes `sequence` = `@{`.
    pub fn message(self) -> Message {
        match self {
            Self::Empty => dialog::DIALOG_REF_NAME_EMPTY_ERROR,
            Self::LeadingDash => dialog::DIALOG_REF_NAME_LEADING_DASH_ERROR,
            Self::ReflogShorthand => dialog::DIALOG_REF_NAME_REFLOG_SHORTHAND_ERROR,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_three_forms_git_cannot_judge_are_refused() {
        assert_eq!(validate_ref_name(""), Err(RefNameError::Empty));
        assert_eq!(validate_ref_name("-x"), Err(RefNameError::LeadingDash));
        for name in ["@{-1}", "foo@{bar"] {
            assert_eq!(validate_ref_name(name), Err(RefNameError::ReflogShorthand));
        }
        for name in ["v1.2.0", "feature/thing"] {
            assert_eq!(validate_ref_name(name), Ok(()));
        }
    }
}
