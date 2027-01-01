//! Shared seams of CLI discovery: a result cache, a binary locator, and the classification of one
//! probe step. It starts nothing itself.

use kira_base::sync::unpoisoned;
use std::collections::HashMap;
use std::ffi::OsString;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use kira_base::clock::{Clock, deadline};
use tokio_util::sync::CancellationToken;

use crate::locate::{Located, is_executable, locate};

/// A healthy CLI rarely needs a recheck; a signed-out or broken one is fixed elsewhere and noticed
/// soon.
pub const OK_TTL: Duration = Duration::from_secs(5 * 60);
pub const NOT_OK_TTL: Duration = Duration::from_secs(30);

/// The time to live of [`OK_TTL`] when `ok` holds, else [`NOT_OK_TTL`].
pub fn asymmetric<V>(ok: impl Fn(&V) -> bool) -> impl Fn(&V) -> Duration {
    move |value| if ok(value) { OK_TTL } else { NOT_OK_TTL }
}

type Ttl<V> = Box<dyn Fn(&V) -> Duration + Send + Sync>;

/// Probe results per key, each trusted for its time to live; zero means never fresh.
pub struct Cache<V> {
    clock: Arc<dyn Clock>,
    ttl: Ttl<V>,
    entries: Mutex<HashMap<String, (V, Instant)>>,
}

impl<V: Clone> Cache<V> {
    pub fn new(
        clock: Arc<dyn Clock>,
        ttl: impl Fn(&V) -> Duration + Send + Sync + 'static,
    ) -> Self {
        Self {
            clock,
            ttl: Box::new(ttl),
            entries: Mutex::default(),
        }
    }

    /// The fresh value of `key`, else what `probe` answers. The probe runs outside the lock, so
    /// two callers may both probe, and a probe may call the cache. A result of a cancelled caller
    /// is not stored, as it would poison others.
    pub async fn get<F: Future<Output = V>>(
        &self,
        cancel: &CancellationToken,
        key: &str,
        probe: impl FnOnce() -> F,
    ) -> V {
        if let Some((value, at)) = self.lock().get(key)
            && self.clock.instant().saturating_duration_since(*at) < (self.ttl)(value)
        {
            return value.clone();
        }
        let value = probe().await;
        if cancel.is_cancelled() {
            return value;
        }
        let stored = (value.clone(), self.clock.instant());
        self.lock().insert(key.to_owned(), stored);
        value
    }

    /// Stores a value the caller got by other means.
    pub fn put(&self, key: &str, value: V) {
        let stored = (value, self.clock.instant());
        self.lock().insert(key.to_owned(), stored);
    }

    /// The value of `key` when it is younger than `age`, whatever its own time to live.
    pub fn within(&self, key: &str, age: Duration) -> Option<V> {
        let entries = self.lock();
        let (value, at) = entries.get(key)?;
        (self.clock.instant().saturating_duration_since(*at) < age).then(|| value.clone())
    }

    /// The value of `key` at any age.
    pub fn peek(&self, key: &str) -> Option<V> {
        self.lock().get(key).map(|(value, _)| value.clone())
    }

    pub fn forget(&self, keys: &[&str]) {
        let mut entries = self.lock();
        for key in keys {
            entries.remove(*key);
        }
    }

    pub fn clear(&self) {
        self.lock().clear();
    }

    /// Forgets every key `listed` refuses: what is gone has no value to keep.
    pub fn forget_unless(&self, listed: impl Fn(&str) -> bool) {
        self.lock().retain(|key, _| listed(key));
    }

