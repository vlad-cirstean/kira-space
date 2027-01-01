use std::future::Future;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use kira_service::{BoxFuture, ServiceError, codes, testkit};
use tokio::sync::Notify;

use super::*;

const PLAIN: &str = "pässwörd 🔐";

/// Runs `work` with the context of a started backend.
fn with_ctx<T, Fut>(work: impl FnOnce(Ctx) -> Fut) -> T
where
    T: Send + 'static,
    Fut: Future<Output = T> + Send + 'static,
{
    let (backend, ctx) = testkit::start(Vec::new()).unwrap();
    let out = testkit::wait(&ctx, work(ctx.clone())).unwrap();
    backend.shutdown();
    out
}

struct Fixed;

impl KeySource for Fixed {
    fn read(&self, _: Ctx) -> BoxFuture<'static, Result<KeyAnswer, ServiceError>> {
        Box::pin(async { Ok(KeyAnswer::Ok(Key::from_bytes(&[1; KEY_BYTES]).unwrap())) })
    }
}

fn cipher(key: [u8; KEY_BYTES]) -> Cipher {
    Cipher::new(Loaded {
        status: Status {
            available: true,
            backend: "keychain".into(),
            insecure_fallback: false,
            reason: None,
        },
        key: Key::from_bytes(&key),
    })
}

fn insecure() -> Cipher {
    let digest = <sha2::Sha256 as sha2::Digest>::digest(b"kira-studio:v2:insecure-development-key");
    cipher(digest.into())
}

fn refused(result: Result<Plain, ServiceError>) -> ServiceError {
    result.map(|_| ()).unwrap_err()
}

#[test]
fn every_encryption_uses_a_fresh_nonce() {
    let cipher = cipher([1; KEY_BYTES]);
    let first = cipher.encrypt(Scope::Connection, PLAIN).unwrap();
    let second = cipher.encrypt(Scope::Connection, PLAIN).unwrap();
    assert_ne!(first, second);
    assert!(first.starts_with("kira:v3:"));
    let opened = cipher.decrypt(Scope::Connection, &first).unwrap();
    assert_eq!(opened.reveal(), PLAIN);
    assert_eq!(format!("{opened:?}"), "[hidden]");
}

/// Sealed by the Go program under the development key.
#[test]
fn values_sealed_by_the_go_code_open() {
    let cases = [
        (
            Scope::Connection,
            "kira:v3:Q8ZisVo3JTvuivqclO+4wjjpDjE44pDq3dh1X72S/G0AhWbfksHmK+yhGg==",
        ),
        (
            Scope::VariableHistory,
            "kira:v3:hl36WfcWMRXODX7ZCgzD7hthhl+/qfjbwhazP90a/9eI8hBGP7+1zH9o7w==",
        ),
    ];
    for (scope, stored) in cases {
        let opened = insecure().decrypt(scope, stored).unwrap();
        assert_eq!(opened.reveal(), PLAIN, "{scope:?}");
    }
}

#[test]
fn a_changed_envelope_fails_authentication() {
    let cipher = cipher([1; KEY_BYTES]);
    let sealed = cipher.encrypt(Scope::Connection, "hunter2").unwrap();
    let raw = STANDARD
        .decode(sealed.strip_prefix(ENVELOPE_PREFIX).unwrap())
        .unwrap();
    let flipped = |at: usize| {
        let mut copy = raw.clone();
        copy[at] ^= 0xff;
        format!("{ENVELOPE_PREFIX}{}", STANDARD.encode(copy))
    };
    let cut = format!(
        "{ENVELOPE_PREFIX}{}",
        STANDARD.encode(&raw[..raw.len() - 5])
    );
    for value in [flipped(0), flipped(20), flipped(raw.len() - 1), cut] {
        let error = refused(cipher.decrypt(Scope::Connection, &value));
        assert_eq!(error.code, codes::SECRET_STORE);
        assert!(
            error.message.contains("couldn’t be decrypted"),
            "{}",
            error.message
        );
    }
}

#[test]
fn a_scope_binds_its_ciphertext() {
    let cipher = cipher([1; KEY_BYTES]);
    let scopes = [Scope::Connection, Scope::Variable, Scope::VariableHistory];
    for sealed_as in scopes {
        let sealed = cipher.encrypt(sealed_as, "s3cr3t").unwrap();
        for opened_as in scopes {
            let opened = cipher.decrypt(opened_as, &sealed);
            if sealed_as == opened_as {
                assert_eq!(opened.unwrap().reveal(), "s3cr3t");
            } else {
                assert_eq!(refused(opened).code, codes::SECRET_STORE);
            }
        }
    }
}

