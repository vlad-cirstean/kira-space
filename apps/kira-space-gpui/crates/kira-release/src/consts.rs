//! The updater's names and limits, one place for the app, the tools and the packaging checks.

use std::time::Duration;

pub const REPO_URL: &str = "https://github.com/vlad-cirstean/kira-space";

/// Metadata, never a binary: the latest release's index asset (a web redirect, so no API rate
/// limit). S10 in `scripts/verify-packaging.sh` allows exactly this address.
pub const INDEX_URL: &str =
    "https://github.com/vlad-cirstean/kira-space/releases/latest/download/kira-space-releases.txt";
/// Fetched fresh for every install, never bundled.
pub const INSTALL_SCRIPT_URL: &str =
    "https://raw.githubusercontent.com/vlad-cirstean/kira-space/main/scripts/install.sh";

/// The one shipped artifact; `scripts/install.sh`'s `ASSET` equals it.
pub const MAC_ASSET: &str = "kira-space-macos-arm64.dmg";
pub const INDEX_ASSET: &str = "kira-space-releases.txt";
pub const INDEX_HEADER: &str = "# kira-release-index 1";
pub const INSTALL_CONTRACT: &str = "# kira-install-contract: 2";

pub const MAX_INDEX_BYTES: usize = 1 << 20;
pub const MAX_SCRIPT_BYTES: usize = 256 << 10;

pub const CHECK_TIMEOUT: Duration = Duration::from_secs(10);
pub const CHECK_OK_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);
pub const CHECK_FAILURE_INTERVAL: Duration = Duration::from_secs(30 * 60);
pub const SCRIPT_TIMEOUT: Duration = Duration::from_secs(30);
/// Backstop only: the script's `curl --speed-limit` aborts a stalled transfer long before.
pub const STAGE_TIMEOUT: Duration = Duration::from_secs(15 * 60);
pub const HANDOFF_GRACE: Duration = Duration::from_secs(5);
/// Wait for a group sent TERM before KILL.
pub const CANCEL_GRACE: Duration = Duration::from_secs(10);

/// Only macOS on arm64 has an asset; elsewhere no update is offered.
pub fn platform_asset() -> &'static str {
    if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        MAC_ASSET
    } else {
        ""
    }
}
