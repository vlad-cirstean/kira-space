//! Real `git` through `kira-runner gitbridge`, against a listener that stands in for the app's.

#[cfg(test)]
mod harness;

#[cfg(test)]
mod cases {
    use std::ffi::OsString;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use std::time::Duration;

    use kira_process::socket::Listener;
    use kira_process::{Env, own_env};
    use kira_runner_client::drive;
    use kira_runner_proto::gitbridge::{
        Reply, Request, SOCKET_ENV, TOKEN_ENV, read_line, write_line,
    };
    use kira_runner_proto::{Service, relay};
    use kira_runner_testkit::program::built;
    use tokio::io::BufReader;
    use tokio::net::UnixStream;
    use tokio_util::sync::CancellationToken;

    use crate::harness::{capture, test};

    const GRACE: Duration = Duration::from_secs(5);
    const IDENT: [(&str, &str); 4] = [
        ("GIT_AUTHOR_NAME", "t"),
        ("GIT_AUTHOR_EMAIL", "t@t"),
        ("GIT_COMMITTER_NAME", "t"),
        ("GIT_COMMITTER_EMAIL", "t@t"),
    ];

    /// One connection: refuses a wrong token, else runs `git upload-pack` on `repo`.
    async fn answer(
        stream: UnixStream,
        cancel: CancellationToken,
        secret: Arc<str>,
        repo: PathBuf,
    ) {
        let mut stream = BufReader::new(stream);
        let request: Request = read_line(&mut stream).await.expect("request");
        if request.token != *secret {
            let refused = Reply {
                error: "refused".to_owned(),
                ..Reply::default()
            };
            write_line(&mut stream, &refused).await.expect("refusal");
            return;
        }
        assert_eq!(
            (
                request.host.as_str(),
                request.service.as_str(),
                request.repo.as_str()
            ),
            ("h1", "git-upload-pack", "r1")
        );
        let mut env = own_env();
        env.push(("GIT_PROTOCOL".into(), request.protocol.into()));
        let argv = vec!["git".into(), "upload-pack".into(), repo.into()];
        let (mut service, driver) = Service::start(&cancel, argv, env, Path::new("."), None, GRACE)
            .await
            .expect("upload-pack");
        drive(driver, async move {
            let ok = Reply {
                ok: true,
                ..Reply::default()
            };
            write_line(&mut stream, &ok).await.expect("reply");
            relay(&mut stream, &mut service, GRACE, &cancel)
                .await
                .expect("relay");
            service.close();
            service.wait().await.expect("upload-pack ends well");
        })
        .await;
    }

    async fn git(dir: &Path, env: &Env, args: &[&str]) -> (i32, String, String) {
        let argv: Vec<OsString> = ["git"].iter().chain(args).map(OsString::from).collect();
        capture(&argv, Some(dir), env.clone()).await
    }

    async fn ok(dir: &Path, env: &Env, args: &[&str]) -> String {
        let (code, out, err) = git(dir, env, args).await;
        assert_eq!(code, 0, "git {args:?}: {err}");
        out
    }

    async fn fetches_through_the_bridge() {
        let root = tempfile::tempdir().expect("root");
        let (source, into) = (root.path().join("source"), root.path().join("into"));
        // git splits the address at spaces and reads `%` as its escape.
        let folder = root.path().join("a folder 100%");
        for dir in [&source, &into, &folder] {
            fs::create_dir(dir).expect("folder");
        }
        let program = folder.join("kira-runner");
        fs::copy(built("suite-runner").expect("runner"), &program).expect("program");

        let mut env = own_env();
        env.extend(IDENT.map(|(key, value)| (key.into(), value.into())));
        ok(&source, &env, &["init", "-q", "-b", "main"]).await;
        ok(
            &source,
            &env,
            &["commit", "-q", "--allow-empty", "-m", "one"],
        )
        .await;
        ok(&into, &env, &["init", "-q", "--bare"]).await;

        let listener = Listener::bind("kira-gb-", 32).expect("bind");
        let secret: Arc<str> = listener.tokens().secret().into();
        let path = listener.path().to_path_buf();
        let escaped = program
            .to_str()
            .expect("a text path")
            .replace('%', "%%")
            .replace(' ', "% ");
        let url = format!("ext::{escaped} gitbridge h1 %S r1");
        let fetch = [
            "-c",
            "protocol.ext.allow=always",
            "fetch",
            &url,
            "refs/heads/main:refs/heads/main",
        ];
        let bridged = |token: &str| {
            let mut env = env.clone();
            env.push((SOCKET_ENV.into(), path.clone().into()));
            env.push((TOKEN_ENV.into(), token.into()));
            env
        };

        let stop = CancellationToken::new();
        let serving = listener.serve(stop.clone(), |stream, cancel| {
            answer(stream, cancel, secret.clone(), source.clone())
        });
        let asking = async {
            ok(&into, &bridged(&secret), &fetch).await;
            let (code, _, err) = git(&into, &bridged("planted-wrong-token"), &fetch).await;
            assert!(code != 0 && err.contains("gitbridge: refused"), "{err}");
            stop.cancel();
        };
        let (served, ()) = tokio::join!(serving, asking);
        served.expect("the listener ends");
        let tip = ok(&source, &env, &["rev-parse", "main"]).await;
        assert_eq!(ok(&into, &env, &["rev-parse", "main"]).await, tip);

        let run = async |args: &[&str]| {
            let argv: Vec<OsString> = std::iter::once(program.clone().into_os_string())
                .chain(args.iter().map(OsString::from))
                .collect();
            capture(&argv, None, env.clone()).await
        };
        let unset = run(&["gitbridge", "h1", "git-upload-pack", "r1"]).await;
        assert_eq!(
            unset,
            (
                1,
                String::new(),
                "gitbridge: not started by Kira".to_owned()
            )
        );
        let (code, _, err) = run(&["gitbridge", "h1"]).await;
        assert!(code == 2 && err.starts_with("usage:"), "{code}: {err}");
    }

    #[test]
    fn gitbridge() {
        test(fetches_through_the_bridge);
    }
}
