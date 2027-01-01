use std::fs;
use std::os::unix::fs::PermissionsExt as _;

use super::*;

struct NoShell;

impl ShellLookup for NoShell {
    fn command_v<'a>(
        &'a self,
        _: &'a CancellationToken,
        _: &'a Path,
        _: Env,
        _: &'a str,
    ) -> BoxFuture<'a, Vec<u8>> {
        Box::pin(async { Vec::new() })
    }
}

fn program(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, "#!/bin/sh\n").expect("write program");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).expect("executable");
    path
}

#[tokio::test]
async fn newer_binary_earlier_on_path_wins() {
    let older = tempfile::tempdir().expect("temp dir");
    let newer = tempfile::tempdir().expect("temp dir");
    let old = program(older.path(), "kira-test-cli");
    let mut path = newer.path().as_os_str().to_os_string();
    path.push(":");
    path.push(older.path());
    let environ: Environ = Arc::new(move || vec![(OsString::from("PATH"), path.clone())]);
    let lookup = Lookup::new(environ, Arc::new(NoShell));
    let spec = CliSpec {
        name: "kira-test-cli",
        product: "Test",
        candidates: Vec::new(),
    };
    let cancel = CancellationToken::new();

    let first = lookup.resolve(&cancel, &spec, "").await;
    assert_eq!(first.path, Some(old));
    let new = program(newer.path(), "kira-test-cli");
    let second = lookup.resolve(&cancel, &spec, "").await;
    assert_eq!(second.path, Some(new));
}
