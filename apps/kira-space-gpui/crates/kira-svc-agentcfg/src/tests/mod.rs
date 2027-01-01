mod support;

use std::os::unix::fs::PermissionsExt as _;
use std::sync::{Arc, Mutex};

use tokio_util::sync::CancellationToken;
use tracing::field::{Field, Visit};
use tracing::span;

use self::support::Rig;
use crate::error::SettingsError;

const FULL: &str = "env:
  B: ${HOME_DIR}/b
  A: ${secret:token}
mcp_servers:
  web:
    url: https://user@example.com:8443/mcp?k=1
    headers: {Authorization: \"Bearer ${secret:token}\"}
fake:
  options: {z: 1.5, a: 1}
  model: m
";

#[tokio::test]
async fn a_launch_leaves_no_file_behind() {
    let rig = Rig::new(FULL);
    let cancel = CancellationToken::new();
    let launch = rig.launch();

    let prepared = rig.store.prepare(&cancel, &launch).await.expect("prepare");
    assert_eq!(rig.left(), ["a-app.mcp.json", "a-app.settings.json"]);
    let mcp = launch.dir.join("a-app.mcp.json");
    let mode = std::fs::metadata(&mcp).expect("stat").permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    assert_eq!(prepared.secrets.len(), 1);
    drop(prepared);
    assert!(rig.left().is_empty());

    let open = rig.store.prepare(&cancel, &launch).await.expect("prepare");
    rig.store.close();
    assert!(rig.left().is_empty());
    drop(open);

    // The second file cannot be written: the first one goes too.
    std::fs::create_dir(launch.dir.join("a-app.settings.json")).expect("block");
    let failed = rig.store.prepare(&cancel, &launch).await;
    assert!(matches!(failed, Err(SettingsError::Launch(_))));
    assert_eq!(rig.left(), ["a-app.settings.json"]);
}

/// Keeps every field of every event.
#[derive(Clone, Default)]
struct Log(Arc<Mutex<String>>);

impl Visit for Log {
    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        kira_base::sync::lock(&self.0).push_str(&format!("{field}={value:?}\n"));
    }
}

impl tracing::Subscriber for Log {
    fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
        true
    }
    fn new_span(&self, _: &span::Attributes<'_>) -> span::Id {
        span::Id::from_u64(1)
    }
    fn record(&self, _: &span::Id, _: &span::Record<'_>) {}
    fn record_follows_from(&self, _: &span::Id, _: &span::Id) {}
    fn event(&self, event: &tracing::Event<'_>) {
        event.record(&mut self.clone());
    }
    fn enter(&self, _: &span::Id) {}
    fn exit(&self, _: &span::Id) {}
}

#[tokio::test]
async fn no_secret_reaches_a_log_an_error_or_the_view() {
    let log = Log::default();
    // Global: a scoped one misses events whose call site another test thread met first.
    tracing::subscriber::set_global_default(log.clone()).expect("one subscriber");
    let rig = Rig::new(FULL);
    let cancel = CancellationToken::new();
    let launch = rig.launch();

    let view = format!("{:?}", rig.store.view().expect("view"));
    assert!(view.contains("${secret:token}") && !view.contains("s3cret"));
    std::fs::create_dir_all(launch.dir.join("a-app.mcp.json")).expect("block");
    let failed = rig
        .store
        .prepare(&cancel, &launch)
        .await
        .err()
        .expect("fails");

    let missing = Rig::new("env: {A: '${secret:token}', B: '${secret:gone}'}\n");
    let refused = missing
        .store
        .prepare(&cancel, &missing.launch())
        .await
        .err();
    let refused = refused.expect("fails").to_string();
    assert!(refused.contains("gone"), "{refused}");
    assert!(missing.left().is_empty());

    let said = format!("{failed} {refused} {}", kira_base::sync::lock(&log.0));
    assert!(said.contains("login shell probe failed"), "{said}");
    assert!(!said.contains("s3cret"), "{said}");
}

#[tokio::test]
async fn the_section_and_the_variables_come_out_sorted_and_compact() {
    let rig = Rig::new(FULL);
    let prepared = rig
        .store
        .prepare(&CancellationToken::new(), &rig.launch())
        .await
        .expect("prepare");
    let app = prepared.app.as_ref().expect("app");
    let section = std::fs::read_to_string(&app.files["settings"]).expect("read");
    assert_eq!(section, r#"{"model":"m","options":{"a":1,"z":1.5}}"#);
    let names: Vec<&str> = app.env.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["A", "B"]);
    assert_eq!(app.env[1].1, "/h/b");
}

#[test]
fn cross_field_rules_name_the_field_and_keep_the_last_good_value() {
    let rig = Rig::new("env: {A: one}\n");
    assert!(rig.store.view().expect("view").problem.is_none());
    let cases = [
        ("mcp_servers: {s: {url: u, command: c}}\n", "s"),
        ("mcp_servers: {s: {}}\n", "s"),
        ("mcp_servers: {s: {url: u, env: {A: b}}}\n", "env"),
        (
            "mcp_servers: {s: {command: c, headers: {A: b}}}\n",
            "headers",
        ),
        ("mcp_servers: {kira_x: {url: u}}\n", "kira_x"),
        ("env: {KIRA_A: b}\n", "KIRA_A"),
        ("hooks: {h: {event: prompt, matcher: x, command: c}}\n", "h"),
        (
            "hooks: {h: {event: prompt, command: c}}\nfake: {skip_hooks: [h, i]}\n",
            "i",
        ),
    ];
    for (text, word) in cases {
        let hash = rig.store.view().expect("view").hash;
        rig.store.save(text, &hash).expect("save");
        let view = rig.store.view().expect("view");
        let problem = view.problem.expect(text);
        assert!(
            problem.message.contains(word),
            "{text}: {}",
            problem.message
        );
        assert!(view.last_good, "{text}");
        assert_eq!(rig.store.settings().expect("last good").env["A"], "one");
    }
    assert_eq!(rig.store.save("{}", "stale"), Err(SettingsError::Conflict));
}
