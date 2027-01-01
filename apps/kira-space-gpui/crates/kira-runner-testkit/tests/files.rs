//! The file ops of a folder on the runner's host.

mod common;
#[cfg(test)]
mod serial;

#[cfg(test)]
mod cases {
    use std::fmt::Debug;
    use std::fs;
    use std::os::unix::fs::{MetadataExt as _, symlink};
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use std::time::Duration;

    use fastrand::Rng;
    use kira_runner_client::{Error, Files, drive};
    use kira_runner_proto::message::{self, CODE_EXIST, CODE_INVALID_PATH, CODE_NOT_EXIST};
    use kira_runner_proto::message::{CODE_TOO_LARGE, CODE_UNSAFE, CODE_VERSION, FILE_CHUNK};
    use kira_runner_proto::message::{FileEntry, Message};
    use kira_runner_proto::transport::Transport as _;
    use kira_runner_proto::{CURRENT_PROTO, client_handshake, mux, read_frame, write_frame};
    use kira_runner_testkit::client::{MemStore, client, wait_for};
    use kira_runner_testkit::link::{Fault, FaultyTransport};
    use kira_runner_testkit::proc::Proc;
    use kira_runner_testkit::program::Kind;
    use kira_runner_testkit::seeds;
    use tempfile::TempDir;
    use tokio::io::{AsyncReadExt as _, BufReader, repeat};
    use tokio::time::timeout;
    use tokio_util::sync::CancellationToken;

    use crate::common::{Running, run};
    use crate::serial::test;

    const LIMIT: Duration = Duration::from_secs(60);

    /// A daemon, a connected client and a task folder that does not exist yet. The client closes
    /// before the daemon stops.
    struct Fixture {
        client: Running,
        proc: Proc,
        root: PathBuf,
        temp: TempDir,
    }

    impl Fixture {
        async fn new() -> Self {
            let temp = tempfile::tempdir().expect("temp dir");
            let proc = Proc::new(&temp.path().join("runner"), Kind::Released)
                .await
                .expect("daemon");
            let store = Arc::new(MemStore::default());
            let client = run(client(Arc::new(proc.transport()), store, |_| {}));
            client.wait().await.expect("link");
            Self {
                client,
                proc,
                root: temp.path().join("task"),
                temp,
            }
        }

        fn files(&self) -> Files {
            self.client.files(text(&self.root))
        }

        async fn close(self) {
            self.client.close().await;
            drop(self.proc);
        }
    }

    fn text(path: &Path) -> &str {
        path.to_str().expect("a UTF-8 path")
    }

    fn payload(rng: &mut Rng, len: usize) -> Vec<u8> {
        std::iter::repeat_with(|| rng.u8(..)).take(len).collect()
    }

    fn want_code<T: Debug>(result: Result<T, Error>, code: &str) {
        match result {
            Err(Error::Runner(error)) if error.code == code => {}
            other => panic!("got {other:?}, want runner error {code}"),
        }
    }

    fn entries_of(root: &Path) -> usize {
        fs::read_dir(root).map_or(0, Iterator::count)
    }

    async fn listed(files: &Files, depth: i64, max: i64) -> (Vec<String>, bool) {
        let (entries, over) = files.list(depth, max).await.expect("list");
        (entries.into_iter().map(|entry| entry.rel).collect(), over)
    }

    #[test]
    fn files_write_stream_past_cap() {
        test(async || {
            let fixture = Fixture::new().await;
            let files = fixture.files();
            let small = payload(&mut seeds::rng(2), FILE_CHUNK + 5);
            files
                .write_stream("small.bin", &mut small.as_slice(), small.len() as u64)
                .await
                .expect("small stream");
            assert!(fs::read(fixture.root.join("small.bin")).expect("read") == small);

            // Past the default read cap.
            const BIG: u64 = 65 << 20;
            files
                .write_stream("big.bin", &mut repeat(0).take(BIG), BIG)
                .await
                .expect("a streamed upload past the default cap");
            let big = fs::metadata(fixture.root.join("big.bin")).expect("big file");
            assert_eq!(big.len(), BIG);
            let short = files
                .write_stream("short.bin", &mut repeat(0).take(BIG - 1), BIG)
                .await;
            assert!(short.is_err(), "a short stream committed a file");
            assert!(
                !fixture.root.join("short.bin").exists(),
                "a short upload left a file"
            );
            fixture.close().await;
        });
    }

