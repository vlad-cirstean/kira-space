//! `SettingsService` and `LayoutService`, and the settings the other areas read.

use kira_base::sync::unpoisoned;
use std::sync::{Arc, Mutex, MutexGuard};

use kira_service::{BoxFuture, Ctx, Registry, Service, ServiceError, codes, log};
use kira_svc_store::{Connection, Db};
use kira_wire::bridge::{
    LAYOUT_SERVICE_GET_ALL, LAYOUT_SERVICE_SET, SETTINGS_SERVICE_GET_ALL, SETTINGS_SERVICE_SET,
};
use kira_wire::channels::{LAYOUT_CHANGED, SETTINGS_CHANGED};
use kira_wire::door_out::{DOOR_SETTINGS_GET, DOOR_SETTINGS_SET_SERVER_ENABLED};
use kira_wire::{Empty, Json, door, model};
use tokio::sync::watch;

use crate::block::Block;
use crate::layout;
use crate::leaves::read;
use crate::read::{Stored, decode, raw_json, warn_exec_rules};
use crate::sql;
use crate::{validate, write};

/// The rows as [`load`] read them, for [`SettingsService::new`].
pub struct Loaded(Stored);

impl Loaded {
    /// `advanced.gitLogLevel`, for the log before any service starts.
    pub fn log_level(&self) -> &str {
        &self.0.settings.advanced.git_log_level
    }
}

/// Reads every stored setting. Blocks.
pub fn load(conn: &Connection) -> Result<Loaded, rusqlite::Error> {
    Ok(Loaded(decode(&read(conn, sql::SETTINGS_ALL)?)))
}

struct State {
    stored: Stored,
    /// The Go program's answer on the stored exec rules; `None` until it gave one.
    rules_compile: Option<bool>,
}

impl State {
    fn pending(&self) -> bool {
        self.stored.needs_check() && self.rules_compile.is_none()
    }

    /// What the app reads: rules without a verdict for them count as invalid.
    fn view(&self) -> model::Settings {
        let mut settings = self.stored.settings.clone();
        if self.stored.needs_check() && self.rules_compile != Some(true) {
            settings.db_mcp.exec_rules.clear();
            settings.db_mcp.exec_defaults.clear();
            settings.db_mcp.exec_rules_invalid = true;
        }
        settings
    }

    /// What the Go program sees. The exec rows travel as stored, and it compiles them itself.
    fn door(&self) -> door::Settings {
        let settings = &self.stored.settings;
        let (db, api, exec) = (&settings.db_mcp, &settings.api, &self.stored.exec);
        let empty_list = Json::Array(Vec::new());
        let empty_map = Json::Object(Default::default());
        door::Settings {
            api: door::ApiSettings {
                http_version: api.http_version.clone(),
                request_timeout_ms: api.request_timeout_ms,
                max_response_mb: api.max_response_mb,
                ssl_verify: api.ssl_verify,
                follow_redirects: api.follow_redirects,
                max_redirects: api.max_redirects,
                disable_cookie_jar: api.disable_cookie_jar,
            },
            db_mcp: door::DbMcpSettings {
                server_enabled: db.server_enabled,
                preview_responses: db.preview_responses,
                focus_on_approval: db.focus_on_approval,
                exec_rules: raw_json(exec.rules.as_deref(), empty_list),
                exec_defaults: raw_json(exec.defaults.as_deref(), empty_map.clone()),
                exec_review: raw_json(exec.review.as_deref(), empty_map),
                exec_rules_invalid: db.exec_rules_invalid || self.rules_compile == Some(false),
                kept_retention_minutes: db.kept_retention_minutes,
                exec_tool: db.exec_tool,
                exec_unknown: db.exec_unknown.clone(),
            },
            cache_budget_mb: settings.cache.l2_budget_mb,
            expensive_query_rows: settings.advanced.expensive_query_rows,
            log_level: settings.advanced.git_log_level.clone(),
        }
    }
}

