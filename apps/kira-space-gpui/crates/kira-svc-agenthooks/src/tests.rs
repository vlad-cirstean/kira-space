//! The endpoints against real sockets.

use std::collections::HashMap;
use std::fmt::{Debug, Write as _};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bytes::Bytes;
use futures_util::FutureExt as _;
use futures_util::future::{BoxFuture, join_all};
use http_body_util::{BodyExt as _, Full};
use hyper::Request;
use hyper_util::rt::TokioIo;
use kira_service::Service;
use kira_svc_agents::claude::Claude;
use kira_svc_agents::headless::RateLimits;
use kira_svc_agents::lookup::{Environ, LoginShell, Lookup};
use kira_svc_agents::provider::HookEvent;
use kira_svc_agents::registry::Registry;
use kira_wire::harness::EventKind;
use tokio::io::AsyncWriteExt as _;
use tokio::net::UnixStream;
use tokio::sync::{Semaphore, oneshot};
use tracing::field::{Field, Visit};
use tracing::{Event, Subscriber};
use tracing_subscriber::Layer;
use tracing_subscriber::layer::{Context, SubscriberExt as _};

use crate::delivery::{Answerer, Events, Refused, Usage};
use crate::hub::{Hub, Launch, Options};
use crate::service::{Config, HooksService, Unheard};

const LIMIT: usize = 4 << 20;

#[derive(Default)]
struct App {
    seen: Mutex<Vec<HookEvent>>,
    answer: Mutex<Option<&'static str>>,
    slow: Option<Duration>,
    usage: Mutex<usize>,
    held: Option<Held>,
}

/// An answer that waits: it says it was asked, then waits for a permit.
struct Held {
    entered: Mutex<Option<oneshot::Sender<()>>>,
    release: Arc<Semaphore>,
}

impl App {
    fn kinds(&self) -> Vec<EventKind> {
        let seen = self.seen.lock().expect("lock");
        seen.iter().map(|event| event.data.event.clone()).collect()
    }

    fn said(&self) -> Option<String> {
        self.answer.lock().expect("lock").map(str::to_owned)
    }
}

impl Answerer for App {
    fn stop<'a>(&'a self, _: &'a HookEvent) -> BoxFuture<'a, Option<String>> {
        async {
            if let Some(held) = &self.held {
                if let Some(entered) = held.entered.lock().expect("lock").take() {
                    entered.send(()).ok();
                }
                held.release.acquire().await.expect("open").forget();
            }
            self.said()
        }
        .boxed()
    }

    fn session_start<'a>(&'a self, _: &'a HookEvent) -> BoxFuture<'a, Option<String>> {
        async { self.said() }.boxed()
    }

    fn read_allowed<'a>(&'a self, _: &'a HookEvent) -> BoxFuture<'a, bool> {
        async { self.said().is_some() }.boxed()
    }
}

impl Events for App {
    fn event(&self, event: HookEvent) -> BoxFuture<'_, ()> {
        async move {
            if let Some(slow) = self.slow {
                tokio::time::sleep(slow).await;
            }
            self.seen.lock().expect("lock").push(event);
        }
        .boxed()
    }
}

impl Usage for App {
    fn usage(&self, _: &str, _: RateLimits) {
        *self.usage.lock().expect("lock") += 1;
    }
}

struct Rig {
    hub: Hub,
    app: Arc<App>,
}

/// A launched terminal: where it posts and with which token.
#[derive(Clone)]
struct Session {
    socket: PathBuf,
    token: String,
    terminal: String,
}

/// Runs `test` against a hub and drives the hub until it closes.
async fn with_rig(app: App, test: impl AsyncFnOnce(&Rig)) {
    let environ: Environ = Arc::new(Vec::new);
    let lookup = Arc::new(Lookup::new(environ, Arc::new(LoginShell)));
    let claude = Claude::new(lookup, Vec::new());
    let app = Arc::new(app);
    let (hub, driver) = Hub::start(Options {
        providers: Arc::new(Registry::new(vec![Arc::new(claude)])),
        dir: None,
        path: std::env::var_os("PATH"),
        status_line: Arc::new(|| false),
        answerer: app.clone(),
        events: app.clone(),
        usage: app.clone(),
    });
    let rig = Rig { hub, app };
    let body = async {
        test(&rig).await;
        rig.hub.close().await;
    };
    tokio::join!(driver, body);
}

