//! Every call the Go module makes, on the local engine and over dial-stdio.

mod common {
    pub mod engine;
    pub mod run;
    pub mod socket;
    pub mod tmp;
}

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use bollard::container::LogOutput;
use bollard::exec::{CreateExecOptions, ResizeExecOptions, StartExecOptions, StartExecResults};
use bollard::models::{
    ContainerUpdateBody, NetworkConnectRequest, NetworkCreateRequest, NetworkDisconnectRequest,
    VolumeCreateRequest,
};
use bollard::query_parameters::{
    DataUsageOptionsBuilder, EventsOptionsBuilder, InspectContainerOptionsBuilder,
    ListContainersOptionsBuilder, ListImagesOptionsBuilder, ListNetworksOptionsBuilder,
    ListVolumesOptionsBuilder, LogsOptionsBuilder, RenameContainerOptionsBuilder,
    StatsOptionsBuilder, UploadToContainerOptionsBuilder,
};
use common::engine::{IMAGE, local, remove, start};
use common::tmp::tmp;
use futures_util::StreamExt as _;
use tokio::io::AsyncWriteExt as _;
use trial_docker::{Endpoint, Engine};

/// `ssh` for the dial-stdio route: drops the ssh flags and destination, runs the rest here.
fn stand_in_ssh(dir: &Path) -> PathBuf {
    use std::os::unix::fs::PermissionsExt as _;
    let path = dir.join("ssh");
    std::fs::write(
        &path,
        "#!/bin/sh\nwhile [ \"$1\" != -- ]; do shift; done\nshift 2\nexec \"$@\"\n",
    )
    .expect("write");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).expect("chmod");
    path
}

fn ssh(dir: &Path) -> Endpoint {
    Endpoint::Ssh {
        program: stand_in_ssh(dir),
        destination: "trial@stand-in".into(),
    }
}

