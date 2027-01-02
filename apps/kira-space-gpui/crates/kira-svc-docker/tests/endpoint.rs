//! Which engine is chosen, what the docker CLI is asked and what TLS material is refused.

#[cfg(test)]
mod cases {
    use std::fs;
    use std::os::unix::fs::PermissionsExt as _;
    use std::path::{Path, PathBuf};

    use kira_base::digest::sha256_hex;
    use kira_svc_docker::engine::{
        CliContext, Client, Env, Resolved, Target, list_contexts, resolve,
    };
    use serde_json::json;

    fn wait<T: Send + 'static>(work: impl Future<Output = T> + Send + 'static) -> T {
        let (_backend, ctx) = kira_service::testkit::start(Vec::new()).unwrap();
        kira_service::testkit::wait(&ctx, work).unwrap()
    }

    fn write(path: &Path, data: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, data).unwrap();
    }

    fn context_dir(home: &Path, kind: &str, name: &str) -> PathBuf {
        home.join(".docker/contexts")
            .join(kind)
            .join(sha256_hex(name.as_bytes()))
    }

    fn context(home: &Path, name: &str, host: &str) {
        let meta = json!({
            "Name": name,
            "Metadata": {"Description": format!("{name} desc")},
            "Endpoints": {"docker": {"Host": host}},
        });
        let path = context_dir(home, "meta", name).join("meta.json");
        write(&path, &meta.to_string());
    }

    /// A `docker` that answers with `script` and counts its runs in `runs`.
    fn cli(home: &Path, script: &str) -> Vec<PathBuf> {
        let path = home.join("docker");
        let log = home.join("runs");
        write(
            &path,
            &format!("#!/bin/sh\necho \"$*\" >> {}\n{script}\n", log.display()),
        );
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        vec![path]
    }

    fn runs(home: &Path) -> usize {
        fs::read_to_string(home.join("runs")).map_or(0, |text| text.lines().count())
    }

    fn at(home: &Path, vars: &[(&str, &str)]) -> Env {
        Env {
            vars: vars
                .iter()
                .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
                .collect(),
            home: home.to_owned(),
            default_socket: home.join("docker.sock"),
            docker_places: Vec::new(),
        }
    }

    async fn resolved(env: &Env, selected: &str) -> Resolved {
        resolve(env, selected, &CliContext::default())
            .await
            .unwrap()
    }

    /// Variables, selected context, and the host and source that win.
    type Case<'a> = (&'a [(&'a str, &'a str)], &'a str, &'a str, &'a str);

    fn chosen(found: &Resolved) -> (String, String) {
        (found.endpoint.host.clone(), found.endpoint.source.clone())
    }

    #[test]
    fn a_selection_beats_the_variables_which_beat_the_cli_context() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().to_owned();
        context(&home, "colima", "unix:///colima.sock");
        context(&home, "other", "unix:///other.sock");
        let places = cli(&home, "echo colima");
        wait(async move {
            let all = [
                ("DOCKER_HOST", "unix:///env.sock"),
                ("DOCKER_CONTEXT", "colima"),
            ];
            let socket = format!("unix://{}", home.join("docker.sock").display());
            let cases: [Case<'_>; 5] = [
                (&all, "other", "unix:///other.sock", "selected"),
                (
                    &[all[0], ("DOCKER_CONTEXT", "other")],
                    "",
                    "unix:///env.sock",
                    "env",
                ),
                (
                    &[("DOCKER_CONTEXT", "other")],
                    "",
                    "unix:///other.sock",
                    "context",
                ),
                (&[], "", "unix:///colima.sock", "context"),
                (&[], "default", &socket, "selected"),
            ];
            for (vars, selected, host, source) in cases {
                let env = Env {
                    docker_places: places.clone(),
                    ..at(&home, vars)
                };
                let found = resolved(&env, selected).await;
                assert_eq!(
                    chosen(&found),
                    (host.to_owned(), source.to_owned()),
                    "{vars:?}"
                );
            }
        });
    }

    #[test]
    fn without_a_default_socket_one_under_home_is_probed() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().to_owned();
        wait(async move {
            let env = at(&home, &[]);
            let fallback = format!("unix://{}", env.default_socket.display());
            let found = resolved(&env, "").await;
            assert_eq!(chosen(&found), (fallback, "default".to_owned()));
            let sock = home.join(".colima/default/docker.sock");
            write(&sock, "");
            let found = resolved(&env, "").await;
            let probed = format!("unix://{}", sock.display());
            assert_eq!(chosen(&found), (probed, "probe".to_owned()));
        });
    }

    #[test]
    fn a_remote_host_says_whether_it_is_secure() {
        wait(async {
            let home = Path::new("/nonexistent");
            let plain = resolved(&at(home, &[("DOCKER_HOST", "tcp://10.0.0.5:2375")]), "").await;
            assert!(plain.endpoint.remote && !plain.endpoint.secure);
            let env = at(home, &[("DOCKER_HOST", "ssh://user@example.com")]);
            let ssh = resolved(&env, "").await;
            assert!(ssh.endpoint.remote && ssh.endpoint.secure);
            assert!(matches!(ssh.target, Target::Ssh { .. }));
            let env = at(home, &[("DOCKER_HOST", "ssh://")]);
            assert!(resolve(&env, "", &CliContext::default()).await.is_err());
        });
    }

    #[test]
    fn material_that_is_no_certificate_is_refused_and_so_is_a_broken_context() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().to_owned();
        context(&home, "remote", "tcp://10.0.0.5:2376");
        let tls = context_dir(&home, "tls", "remote").join("docker/ca.pem");
        write(&tls, "not a pem");
        write(&home.join("certs/ca.pem"), "not a pem");
        write(
            &context_dir(&home, "meta", "bad").join("meta.json"),
            "{oops",
        );
        let (backend, ctx) = kira_service::testkit::start(Vec::new()).unwrap();
        let inner = ctx.clone();
        kira_service::testkit::wait(&ctx, async move {
            let certs = home.join("certs").display().to_string();
            let vars = [
                ("DOCKER_HOST", "tcp://10.0.0.5:2376"),
                ("DOCKER_CERT_PATH", certs.as_str()),
                ("DOCKER_TLS_VERIFY", "1"),
            ];
            for (env, selected) in [(at(&home, &[]), "remote"), (at(&home, &vars), "")] {
                let found = resolved(&env, selected).await;
                assert!(Client::connect(&inner, &env, found).await.is_err());
            }
            let env = at(&home, &[]);
            for name in ["missing", "bad"] {
                assert!(resolve(&env, name, &CliContext::default()).await.is_err());
            }
        })
        .unwrap();
        drop(backend);
    }

    #[test]
    fn contexts_are_listed_with_default_first_and_the_current_one_marked() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().to_owned();
        context(&home, "b", "unix:///b.sock");
        context(&home, "a", "unix:///a.sock");
        let places = cli(&home, "echo b");
        let list = wait(async move {
            let env = Env {
                docker_places: places,
                ..at(&home, &[])
            };
            list_contexts(&env, "", &CliContext::default())
                .await
                .unwrap()
        });
        let marked: Vec<(&str, bool)> = list.iter().map(|c| (c.name.as_str(), c.current)).collect();
        assert_eq!(marked, [("default", false), ("a", false), ("b", true)]);
    }

    #[test]
    fn the_cli_context_is_asked_once_until_it_is_forgotten() {
        for (script, want) in [("echo colima", "colima"), ("printf 'a\\nb\\n'", "")] {
            let dir = tempfile::tempdir().unwrap();
            let home = dir.path().to_owned();
            let env = Env {
                docker_places: cli(&home, script),
                ..at(&home, &[])
            };
            wait(async move {
                let cli = CliContext::default();
                for _ in 0..2 {
                    assert_eq!(cli.name(&env).await, want);
                }
                assert_eq!(runs(&home), 1);
                cli.forget();
                cli.name(&env).await;
                assert_eq!(runs(&home), 2);
            });
        }
    }

    #[test]
    fn a_failed_cli_is_asked_again_and_an_old_one_lists() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().to_owned();
        let flag = home.join("up");
        // `context show` fails as on an old CLI; `ls` fails until the flag file is there.
        let script = format!(
            "[ \"$2\" = ls ] && [ -e {} ] && echo remote && exit 0\nexit 1",
            flag.display()
        );
        let env = Env {
            docker_places: cli(&home, &script),
            ..at(&home, &[])
        };
        wait(async move {
            let cli = CliContext::default();
            for _ in 0..2 {
                assert_eq!(cli.name(&env).await, "");
            }
            assert_eq!(runs(&home), 4);
            write(&flag, "");
            assert_eq!(cli.name(&env).await, "remote");
            let asked = runs(&home);
            assert_eq!(cli.name(&env).await, "remote");
            assert_eq!(runs(&home), asked);
        });
    }
}
