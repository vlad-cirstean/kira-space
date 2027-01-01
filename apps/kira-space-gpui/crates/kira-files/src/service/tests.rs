use std::fs;
use std::os::unix::fs::symlink;
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use super::*;

/// A root holding a plain file, each link kind (contained, escaping, folder, dangling, hard) and a
/// FIFO, beside an outside secret.
struct Fixture {
    _base: TempDir,
    root: PathBuf,
    outside: PathBuf,
}

fn fixture() -> Fixture {
    let base = Service::host().temp_dir(None, "kira-files-*").unwrap();
    let real = fs::canonicalize(base.path()).unwrap();
    let root = real.join("root");
    let outside = real.join("outside");
    for dir in [&root, &outside, &root.join("dir")] {
        fs::create_dir_all(dir).unwrap();
    }
    fs::write(outside.join("secret"), "secret").unwrap();
    fs::write(root.join("real.md"), "real").unwrap();
    fs::write(root.join("dir/in.md"), "in").unwrap();
    for (name, target) in [
        ("inlink", root.join("real.md")),
        ("outlink", outside.join("secret")),
        ("dirlink", outside.clone()),
        ("dangling", outside.join("nothing")),
    ] {
        symlink(target, root.join(name)).unwrap();
    }
    fs::hard_link(root.join("real.md"), root.join("hard.md")).unwrap();
    // A special file: the socket stays after the listener goes.
    UnixListener::bind(root.join("pipe")).unwrap();
    Fixture {
        _base: base,
        root,
        outside,
    }
}

fn contain(root: &Path) -> Service {
    Service::new(Policy {
        root: Some(root.to_path_buf()),
        ..Policy::default()
    })
    .unwrap()
}

fn strict(root: &Path) -> Service {
    Service::new(Policy {
        root: Some(root.to_path_buf()),
        symlinks: Symlinks::Refuse,
        plain_only: true,
        ..Policy::default()
    })
    .unwrap()
}

fn p(name: &str) -> &Path {
    Path::new(name)
}

fn put(service: &Service, name: &str, data: &str) -> Result<Info, FileError> {
    service.write(p(name), data.as_bytes(), &WriteOptions::default())
}

#[test]
fn rooted_names() {
    use Kind::{Escapes, InvalidPath};
    let f = fixture();
    let (loose, strict) = (contain(&f.root), strict(&f.root));
    let cases: [(&str, Option<Kind>, Kind); 9] = [
        ("/abs", Some(Escapes), InvalidPath),
        ("../x", Some(Escapes), InvalidPath),
        ("a/../../x", Some(Escapes), InvalidPath),
        ("", Some(InvalidPath), InvalidPath),
        ("a//b", None, InvalidPath),
        ("a/./b", None, InvalidPath),
        ("c/", None, InvalidPath),
        ("a\0b", Some(InvalidPath), InvalidPath),
        (".", Some(InvalidPath), InvalidPath),
    ];
    for (name, contained, refused) in cases {
        for (service, want) in [(&loose, contained), (&strict, Some(refused))] {
            let written = put(service, name, "x");
            assert_eq!(written.err().map(|e| e.kind()), want, "write {name:?}");
            if name != "." && want.is_some() {
                let e = service.stat(p(name)).err();
                assert_eq!(e.map(|e| e.kind()), want, "stat {name:?}");
            }
        }
    }
    assert!(loose.remove_all(p(".")).is_err());
    for name in ["relative.md", ""] {
        let e = Service::host().stat(p(name)).unwrap_err();
        assert_eq!(e.kind(), InvalidPath, "host stat {name:?}");
    }
}

#[test]
fn contained_links() {
    let f = fixture();
    let s = contain(&f.root);
    assert_eq!(s.read(p("inlink"), 0).unwrap().0, b"real");
    for name in ["outlink", "dirlink/secret", "dangling", "dirlink/new.md"] {
        assert_eq!(
            s.read(p(name), 0).unwrap_err().kind(),
            Kind::Escapes,
            "{name}"
        );
        assert_eq!(
            put(&s, name, "y").unwrap_err().kind(),
            Kind::Escapes,
            "{name}"
        );
        assert_eq!(s.path(p(name)).unwrap_err().kind(), Kind::Escapes, "{name}");
    }
    assert_eq!(fs::read(f.outside.join("secret")).unwrap(), b"secret");
    put(&s, "new/deep/file.md", "n").unwrap();
    s.remove(p("outlink")).unwrap();
    assert!(f.outside.join("secret").symlink_metadata().is_ok());
    assert!(f.root.join("outlink").symlink_metadata().is_err());
    assert_eq!(s.mkdir(p("dir")).unwrap_err().kind(), Kind::Exists);
    s.remove_all(p("dirlink")).unwrap();
    assert!(f.outside.join("secret").exists());
}

