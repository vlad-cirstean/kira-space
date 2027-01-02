use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::PermissionsExt;

use kira_base::clock::SystemClock;
use kira_service::testkit;

use super::*;
use crate::lookup::LoginShell;

/// A caller that leaves does not fail the listing the others wait for.
#[test]
fn a_shared_listing_survives_a_cancelled_caller() {
    let bin = tempfile::tempdir().expect("temp dir");
    // The shell stands in for the login shell, so a profile cannot put a real CLI first on PATH.
    let script = "#!/bin/sh\n/bin/sleep 1\necho 'alpha: /usr/bin/alpha - ✓ Connected'\n";
    for name in ["claude", "shell"] {
        let path = bin.path().join(name);
        fs::write(&path, script).expect("write script");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).expect("chmod");
    }
    let env = vec![
        (OsString::from("PATH"), bin.path().as_os_str().to_owned()),
        (OsString::from("SHELL"), bin.path().join("shell").into()),
        (OsString::from("HOME"), bin.path().as_os_str().to_owned()),
    ];
    let service = Arc::new(AgentsService::new(Config {
        environ: Arc::new(move || env.clone()),
        shell: Arc::new(LoginShell),
        claude_system_paths: Vec::new(),
        opencode_system_paths: Vec::new(),
        clock: Arc::new(SystemClock),
        list_ttl: Duration::ZERO,
        presence_ttl: Duration::ZERO,
        current: Arc::new(String::new),
        installer: None,
    }));
    let (_backend, ctx) = testkit::start(vec![service.clone()]).expect("start");
    let dir = bin.path().to_path_buf();
    let (first, second) = testkit::wait(&ctx, async move {
        let claude = service.registry().get("claude").expect("claude");
        let cancel = CancellationToken::new();
        let never = CancellationToken::new();
        let leaving = async {
            tokio::time::sleep(Duration::from_millis(200)).await;
            cancel.cancel();
        };
        let (first, second, ()) = tokio::join!(
            service.user_servers(&cancel, claude.clone(), &dir),
            service.user_servers(&never, claude.clone(), &dir),
            leaving,
        );
        (first, second)
    })
    .expect("ran");
    assert!(first.is_err());
    let names: Vec<String> = second
        .expect("listed")
        .into_iter()
        .map(|s| s.name)
        .collect();
    assert_eq!(names, ["alpha"]);
}