async fn every_call(engine: &Engine, tag: &str) {
    let d = &engine.docker;
    let since = std::time::UNIX_EPOCH.elapsed().expect("clock").as_secs() - 1;
    let name = start(
        engine,
        &format!("calls-{tag}"),
        &["sh", "-c", "echo out; echo err >&2; sleep 600"],
    )
    .await;

    let listed = d
        .list_containers(Some(
            ListContainersOptionsBuilder::default().all(true).build(),
        ))
        .await
        .expect("list");
    assert!(listed.iter().any(|c| {
        c.names
            .as_ref()
            .is_some_and(|n| n.iter().any(|n| n.ends_with(&name)))
    }));
    let inspect = d
        .inspect_container(
            &name,
            Some(InspectContainerOptionsBuilder::default().size(true).build()),
        )
        .await
        .expect("inspect");
    assert!(inspect.size_root_fs.is_some());

    let logs: Vec<_> = d
        .logs(
            &name,
            Some(
                LogsOptionsBuilder::default()
                    .stdout(true)
                    .stderr(true)
                    .tail("all")
                    .timestamps(true)
                    .build(),
            ),
        )
        .map(|l| l.expect("log"))
        .collect()
        .await;
    assert!(logs.iter().any(|l| matches!(l, LogOutput::StdOut { .. })));
    assert!(logs.iter().any(|l| matches!(l, LogOutput::StdErr { .. })));

    let mut stats = d.stats(
        &name,
        Some(StatsOptionsBuilder::default().stream(true).build()),
    );
    for _ in 0..2 {
        assert!(
            stats
                .next()
                .await
                .expect("stats")
                .expect("stats")
                .memory_stats
                .is_some()
        );
    }
    drop(stats);

    d.update_container(
        &name,
        ContainerUpdateBody {
            memory: Some(256 << 20),
            memory_swap: Some(512 << 20),
            ..Default::default()
        },
    )
    .await
    .expect("update");
    let renamed = format!("{name}-b");
    d.rename_container(
        &name,
        RenameContainerOptionsBuilder::default()
            .name(&renamed)
            .build(),
    )
    .await
    .expect("rename");

    let net = format!("{renamed}-net");
    d.create_network(NetworkCreateRequest {
        name: net.clone(),
        ..Default::default()
    })
    .await
    .expect("network create");
    d.connect_network(
        &net,
        NetworkConnectRequest {
            container: renamed.clone(),
            ..Default::default()
        },
    )
    .await
    .expect("connect");
    d.disconnect_network(
        &net,
        NetworkDisconnectRequest {
            container: renamed.clone(),
            ..Default::default()
        },
    )
    .await
    .expect("disconnect");
    assert!(
        !d.list_networks(Some(ListNetworksOptionsBuilder::default().build()))
            .await
            .expect("networks")
            .is_empty()
    );
    d.inspect_network(&net, None)
        .await
        .expect("network inspect");
    d.remove_network(&net).await.expect("network remove");

    let vol = format!("{renamed}-vol");
    d.create_volume(VolumeCreateRequest {
        name: Some(vol.clone()),
        ..Default::default()
    })
    .await
    .expect("volume create");
    d.list_volumes(Some(ListVolumesOptionsBuilder::default().build()))
        .await
        .expect("volumes");
    d.inspect_volume(&vol).await.expect("volume inspect");
    d.remove_volume(&vol, None::<bollard::query_parameters::RemoveVolumeOptions>)
        .await
        .expect("volume remove");

    d.list_images(Some(ListImagesOptionsBuilder::default().build()))
        .await
        .expect("images");
    d.inspect_image(
        IMAGE,
        None::<bollard::query_parameters::InspectImageOptions>,
    )
    .await
    .expect("image inspect");
    // The inspect view shows the engine's own JSON.
    let (status, raw) = engine
        .raw_get(&format!("/images/{IMAGE}/json"))
        .await
        .expect("raw");
    assert!(status == 200 && raw.starts_with(b"{"));
    let usage = d
        .df(Some(
            DataUsageOptionsBuilder::default().verbose(true).build(),
        ))
        .await
        .expect("df");
    assert!(usage.image_usage.is_some() && usage.container_usage.is_some());
    d.ping().await.expect("ping");
    d.info().await.expect("info");

    // Archive upload, as the runner install does it.
    let dir = tmp(&format!("tar-{tag}"));
    std::fs::write(dir.join("runner"), "bytes\n").expect("write");
    common::run::run("tar", &["-cf", "a.tar", "runner"], &dir);
    let tar = std::fs::read(dir.join("a.tar")).expect("tar");
    d.upload_to_container(
        &renamed,
        Some(
            UploadToContainerOptionsBuilder::default()
                .path("/tmp")
                .build(),
        ),
        bollard::body_full(tar.into()),
    )
    .await
    .expect("upload");
    let (out, _, code) = exec(engine, &renamed, &["cat", "/tmp/runner"]).await;
    assert_eq!((out.as_str(), code), ("bytes\n", 0));

    d.stop_container(
        &renamed,
        None::<bollard::query_parameters::StopContainerOptions>,
    )
    .await
    .expect("stop");
    d.restart_container(
        &renamed,
        None::<bollard::query_parameters::RestartContainerOptions>,
    )
    .await
    .expect("restart");

    let filters: HashMap<String, Vec<String>> = [(
        "type".to_owned(),
        ["container", "image", "volume", "network"]
            .map(str::to_owned)
            .to_vec(),
    )]
    .into();
    let mut events = d.events(Some(
        EventsOptionsBuilder::default()
            .since(&since.to_string())
            .filters(&filters)
            .build(),
    ));
    let first = tokio::time::timeout(Duration::from_secs(5), events.next())
        .await
        .expect("event in time")
        .expect("event")
        .expect("event");
    assert!(first.action.is_some());
    drop(events);

    remove(engine, &renamed).await;
}

/// Non-terminal exec: stdout, stderr, exit code.
async fn exec(engine: &Engine, container: &str, cmd: &[&str]) -> (String, String, i64) {
    let d = &engine.docker;
    let id = d
        .create_exec(
            container,
            CreateExecOptions {
                attach_stdout: Some(true),
                attach_stderr: Some(true),
                cmd: Some(cmd.to_vec()),
                ..Default::default()
            },
        )
        .await
        .expect("create exec")
        .id;
    let StartExecResults::Attached { mut output, .. } =
        d.start_exec(&id, None).await.expect("start exec")
    else {
        panic!("detached");
    };
    let (mut out, mut err) = (Vec::new(), Vec::new());
    while let Some(item) = output.next().await {
        match item.expect("output") {
            LogOutput::StdErr { message } => err.extend_from_slice(&message),
            other => out.extend_from_slice(&other.into_bytes()),
        }
    }
    let code = d.inspect_exec(&id).await.expect("inspect exec").exit_code;
    (
        String::from_utf8_lossy(&out).into_owned(),
        String::from_utf8_lossy(&err).into_owned(),
        code.expect("exit code"),
    )
}

