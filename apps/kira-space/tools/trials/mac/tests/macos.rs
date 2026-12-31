//! On a Mac with nobody at the screen. Writes the trial item only, through the Go peer.

#![cfg(target_os = "macos")]

use std::process::Command;
use std::time::Duration;

use trial_mac::{ReadError, TRIAL_ACCOUNT, TRIAL_SERVICE, keychain, touchid};

const LIMIT: Duration = Duration::from_secs(30);

fn peer(command: &str) {
    let status = Command::new("go")
        .args([
            "run",
            "github.com/kirathecat/kira-studio/apps/kira-space/tools/trials/mac/peer",
            command,
        ])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .status()
        .expect("go");
    assert!(status.success(), "peer {command}");
}

#[test]
fn item_made_by_go() {
    let missing = keychain::read_unattended(TRIAL_SERVICE, "no such account", LIMIT);
    assert!(matches!(missing, Some(Err(ReadError::Missing))));

    peer("make");
    let read = keychain::read_unattended(TRIAL_SERVICE, TRIAL_ACCOUNT, LIMIT);
    peer("remove");
    match read {
        Some(Ok(_)) => println!("item made by Go: read"),
        Some(Err(e)) => {
            println!("item made by Go: {e}");
            assert_ne!(e, ReadError::Missing);
        }
        None => panic!("no answer within {LIMIT:?} with prompts off"),
    }
}

#[test]
fn availability_answers() {
    println!("touch id can be asked for: {:?}", touchid::can_evaluate());
}