impl Rig {
    fn session(&self, terminal: &str) -> Session {
        let launched = self
            .hub
            .compose(&Launch {
                provider: "claude",
                terminal_id: terminal,
                command: "claude",
                config: None,
                add_dirs: &[],
            })
            .expect("composes");
        let mut env: HashMap<String, String> = launched.env.into_iter().collect();
        Session {
            socket: env.remove("KIRA_AGENT_HOOK_SOCKET").expect("socket").into(),
            token: env.remove("KIRA_AGENT_HOOK_TOKEN").expect("token"),
            terminal: terminal.to_owned(),
        }
    }
}

/// The status and body of one post; `None` when the listener is gone.
async fn post(session: &Session, body: impl Into<Bytes>) -> Option<(u16, String)> {
    let stream = UnixStream::connect(&session.socket).await.ok()?;
    let (mut sender, connection) = hyper::client::conn::http1::handshake(TokioIo::new(stream))
        .await
        .ok()?;
    let mut request = Request::post("http://localhost/hook")
        .header("authorization", format!("Bearer {}", session.token));
    if !session.terminal.is_empty() {
        request = request.header("x-kira-terminal", &session.terminal);
    }
    let request = request.body(Full::new(body.into())).expect("request");
    let exchange = async move {
        let response = sender.send_request(request).await.ok()?;
        let status = response.status().as_u16();
        let body = response.into_body().collect().await.ok()?.to_bytes();
        Some((status, String::from_utf8_lossy(&body).into_owned()))
    };
    tokio::join!(exchange, connection).0
}

fn event(name: &str) -> String {
    format!(
        r#"{{"hook_event_name":"{name}","source":"startup","tool_name":"Read","tool_input":{{"file_path":"/f"}}}}"#
    )
}

#[tokio::test]
async fn a_valid_post_delivers_its_event() {
    with_rig(App::default(), async |rig| {
        let session = rig.session("term-1");
        let body = r#"{"hook_event_name":"PreToolUse","session_id":"s-1","tool_name":"Bash","tool_use_id":"tu-1"}"#;
        assert_eq!(post(&session, body).await, Some((200, String::new())));
        rig.hub.flush().await;
        let seen = rig.app.seen.lock().expect("lock");
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0].data.terminal_id, "term-1");
        assert_eq!(seen[0].data.event, EventKind::PRE_TOOL_USE);
        assert_eq!(seen[0].data.tool_name, "Bash");
        assert_eq!(seen[0].data.tool_use_id, "tu-1");
    })
    .await;
}

/// Posts `name` from a session changed by `forge`, which must be refused and deliver nothing.
async fn refused(name: &str, forge: fn(&mut Session), status: u16) {
    with_rig(App::default(), async |rig| {
        let mut session = rig.session("term-1");
        forge(&mut session);
        let reply = post(&session, event(name)).await;
        assert_eq!(reply.map(|(status, _)| status), Some(status));
        rig.hub.flush().await;
        assert!(rig.app.kinds().is_empty());
    })
    .await;
}

#[tokio::test]
async fn a_wrong_token_is_refused() {
    refused("Stop", |s| s.token = "not-the-token".to_owned(), 401).await;
}

/// A forged terminal header cannot speak for another terminal.
#[tokio::test]
async fn a_token_opens_only_its_own_terminal() {
    refused("SessionStart", |s| s.terminal = "term-2".to_owned(), 401).await;
}

#[tokio::test]
async fn a_post_without_a_terminal_is_refused() {
    refused("Stop", |s| s.terminal.clear(), 400).await;
}

