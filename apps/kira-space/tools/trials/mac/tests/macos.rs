//! On a Mac with nobody at the screen. Writes trial items only, never the app's.

#![cfg(target_os = "macos")]

use std::process::Command;
use std::sync::mpsc;
use std::time::Duration;

use security_framework::os::macos::keychain::SecKeychain;
use security_framework::passwords::{
    PasswordOptions, delete_generic_password, generic_password, set_generic_password,
};
use trial_mac::{ReadError, TRIAL_ACCOUNT, TRIAL_SERVICE, keychain, touchid};

const LIMIT: Duration = Duration::from_secs(30);
/// Apart from the Go peer's item, so that neither replaces the other.
const OWN_ACCOUNT: &str = "Kira Space Trial own";

/// An item this program makes comes back byte for byte, with prompts off.
fn own_item_round_trip() {
    let (send, answer) = mpsc::channel();
    std::thread::spawn(move || {
        let written = [7u8; trial_mac::KEY_LEN];
        let _no_prompts = SecKeychain::disable_user_interaction().expect("prompts off");
        set_generic_password(TRIAL_SERVICE, OWN_ACCOUNT, &written).expect("write");
        let read = generic_password(PasswordOptions::new_generic_password(
            TRIAL_SERVICE,
            OWN_ACCOUNT,
        ));
        delete_generic_password(TRIAL_SERVICE, OWN_ACCOUNT).expect("remove");
        let _ = send.send(read.map(|bytes| bytes == written).map_err(|e| e.code()));
    });
    assert_eq!(answer.recv_timeout(LIMIT), Ok(Ok(true)));
    println!("item made by Rust: read back");
}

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

// One test: switching prompts off holds for the whole process.
#[test]
fn keychain_items() {
    own_item_round_trip();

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