    #[test]
    fn files_round_trip() {
        test(async || {
            let fixture = Fixture::new().await;
            let files = fixture.files();
            let mut rng = seeds::rng(1);
            let blob = "d/blob.bin";
            let sizes = [
                0,
                1,
                FILE_CHUNK - 1,
                FILE_CHUNK,
                FILE_CHUNK + 1,
                3 * FILE_CHUNK + 17,
            ];
            for size in sizes {
                let data = payload(&mut rng, size);
                let info = files.write(blob, &data, None).await.expect("write");
                let (got, read) = files.read(blob, 0).await.expect("read");
                assert!(got == data, "read of {size} bytes differs");
                assert_eq!(read.version, info.version, "version of {size} bytes");
                assert_eq!(read.size, size as i64);
                let disk = fs::read(fixture.root.join(blob)).expect("on disk");
                assert!(disk == data, "{size} bytes on disk differ");
            }
            // Absent, stale and current versions.
            want_code(files.write(blob, b"x", Some("")).await, CODE_VERSION);
            want_code(files.write(blob, b"x", Some("1-1")).await, CODE_VERSION);
            let current = files.stat(blob).await.expect("stat");
            files
                .write(blob, b"y", Some(&current.version))
                .await
                .expect("write at the current version");
            files.read(blob, 0).await.expect("read");
            // A cap below the size refuses the read.
            let data = payload(&mut rng, 100);
            files.write("big", &data, None).await.expect("write");
            want_code(files.read("big", 10).await, CODE_TOO_LARGE);
            fixture.close().await;
        });
    }

    #[test]
    fn files_refusals() {
        test(async || {
            let fixture = Fixture::new().await;
            let files = fixture.files();
            for path in ["ok.txt", "orig.txt"] {
                files.write(path, b"ok", None).await.expect("write");
            }
            let outside = fixture.temp.path().join("outside");
            fs::write(&outside, b"s").expect("outside file");
            symlink(&outside, fixture.root.join("link")).expect("symlink");
            fs::hard_link(fixture.root.join("orig.txt"), fixture.root.join("hard"))
                .expect("hard link");
            for bad in ["../x", "/etc/passwd", "a//b", "./a", ""] {
                want_code(files.stat(bad).await, CODE_INVALID_PATH);
            }
            for path in ["link", "hard"] {
                want_code(files.read(path, 0).await, CODE_UNSAFE);
                let written = files.write(path, b"w", None).await;
                assert!(written.is_err(), "write through {path} succeeded");
            }
            assert_eq!(
                fs::read(&outside).expect("outside"),
                b"s",
                "a write escaped"
            );
            let (entries, over) = files.list(3, 0).await.expect("list");
            assert!(!over);
            let refused = |rel: &str| {
                let found = entries.iter().find(|entry: &&FileEntry| entry.rel == rel);
                !found.expect("listed").refused.is_empty()
            };
            assert!(refused("link") && refused("hard") && !refused("ok.txt"));
            let relative = fixture.client.files("relative/root");
            want_code(relative.remove("x").await, CODE_INVALID_PATH);
            want_code(files.remove("missing").await, CODE_NOT_EXIST);
            fixture.close().await;
        });
    }

    #[test]
    fn files_list_rename_remove() {
        test(async || {
            let fixture = Fixture::new().await;
            let files = fixture.files();
            for path in ["a.md", "dir/b.md", "dir/deep/c.md"] {
                files
                    .write(path, path.as_bytes(), None)
                    .await
                    .expect("write");
            }
            let (got, over) = listed(&files, 2, 0).await;
            assert_eq!(got, ["a.md", "dir/b.md", "dir/deep"]);
            assert!(!over);
            let (got, over) = listed(&files, 3, 2).await;
            assert_eq!(got.len(), 2, "capped listing {got:?}");
            assert!(over);
            want_code(files.rename("a.md", "dir/b.md").await, CODE_EXIST);
            files.rename("dir", "moved").await.expect("rename");
            files.stat("moved/deep/c.md").await.expect("stat");
            files.remove("moved").await.expect("remove");
            assert_eq!(listed(&files, 3, 0).await.0, ["a.md"]);
            fixture.close().await;
        });
    }