#[tokio::test]
async fn an_oversized_body_is_refused() {
    with_rig(App::default(), async |rig| {
        let session = rig.session("term-1");
        let body = format!(
            r#"{{"hook_event_name":"PreToolUse","message":"{}"}}"#,
            "x".repeat(LIMIT + 1)
        );
        // The listener may close before the whole body is sent.
        let reply = post(&session, body).await;
        assert!(reply.is_none_or(|(status, _)| status == 413));
        rig.hub.flush().await;
        assert!(rig.app.kinds().is_empty());
    })
    .await;
}

#[tokio::test]
async fn a_blocked_stop_is_not_delivered() {
    with_rig(App::default(), async |rig| {
        let session = rig.session("term-1");
        let say = |text| *rig.app.answer.lock().expect("lock") = text;
        let send = async |name: &str| {
            let reply = post(&session, event(name)).await.expect("a reply");
            rig.hub.flush().await;
            assert_eq!(reply.0, 200);
            (reply.1, rig.app.kinds().len())
        };
        say(Some("go on"));
        let (reply, delivered) = send("Stop").await;
        assert!(
            reply.contains(r#""decision":"block""#) && reply.contains("go on"),
            "{reply}"
        );
        assert_eq!(delivered, 0);
        say(None);
        assert_eq!(send("Stop").await, (String::new(), 1));
        say(Some("context"));
        assert_eq!(send("PreToolUse").await, (String::new(), 2));
        let (reply, delivered) = send("PermissionRequest").await;
        assert!(reply.contains(r#""behavior":"allow""#), "{reply}");
        assert_eq!(delivered, 2);
        say(None);
        assert_eq!(send("PermissionRequest").await, (String::new(), 2));
        let (reply, delivered) = {
            say(Some("context"));
            send("SessionStart").await
        };
        assert!(
            reply.contains(r#""additionalContext":"context""#),
            "{reply}"
        );
        assert_eq!(delivered, 3);
    })
    .await;
}

#[tokio::test]
async fn close_removes_the_socket_and_its_folder() {
    with_rig(App::default(), async |rig| {
        let session = rig.session("term-1");
        let folder = session.socket.parent().expect("folder").to_path_buf();
        assert!(session.socket.exists());
        assert!(rig.hub.status("claude").running);
        assert!(rig.hub.status("claude").settings_path.exists());
        rig.hub.close().await;
        assert!(!session.socket.exists() && !folder.exists());
    })
    .await;
}

/// An event in flight while the hub closes is handled before `close` returns, or refused.
#[tokio::test]
async fn an_event_answered_with_200_is_handled_before_close_returns() {
    let slow = App {
        slow: Some(Duration::from_millis(5)),
        ..App::default()
    };
    with_rig(slow, async |rig| {
        let sessions: Vec<_> = (0..40)
            .map(|at| rig.session(&format!("t{}", at % 4)))
            .collect();
        let posts = join_all(
            sessions
                .iter()
                .map(|session| post(session, event("PreToolUse"))),
        );
        let close = async {
            tokio::time::sleep(Duration::from_millis(2)).await;
            rig.hub.close().await;
            rig.app.kinds().len()
        };
        let (replies, handled) = tokio::join!(posts, close);
        let taken = replies
            .iter()
            .filter(|reply| matches!(reply, Some((200, _))))
            .count();
        assert!(handled >= taken, "{handled} handled, {taken} taken");
        assert_eq!(rig.app.kinds().len(), handled, "delivered after close");
        let relayed = rig
            .hub
            .delivery()
            .take("t0", "claude", event("PreToolUse").as_bytes())
            .await;
        assert_eq!(relayed, Err(Refused::Stopped));
    })
    .await;
}

/// The agent's `curl` gives up after a few seconds; the event it posted still arrives.
#[tokio::test]
async fn an_event_outlives_the_client_that_posted_it() {
    let held = Arc::new(Semaphore::new(0));
    let (entered, waiting) = oneshot::channel();
    let app = App {
        held: Some(Held {
            entered: Mutex::new(Some(entered)),
            release: Arc::clone(&held),
        }),
        ..App::default()
    };
    with_rig(app, async |rig| {
        let session = rig.session("term-1");
        let mut stream = UnixStream::connect(&session.socket).await.expect("connect");
        let body = event("Stop");
        let head = format!(
            "POST /hook HTTP/1.1\r\nhost: localhost\r\nauthorization: Bearer {}\r\n\
             x-kira-terminal: {}\r\ncontent-length: {}\r\n\r\n{body}",
            session.token,
            session.terminal,
            body.len()
        );
        stream.write_all(head.as_bytes()).await.expect("send");
        waiting.await.expect("the answer is asked");
        drop(stream);
        // Lets the server see the end of the connection.
        tokio::time::sleep(Duration::from_millis(50)).await;
        held.add_permits(1);
        let delivered = async {
            while rig.app.kinds().is_empty() {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(5), delivered)
            .await
            .expect("the event arrives");
        assert_eq!(rig.app.kinds(), [EventKind::STOP]);
    })
    .await;
}

#[derive(Clone, Default)]
struct Capture(Arc<Mutex<String>>);

struct Line<'a>(&'a mut String);

impl Visit for Line<'_> {
    fn record_debug(&mut self, field: &Field, value: &dyn Debug) {
        write!(self.0, " {}={value:?}", field.name()).ok();
    }
}

impl<S: Subscriber> Layer<S> for Capture {
    fn on_event(&self, event: &Event<'_>, _: Context<'_, S>) {
        let mut text = self.0.lock().expect("lock");
        event.record(&mut Line(&mut text));
        text.push('\n');
    }
}

#[tokio::test]
async fn no_log_line_holds_a_token_or_a_body() {
    const MARKER: &str = "kira-log-payload-5d20";
    let capture = Capture::default();
    let _guard =
        tracing::subscriber::set_default(tracing_subscriber::registry().with(capture.clone()));
    with_rig(App::default(), async |rig| {
        let session = rig.session("term-1");
        let prompt = format!(r#"{{"hook_event_name":"UserPromptSubmit","prompt":"{MARKER}"}}"#);
        assert_eq!(post(&session, prompt).await.map(|reply| reply.0), Some(200));
        for broken in [
            format!(r#"{{"hook_event_name":"Stop","session_id":{{"{MARKER}":1}}}}"#),
            format!(r#"{{"hook_event_name":"{MARKER}","#),
            format!(r#"{{"hook_event_name":"Stop","background_tasks":"{MARKER}"}}"#),
        ] {
            assert_eq!(post(&session, broken).await.map(|reply| reply.0), Some(400));
        }
        rig.hub.close().await;
        let logged = capture.0.lock().expect("lock").clone();
        assert!(logged.contains("refused"), "{logged}");
        assert!(!logged.contains(MARKER), "{logged}");
        assert!(!logged.contains(&session.token), "{logged}");
    })
    .await;
}

#[test]
fn the_service_listens_from_the_start_of_the_backend_to_its_stop() {
    let dir = tempfile::tempdir().expect("temp dir");
    let environ: Environ = Arc::new(Vec::new);
    let lookup = Arc::new(Lookup::new(environ, Arc::new(LoginShell)));
    let service = Arc::new(HooksService::new(Config {
        providers: Arc::new(Registry::new(vec![Arc::new(Claude::new(
            lookup,
            Vec::new(),
        ))])),
        dir: Some(dir.path().to_owned()),
        status_line: Arc::new(|| false),
        answerer: Arc::new(Unheard),
        events: Arc::new(Unheard),
        usage: Arc::new(Unheard),
    }));
    let services = vec![service.clone() as Arc<dyn Service>];
    let (backend, _) = kira_service::testkit::start(services).expect("starts");
    let launched = service
        .hub()
        .expect("started")
        .compose(&Launch {
            provider: "claude",
            terminal_id: "t1",
            command: "claude",
            config: None,
            add_dirs: &[],
        })
        .expect("composes");
    let mut env: HashMap<String, String> = launched.env.into_iter().collect();
    let socket = PathBuf::from(env.remove("KIRA_AGENT_HOOK_SOCKET").expect("socket"));
    assert!(socket.exists(), "{socket:?}");
    backend.shutdown();
    assert!(!socket.exists());
}