/// The one writer of settings and layout. Other areas read through [`SettingsService::current`]
/// and [`SettingsService::watch`], with no database call.
pub struct SettingsService {
    db: Db,
    block: Arc<dyn Block>,
    state: Mutex<State>,
    /// Orders a write and its effects, so that two writes cannot swap their events.
    effects: tokio::sync::Mutex<()>,
    watchers: watch::Sender<Arc<model::Settings>>,
    applied: Mutex<Vec<Effect>>,
}

/// Runs before a write is answered, so that its caller finds the change in effect.
pub type Effect = Arc<dyn Fn(Ctx, Arc<model::Settings>) -> BoxFuture<'static, ()> + Send + Sync>;

impl SettingsService {
    pub fn new(db: Db, loaded: Loaded, block: Arc<dyn Block>) -> Arc<Self> {
        let state = State {
            stored: loaded.0,
            rules_compile: None,
        };
        let watchers = watch::Sender::new(Arc::new(state.view()));
        Arc::new(Self {
            db,
            block,
            state: Mutex::new(state),
            effects: tokio::sync::Mutex::new(()),
            watchers,
            applied: Mutex::default(),
        })
    }

    fn state(&self) -> MutexGuard<'_, State> {
        unpoisoned(self.state.lock())
    }

    /// The settings now.
    pub fn current(&self) -> Arc<model::Settings> {
        Arc::new(self.state().view())
    }

    pub fn on_applied(&self, effect: Effect) {
        unpoisoned(self.applied.lock()).push(effect);
    }

    /// Told of every change, after its other effects.
    pub fn watch(&self) -> watch::Receiver<Arc<model::Settings>> {
        self.watchers.subscribe()
    }

    /// Asks for the verdict on stored exec rules that have none. The caller holds `effects`. No
    /// answer leaves them invalid, and the next read asks again.
    async fn judge(&self, ctx: &Ctx) {
        let exec = {
            let state = self.state();
            if !state.pending() {
                return;
            }
            let db = &state.stored.settings.db_mcp;
            serde_json::to_value(&db.exec_rules).and_then(|rules| {
                Ok(door::ExecSettings {
                    exec_rules: rules,
                    exec_defaults: serde_json::to_value(&db.exec_defaults)?,
                    exec_unknown: db.exec_unknown.clone(),
                })
            })
        };
        let verdict = match exec {
            Ok(exec) => self.block.check(ctx, exec).await,
            Err(error) => Err(error.into()),
        };
        match verdict {
            Ok(verdict) => {
                if !verdict.error.is_empty() {
                    warn_exec_rules(&verdict.error);
                }
                self.state().rules_compile = Some(verdict.error.is_empty());
            }
            Err(error) => warn_exec_rules(&error.message),
        }
    }

    async fn get_all(&self, ctx: &Ctx) -> Result<model::Settings, ServiceError> {
        if self.state().pending() {
            let _effects = self.effects.lock().await;
            self.judge(ctx).await;
            self.watchers.send_replace(self.current());
        }
        Ok(self.state().view())
    }

    /// The patched exec rules or defaults, each judged on its own before the save.
    async fn check_exec(&self, ctx: &Ctx, patch: &model::DbMcpPatch) -> Result<(), ServiceError> {
        let exec = |rules: Json, defaults: Json| door::ExecSettings {
            exec_rules: rules,
            exec_defaults: defaults,
            exec_unknown: "allow".to_owned(),
        };
        let mut parts = Vec::new();
        if let Some(rules) = &patch.exec_rules {
            parts.push(("execRules", exec(serde_json::to_value(rules)?, Json::Null)));
        }
        if let Some(defaults) = &patch.exec_defaults {
            parts.push((
                "execDefaults",
                exec(Json::Null, serde_json::to_value(defaults)?),
            ));
        }
        for (name, part) in parts {
            let verdict = self.block.check(ctx, part).await?;
            if !verdict.error.is_empty() {
                return Err(refused(&format!("model: dbMcp.{name}: {}", verdict.error)));
            }
        }
        Ok(())
    }

    async fn set(
        &self,
        ctx: &Ctx,
        patch: model::SettingsPatch,
    ) -> Result<model::Settings, ServiceError> {
        validate::before_exec(&patch).map_err(|why| refused(&why))?;
        if let Some(db) = &patch.db_mcp {
            self.check_exec(ctx, db).await?;
        }
        validate::after_exec(&patch).map_err(|why| refused(&why))?;

        let _effects = self.effects.lock().await;
        let level = patch
            .advanced
            .as_ref()
            .and_then(|a| a.git_log_level.clone());
        let stored = self
            .db
            .write(ctx, move |tx| {
                write::apply(tx, &patch)?;
                Ok(decode(&read(tx, sql::SETTINGS_ALL)?))
            })
            .await?;
        // The write is stored: a caller gone now must not leave the Go program on the old rules.
        let ctx = &ctx.detached();
        let (before, exec_changed) = {
            let mut state = self.state();
            let before = state.door();
            let exec_changed = state.stored.exec != stored.exec;
            if exec_changed {
                state.rules_compile = None;
            }
            state.stored = stored;
            (before, exec_changed)
        };
        if exec_changed {
            self.judge(ctx).await;
        }
        let (view, after) = {
            let state = self.state();
            (Arc::new(state.view()), state.door())
        };
        if let Some(level) = level {
            log::set_level(&level);
        }
        ctx.events().emit(SETTINGS_CHANGED, view.as_ref().clone());
        if after != before
            && let Err(error) = self.block.changed(ctx, after).await
        {
            tracing::warn!(
                scope = "settings",
                err = %error.message,
                "the data program was not told of changed settings"
            );
        }
        let effects = unpoisoned(self.applied.lock()).clone();
        for effect in effects {
            effect(ctx.clone(), view.clone()).await;
        }
        self.watchers.send_replace(view.clone());
        Ok(view.as_ref().clone())
    }

    /// `DoorSettings.Get`.
    pub fn door_get(&self) -> door::Settings {
        self.state().door()
    }

    /// `DoorSettings.SetServerEnabled`: the write of a patch of that one leaf.
    pub async fn door_set_server_enabled(
        &self,
        ctx: &Ctx,
        args: door::ServerEnabled,
    ) -> Result<(), ServiceError> {
        let patch = model::SettingsPatch {
            db_mcp: Some(model::DbMcpPatch {
                server_enabled: Some(args.enabled),
                ..Default::default()
            }),
            ..Default::default()
        };
        self.set(ctx, patch).await.map(drop)
    }

    async fn layout(&self, ctx: &Ctx) -> Result<model::Layout, ServiceError> {
        self.db.read(ctx, layout::get).await
    }

    /// The layout is the app's, so every window is told.
    async fn set_layout(
        &self,
        ctx: &Ctx,
        patch: model::LayoutPatch,
    ) -> Result<model::Layout, ServiceError> {
        layout::check(&patch)?;
        let merged = self
            .db
            .write(ctx, move |tx| layout::set(tx, &patch))
            .await?;
        ctx.events().emit(LAYOUT_CHANGED, merged.clone());
        Ok(merged)
    }
}

