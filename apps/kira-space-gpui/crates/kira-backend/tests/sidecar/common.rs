//! A real sidecar on a temporary home: what drives it.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, PoisonError, RwLockWriteGuard};

use kira_backend::fake::FakeHost;
use kira_backend::{Backend, StartError, StartOptions, start};

pub(crate) use crate::home::{Home, MACHINE, TestResult, eventually, repo_root, shared, sidecar};

pub(crate) fn alone() -> RwLockWriteGuard<'static, ()> {
    MACHINE.write().unwrap_or_else(PoisonError::into_inner)
}

impl Home {
    pub(crate) fn options(&self, host: Arc<FakeHost>) -> TestResult<StartOptions> {
        let mut options = StartOptions::new("/usr/bin/env", env!("CARGO_PKG_VERSION"));
        options.args = self.environment();
        options.args.push(sidecar()?.into());
        options.host = Some(host);
        Ok(options)
    }

    pub(crate) fn start(
        &self,
        host: Arc<FakeHost>,
    ) -> TestResult<Result<Arc<dyn Backend>, StartError>> {
        Ok(start(self.options(host)?))
    }

    pub(crate) fn git(&self, directory: &Path, args: &[&str]) -> TestResult {
        let status = Command::new("git")
            .args(args)
            .current_dir(directory)
            .env("GIT_CONFIG_GLOBAL", self.root.join("home/.gitconfig"))
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .status()?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("git {args:?}: {status}").into())
        }
    }

    /// A repository with one commit per subject, each adding a file.
    pub(crate) fn repository(&self, name: &str, subjects: &[&str]) -> TestResult<PathBuf> {
        let path = self.work().join(name);
        fs::create_dir_all(&path)?;
        self.git(&path, &["init", "-q"])?;
        for (index, subject) in subjects.iter().enumerate() {
            fs::write(
                path.join(format!("file{index}.txt")),
                format!("{subject}\n"),
            )?;
            self.git(&path, &["add", "-A"])?;
            self.git(&path, &["commit", "-qm", subject])?;
        }
        Ok(path)
    }
}

/// What a `Mutex` in a test holds, whether or not another test thread panicked.
pub(crate) fn locked<T: Clone>(value: &Mutex<T>) -> T {
    value.lock().unwrap_or_else(PoisonError::into_inner).clone()
}
