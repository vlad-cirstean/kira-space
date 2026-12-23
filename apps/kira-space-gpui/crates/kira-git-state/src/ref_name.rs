//! The prefilter a new ref name passes before git sees it.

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
