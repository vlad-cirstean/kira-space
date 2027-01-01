//! The app's item holds the key of every stored password: nothing here may write to it.

use std::path::Path;

fn sources(dir: &str) -> Vec<(String, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(dir);
    std::fs::read_dir(root)
        .expect("dir")
        .map(|e| {
            let path = e.expect("entry").path();
            let text = std::fs::read_to_string(&path).expect("read");
            (path.display().to_string(), text)
        })
        .collect()
}

#[test]
fn rust_has_no_keychain_write() {
    let files = sources("src");
    assert!(files.len() >= 5);
    for (path, text) in files {
        for call in [
            "set_generic_password",
            "delete_generic_password",
            "set_password",
            "delete_password",
            "add_item",
            "SecItemAdd",
            "SecItemUpdate",
            "SecItemDelete",
            "SecKeychainItem",
            "ItemAddOptions",
        ] {
            assert!(!text.contains(call), "{path} calls {call}");
        }
    }
}

#[test]
fn rust_tests_write_only_trial_items() {
    for (path, text) in sources("tests") {
        if path.ends_with("safety.rs") {
            continue;
        }
        for line in text.lines() {
            let write = ["set_generic_password(", "delete_generic_password("]
                .iter()
                .any(|call| line.contains(call));
            assert!(
                !write || line.contains("(TRIAL_SERVICE, OWN_ACCOUNT"),
                "{path}: {line}"
            );
        }
        assert!(!text.contains("APP_SERVICE"), "{path} names the app's item");
    }
}

#[test]
fn go_writes_only_the_trial_item() {
    for (path, text) in sources("peer") {
        assert!(
            !text.contains("Kira Space Secrets"),
            "{path} names the app's item"
        );
        // It makes a new key when it finds none.
        assert!(!text.contains("secrets.New("), "{path} calls secrets.New");
        let writes = ["AddItem", "UpdateItem", "DeleteItem"]
            .iter()
            .any(|call| text.contains(call));
        // Every write goes through `trialItem`, whose service is a constant.
        assert!(!writes || path.ends_with("item_darwin.go"), "{path} writes");
        assert_eq!(
            text.matches("keychain.NewItem()").count(),
            usize::from(path.ends_with("item_darwin.go")),
            "{path}"
        );
    }
}
