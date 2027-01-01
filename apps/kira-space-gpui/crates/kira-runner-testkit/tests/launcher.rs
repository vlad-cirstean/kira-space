//! The local launcher with the released program.

#[cfg(test)]
mod harness;

#[cfg(test)]
mod cases {
    use std::fs;
    use std::os::unix::fs::PermissionsExt as _;
    use std::time::Duration;

    use kira_runner_client::{Conn, Launcher, drive};
    use kira_runner_testkit::client::{options, wait_for};
    use kira_runner_testkit::proc::{daemon_pid, stop};
    use kira_runner_testkit::program::{Kind, runner};
    use tokio_util::sync::CancellationToken;

    use super::harness::test;

    /// Install is atomic and idempotent, the transport starts a daemon from the installed copy,
    /// `versions` sees it run, and `gc` removes only idle folders that are not kept.
    #[test]
    fn launcher_install_start_gc() {
        test(async || {
            let home = tempfile::tempdir().expect("home");
            let launcher = Launcher {
                home: home.path().to_owned(),
                version: "v1".to_owned(),
                source: runner(Kind::Released).await.unwrap(),
                options: options(),
            };
            let exe = launcher.install().unwrap();
            let installed = fs::metadata(&exe).unwrap();
            assert_eq!(installed.permissions().mode() & 0o777, 0o700);
            launcher.install().unwrap();
            let again = fs::metadata(&exe).unwrap();
            assert_eq!(
                again.modified().unwrap(),
                installed.modified().unwrap(),
                "a matching program was rewritten"
            );

            let state = launcher.dir("v1");
            let cancel = CancellationToken::new();
            let transport = launcher.transport(std::future::ready(Ok(exe)));
            let (conn, driver) = Conn::dial(&cancel, &transport, options()).await.unwrap();
            let version = drive(driver, async move {
                let version = conn.info().runner_version.clone();
                conn.close();
                version
            })
            .await;
            assert!(!version.is_empty());

            for name in ["v0", "v-keep"] {
                fs::create_dir_all(launcher.dir(name)).unwrap();
            }
            let versions = launcher.versions(&cancel).await.unwrap();
            assert_eq!(versions.len(), 3, "{versions:?}");
            for found in &versions {
                let running = found.version == "v1";
                assert_eq!(found.running, running, "{found:?}");
                assert_eq!(found.info.is_some(), running, "{found:?}");
            }
            // The running one is not kept, so only the held lock spares it.
            let removed = launcher.gc(&["v-keep"]).unwrap();
            assert_eq!(removed, ["v0"]);
            assert!(state.is_dir());

            let pid = daemon_pid(&state).expect("pid");
            stop(&state);
            wait_for(Duration::from_secs(10), "the daemon to be gone", || {
                !std::path::Path::new(&format!("/proc/{pid}/exe")).exists()
            })
            .await
            .unwrap();
        });
    }
}