#[test]
fn an_older_envelope_is_refused_even_with_the_right_key() {
    let cipher = cipher([1; KEY_BYTES]);
    let sealed = cipher.encrypt(Scope::Connection, "hunter2").unwrap();
    let body = sealed.strip_prefix(ENVELOPE_PREFIX).unwrap();
    for prefix in ["kira:v2:", "kira:v1:"] {
        let error = refused(cipher.decrypt(Scope::Connection, &format!("{prefix}{body}")));
        assert_eq!(error.code, codes::SECRET_STORE);
        assert!(
            error.message.contains("must be entered again"),
            "{}",
            error.message
        );
    }
}

#[test]
fn an_unknown_scope_name_is_a_caller_bug() {
    for name in ["connections", ""] {
        assert_eq!(Scope::parse(name).unwrap_err().code, codes::CONTRACT);
    }
}

#[test]
fn scope_names_and_the_prefix_are_frozen() {
    assert_eq!(ENVELOPE_PREFIX, "kira:v3:");
    let names: Vec<&str> = Scope::ALL.iter().map(|scope| scope.as_str()).collect();
    assert_eq!(
        names,
        [
            "connection",
            "variable",
            "variable-history",
            "mask-key",
            "connection-uri",
            "script-param",
            "agent-credential",
            "run-mask",
        ]
    );
}

#[test]
fn a_key_of_another_length_is_refused() {
    assert!(Key::from_wire(&Secret(STANDARD.encode([0; 31]))).is_none());
    let key = Key::from_wire(&Secret(STANDARD.encode([7; KEY_BYTES]))).unwrap();
    assert_eq!(format!("{key:?}"), "[hidden]");
    assert_eq!(key.to_wire().0, STANDARD.encode([7; KEY_BYTES]));
}

#[test]
fn every_place_of_the_key() {
    let cases = [
        ("macos", "1", true, "keychain"),
        ("macos", "1", false, "unavailable"),
        ("linux", "", false, "unavailable"),
        ("linux", "0", false, "unavailable"),
        ("linux", "false", false, "unavailable"),
        ("linux", "1", false, "basic_text"),
        ("linux", "yes", false, "basic_text"),
        ("windows", "1", false, "unavailable"),
    ];
    for (os, insecure, program, want) in cases {
        let source = program.then(|| Arc::new(Fixed) as Arc<dyn KeySource>);
        let keyring = Keyring::probe(os, insecure, source);
        let loaded = with_ctx(|ctx| async move { keyring.load(&ctx).await.unwrap() });
        let status = loaded.status;
        assert_eq!(status.backend, want, "{os} {insecure:?}");
        assert_eq!(status.insecure_fallback, want == "basic_text", "{os}");
        assert_eq!(status.available, loaded.key.is_some(), "{os}");
    }
}

#[derive(Default)]
struct Counted {
    reads: AtomicUsize,
}

impl KeySource for Counted {
    fn read(&self, _: Ctx) -> BoxFuture<'static, Result<KeyAnswer, ServiceError>> {
        let first = self.reads.fetch_add(1, Ordering::SeqCst) == 0;
        Box::pin(async move {
            if first {
                Err(ServiceError::new(codes::UNAVAILABLE, "no program"))
            } else {
                Ok(KeyAnswer::Refused)
            }
        })
    }
}

#[test]
fn an_unreachable_program_is_asked_again_and_a_refusal_is_kept() {
    let source = Arc::new(Counted::default());
    let secrets = Arc::new(Secrets::new(Keyring::probe(
        "macos",
        "",
        Some(source.clone()),
    )));
    with_ctx(move |ctx| async move {
        assert!(secrets.status(&ctx).await.is_err());
        assert!(!secrets.status(&ctx).await.unwrap().available);
        assert!(!secrets.status(&ctx).await.unwrap().available);
        assert_eq!(secrets.wire_key(&ctx).await.unwrap().0, "");
    });
    assert_eq!(source.reads.load(Ordering::SeqCst), 2);
}

/// Answers only once a person did.
#[derive(Default)]
struct Prompted {
    reads: AtomicUsize,
    answered: Arc<Notify>,
}

impl KeySource for Prompted {
    fn read(&self, _: Ctx) -> BoxFuture<'static, Result<KeyAnswer, ServiceError>> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        let answered = self.answered.clone();
        Box::pin(async move {
            answered.notified().await;
            Ok(KeyAnswer::Locked)
        })
    }
}

#[test]
fn a_caller_that_stops_waiting_leaves_the_one_read_running() {
    let source = Arc::new(Prompted::default());
    let secrets = Secrets::new(Keyring::probe("macos", "", Some(source.clone())));
    let answered = source.answered.clone();
    with_ctx(move |ctx| async move {
        let gave_up = tokio::time::timeout(Duration::from_millis(20), secrets.status(&ctx)).await;
        assert!(gave_up.is_err());
        answered.notify_one();
        let status = secrets.status(&ctx).await.unwrap();
        assert!(!status.available);
        assert!(status.reason.unwrap().contains("locked"));
    });
    assert_eq!(source.reads.load(Ordering::SeqCst), 1);
}