async fn exec_rules(engine: &Engine, tag: &str) {
    let d = &engine.docker;
    let name = start(engine, &format!("exec-{tag}"), &["sleep", "600"]).await;

    let (out, err, code) = exec(engine, &name, &["sh", "-c", "echo o; echo e >&2; exit 7"]).await;
    assert_eq!((out.as_str(), err.as_str(), code), ("o\n", "e\n", 7));

    for tty in [true, false] {
        let script = if tty {
            "stty -echo; read line; echo got:$line; read line; stty size; read line; sleep 1; echo late; exit 5"
        } else {
            "cat; echo after-eof; exit 3"
        };
        let id = d
            .create_exec(
                &name,
                CreateExecOptions {
                    attach_stdin: Some(true),
                    attach_stdout: Some(true),
                    attach_stderr: Some(true),
                    tty: Some(tty),
                    cmd: Some(vec!["sh", "-c", script]),
                    ..Default::default()
                },
            )
            .await
            .expect("create exec")
            .id;
        let StartExecResults::Attached {
            mut output,
            mut input,
        } = d
            .start_exec(
                &id,
                Some(StartExecOptions {
                    tty,
                    ..Default::default()
                }),
            )
            .await
            .expect("start exec")
        else {
            panic!("detached");
        };
        input.write_all(b"hello\n").await.expect("write");
        let mut seen = String::new();
        let marker = if tty { "got:hello" } else { "hello" };
        while !seen.contains(marker) {
            let item = output.next().await.expect("open").expect("output");
            seen.push_str(&String::from_utf8_lossy(&item.into_bytes()));
        }
        if tty {
            d.resize_exec(
                &id,
                ResizeExecOptions {
                    height: 33,
                    width: 101,
                },
            )
            .await
            .expect("resize");
            input.write_all(b"go\n").await.expect("write");
        }
        if tty {
            while !seen.contains("33 101") {
                let item = output.next().await.expect("open").expect("output");
                seen.push_str(&String::from_utf8_lossy(&item.into_bytes()));
            }
            input.write_all(b"end\n").await.expect("write");
        }
        // Half-close of input with output still arriving.
        input.shutdown().await.expect("shutdown");
        let rest = tokio::time::timeout(Duration::from_secs(10), async {
            while let Some(item) = output.next().await {
                seen.push_str(&String::from_utf8_lossy(
                    &item.expect("output").into_bytes(),
                ));
            }
        })
        .await;
        assert!(
            rest.is_ok(),
            "{tag} tty={tty}: no end after half-close: {seen:?}"
        );
        // With a terminal the engine ends the output at the half-close, as it does for Go's
        // client; without one the output goes on to the end.
        assert_eq!(
            seen.contains("after-eof"),
            !tty,
            "{tag} tty={tty}: {seen:?}"
        );
        assert!(!seen.contains("late"), "{tag} tty={tty}: {seen:?}");
        let mut code = None;
        for _ in 0..50 {
            let state = d.inspect_exec(&id).await.expect("inspect");
            if state.running == Some(false) {
                code = state.exit_code;
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        assert_eq!(code, Some(if tty { 5 } else { 3 }), "{tag} tty={tty}");
    }
    remove(engine, &name).await;
}

fn children() -> usize {
    let me = std::process::id().to_string();
    std::fs::read_dir("/proc")
        .expect("proc")
        .filter_map(|e| std::fs::read_to_string(e.ok()?.path().join("stat")).ok())
        .filter(|stat| {
            // "pid (comm) state ppid"
            stat.rsplit(')')
                .next()
                .and_then(|rest| rest.split_whitespace().nth(1))
                == Some(me.as_str())
        })
        .count()
}

#[tokio::test(flavor = "multi_thread")]
async fn calls_on_the_local_engine() {
    let engine = local().await;
    println!("negotiated API {}", engine.version());
    every_call(&engine, "unix").await;
    exec_rules(&engine, "unix").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn calls_over_dial_stdio() {
    let dir = tmp("ssh");
    {
        let engine = Engine::connect(ssh(&dir)).await.expect("dial-stdio");
        every_call(&engine, "ssh").await;
        exec_rules(&engine, "ssh").await;

        let start = Instant::now();
        let mut set = tokio::task::JoinSet::new();
        for _ in 0..20 {
            let d = engine.docker.clone();
            set.spawn(async move { d.version().await.map(drop) });
        }
        while let Some(done) = set.join_next().await {
            done.expect("join").expect("parallel call");
        }
        println!("20 parallel calls over dial-stdio: {:?}", start.elapsed());
    }
    // The other test in this binary starts no process but `tar`, which is waited for.
    let mut left = children();
    for _ in 0..50 {
        if left == 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
        left = children();
    }
    assert_eq!(left, 0, "child processes left");
}
