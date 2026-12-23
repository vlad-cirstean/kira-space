//! Writes one constant per message of the web catalog.

use std::error::Error;
use std::path::PathBuf;

const CATALOG: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../../packages/theme/src/i18n/en.json"
);

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo::rerun-if-changed={CATALOG}");
    let catalog: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(CATALOG)?)?;
    let mut out = String::new();
    for (name, pointer) in [
        ("COMMON_ERROR_CONTRACT_BODY", "/common/error/contract/body"),
        (
            "WORKBENCH_BOOT_FAILURE_TITLE",
            "/workbench/bootFailure/title",
        ),
    ] {
        let message = catalog
            .pointer(pointer)
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| format!("en.json lacks {pointer}"))?;
        out.push_str(&format!("pub(super) const {name}: &str = {message:?};\n"));
    }
    let directory = PathBuf::from(std::env::var("OUT_DIR")?);
    std::fs::write(directory.join("messages.rs"), out)?;
    Ok(())
}
