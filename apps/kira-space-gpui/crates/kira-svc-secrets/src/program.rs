//! The storage key as the data program hands it over: on macOS that program reads the Keychain.

use std::path::Path;
use std::sync::Arc;

use kira_service::{BoxFuture, Ctx, ServiceError};
use kira_svc_store::{Db, holds_sealed};
use kira_wire::door::{KeyRead, StorageKey};
use kira_wire::door_in::DOOR_KEY_READ;
use kira_wire::hostcall;
use tokio::sync::OnceCell;

use crate::key::Key;
use crate::keyring::{KeyAnswer, KeySource};

/// Reads through [`DOOR_KEY_READ`]. A new key over values sealed with a lost one is made only once
/// the user chose it.
pub struct ProgramKeys {
    home: String,
    db: Db,
    /// The user's choice. Asked for at most once per run.
    new_key: Arc<OnceCell<bool>>,
}

impl ProgramKeys {
    pub fn new(home: &Path, db: Db) -> Self {
        Self {
            home: home.to_string_lossy().into_owned(),
            db,
            new_key: Arc::default(),
        }
    }
}

/// Anything but a clear yes is a no, a shell without this call included.
async fn ask(ctx: &Ctx) -> bool {
    ctx.host()
        .call("dialog.confirmNewKey", |host| {
            host.dialog_confirm_new_key(hostcall::Empty::default())
        })
        .await
        .is_ok_and(|answer| answer.confirmed)
}

fn answer_of(read: &StorageKey) -> KeyAnswer {
    match read.state.as_str() {
        "ok" => Key::from_wire(&read.key).map_or(KeyAnswer::Malformed, KeyAnswer::Ok),
        "missing" => KeyAnswer::Missing,
        "refused" => KeyAnswer::Refused,
        "locked" => KeyAnswer::Locked,
        "malformed" => KeyAnswer::Malformed,
        _ => KeyAnswer::Failed,
    }
}

impl KeySource for ProgramKeys {
    fn read(&self, ctx: Ctx) -> BoxFuture<'static, Result<KeyAnswer, ServiceError>> {
        let (home, db, new_key) = (self.home.clone(), self.db.clone(), self.new_key.clone());
        Box::pin(async move {
            // A check that cannot run counts as sealed.
            let sealed = db
                .read(&ctx, |conn| Ok(holds_sealed(conn)))
                .await
                .unwrap_or(true);
            let confirmed = new_key.get() == Some(&true);
            let mut args = KeyRead {
                home,
                may_create: confirmed || !sealed,
                user_confirmed: confirmed,
            };
            let mut read = ctx.door(DOOR_KEY_READ, args.clone()).await?;
            // The program answers this over values of its own too, when this side found none.
            if read.state == "missing" && !confirmed && *new_key.get_or_init(|| ask(&ctx)).await {
                args.may_create = true;
                args.user_confirmed = true;
                read = ctx.door(DOOR_KEY_READ, args).await?;
            }
            Ok(answer_of(&read))
        })
    }
}
