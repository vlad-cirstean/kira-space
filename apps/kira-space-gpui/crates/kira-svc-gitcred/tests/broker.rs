//! The broker with the helper run in process against it, over the real socket.

#![cfg(test)]

use std::ffi::OsString;
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::future::BoxFuture;
use kira_process::run::Env;
use kira_svc_gitcred::{
    Answer, Broker, Options, Prompter, Request, derive_masked, run_helper, should_interpose,
};
use tokio::sync::{Notify, oneshot};
use tokio_util::sync::CancellationToken;

enum Behaviour {
    Answer(&'static str),
    Dismiss,
    /// Ends only when the owning connection of the prompter dies.
    Block,
}

struct Fake {
    behaviour: Behaviour,
    asked: Mutex<Option<Request>>,
    connection_lost: Notify,
    started: Notify,
}

impl Fake {
    fn new(behaviour: Behaviour) -> Arc<Self> {
        Arc::new(Self {
            behaviour,
            asked: Mutex::default(),
            connection_lost: Notify::new(),
            started: Notify::new(),
        })
    }

    fn asked(&self) -> Option<Request> {
        self.asked.lock().expect("lock").clone()
    }
}

impl Prompter for Fake {
    fn ask(&self, request: Request) -> BoxFuture<'_, Option<Answer>> {
        *self.asked.lock().expect("lock") = Some(request);
        self.started.notify_one();
        Box::pin(async move {
            match self.behaviour {
                Behaviour::Answer(text) => Some(Answer::new(text.to_owned())),
                Behaviour::Dismiss => None,
                Behaviour::Block => {
                    self.connection_lost.notified().await;
                    None
                }
            }
        })
    }
}

/// Serves `broker` while `test` runs.
async fn serving<T>(options: Options, test: impl AsyncFnOnce(Arc<Broker>) -> T) -> T {
    let (broker, server) = Broker::bind(options).expect("bind");
    let stop = CancellationToken::new();
    let run = async {
        let out = test(broker).await;
        stop.cancel();
        out
    };
    let (served, out) = tokio::join!(server.serve(stop.clone()), run);
    served.expect("serve");
    out
}

fn options(timeout: Duration) -> Options {
    Options {
        timeout: Some(timeout),
        helper: vec!["/bin/false".into()],
    }
}

/// Runs the helper on a thread of its own, as git runs it: another program.
async fn helper(env: Env, prompt: &str) -> (String, u8) {
    let (done, result) = oneshot::channel();
    let prompt = OsString::from(prompt);
    std::thread::spawn(move || {
        let mut out = Vec::new();
        let var = |name: &str| {
            env.iter()
                .rev()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.clone())
        };
        let code = run_helper(&[prompt], var, &mut out);
        done.send((String::from_utf8(out).expect("utf-8"), code))
    });
    result.await.expect("helper")
}

async fn prompted(
    timeout: Duration,
    fake: Arc<Fake>,
    extra: &[(&str, &str)],
    prompt: &str,
) -> (String, u8) {
    serving(options(timeout), async |broker| {
        let operation = broker
            .operation(CancellationToken::new(), fake)
            .expect("operation");
        let mut env = broker.env();
        env.extend(operation.env());
        env.extend(extra.iter().map(|(k, v)| (k.into(), v.into())));
        helper(env, prompt).await
    })
    .await
}

const LONG: Duration = Duration::from_secs(30);

#[tokio::test]
async fn an_answer_reaches_git_as_stdout() {
    let fake = Fake::new(Behaviour::Answer("s3cr3t"));
    let got = prompted(
        LONG,
        fake.clone(),
        &[],
        "Password for 'https://a@example.com': ",
    )
    .await;
    assert_eq!(got, ("s3cr3t\n".to_owned(), 0));
    let asked = fake.asked().expect("asked");
    assert!(asked.masked && !asked.confirm);
}

#[tokio::test]
async fn a_dismissal_exits_non_zero() {
    let fake = Fake::new(Behaviour::Dismiss);
    let got = prompted(LONG, fake, &[], "Username for 'https://example.com': ").await;
    assert_eq!(got, (String::new(), 1));
}