    /// A reader that races a writer swapping a multi-chunk file sees one whole version or the
    /// named error, never a mix of two.
    #[test]
    fn files_read_during_write() {
        test(async || {
            let fixture = Fixture::new().await;
            let files = fixture.files();
            let mut rng = seeds::rng(2);
            let first = payload(&mut rng, 3 * FILE_CHUNK + 5);
            let second = payload(&mut rng, 3 * FILE_CHUNK + 5);
            files.write("swap", &first, None).await.expect("write");
            let writes = async {
                for data in [&second, &first].into_iter().cycle() {
                    files.write("swap", data, None).await.expect("swap");
                }
            };
            let reads = async {
                for _ in 0..8 {
                    match files.read("swap", 0).await {
                        Ok((got, _)) => {
                            assert!(got == first || got == second, "a mix of two versions");
                        }
                        Err(Error::FileMoved) => {}
                        Err(error) => panic!("read: {error}"),
                    }
                }
            };
            let raced = async {
                tokio::select! {
                    () = writes => {}
                    () = reads => {}
                }
            };
            timeout(LIMIT, raced).await.expect("reads in time");
            fixture.close().await;
        });
    }

    #[test]
    fn files_watch_coalesces() {
        test(async || {
            let fixture = Fixture::new().await;
            let files = fixture.files();
            fs::create_dir_all(fixture.root.join("notes")).expect("notes");
            let mut watch = files.changes(3).await.expect("watch");
            const FILES: u8 = 40;
            let mut unseen: Vec<String> = (0..FILES)
                .map(|i| {
                    let first = char::from(b'a' + i % 26);
                    let second = char::from(b'a' + i / 26);
                    format!("notes/{first}{second}.md")
                })
                .collect();
            for path in &unseen {
                fs::write(fixture.root.join(path), b"x").expect("write");
            }
            let mut frames = 0;
            let seen = async {
                while !unseen.is_empty() {
                    let change = watch.next().await.expect("watch");
                    frames += 1;
                    unseen.retain(|path| !change.paths.contains(path));
                }
            };
            timeout(Duration::from_secs(10), seen)
                .await
                .expect("every path named");
            assert!(frames < FILES, "nothing coalesced in {frames} frames");
            drop(watch);
            fixture.close().await;
        });
    }

    /// Link faults during chunked writes: whichever way a write ends, the file is a whole old or a
    /// whole new version, no temp file outlives the link, and a version-checked writer never loses
    /// an update made by someone else.
    #[test]
    fn chaos_files() {
        test(async || {
            let mut fired = 0;
            seeds::each("chaos_files", 8, async |_, rng| {
                fired += timeout(LIMIT, chaos_files_seed(rng))
                    .await
                    .expect("seed in time");
            })
            .await
            .expect("seeds");
            let many = seeds::seeds(8).expect("seeds").len() > 1;
            assert!(fired > 0 || !many, "no link fault fired in any seed");
        });
    }

