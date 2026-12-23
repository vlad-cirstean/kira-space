//! Messages of `packages/theme/src/i18n/en.json`, the file the web app reads.

mod catalog {
    include!(concat!(env!("OUT_DIR"), "/messages.rs"));
}

/// The text of a contract violation, a Kira bug; `detail` is the backend's message.
pub fn contract_error(detail: &str) -> String {
    catalog::COMMON_ERROR_CONTRACT_BODY.replace("{detail}", detail)
}

/// The heading of the view that replaces a window that could not start.
pub fn boot_failure_title(product: &str) -> String {
    catalog::WORKBENCH_BOOT_FAILURE_TITLE.replace("{product}", product)
}

#[cfg(test)]
mod tests {
    use super::{boot_failure_title, contract_error};

    #[test]
    fn placeholders_are_the_ones_the_catalog_uses() {
        assert!(!contract_error("x").contains('{'));
        assert!(!boot_failure_title("x").contains('{'));
        let catalog: Result<serde_json::Value, _> = serde_json::from_str(include_str!(
            "../../../../../packages/theme/src/i18n/en.json"
        ));
        assert!(catalog.is_ok());
    }
}