#[tokio::test]
async fn prompt_none_never_contacts_the_broker() {
    let fake = Fake::new(Behaviour::Answer("unused"));
    let extra = [("SSH_ASKPASS_PROMPT", "none")];
    let got = prompted(LONG, fake.clone(), &extra, "Confirm user presence").await;
    assert_eq!(got, (String::new(), 0));
    assert!(fake.asked().is_none());
}

#[tokio::test]
async fn prompt_confirm_answers_by_exit_code_and_prints_nothing() {
    let extra = [("SSH_ASKPASS_PROMPT", "confirm")];
    let fake = Fake::new(Behaviour::Answer("yes"));
    let got = prompted(LONG, fake.clone(), &extra, "Allow user@host?").await;
    assert_eq!(got, (String::new(), 0));
    let asked = fake.asked().expect("asked");
    assert!(asked.confirm && !asked.masked);

    let fake = Fake::new(Behaviour::Dismiss);
    let got = prompted(LONG, fake, &extra, "Allow user@host?").await;
    assert_eq!(got.1, 1);
}

#[tokio::test]
async fn the_broker_timeout_ends_the_wait() {
    let fake = Fake::new(Behaviour::Block);
    let wait = prompted(Duration::from_millis(100), fake, &[], "Password: ");
    let got = tokio::time::timeout(Duration::from_secs(3), wait).await;
    assert_eq!(got.expect("ended").1, 1);
}

#[tokio::test]
async fn a_dead_owning_connection_ends_the_wait() {
    let fake = Fake::new(Behaviour::Block);
    let lose = async {
        fake.started.notified().await;
        fake.connection_lost.notify_one();
    };
    let wait = prompted(LONG, fake.clone(), &[], "Password: ");
    let (got, ()) =
        tokio::time::timeout(Duration::from_secs(3), async { tokio::join!(wait, lose) })
            .await
            .expect("ended");
    assert_eq!(got.1, 1);
}

#[tokio::test]
async fn an_operation_cancel_ends_the_wait() {
    let fake = Fake::new(Behaviour::Block);
    let got = serving(options(LONG), async |broker| {
        let cancel = CancellationToken::new();
        let operation = broker
            .operation(cancel.clone(), fake.clone())
            .expect("operation");
        let mut env = broker.env();
        env.extend(operation.env());
        let stop = async {
            fake.started.notified().await;
            cancel.cancel();
        };
        tokio::time::timeout(Duration::from_secs(3), async {
            tokio::join!(helper(env, "Password: "), stop).0
        })
        .await
        .expect("ended")
    })
    .await;
    assert_eq!(got.1, 1);
}

fn value(env: &Env, name: &str) -> String {
    let (_, value) = env.iter().find(|(key, _)| key == name).expect(name);
    value.to_str().expect("utf-8").to_owned()
}

/// One raw request line, the reply line back.
async fn request(socket: String, token: String, op_id: String) -> String {
    let (done, result) = oneshot::channel();
    std::thread::spawn(move || {
        let mut stream = UnixStream::connect(socket).expect("dial");
        let line = serde_json::json!({"token": token, "opId": op_id, "prompt": "Password: "});
        writeln!(stream, "{line}").expect("write");
        let mut reply = String::new();
        BufReader::new(stream).read_line(&mut reply).expect("read");
        done.send(reply)
    });
    result.await.expect("reply")
}

#[tokio::test]
async fn a_wrong_token_is_refused() {
    let fake = Fake::new(Behaviour::Answer("x"));
    serving(options(LONG), async |broker| {
        let operation = broker
            .operation(CancellationToken::new(), fake.clone())
            .expect("operation");
        let socket = value(&broker.env(), "KIRA_ASKPASS_SOCK");
        let id = value(&operation.env(), "KIRA_ASKPASS_OPID");
        let reply = request(socket, "not-the-token".to_owned(), id).await;
        assert_eq!(reply, "{\"ok\":false}\n");
    })
    .await;
    assert!(fake.asked().is_none());
}

#[tokio::test]
async fn a_stale_operation_is_refused() {
    serving(options(LONG), async |broker| {
        let operation = broker
            .operation(CancellationToken::new(), Fake::new(Behaviour::Answer("x")))
            .expect("operation");
        let id = value(&operation.env(), "KIRA_ASKPASS_OPID");
        drop(operation);
        let env = broker.env();
        let socket = value(&env, "KIRA_ASKPASS_SOCK");
        let token = value(&env, "KIRA_ASKPASS_TOKEN");
        assert_eq!(request(socket, token, id).await, "{\"ok\":false}\n");
    })
    .await;
}

