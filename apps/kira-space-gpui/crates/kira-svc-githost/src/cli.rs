//! What the providers built on a CLI have in common.

use std::sync::Arc;

use kira_base::clock::{Clock, SystemClock};
use kira_process::probe::{Locator, PathLocator, homebrew_paths};

/// Finds a provider's CLI.
pub type SharedLocator = Arc<dyn Locator + Send + Sync>;

/// The seams of a provider's CLI; `None` takes the real one.
pub struct CliOptions<R: ?Sized> {
    pub locator: Option<SharedLocator>,
    pub runner: Option<Arc<R>>,
    pub clock: Option<Arc<dyn Clock>>,
}

impl<R: ?Sized> Default for CliOptions<R> {
    fn default() -> Self {
        Self {
            locator: None,
            runner: None,
            clock: None,
        }
    }
}

impl<R: ?Sized> CliOptions<R> {
    /// With the real seams of `program` where none was given.
    pub(crate) fn resolve(
        self,
        program: &'static str,
        runner: impl FnOnce() -> Arc<R>,
    ) -> (SharedLocator, Arc<R>, Arc<dyn Clock>) {
        (
            self.locator
                .unwrap_or_else(|| Arc::new(PathLocator::new(program, homebrew_paths(program)))),
            self.runner.unwrap_or_else(runner),
            self.clock.unwrap_or_else(|| Arc::new(SystemClock)),
        )
    }
}

/// A provider's calls: what it knows of its CLI and how it starts it.
pub(crate) struct Cli<D, R: ?Sized> {
    pub(crate) discovery: Arc<D>,
    pub(crate) runner: Arc<R>,
}

impl<D, R: ?Sized> Cli<D, R> {
    pub(crate) fn new(discovery: Arc<D>, runner: Arc<R>) -> Self {
        Self { discovery, runner }
    }
}

/// The `Provider` methods that read the same over either client: `ID`, `TERMS`, `remote` and
/// `self.client` of the invoking module.
macro_rules! shared_provider_methods {
    () => {
        fn id(&self) -> &'static str {
            ID
        }

        fn terms(&self) -> &'static Terms {
            &TERMS
        }

        fn parse_remote(&self, url: &str) -> Option<Repo> {
            remote::parse_remote(url)
        }

        fn account<'a>(&'a self, call: &'a Ctx, repo: &'a Repo) -> BoxFuture<'a, String> {
            Box::pin(async move { self.status(call, repo).await.account })
        }

        fn for_commit<'a>(
            &'a self,
            call: &'a Ctx,
            repo: &'a Repo,
            sha: &'a str,
        ) -> BoxFuture<'a, Answer<Vec<ChangeRequest>>> {
            Box::pin(self.client.for_commit(call, repo, sha))
        }

        fn for_branch<'a>(
            &'a self,
            call: &'a Ctx,
            repo: &'a Repo,
            branch: &'a str,
        ) -> BoxFuture<'a, Answer<Vec<ChangeRequest>>> {
            Box::pin(self.client.for_branch(call, repo, branch))
        }

        fn open<'a>(
            &'a self,
            call: &'a Ctx,
            repo: &'a Repo,
        ) -> BoxFuture<'a, Answer<Vec<ChangeRequest>>> {
            Box::pin(self.client.open(call, repo))
        }

        fn sync(&self) -> Option<&dyn ChangeRequestSync> {
            Some(self)
        }

        fn reviews(&self) -> Option<&dyn Reviews> {
            Some(self)
        }

        fn line_comments(&self) -> Option<&dyn LineComments> {
            Some(self)
        }

        fn links(&self) -> Option<&dyn ChangeRequestLinks> {
            Some(self)
        }

        fn branch_links(&self) -> Option<&dyn BranchLinks> {
            Some(self)
        }

        fn cli(&self) -> Option<&dyn CliSetup> {
            Some(self)
        }
    };
}

pub(crate) use shared_provider_methods;
