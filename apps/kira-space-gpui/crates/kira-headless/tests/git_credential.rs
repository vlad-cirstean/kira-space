//! Git's password prompt, from a real `git ls-remote` over HTTP to the window calls and back.

#[cfg(test)]
mod common;

#[cfg(test)]
mod cases {
    use std::fs;
    use std::io::{BufRead as _, BufReader, Write as _};
    use std::net::{TcpListener, TcpStream};
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use kira_backend::fake::FakeHost;
    use kira_backend::{Backend, CallError, StartOptions};
    use kira_wire::Json;
    use serde_json::json;

    use crate::common::{ask, program, within};

    use base64 as _;
    use futures_util as _;
    use jiff as _;
    use kira_assembly as _;
    use kira_base as _;
    use kira_service as _;
    use kira_svc_gitclient as _;
    use rusqlite as _;
    use rustix as _;
    use serde as _;
    use serde_path_to_error as _;
    use signal_hook as _;
    use tracing as _;

    const WAIT: Duration = Duration::from_secs(20);
    const SHA: &str = "0123456789012345678901234567890123456789";
    /// `user:secret`, made up.
    const LOGIN: &str = "Authorization: Basic dXNlcjpzZWNyZXQ=";

    /// A dumb HTTP git server with one branch that wants the made-up login.
    fn serve() -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/demo.git", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                std::thread::spawn(move || answer(stream));
            }
        });
        url
    }

    fn answer(mut stream: TcpStream) {
        let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
        let Some(Ok(request)) = lines.next() else {
            return;
        };
        let head: Vec<String> = lines
            .map_while(Result::ok)
            .take_while(|line| !line.is_empty())
            .collect();
        let (status, body) = if !head.iter().any(|line| line == LOGIN) {
            (
                "401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"demo\"",
                String::new(),
            )
        } else if request.contains("/info/refs") {
            ("200 OK", format!("{SHA}\trefs/heads/main\n"))
        } else {
            ("404 Not Found", String::new())
        };
        // A client that went away ends the exchange.
        write!(
            stream,
            "HTTP/1.1 {status}\r\nContent-Type: text/plain\r\nContent-Length: {}\r\n\
             Connection: close\r\n\r\n{body}",
            body.len()
        )
        .ok();
    }

    fn start(name: &str) -> Arc<dyn Backend> {
        let home = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("askpass-{}-{name}", std::process::id()));
        fs::create_dir_all(&home).unwrap();
        let mut options = StartOptions::new(program(), "test");
        options.envs = [
            ("KIRA_SPACE_HOME", home.clone()),
            ("HOME", home),
            ("GIT_CONFIG_GLOBAL", "/dev/null".into()),
            ("GIT_CONFIG_NOSYSTEM", "1".into()),
        ]
        .map(|(name, value)| (name.into(), value.into_os_string()))
        .into();
        options.host = Some(Arc::new(FakeHost::default()));
        kira_backend::start(options).unwrap()
    }

    /// The prompt waiting, once there is one whose text starts with `starts`.
    fn pending(backend: &Arc<dyn Backend>, starts: &str) -> Json {
        let until = Instant::now() + WAIT;
        loop {
            let list = ask(backend, "GitCredentialService.Pending", json!([])).unwrap();
            let found = list
                .as_array()
                .unwrap()
                .iter()
                .find(|prompt| prompt["prompt"].as_str().unwrap().starts_with(starts));
            if let Some(prompt) = found {
                return prompt.clone();
            }
            assert!(Instant::now() < until, "no {starts} prompt: {list}");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn none_pending(backend: &Arc<dyn Backend>) {
        let until = Instant::now() + WAIT;
        while ask(backend, "GitCredentialService.Pending", json!([])) != Ok(json!([])) {
            assert!(Instant::now() < until, "a prompt stayed");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn provide(backend: &Arc<dyn Backend>, prompt: &Json, secret: Option<&str>) -> Json {
        let args = json!([{ "requestId": prompt["requestId"], "secret": secret }]);
        ask(backend, "GitCredentialService.Provide", args).unwrap()
    }

    fn ls_remote(
        backend: &Arc<dyn Backend>,
        url: &str,
    ) -> impl FnOnce() -> Result<Json, CallError> + Send + 'static {
        let call = backend.call_raw("RustTest.LsRemote", json!([url]));
        move || call.wait_blocking()
    }

    #[test]
    fn a_login_answered_in_the_window_reaches_git() {
        let backend = start("login");
        let url = serve();
        let listed = std::thread::spawn(ls_remote(&backend, &url));

        let user = pending(&backend, "Username");
        assert_eq!(user["masked"], json!(false));
        assert_eq!(user["repoLabel"], json!("demo"));
        assert_eq!(user["source"], json!("headless"));
        assert_eq!(provide(&backend, &user, Some("user")), json!(true));
        assert_eq!(provide(&backend, &user, Some("user")), json!(false));
        let password = pending(&backend, "Password");
        assert_eq!(password["masked"], json!(true));
        assert_eq!(provide(&backend, &password, Some("secret")), json!(true));

        let out = within(move || listed.join().unwrap()).unwrap();
        assert!(out.as_str().unwrap().contains(SHA), "{out}");
        none_pending(&backend);
        backend.shutdown();
    }

    #[test]
    fn a_dismissed_prompt_fails_git() {
        let backend = start("dismissed");
        let url = serve();
        let listed = std::thread::spawn(ls_remote(&backend, &url));

        let user = pending(&backend, "Username");
        assert_eq!(provide(&backend, &user, None), json!(true));

        assert!(within(move || listed.join().unwrap()).is_err());
        none_pending(&backend);
        backend.shutdown();
    }

    #[test]
    fn a_cancelled_call_withdraws_its_prompt() {
        let backend = start("cancelled");
        let url = serve();
        let call = backend.call_raw("RustTest.LsRemote", json!([url]));

        let user = pending(&backend, "Username");
        drop(call);

        none_pending(&backend);
        assert_eq!(provide(&backend, &user, Some("user")), json!(false));
        backend.shutdown();
    }
}
