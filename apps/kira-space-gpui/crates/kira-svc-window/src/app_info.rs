//! `AppService`: what the About view shows.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use kira_release::consts::REPO_URL;
use kira_service::{Registry, Service};
use kira_wire::bridge::{APP_SERVICE_INFO, AppInfo};
use tokio::sync::watch;
use tokio::time::timeout;

/// The longest the info waits for the data program to say its toolchain.
const PROGRAM_LIMIT: Duration = Duration::from_secs(5);

pub struct AppService {
    version: String,
    home: PathBuf,
    /// The Go version of the data program, empty until it said it. Closed without one.
    go: watch::Receiver<String>,
}

impl AppService {
    pub fn new(version: String, home: PathBuf, go: watch::Receiver<String>) -> Arc<Self> {
        Arc::new(Self { version, home, go })
    }

    async fn info(&self) -> AppInfo {
        let mut go = self.go.clone();
        let said = match timeout(PROGRAM_LIMIT, go.wait_for(|v| !v.is_empty())).await {
            Ok(Ok(version)) => version.clone(),
            _ => String::new(),
        };
        AppInfo {
            app_version: self.version.clone(),
            go: said,
            kira_home: self.home.to_string_lossy().into_owned(),
            repo_url: REPO_URL.to_owned(),
        }
    }
}

impl Service for AppService {
    fn name(&self) -> &'static str {
        "app info"
    }

    fn register(self: Arc<Self>, to: &mut Registry) {
        to.method(APP_SERVICE_INFO, |service: Arc<Self>, _, _| async move {
            Ok(service.info().await)
        });
    }
}
