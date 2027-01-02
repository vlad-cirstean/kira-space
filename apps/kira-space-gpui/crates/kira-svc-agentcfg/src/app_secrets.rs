//! The app's agent credentials: the [`SecretStore`] over `secret_values`.

use std::sync::{Arc, OnceLock};

use futures_util::future::BoxFuture;
use kira_base::clock::Clock;
use kira_service::{Ctx, ServiceError};
use kira_svc_secrets::{Cipher, Scope, Secrets, rows};
use kira_svc_store::Db;
use kira_wire::Secret;
use kira_wire::secrets::Status;

use crate::secrets::{Opened, SecretStore, SecretStoreError};

const OWNER: &str = "agent";
const UNREAD: &str = "the storage key has not been read";

/// The synchronous calls use the key only once something awaited it: [`AppSecrets::ready`].
pub struct AppSecrets {
    db: Db,
    secrets: Arc<Secrets>,
    clock: Arc<dyn Clock>,
    /// For a launch, which passes no context.
    ctx: OnceLock<Ctx>,
}

impl AppSecrets {
    pub fn new(db: Db, secrets: Arc<Secrets>, clock: Arc<dyn Clock>) -> Self {
        Self {
            db,
            secrets,
            clock,
            ctx: OnceLock::new(),
        }
    }

    /// The backend's context, given once at the start.
    pub fn attach(&self, ctx: Ctx) {
        self.ctx.set(ctx).ok();
    }

    /// Reads the storage key, which may wait for a person.
    pub async fn ready(&self, ctx: &Ctx) -> Result<Status, ServiceError> {
        self.secrets.status(ctx).await
    }

    fn cipher(&self) -> Result<&Cipher, SecretStoreError> {
        self.secrets
            .loaded()
            .ok_or_else(|| SecretStoreError(UNREAD.to_owned()))
    }
}

fn failed(error: ServiceError) -> SecretStoreError {
    SecretStoreError(error.message)
}

fn opened(rows: rows::Opened) -> Opened {
    Opened {
        values: rows
            .values
            .into_iter()
            .map(|(name, plain)| (name, Secret(plain.reveal().to_owned())))
            .collect(),
        unreadable: rows.unreadable,
    }
}

impl SecretStore for AppSecrets {
    fn status(&self) -> Status {
        match self.secrets.loaded() {
            Some(cipher) => cipher.status().clone(),
            None => Status {
                reason: Some(UNREAD.to_owned()),
                ..Status::default()
            },
        }
    }

    fn names(&self) -> Result<Vec<String>, SecretStoreError> {
        self.db
            .blocking_read(|conn| rows::names(conn, Scope::AgentCredential, OWNER))
            .map_err(failed)
    }

    fn open(&self) -> Result<Opened, SecretStoreError> {
        let cipher = self.cipher()?;
        self.db
            .blocking_read(|conn| rows::open(conn, cipher, Scope::AgentCredential, OWNER))
            .map(opened)
            .map_err(failed)
    }

    fn open_for_launch(&self) -> BoxFuture<'_, Result<Opened, SecretStoreError>> {
        Box::pin(async {
            let ctx = self
                .ctx
                .get()
                .ok_or_else(|| SecretStoreError(UNREAD.to_owned()))?;
            self.ready(ctx).await.map_err(failed)?;
            let secrets = Arc::clone(&self.secrets);
            self.db
                .read(ctx, move |conn| {
                    let cipher = secrets
                        .loaded()
                        .ok_or_else(|| ServiceError::new(kira_service::codes::INTERNAL, UNREAD))?;
                    rows::open(conn, cipher, Scope::AgentCredential, OWNER)
                })
                .await
                .map(opened)
                .map_err(failed)
        })
    }

    fn put(&self, name: &str, value: &Secret) -> Result<(), SecretStoreError> {
        let cipher = self.cipher()?;
        let now = self.clock.now().timestamp().as_millisecond();
        self.db
            .blocking_write(|tx| {
                rows::put(
                    tx,
                    cipher,
                    Scope::AgentCredential,
                    OWNER,
                    name,
                    &value.0,
                    now,
                )
            })
            .map_err(failed)
    }

    fn delete(&self, name: &str) -> Result<(), SecretStoreError> {
        self.db
            .blocking_write(|tx| rows::delete(tx, Scope::AgentCredential, OWNER, name))
            .map_err(failed)
    }
}