fn missing_env(args: &[OsString], env: &[(&str, &str)]) -> u8 {
    let var = |name: &str| {
        env.iter()
            .find(|(key, _)| *key == name)
            .map(|(_, value)| value.into())
    };
    run_helper(args, var, &mut Vec::new())
}

#[test]
fn a_missing_environment_exits_one() {
    assert_eq!(missing_env(&["Password: ".into()], &[]), 1);
}

#[test]
fn a_missing_prompt_argument_exits_one() {
    let env = [
        ("KIRA_ASKPASS_SOCK", "/nonexistent"),
        ("KIRA_ASKPASS_TOKEN", "t"),
        ("KIRA_ASKPASS_OPID", "o"),
    ];
    assert_eq!(missing_env(&[], &env), 1);
}

#[test]
fn a_silent_broker_ends_within_the_helpers_own_timeout() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("s");
    let listener = UnixListener::bind(&path).expect("listen");
    let silent = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept");
        // Reads until the helper gives up, and never answers.
        stream.read_to_end(&mut Vec::new()).ok();
    });
    let env = [
        ("KIRA_ASKPASS_SOCK", path.to_str().expect("utf-8")),
        ("KIRA_ASKPASS_TOKEN", "t"),
        ("KIRA_ASKPASS_OPID", "o"),
        ("KIRA_ASKPASS_TIMEOUT_MS", "100"),
    ];
    assert_eq!(missing_env(&["Password: ".into()], &env), 1);
    silent.join().expect("join");
}

/// The shim of a broker whose helper is `helper`, run as git runs it.
fn run_shim(helper: &[&str], prompt: &str) -> std::process::Output {
    let (broker, _server) = Broker::bind(Options {
        timeout: None,
        helper: helper.iter().map(Into::into).collect(),
    })
    .expect("bind");
    let shim = value(&broker.env(), "GIT_ASKPASS");
    Command::new(shim).arg(prompt).output().expect("run shim")
}

#[test]
fn a_shim_takes_every_character() {
    let args = [
        "/usr/bin/printf",
        "%s|",
        "has a \"quote\"",
        "has\na newline",
        "has a $ dollar, ` backtick and \\ backslash",
        "has an embedded ' quote",
    ];
    let got = run_shim(&args, "Password: ");
    let want = format!("{}|Password: |", args[2..].join("|"));
    assert_eq!(String::from_utf8_lossy(&got.stdout), want);
}

#[test]
fn shell_metacharacters_in_a_shim_do_not_expand() {
    let dir = tempfile::tempdir().expect("temp dir");
    let canary = dir.path().join("pwned");
    let path = canary.to_str().expect("utf-8");
    for evil in [format!("$(touch {path})"), format!("`touch {path}`")] {
        run_shim(&[&evil], "prompt");
        assert!(!Path::new(path).exists(), "{evil} was expanded");
    }
}

#[test]
fn only_a_user_name_prompt_is_unmasked() {
    let cases = [
        ("Username for 'https://github.com': ", false),
        ("username for 'https://github.com': ", false),
        ("Password for 'https://alice@github.com': ", true),
        ("Enter passphrase for /home/kira/.ssh/id_ed25519: ", true),
        ("", true),
    ];
    for (prompt, masked) in cases {
        assert_eq!(derive_masked(prompt), masked, "{prompt:?}");
    }
}

#[test]
fn the_users_own_askpass_wins() {
    let cases = [
        ("", "", true),
        ("/usr/bin/true", "", false),
        ("", "/some/other/askpass", false),
        ("/usr/bin/true", "/some/other/askpass", false),
    ];
    for (core, inherited, want) in cases {
        assert_eq!(
            should_interpose(core, inherited),
            want,
            "{core:?} {inherited:?}"
        );
    }
}

#[test]
fn the_server_future_may_be_spawned() {
    fn send<T: Send>(_: &T) {}
    let (_broker, server) = Broker::bind(options(LONG)).expect("bind");
    send(&server.serve(CancellationToken::new()));
}