#[test]
fn refused_links_and_special_files() {
    let f = fixture();
    let s = strict(&f.root);
    for name in [
        "inlink",
        "outlink",
        "dirlink/secret",
        "dangling",
        "hard.md",
        "real.md",
        "pipe",
    ] {
        assert_eq!(
            s.read(p(name), 0).unwrap_err().kind(),
            Kind::Unsafe,
            "{name}"
        );
        assert_eq!(
            put(&s, name, "y").unwrap_err().kind(),
            Kind::Unsafe,
            "{name}"
        );
        assert_eq!(s.stat(p(name)).unwrap_err().kind(), Kind::Unsafe, "{name}");
    }
    assert_eq!(fs::read(f.outside.join("secret")).unwrap(), b"secret");
    // real.md and hard.md share an inode; drop one and the other is usable.
    fs::remove_file(f.root.join("hard.md")).unwrap();
    assert_eq!(s.read(p("real.md"), 0).unwrap().0, b"real");
    for entry in s.read_dir(p(".")).unwrap() {
        let want = match entry.name.to_str().unwrap() {
            "inlink" | "outlink" | "dirlink" | "dangling" => Some("symlink"),
            "pipe" => Some("special file"),
            _ => None,
        };
        assert_eq!(entry.info.refused, want, "{:?}", entry.name);
    }
}

#[test]
fn errors_name_the_call_and_not_the_root() {
    let f = fixture();
    let s = contain(&f.root);
    let e = s.read(p("missing.md"), 0).unwrap_err();
    assert_eq!(e.kind(), Kind::NotFound);
    assert_eq!(e.to_string(), "read missing.md: no such file or directory");
    assert_eq!(s.read(p("real.md"), 2).unwrap_err().kind(), Kind::TooLarge);
    let stale = WriteOptions {
        if_version: Some(Version::from("1-1".to_owned())),
        ..WriteOptions::default()
    };
    let e = s.write(p("real.md"), b"x", &stale).unwrap_err();
    assert_eq!(e.kind(), Kind::Conflict);
    assert_eq!(
        e.to_string(),
        "create real.md: fileservice: version conflict: real.md changed"
    );
    s.remove(p("missing.md")).unwrap();
    let at = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
    s.set_times(p("real.md"), at).unwrap();
    assert_eq!(s.stat(p("real.md")).unwrap().modified, at);
}

#[test]
fn one_exclusive_writer_wins() {
    let f = fixture();
    let rooted = contain(&f.root);
    let host = Service::host();
    let outside = f.outside.join("excl.txt");
    let cases = [
        (&rooted, Path::new("dir/excl.txt"), f.root.join("dir")),
        (&host, outside.as_path(), f.outside.clone()),
    ];
    for (service, name, dir) in cases {
        let results: Vec<_> = std::thread::scope(|scope| {
            let writers: Vec<_> = (0..8u8)
                .map(|i| {
                    scope.spawn(move || {
                        let options = WriteOptions {
                            exclusive: true,
                            ..WriteOptions::default()
                        };
                        service.write(name, &[b'a' + i], &options)
                    })
                })
                .collect();
            writers.into_iter().map(|w| w.join().unwrap()).collect()
        });
        assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1);
        for lost in results.iter().filter_map(|r| r.as_ref().err()) {
            assert_eq!(lost.kind(), Kind::Exists, "{lost}");
        }
        let left = fs::read_dir(dir).unwrap().filter_map(Result::ok);
        assert!(
            !left
                .map(|e| e.file_name())
                .any(|n| n.to_string_lossy().starts_with(".excl.txt"))
        );
    }
}

#[test]
fn host_write_follows_a_link_and_copy_verifies() {
    let f = fixture();
    let host = Service::host();
    let link = f.root.join("inlink");
    host.write(&link, b"through", &WriteOptions::default())
        .unwrap();
    assert!(link.symlink_metadata().unwrap().file_type().is_symlink());
    assert_eq!(fs::read(f.root.join("real.md")).unwrap(), b"through");

    let rooted = contain(&f.root);
    let target = contain(&f.outside);
    fs::remove_file(f.root.join("pipe")).unwrap();
    rooted.copy(p("."), &target, p("copy")).unwrap();
    let copy = f.outside.join("copy");
    assert_eq!(fs::read(copy.join("dir/in.md")).unwrap(), b"in");
    assert_eq!(
        fs::read_link(copy.join("outlink")).unwrap(),
        f.outside.join("secret")
    );
    assert!(!f.outside.join("copy.tmp").exists());
}

#[test]
fn walk_and_glob() {
    let f = fixture();
    let s = contain(&f.root);
    let mut seen = Vec::new();
    let options = WalkOptions {
        max_depth: 1,
        ..WalkOptions::default()
    };
    s.walk(p("."), &options, |entry| {
        seen.push(entry.name.into_string().unwrap());
        Ok::<_, FileError>(Flow::Continue)
    })
    .unwrap();
    assert!(seen.contains(&"dir".to_owned()) && !seen.contains(&"dir/in.md".to_owned()));
    let few = WalkOptions {
        max_files: 1,
        ..WalkOptions::default()
    };
    let e = s
        .walk(p("."), &few, |_| Ok::<_, FileError>(Flow::Continue))
        .unwrap_err();
    assert_eq!(e.kind(), Kind::TooMany);
    assert_eq!(s.glob("dir/*.md").unwrap(), [PathBuf::from("dir/in.md")]);
    let absolute = format!("{}/d*/[!x]n.md", f.root.display());
    assert_eq!(
        Service::host().glob(&absolute.replace('!', "^")).unwrap(),
        [f.root.join("dir/in.md")]
    );
}