/// A patch the checks refuse, as the Go app answers it.
fn refused(why: &str) -> ServiceError {
    ServiceError::new(codes::INTERNAL, format!("repos: {why}"))
}

impl Service for SettingsService {
    fn name(&self) -> &'static str {
        "settings"
    }

    fn register(self: Arc<Self>, to: &mut Registry) {
        to.method(
            SETTINGS_SERVICE_GET_ALL,
            |service: Arc<Self>, ctx, _| async move { service.get_all(&ctx).await },
        );
        to.method(
            SETTINGS_SERVICE_SET,
            |service: Arc<Self>, ctx, (args,)| async move { service.set(&ctx, args.patch).await },
        );
        to.method(
            LAYOUT_SERVICE_GET_ALL,
            |service: Arc<Self>, ctx, _| async move { service.layout(&ctx).await },
        );
        to.method(
            LAYOUT_SERVICE_SET,
            |service: Arc<Self>, ctx, (args,)| async move {
                service.set_layout(&ctx, args.patch).await
            },
        );
        to.door(
            DOOR_SETTINGS_GET,
            |service: Arc<Self>, _, _: Empty| async move { Ok(service.door_get()) },
        );
        to.door(
            DOOR_SETTINGS_SET_SERVER_ENABLED,
            |service: Arc<Self>, ctx, args: door::ServerEnabled| async move {
                service
                    .door_set_server_enabled(&ctx, args)
                    .await
                    .map(|()| Empty {})
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use kira_service::BoxFuture;
    use kira_service::testkit::{start, wait};
    use kira_svc_store::{steps, testkit as store};

    use super::*;

    #[derive(Clone, Copy)]
    enum Verdict {
        Clean,
        Fails,
        Refuses,
    }

    struct Judge(Mutex<Verdict>);

    impl Block for Judge {
        fn check<'a>(
            &'a self,
            _: &'a Ctx,
            _: door::ExecSettings,
        ) -> BoxFuture<'a, Result<door::ExecVerdict, ServiceError>> {
            let verdict = *unpoisoned(self.0.lock());
            Box::pin(async move {
                let error = match verdict {
                    Verdict::Fails => return Err(ServiceError::new(codes::INTERNAL, "gone")),
                    Verdict::Refuses => "nope",
                    Verdict::Clean => "",
                };
                Ok(door::ExecVerdict {
                    error: error.to_owned(),
                })
            })
        }

        fn changed<'a>(
            &'a self,
            _: &'a Ctx,
            _: door::Settings,
        ) -> BoxFuture<'a, Result<(), ServiceError>> {
            Box::pin(async { Ok(()) })
        }
    }

    fn patch() -> model::SettingsPatch {
        serde_json::from_str(
            r#"{"dbMcp":{"execRules":[],"execDefaults":{"postgres":{"read":"allow","write":"ask","destructive":"deny"}},"execUnknown":"ask"}}"#,
        )
        .unwrap()
    }

    /// Save and load both close when the block gives no good verdict.
    #[test]
    fn the_exec_check_fails_closed() {
        let (_backend, ctx) = start(Vec::new()).unwrap();
        let db = Db::new(store::fresh(steps::KIRA).unwrap());
        let judge = Arc::new(Judge(Mutex::new(Verdict::Clean)));
        let run = ctx.clone();
        let blocker = judge.clone();
        let open = Arc::new(move || {
            let loaded = db.blocking_read(load).unwrap();
            SettingsService::new(db.clone(), loaded, blocker.clone())
        });
        let first = open();
        wait(&ctx, async move {
            let saving = first;
            let reopen = || async {
                let open = open.clone();
                run.blocking(move || open()).await.unwrap()
            };
            saving.set(&run, patch()).await.unwrap();
            for verdict in [Verdict::Fails, Verdict::Refuses] {
                *unpoisoned(judge.0.lock()) = verdict;
                assert!(saving.set(&run, patch()).await.is_err());
                let read = reopen().await.get_all(&run).await.unwrap().db_mcp;
                assert!(read.exec_rules_invalid);
                assert!(read.exec_defaults.is_empty());
            }
            *unpoisoned(judge.0.lock()) = Verdict::Clean;
            let read = reopen().await.get_all(&run).await.unwrap().db_mcp;
            assert!(!read.exec_rules_invalid);
            assert_eq!(read.exec_unknown, "ask");
        })
        .unwrap();
    }
}
