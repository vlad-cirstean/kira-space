// Each test binary uses its own part.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::Command;

use bollard::models::ContainerCreateBody;
use bollard::query_parameters::{CreateContainerOptionsBuilder, RemoveContainerOptionsBuilder};
use trial_docker::{Endpoint, Engine};

pub const IMAGE: &str = "mirror.gcr.io/library/alpine:3.20";
pub const SOCKET: &str = "/var/run/docker.sock";

pub fn tmp(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

pub async fn local() -> Engine {
    Engine::connect(Endpoint::Unix(SOCKET.into()))
        .await
        .expect("engine")
}

/// `ssh` for the dial-stdio route: drops the ssh flags and destination, runs the rest here.
pub fn stand_in_ssh(dir: &Path) -> PathBuf {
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

pub fn ssh(dir: &Path) -> Endpoint {
    Endpoint::Ssh {
        program: stand_in_ssh(dir),
        destination: "trial@stand-in".into(),
    }
}

pub fn run(program: &str, args: &[&str], dir: &Path) {
    let out = Command::new(program)
        .args(args)
        .current_dir(dir)
        .output()
        .expect(program);
    assert!(
        out.status.success(),
        "{program} {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

pub async fn start(engine: &Engine, name: &str, cmd: &[&str]) -> String {
    let name = format!("kira-trial-{}-{name}", std::process::id());
    let body = ContainerCreateBody {
        image: Some(IMAGE.into()),
        cmd: Some(cmd.iter().map(|s| (*s).to_owned()).collect()),
        labels: Some([("kira.trial".to_owned(), "p1006".to_owned())].into()),
        ..Default::default()
    };
    engine
        .docker
        .create_container(
            Some(CreateContainerOptionsBuilder::default().name(&name).build()),
            body,
        )
        .await
        .expect("create");
    engine
        .docker
        .start_container(&name, None)
        .await
        .expect("start");
    name
}

pub async fn remove(engine: &Engine, name: &str) {
    engine
        .docker
        .remove_container(
            name,
            Some(RemoveContainerOptionsBuilder::default().force(true).build()),
        )
        .await
        .expect("remove");
}
