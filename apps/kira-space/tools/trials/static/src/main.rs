//! What the runner needs from the system and nothing else, to link statically.
//!
//! `trial-static` runs every check and prints one `ok` or `FAIL` line each.
//! `trial-static alloc` prints the seconds of the allocation loop.

use std::fs::File;
use std::process::ExitCode;
use std::time::Instant;

use serde::{Deserialize, Serialize};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, Users};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::UnixStream;

// musl's own allocator takes a process-wide lock.
#[cfg(feature = "mimalloc")]
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

#[derive(Serialize, Deserialize, PartialEq, Debug)]
struct Record {
    seq: u64,
    name: String,
    data: Vec<u8>,
}

type Check = Result<String, String>;

fn text(e: impl std::fmt::Display) -> String {
    e.to_string()
}

async fn peer_credentials() -> Check {
    let (mut a, mut b) = UnixStream::pair().map_err(text)?;
    a.write_all(b"x").await.map_err(text)?;
    let mut byte = [0u8];
    b.read_exact(&mut byte).await.map_err(text)?;
    let uid = b.peer_cred().map_err(text)?.uid();
    let own = rustix::process::getuid().as_raw();
    if uid != own {
        return Err(format!("peer uid {uid}, own {own}"));
    }
    Ok(format!("uid {uid}"))
}

async fn pty_child() -> Check {
    let (mut pty, pts) = pty_process::open().map_err(text)?;
    pty.resize(pty_process::Size::new(30, 100)).map_err(text)?;
    let mut child = pty_process::Command::new("/bin/sh")
        .args(["-c", "stty size"])
        .spawn(pts)
        .map_err(text)?;
    let mut out = Vec::new();
    // Linux reports EIO once the last writer is gone.
    let mut buf = [0u8; 256];
    while let Ok(n) = pty.read(&mut buf).await {
        if n == 0 {
            break;
        }
        out.extend_from_slice(&buf[..n]);
    }
    child.wait().await.map_err(text)?;
    let out = String::from_utf8_lossy(&out).trim().to_owned();
    if out != "30 100" {
        return Err(format!("stty said {out:?}"));
    }
    Ok(out)
}

fn file_lock() -> Check {
    let path = std::env::temp_dir().join(format!("trial-static-{}.lock", std::process::id()));
    let first = File::create(&path).map_err(text)?;
    let second = File::open(&path).map_err(text)?;
    first.try_lock().map_err(text)?;
    let refused = second.try_lock().is_err();
    drop(first);
    let taken = second.try_lock().is_ok();
    std::fs::remove_file(&path).map_err(text)?;
    if !refused || !taken {
        return Err(format!("refused {refused}, taken after unlock {taken}"));
    }
    Ok("exclusive".to_owned())
}

fn start_time() -> Check {
    let pid = Pid::from_u32(std::process::id());
    let read = || {
        let mut system = System::new().ok()?;
        system.refresh_processes_specifics(
            ProcessesToUpdate::Some(&[pid]),
            true,
            ProcessRefreshKind::nothing(),
        );
        system.process(pid).map(|p| p.start_time())
    };
    match (read(), read()) {
        (Some(a), Some(b)) if a == b && a > 0 => Ok(format!("{a}")),
        other => Err(format!("{other:?}")),
    }
}

fn cbor() -> Check {
    let record = Record {
        seq: 7,
        name: "attach".to_owned(),
        data: vec![0, 1, 2, 255],
    };
    let mut bytes = Vec::new();
    ciborium::into_writer(&record, &mut bytes).map_err(text)?;
    let back: Record = ciborium::from_reader(bytes.as_slice()).map_err(text)?;
    if back != record {
        return Err(format!("{back:?}"));
    }
    Ok(format!("{} bytes", bytes.len()))
}

fn user_lookup() -> Check {
    let uid = rustix::process::getuid().as_raw();
    let users = Users::new_with_refreshed_list().map_err(text)?;
    users
        .iter()
        .find(|u| **u.id() == uid)
        .map(|u| u.name().to_owned())
        .ok_or_else(|| format!("no account for uid {uid}"))
}

/// Many short-lived buffers of mixed size across threads, as a server moving output does.
fn allocate() -> f64 {
    let start = Instant::now();
    std::thread::scope(|scope| {
        for t in 0..4usize {
            scope.spawn(move || {
                let mut keep: Vec<Vec<u8>> = (0..1024).map(|_| Vec::new()).collect();
                for i in 0..2_000_000usize {
                    let size = 16 + (i.wrapping_mul(2_654_435_761) >> 7) % (8192 + t);
                    let mut v = Vec::with_capacity(size);
                    v.push(i as u8);
                    keep[i % 1024] = std::hint::black_box(v);
                }
            });
        }
    });
    start.elapsed().as_secs_f64()
}

#[tokio::main]
async fn main() -> ExitCode {
    if std::env::args().nth(1).as_deref() == Some("alloc") {
        println!("{:.3}", allocate());
        return ExitCode::SUCCESS;
    }
    let checks = [
        ("peer credentials", peer_credentials().await),
        ("pty child", pty_child().await),
        ("file lock", file_lock()),
        ("start time", start_time()),
        ("cbor", cbor()),
        ("user lookup", user_lookup()),
    ];
    let mut failed = false;
    for (name, result) in checks {
        match result {
            Ok(detail) => println!("ok {name}: {detail}"),
            Err(why) => {
                failed = true;
                println!("FAIL {name}: {why}");
            }
        }
    }
    if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
