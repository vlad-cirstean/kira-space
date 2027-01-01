//! The runner archive read back.

use std::io::Read as _;

use kira_svc_hosts::bundle::archive;
use tar::{Archive, EntryType};

#[test]
fn same_bytes_twice_with_links_and_owners() {
    let bytes = archive("0.4.11", b"program").expect("archive");
    assert_eq!(bytes, archive("0.4.11", b"program").expect("archive"));

    let mut read = Archive::new(bytes.as_slice());
    let mut seen = Vec::new();
    for entry in read.entries().expect("entries") {
        let mut entry = entry.expect("entry");
        let header = entry.header();
        assert_eq!(header.uid().expect("uid"), 1000);
        assert_eq!(header.gid().expect("gid"), 1000);
        assert_eq!(header.mtime().expect("mtime"), 0);
        let kind = header.entry_type();
        let mode = header.mode().expect("mode");
        let path = entry.path().expect("path").display().to_string();
        let link = entry
            .link_name()
            .expect("link")
            .map(|link| link.display().to_string());
        let mut body = String::new();
        entry.read_to_string(&mut body).expect("body");
        seen.push((path, kind, mode, link, body));
    }
    let program = "opt/kira/runner/0.4.11/kira-runner";
    let dir = |path: &str| {
        let path = format!("{path}/");
        (path, EntryType::Directory, 0o755, None, String::new())
    };
    let link = |path: &str| {
        let target = Some(format!("/{program}"));
        (
            path.to_owned(),
            EntryType::Symlink,
            0o777,
            target,
            String::new(),
        )
    };
    assert_eq!(
        seen,
        [
            dir("opt/kira"),
            dir("opt/kira/bin"),
            dir("opt/kira/runner"),
            dir("opt/kira/runner/0.4.11"),
            (
                program.to_owned(),
                EntryType::Regular,
                0o755,
                None,
                "program".to_owned()
            ),
            link("opt/kira/bin/kira-runner"),
            link("opt/kira/bin/kira-git"),
        ]
    );
}
