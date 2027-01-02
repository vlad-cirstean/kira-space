//! The bare clone under `.sync/repo.git`: no worktree, no hooks, and every git run of config sync.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use kira_base::mask::Masker;
use kira_git_porcelain::ls_tree::{ls_tree_args, parse_ls_tree};
use kira_git_porcelain::op_error::classify_op_error;
use kira_git_porcelain::ops::{fetch_refspecs_args, remote_url_list_args};
use kira_messages::messages::catalog::backend as catalog;
use kira_process::run::Env;
use kira_service::Ctx;
use kira_svc_gitclient::catfile::{CatError, Session};
use kira_svc_gitclient::{Call, Discovery, Runner, Spec};
use kira_wire::configsync::Problem;

use crate::manifest;
use crate::modules::MANIFEST_FILE;
use crate::repos::{Origins, classify_origins};
use crate::settings::sync_dir;
use crate::tree::{Blob, MAX_BLOB_BYTES, MAX_ENTRIES, ReadError, SharedTree, module_file};

const MIRROR_DIR: &str = "repo.git";
/// Only these transports, whatever the user's git configuration allows.
const PROTOCOLS: &str = "file:https:ssh";

/// A failed fetch or tree read, classified.
#[derive(Clone, Debug)]
pub(crate) struct Failure {
    pub problem: Problem,
    /// Worth trying again on its own.
    pub transient: bool,
}

fn failure(kind: &str, message: impl Into<String>, transient: bool) -> Failure {
    Failure {
        problem: Problem {
            kind: kind.to_owned(),
            message: message.into(),
        },
        transient,
    }
}

/// The first line of git's text, without the repository's address.
fn first_line(text: &str, url: &str) -> String {
    let text = Masker::new([url]).mask(text.trim()).into_owned();
    text.split('\n').next().unwrap_or_default().to_owned()
}

fn classify_fetch(stderr: &str, url: &str) -> Failure {
    if stderr.contains("couldn't find remote ref") {
        let message = catalog::SPACE_CONFIG_SYNC_BRANCH_MISSING_BODY.text();
        return failure("branch", message, false);
    }
    match classify_op_error(stderr) {
        "AuthFailed" => failure(
            "auth",
            catalog::SPACE_CONFIG_SYNC_AUTH_REQUIRED_BODY.text(),
            false,
        ),
        "NetworkFailed" | "LockHeld" => failure("network", first_line(stderr, url), true),
        "RemoteNotFound" => failure(
            "notFound",
            catalog::SPACE_CONFIG_SYNC_REPO_NOT_FOUND_BODY.text(),
            false,
        ),
        _ => failure("git", first_line(stderr, url), false),
    }
}

/// How config sync reaches the user's git.
pub struct Git {
    pub runner: Arc<dyn Runner>,
    pub discovery: Discovery,
    /// The git path of the settings; empty means discovery.
    pub configured: Box<dyn Fn() -> String + Send + Sync>,
}

pub(crate) struct Mirror {
    dir: PathBuf,
    git: Git,
}

impl Mirror {
    pub(crate) fn new(home: &Path, git: Git) -> Self {
        Self {
            dir: sync_dir(home).join(MIRROR_DIR),
            git,
        }
    }

    async fn path(&self, ctx: &Ctx) -> Result<PathBuf, Failure> {
        let call = Call::new(ctx.clone());
        let status = self
            .git
            .discovery
            .status(&call, &(self.git.configured)())
            .await;
        if status.kind != "ok" {
            let message = catalog::SPACE_CONFIG_SYNC_GIT_UNAVAILABLE_BODY.text();
            return Err(failure("git", message, false));
        }
        Ok(PathBuf::from(status.path))
    }

    /// One git command in `dir`; a non-zero exit is classified.
    async fn run(
        &self,
        ctx: &Ctx,
        dir: &Path,
        args: Vec<OsString>,
        env: Env,
        read_only: bool,
        url: &str,
    ) -> Result<Vec<u8>, Failure> {
        let git = self.path(ctx).await?;
        let mut all: Env = vec![("GIT_ALLOW_PROTOCOL".into(), PROTOCOLS.into())];
        all.extend(env);
        let spec = Spec {
            dir: Some(dir.to_owned()),
            args,
            read_only,
            env: all,
            // Without a terminal, so that a prompt cannot hang the run.
            session: true,
            ..Spec::default()
        };
        let result = self
            .git
            .runner
            .run(&Call::new(ctx.clone()), &git, spec)
            .await;
        let cut = || failure("network", "context deadline exceeded", true);
        match result {
            Ok(output) if output.code == 0 => Ok(output.stdout),
            _ if ctx.is_cancelled() => Err(cut()),
            Ok(output) => Err(classify_fetch(
                &String::from_utf8_lossy(&output.stderr),
                url,
            )),
            Err(error) => Err(failure("git", first_line(&error.to_string(), url), false)),
        }
    }