    /// Returns how many faults fired.
    async fn chaos_files_seed(mut rng: Rng) -> usize {
        let temp = tempfile::tempdir().expect("temp dir");
        let proc = Proc::new(&temp.path().join("runner"), Kind::Released)
            .await
            .expect("daemon");
        // The plan takes `rng`; the payloads draw from a source of their own.
        let mut data = seeds::rng(rng.u64(..));
        let kinds = [Fault::Cut, Fault::Truncate, Fault::HalfClose];
        let link = FaultyTransport::random(proc.transport(), rng, 3, Duration::ZERO, &kinds);
        let store = Arc::new(MemStore::default());
        let client = run(client(Arc::new(link.clone()), store, |_| {}));
        let root = temp.path().join("task");
        let files = client.files(text(&root));
        let target = root.join("f.bin");
        let mut produced = vec![payload(&mut data, 1000)];
        fs::create_dir_all(&root).expect("root");
        fs::write(&target, &produced[0]).expect("first version");
        for round in 0..4 {
            let len = 2 * FILE_CHUNK + data.usize(0..FILE_CHUNK);
            let next = payload(&mut data, len);
            client.wait().await.expect("link");
            // A link cut under the stat skips the round's write.
            let Ok(info) = files.stat("f.bin").await else {
                continue;
            };
            produced.push(next.clone());
            let written = files.write("f.bin", &next, Some(&info.version)).await;
            let disk = fs::read(&target).expect("read");
            if written.is_ok() {
                assert!(disk == next, "round {round}: acknowledged but not on disk");
            }
            // A write cut by the link may still land after the error returned. Either way the
            // file is one whole payload this test produced.
            assert!(
                produced.contains(&disk),
                "round {round}: no written version, {} bytes: {written:?}",
                disk.len()
            );
            // An agent edits the file; the next write at the old version must conflict.
            let agent = payload(&mut data, 64);
            produced.push(agent.clone());
            fs::write(&target, &agent).expect("agent edit");
            let late = files.write("f.bin", b"late", Some(&info.version)).await;
            assert!(
                late.is_err(),
                "round {round}: a stale write replaced the edit"
            );
        }
        let fired = link.fired();
        wait_for(Duration::from_secs(10), "temp files to be gone", || {
            entries_of(&root) == 1
        })
        .await
        .expect("clean folder");
        let disk = fs::read(&target).expect("read");
        if let Ok((got, _)) = files.read("f.bin", 0).await {
            assert!(got == disk, "the final read differs from the file");
        }
        client.close().await;
        drop(proc);
        fired
    }

    /// A chunked write checks its condition again at the last chunk: an agent that wrote the file
    /// between the first and the last chunk wins, and the upload leaves nothing behind.
    #[test]
    fn files_chunked_recheck() {
        test(async || {
            let temp = tempfile::tempdir().expect("temp dir");
            let proc = Proc::new(&temp.path().join("runner"), Kind::Released)
                .await
                .expect("daemon");
            let root = temp.path().join("task");
            let target = root.join("f.txt");
            fs::create_dir_all(&root).expect("root");
            fs::write(&target, b"v1").expect("first version");
            let info = fs::metadata(&target).expect("stat");
            let mtime = i128::from(info.mtime()) * 1_000_000_000 + i128::from(info.mtime_nsec());
            let base = message::FileWrite {
                root: text(&root).to_owned(),
                path: "f.txt".to_owned(),
                upload: "u1".to_owned(),
                if_set: true,
                if_version: format!("{}-{mtime}", info.len()),
                ..message::FileWrite::default()
            };

            let cancel = CancellationToken::new();
            let dialed = proc.transport().dial(&cancel).await.expect("dial");
            let hello = message::Hello {
                proto: CURRENT_PROTO,
                min_proto: CURRENT_PROTO,
                ..message::Hello::default()
            };
            let (_, link) = client_handshake(dialed.link, hello)
                .await
                .expect("handshake");
            let (session, driver) = mux::Session::client(link, mux::Config::default());
            drive(driver, async {
                let mut stream = BufReader::new(session.open().expect("stream"));
                let mut send = async |chunk: message::FileWrite| -> Message {
                    write_frame(stream.get_mut(), &chunk.into())
                        .await
                        .expect("send");
                    read_frame(&mut stream).await.expect("reply")
                };
                let mut first = base.clone();
                first.data = b"new ".to_vec();
                let reply = send(first).await;
                assert!(matches!(reply, Message::FileDone(_)), "first: {reply:?}");
                fs::write(&target, b"agent edit").expect("agent edit");
                let mut last = base.clone();
                last.data = b"version".to_vec();
                last.offset = 4;
                last.last = true;
                let reply = send(last).await;
                assert!(
                    matches!(&reply, Message::Error(error) if error.code == CODE_VERSION),
                    "last chunk after an agent write: {reply:?}"
                );
                session.close();
            })
            .await;
            assert_eq!(fs::read(&target).expect("read"), b"agent edit");
            assert_eq!(entries_of(&root), 1, "a temp file was left behind");
            drop(proc);
        });
    }
}