    /// Keys, of any age, whose value passes `keep`.
    pub fn keys(&self, keep: impl Fn(&V) -> bool) -> Vec<String> {
        self.lock()
            .iter()
            .filter(|(_, (value, _))| keep(value))
            .map(|(key, _)| key.clone())
            .collect()
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<String, (V, Instant)>> {
        unpoisoned(self.entries.lock())
    }
}

/// Resolves a candidate CLI binary without running it.
pub trait Locator {
    /// The first usable candidate and every path considered; `configured`, when not empty, goes
    /// first.
    fn locate(&self, configured: &str) -> Located;
}

/// The configured path, then `PATH`, then absolute candidates.
pub struct PathLocator {
    pub name: String,
    pub candidates: Vec<PathBuf>,
    /// `None` reads this process's `PATH` at each call.
    pub path: Option<OsString>,
}

impl PathLocator {
    pub fn new(name: &str, candidates: Vec<PathBuf>) -> Self {
        Self {
            name: name.to_owned(),
            candidates,
            path: None,
        }
    }
}

impl Locator for PathLocator {
    fn locate(&self, configured: &str) -> Located {
        let mut probed = Vec::new();
        if !configured.is_empty() {
            probed.push(configured.to_owned());
            if is_executable(Path::new(configured)) {
                return Located {
                    path: Some(PathBuf::from(configured)),
                    probed,
                };
            }
        }
        let path = self.path.clone().or_else(|| std::env::var_os("PATH"));
        let found = locate(&self.name, path.as_deref(), &self.candidates);
        probed.extend(found.probed);
        Located {
            path: found.path,
            probed,
        }
    }
}

/// Homebrew's install places of `name`: a Finder-launched app has none of them on `PATH`.
pub fn homebrew_paths(name: &str) -> Vec<PathBuf> {
    ["/opt/homebrew/bin", "/usr/local/bin"]
        .map(|dir| Path::new(dir).join(name))
        .to_vec()
}

/// A finished start of a probe command.
#[derive(Debug, Default)]
pub struct Output {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub exit_code: i32,
}

/// Why a step did not succeed.
#[derive(Debug)]
pub enum Fault<E> {
    /// The step's own deadline passed.
    Timeout,
    /// The caller was cancelled.
    Cancelled,
    Start(E),
    Exit,
}

/// The reason of a probe whose caller went away.
pub const REASON_CANCELLED: &str = "the request was cancelled";

/// The reason of a step that outlived `limit`.
pub fn timeout_reason(what: &str, limit: Duration) -> String {
    format!("{what} did not respond within {}s", limit.as_secs())
}

/// Runs `run` under its own deadline and names the end in this order: own deadline, caller
/// cancel, start error, non-zero exit. `run` gets a token that the deadline cancels too, and is
/// awaited to its end.
pub async fn step<E, F: Future<Output = Result<Output, E>>>(
    cancel: &CancellationToken,
    limit: Duration,
    run: impl FnOnce(CancellationToken) -> F,
) -> (Output, Option<Fault<E>>) {
    let token = cancel.child_token();
    let ends_at = deadline(limit);
    let mut running = std::pin::pin!(run(token.clone()));
    let mut timed_out = false;
    let ran = loop {
        tokio::select! {
            biased;
            ran = &mut running => break ran,
            () = tokio::time::sleep_until(ends_at), if !timed_out && !cancel.is_cancelled() => {
                timed_out = true;
                token.cancel();
            }
        }
    };
    timed_out |= !cancel.is_cancelled() && deadline(Duration::ZERO) >= ends_at;
    let (output, failed) = match ran {
        Ok(output) => (output, None),
        Err(error) => (Output::default(), Some(error)),
    };
    let fault = if timed_out {
        Some(Fault::Timeout)
    } else if cancel.is_cancelled() {
        Some(Fault::Cancelled)
    } else if let Some(error) = failed {
        Some(Fault::Start(error))
    } else if output.exit_code != 0 {
        Some(Fault::Exit)
    } else {
        None
    };
    (output, fault)
}

/// `X` of `<name> version X ...`.
pub fn parse_version_line<'a>(output: &'a str, name: &str) -> Option<&'a str> {
    let mut fields = output.split_whitespace();
    if fields.next()? != name || fields.next()? != "version" {
        return None;
    }
    fields.next()
}

/// The leading digits of up to three dot-separated parts.
fn version_triple(version: &str) -> [u64; 3] {
    let mut out = [0; 3];
    for (slot, part) in out.iter_mut().zip(version.split('.')) {
        let digits = part
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(part.len());
        *slot = part[..digits].parse().unwrap_or(0);
    }
    out
}