    /// Updates the mirror from `url` and gives the branch tip. With no `env` a credential prompt
    /// fails at once.
    pub(crate) async fn fetch(
        &self,
        ctx: &Ctx,
        url: &str,
        branch: &str,
        env: Env,
    ) -> Result<String, Failure> {
        let parent = self.dir.parent().map(Path::to_path_buf).unwrap_or_default();
        let (made, head) = (parent.clone(), self.dir.join("HEAD"));
        let exists = ctx
            .blocking(move || {
                let files = kira_files::Service::host();
                files.mkdir_all(&made).map_err(|error| error.to_string())?;
                Ok::<_, String>(files.exists(&head).unwrap_or(false))
            })
            .await
            .map_err(|error| failure("git", error.message, false))?
            .map_err(|error| failure("git", error, false))?;
        if !exists {
            let args = ["init", "--bare", "--quiet", MIRROR_DIR].map(OsString::from);
            self.run(ctx, &parent, args.into(), Env::new(), false, url)
                .await?;
        }
        let set = ["config", "remote.origin.url", url].map(OsString::from);
        self.run(ctx, &self.dir, set.into(), Env::new(), false, url)
            .await?;
        let tracking = format!("refs/remotes/origin/{branch}");
        let refspec = format!("+refs/heads/{branch}:{tracking}");
        let mut args = fetch_refspecs_args("origin", &[&refspec]);
        args.push("--no-tags".into());
        self.run(ctx, &self.dir, args, env, false, url).await?;
        let tip = format!("{tracking}^{{commit}}");
        let args = ["rev-parse", "--verify", "--quiet", &tip].map(OsString::from);
        let out = self
            .run(ctx, &self.dir, args.into(), Env::new(), true, url)
            .await?;
        Ok(String::from_utf8_lossy(&out).trim().to_owned())
    }

    /// The manifest of `commit` and the files of its modules.
    pub(crate) async fn read_tree(
        &self,
        ctx: &Ctx,
        commit: &str,
        url: &str,
    ) -> Result<SharedTree, Failure> {
        let args = ls_tree_args(commit);
        let out = self
            .run(ctx, &self.dir, args, Env::new(), true, url)
            .await?;
        let listing = parse_ls_tree(&out)
            .map_err(|error| failure("git", first_line(&error.to_string(), url), false))?;
        let blobs: Vec<Blob> = listing
            .blobs
            .into_iter()
            .filter_map(|blob| {
                Some(Blob {
                    path: String::from_utf8(blob.path.into()).ok()?,
                    object: blob.object,
                })
            })
            .collect();
        let mut read: BTreeMap<String, _> = BTreeMap::new();
        if listing.entries <= MAX_ENTRIES {
            self.read_blobs(ctx, url, &blobs, &mut read).await?;
        }
        SharedTree::read(commit, listing.entries, &blobs, |object| {
            read.get(object).cloned().unwrap_or_else(|| {
                let problem = failure("git", "an object of the listing was not read", false);
                Err(ReadError::Failed(problem.problem))
            })
        })
        .map_err(|problem| Failure {
            transient: problem.kind == "git" && ctx.is_cancelled(),
            problem,
        })
    }

    /// Reads the manifest, then the files it lists, up to the first that cannot be read; the
    /// tree's reader asks in the same order and reports that one.
    async fn read_blobs(
        &self,
        ctx: &Ctx,
        url: &str,
        blobs: &[Blob],
        into: &mut BTreeMap<String, Result<Vec<u8>, ReadError>>,
    ) -> Result<(), Failure> {
        let Some(listed) = blobs.iter().find(|blob| blob.path == MANIFEST_FILE) else {
            return Ok(());
        };
        let git = self.path(ctx).await?;
        let objects = Session::new(
            ctx,
            self.git.runner.clone(),
            git,
            self.dir.clone(),
            MAX_BLOB_BYTES as u64,
        );
        let one = async |object: &str| match objects.read(ctx, object).await {
            Ok((_, data)) => Ok(data),
            Err(CatError::TooLarge(_)) => Err(ReadError::TooLarge),
            Err(error) => {
                let message = first_line(&error.to_string(), url);
                Err(ReadError::Failed(failure("git", message, false).problem))
            }
        };
        let manifest = one(&listed.object).await;
        let modules = manifest
            .as_ref()
            .ok()
            .and_then(|data| manifest::parse(data).ok())
            .unwrap_or_default();
        into.insert(listed.object.clone(), manifest);
        for blob in blobs {
            if module_file(&blob.path, &modules).is_none() {
                continue;
            }
            let data = one(&blob.object).await;
            let failed = data.is_err();
            into.insert(blob.object.clone(), data);
            if failed {
                break;
            }
        }
        objects.close().await;
        Ok(())
    }

    /// What the origin remote of the repository at `repo` says; none for one git cannot tell.
    pub(crate) async fn origins(&self, ctx: &Ctx, repo: &str) -> Origins {
        let args = remote_url_list_args("origin");
        let out = self
            .run(ctx, Path::new(repo), args, Env::new(), true, "")
            .await;
        out.map(|out| classify_origins(&String::from_utf8_lossy(&out)))
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_fetch_never_quotes_the_address() {
        let url = "ssh://hunter2-seeded-5d20@git.example.com/acme/config.git";
        for stderr in [
            format!("fatal: unable to access '{url}': boom\nmore"),
            format!("fatal: unable to access '{url}': Could not resolve host: git.example.com"),
        ] {
            let message = classify_fetch(&stderr, url).problem.message;
            assert!(!message.contains("hunter2"), "{message}");
            assert!(!message.contains('\n'), "{message}");
        }
    }
}
