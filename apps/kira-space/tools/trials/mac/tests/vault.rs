//! Values sealed by the Go cipher open in Rust, in every sealed column of the app's own schema.

#![cfg(feature = "db")]

use std::path::{Path, PathBuf};
use std::process::Command;

use trial_mac::vault::{Count, count};
use trial_mac::{Key, ReadError};

fn peer(package: &str, args: &[&str]) -> String {
    let out = Command::new("go")
        .arg("run")
        .arg(format!(
            "github.com/kirathecat/kira-studio/apps/kira-space/tools/trials/{package}"
        ))
        .args(args)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("go");
    assert!(
        out.status.success(),
        "{package} {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

fn database(name: &str) -> (PathBuf, usize) {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    let dir_arg = dir.to_str().expect("path");
    peer("sqlitepeer", &["make", dir_arg]);
    let db = dir.join("kira-new.db");
    let sealed = peer("mac/peer", &["vault", db.to_str().expect("path")]);
    // The owner copies the one file of a stopped app.
    let copy = dir.join("copy.db");
    std::fs::copy(&db, &copy).expect("copy");
    (copy, sealed.parse().expect("count"))
}

/// The public development key of `KIRA_INSECURE_SECRETS`, which the peer seals with.
fn development_key() -> Key {
    let digest = ring::digest::digest(
        &ring::digest::SHA256,
        b"kira-studio:v2:insecure-development-key",
    );
    Key::new(digest.as_ref()).expect("32 bytes")
}

#[test]
fn go_sealed_values_open() {
    let (copy, sealed) = database("vault");
    let before = std::fs::read(&copy).expect("read");
    let got = count(&copy, &development_key()).expect("count");
    println!("{got}");
    assert!(sealed > 8);
    assert_eq!(
        got,
        Count {
            opened: sealed,
            total: sealed
        }
    );
    let other = Key::new(&[7; 32]).expect("key");
    assert_eq!(count(&copy, &other).expect("count").opened, 0);
    assert!(
        std::fs::read(&copy).expect("read") == before,
        "file changed"
    );
}

#[test]
fn wrong_length_and_codes() {
    assert_eq!(Key::new(&[0; 16]).err(), Some(ReadError::WrongLength(16)));
    let errors = [-25300, -128, -25308].map(ReadError::from_status);
    assert!(matches!(
        errors,
        [
            ReadError::Missing,
            ReadError::Refused(_),
            ReadError::Locked(_)
        ]
    ));
}