/// Whether `a < b` as dotted numbers.
pub fn version_less(a: &str, b: &str) -> bool {
    version_triple(a) < version_triple(b)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::PermissionsExt as _;

    use kira_base::clock::ManualClock;

    use super::*;

    fn bool_cache(clock: Arc<ManualClock>) -> Cache<bool> {
        Cache::new(clock, asymmetric(|ok: &bool| *ok))
    }

    async fn get(cache: &Cache<bool>, key: &str, value: bool, calls: &mut u32) -> bool {
        let token = CancellationToken::new();
        cache
            .get(&token, key, || async {
                *calls += 1;
                value
            })
            .await
    }

    #[tokio::test]
    async fn asymmetric_ttl() {
        let second = Duration::from_secs(1);
        let cases = [
            ("ok cached within 5m", true, OK_TTL - second, 1),
            ("ok reprobes after 5m", true, OK_TTL + second, 2),
            ("not ok cached within 30s", false, NOT_OK_TTL - second, 1),
            ("not ok reprobes after 30s", false, NOT_OK_TTL + second, 2),
        ];
        for (name, ok, advance, want) in cases {
            let clock = ManualClock::new();
            let cache = bool_cache(clock.clone());
            let mut calls = 0;
            get(&cache, "k", ok, &mut calls).await;
            clock.advance(advance);
            get(&cache, "k", ok, &mut calls).await;
            assert_eq!(calls, want, "{name}");
        }
    }

    #[tokio::test]
    async fn zero_ttl_is_never_fresh() {
        let cache = Cache::new(ManualClock::new(), |_: &bool| Duration::ZERO);
        let mut calls = 0;
        get(&cache, "k", true, &mut calls).await;
        get(&cache, "k", true, &mut calls).await;
        assert_eq!(calls, 2);
    }

    #[tokio::test]
    async fn keys_cache_separately() {
        let cache = bool_cache(ManualClock::new());
        let mut calls = 0;
        get(&cache, "a", true, &mut calls).await;
        get(&cache, "b", true, &mut calls).await;
        assert_eq!(calls, 2);
    }

    #[tokio::test]
    async fn a_cancelled_caller_is_not_cached() {
        let cache = bool_cache(ManualClock::new());
        let cancelled = CancellationToken::new();
        cancelled.cancel();
        cache.get(&cancelled, "k", || async { false }).await;
        assert_eq!(cache.peek("k"), None);
        let mut calls = 0;
        get(&cache, "k", true, &mut calls).await;
        assert_eq!(calls, 1);
    }

    #[tokio::test]
    async fn a_probe_may_call_the_cache() {
        let cache = bool_cache(ManualClock::new());
        let token = CancellationToken::new();
        let got = cache
            .get(&token, "outer", || {
                cache.get(&token, "inner", || async { true })
            })
            .await;
        assert!(got);
    }

    #[tokio::test]
    async fn keys_peek_forget_clear() {
        let cache = bool_cache(ManualClock::new());
        let mut calls = 0;
        get(&cache, "ok", true, &mut calls).await;
        get(&cache, "bad", false, &mut calls).await;
        assert_eq!(cache.keys(|ok| *ok), ["ok"]);
        cache.forget(&["ok", "missing"]);
        assert_eq!(cache.peek("ok"), None);
        cache.forget_unless(|key| key != "bad");
        assert_eq!(cache.peek("bad"), None);
        get(&cache, "bad", false, &mut calls).await;
        cache.clear();
        assert_eq!(cache.peek("bad"), None);
    }

    #[test]
    fn path_locator() {
        let dir = tempfile::tempdir().expect("temp dir");
        let tool = |name: &str| {
            let sub = dir.path().join(name);
            fs::create_dir_all(&sub).expect("dir");
            let path = sub.join("gh");
            fs::write(&path, "#!/bin/sh\n").expect("write");
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).expect("mode");
            path
        };
        let (on_path, first, second, configured) =
            (tool("path"), tool("brew"), tool("local"), tool("x"));
        let absent = dir.path().join("absent/gh");
        let path = |file: &Path| file.parent().expect("parent").as_os_str().to_os_string();
        let empty = dir.path().as_os_str().to_os_string();
        let text = |file: &Path| file.display().to_string();

        // Name, PATH, candidates, configured, hit, probed count.
        type Case<'a> = (
            &'a str,
            &'a OsString,
            [&'a PathBuf; 2],
            String,
            Option<&'a PathBuf>,
            usize,
        );
        let cases: [Case<'_>; 6] = [
            (
                "PATH wins",
                &path(&on_path),
                [&first, &second],
                String::new(),
                Some(&on_path),
                1,
            ),
            (
                "first candidate before second",
                &empty,
                [&first, &second],
                String::new(),
                Some(&first),
                2,
            ),
            (
                "second candidate",
                &empty,
                [&absent, &second],
                String::new(),
                Some(&second),
                3,
            ),
            (
                "miss lists every step",
                &empty,
                [&absent, &absent],
                String::new(),
                None,
                3,
            ),
            (
                "configured first",
                &empty,
                [&absent, &second],
                text(&configured),
                Some(&configured),
                1,
            ),
            (
                "configured miss falls through",
                &empty,
                [&absent, &second],
                text(&absent),
                Some(&second),
                4,
            ),
        ];
        for (name, path, candidates, configured, want, probed) in cases {
            let locator = PathLocator {
                name: "gh".to_owned(),
                candidates: candidates.map(Clone::clone).to_vec(),
                path: Some(path.clone()),
            };
            let got = locator.locate(&configured);
            assert_eq!(got.path.as_ref(), want, "{name}: {:?}", got.probed);
            assert_eq!(got.probed.len(), probed, "{name}: {:?}", got.probed);
        }
        assert_eq!(
            homebrew_paths("gh"),
            [
                PathBuf::from("/opt/homebrew/bin/gh"),
                PathBuf::from("/usr/local/bin/gh")
            ]
        );
    }

    #[test]
    fn version_line() {
        let cases = [
            ("git version 2.42.0\n", "git", Some("2.42.0")),
            (
                "git version 2.42.0 (Apple Git-135)\n",
                "git",
                Some("2.42.0"),
            ),
            ("gh version 2.42.0 (2024-01-08)\n", "gh", Some("2.42.0")),
            ("gh version 2.42.0\n", "git", None),
            ("not git output at all\n", "git", None),
            ("", "git", None),
        ];
        for (output, name, want) in cases {
            assert_eq!(parse_version_line(output, name), want, "{output:?}");
        }
    }

    #[test]
    fn versions_compare() {
        let cases = [
            ("2.37.9", "2.38.0", true),
            ("2.38.0", "2.38.0", false),
            ("2.39.0", "2.38.0", false),
            ("2.38.0.windows.1", "2.38.0", false),
            ("1.9.9", "2.38.0", true),
        ];
        for (a, b, want) in cases {
            assert_eq!(version_less(a, b), want, "{a} < {b}");
        }
    }
}
