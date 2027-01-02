use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use kira_agent_texts::{FILE, FOLDER, SaveError, Source, Store, entry, render_parts};
use kira_config::watch_dir;
use kira_messages::messages::catalog::backend as messages;
use kira_messages::text::backend::{
    LlmPromptsBadVarsBody, LlmPromptsSaveFailedBody, LlmPromptsUnknownBody,
};
use kira_service::{BoxFuture, Ctx, Registry, Service, ServiceError, codes};
use kira_wire::bridge::{
    LLM_PROMPTS_SERVICE_LIST, LLM_PROMPTS_SERVICE_PREVIEW, LLM_PROMPTS_SERVICE_SAVE,
    LlmPromptsChangedEvent,
};
use kira_wire::channels::LLM_PROMPTS_CHANGED;
use kira_wire::door;
use kira_wire::llmprompts::{Change, PreviewArgs, Problem, PromptList, PromptPreview};
use serde_json::{Value as Json, json};
use tokio::sync::watch;

use crate::views;

/// How long a save waits for the data program to take the new texts.
const SENT_WAIT: Duration = Duration::from_secs(5);

/// A value and how often this process changed it.
#[derive(Clone, Debug, Default)]
pub struct Versioned<T> {
    pub version: u64,
    pub value: T,
}

pub struct LlmPromptsService {
    home: PathBuf,
    store: Arc<Store>,
    texts: watch::Sender<Versioned<door::Texts>>,
    /// The newest version a program reports as taken.
    sent: watch::Sender<u64>,
    sent_wait: Duration,
    saving: tokio::sync::Mutex<()>,
}

fn folder(home: &Path) -> PathBuf {
    home.join("config").join(FOLDER)
}

fn problems_error(problems: &[Problem]) -> ServiceError {
    ServiceError::text(
        codes::BAD_REQUEST,
        messages::LLM_PROMPTS_INVALID_BODY.text(),
    )
    .with_details(json!({ "problems": problems }))
}

fn unknown(id: &str) -> Problem {
    Problem {
        id: id.to_owned(),
        message: LlmPromptsUnknownBody { name: &id }.to_string(),
        line: 0,
        col: 0,
    }
}

fn preview(store: &Store, args: PreviewArgs) -> Result<PromptPreview, ServiceError> {
    let Some(entry) = entry(&args.id) else {
        let text = LlmPromptsUnknownBody { name: &args.id };
        return Err(ServiceError::text(codes::NOT_FOUND, text));
    };
    let text = args.text.unwrap_or_else(|| store.resolve(entry.id).text);
    let vars = match args.vars {
        Json::Null => (entry.example)(),
        vars => entry.decode(vars).map_err(|cause| {
            let text = LlmPromptsBadVarsBody { cause: &cause };
            ServiceError::text(codes::BAD_REQUEST, text)
        })?,
    };
    let mut out = PromptPreview {
        errors: store.validate(entry.id, &text),
        parts: Vec::new(),
    };
    if !out.errors.is_empty() {
        return Ok(out);
    }
    let texts = |id: &str| {
        if id == entry.id {
            text.clone()
        } else {
            store.resolve(id).text
        }
    };
    match render_parts(entry, &texts, &vars) {
        Ok(parts) => out.parts = parts,
        Err(problem) => out.errors.push(problem),
    }
    Ok(out)
}

impl LlmPromptsService {
    /// `home` is the app's home folder; nothing is read before the service starts or is called.
    pub fn new(home: &Path) -> Arc<Self> {
        Self::waiting(home, SENT_WAIT)
    }

    pub(crate) fn waiting(home: &Path, sent_wait: Duration) -> Arc<Self> {
        Arc::new(Self {
            home: home.to_path_buf(),
            store: Arc::new(Store::new(folder(home).join(FILE))),
            texts: watch::Sender::default(),
            sent: watch::Sender::default(),
            sent_wait,
            saving: tokio::sync::Mutex::default(),
        })
    }

    /// The texts as agents read them.
    pub fn source(&self) -> Arc<dyn Source + Send + Sync> {
        self.store.clone()
    }

    /// The overrides in use. A running data program holds one receiver, and drops it when it is
    /// lost: with none held no save waits.
    pub fn texts(&self) -> watch::Receiver<Versioned<door::Texts>> {
        self.texts.subscribe()
    }

    /// The program reports that it has the texts of `version`.
    pub fn sent(&self, version: u64) {
        self.sent.send_modify(|sent| *sent = (*sent).max(version));
    }

    /// Reads the overrides and tells the program when they changed; returns the version that holds
    /// them. Blocks. Reading inside the channel's lock keeps an older read from landing last.
    fn publish(&self) -> u64 {
        let mut version = 0;
        self.texts.send_if_modified(|current| {
            let (revision, overrides) = self.store.overrides();
            let value = door::Texts {
                revision,
                overrides,
            };
            let changed = current.version == 0 || current.value != value;
            if changed {
                current.version += 1;
                current.value = value;
            }
            version = current.version;
            changed
        });
        version
    }

    /// Reads the overrides again, after something else wrote them. Blocks.
    pub fn reload(&self) {
        self.publish();
    }

    /// Waits until the program has `version`, is lost, or takes too long.
    async fn taken(&self, version: u64) {
        if self.texts.receiver_count() == 0 {
            return;
        }
        let mut sent = self.sent.subscribe();
        tokio::select! {
            _ = sent.wait_for(|sent| *sent >= version) => {}
            () = self.texts.closed() => {}
            () = tokio::time::sleep(self.sent_wait) => {
                tracing::warn!(scope = "llmprompts", "the data program has not taken the texts");
            }
        }
    }

    pub(crate) async fn list(&self, ctx: &Ctx) -> Result<PromptList, ServiceError> {
        let store = self.store.clone();
        ctx.blocking(move || views::list(&store.snapshot())).await
    }

    pub(crate) async fn save(
        self: &Arc<Self>,
        ctx: &Ctx,
        changes: Vec<Change>,
    ) -> Result<PromptList, ServiceError> {
        if let Some(change) = changes.iter().find(|change| entry(&change.id).is_none()) {
            return Err(problems_error(&[unknown(&change.id)]));
        }
        let _one = self.saving.lock().await;
        let service = self.clone();
        let (list, changed) = ctx
            .blocking(move || {
                let before = service.store.revision();
                let saved = service.store.save(&changes)?;
                let changed =
                    (saved.revision != before).then(|| (saved.revision, service.publish()));
                Ok((views::list(&saved), changed))
            })
            .await?
            .map_err(|error| match error {
                SaveError::Conflict => {
                    ServiceError::text(codes::CONFLICT, messages::LLM_PROMPTS_CONFLICT_BODY.text())
                }
                SaveError::Problems(problems) => problems_error(&problems),
                SaveError::Write(cause) => {
                    ServiceError::text(codes::INTERNAL, LlmPromptsSaveFailedBody { cause: &cause })
                }
            })?;
        if let Some((revision, version)) = changed {
            self.taken(version).await;
            ctx.events()
                .emit(LLM_PROMPTS_CHANGED, LlmPromptsChangedEvent { revision });
        }
        Ok(list)
    }

    pub(crate) async fn preview(
        &self,
        ctx: &Ctx,
        args: PreviewArgs,
    ) -> Result<PromptPreview, ServiceError> {
        let store = self.store.clone();
        ctx.blocking(move || preview(&store, args)).await?
    }

    /// Follows edits of the file by hand, which no save announces. They go to the program and not
    /// to the windows.
    async fn follow(self: Arc<Self>, ctx: Ctx) -> Result<(), ServiceError> {
        let dir = folder(&self.home);
        let (service, blocking) = (self.clone(), ctx.clone());
        let on_change = move || {
            let service = service.clone();
            // The work runs whether or not its end is waited for.
            drop(blocking.blocking(move || service.publish()));
        };
        match watch_dir(&dir, ".json", on_change) {
            Ok((watch, run)) => {
                let stopping = ctx.clone();
                ctx.spawn("llmprompts-watch", async move {
                    let mut run = std::pin::pin!(run);
                    tokio::select! {
                        () = &mut run => {}
                        () = stopping.cancelled() => {
                            watch.stop();
                            run.await;
                        }
                    }
                    Ok(())
                });
            }
            Err(error) => tracing::warn!(scope = "llmprompts", %error, "watch the overrides"),
        }
        // After the watch is set, so that no edit falls between.
        let service = self.clone();
        ctx.blocking(move || service.publish()).await.map(drop)
    }
}

impl Service for LlmPromptsService {
    fn name(&self) -> &'static str {
        "llmprompts"
    }

    fn register(self: Arc<Self>, to: &mut Registry) {
        to.method(
            LLM_PROMPTS_SERVICE_LIST,
            |service: Arc<Self>, ctx, _| async move { service.list(&ctx).await },
        );
        to.method(
            LLM_PROMPTS_SERVICE_SAVE,
            |service: Arc<Self>, ctx, (args,)| async move {
                service.save(&ctx, args.changes).await
            },
        );
        to.method(
            LLM_PROMPTS_SERVICE_PREVIEW,
            |service: Arc<Self>, ctx, (args,)| async move { service.preview(&ctx, args).await },
        );
    }

    fn start(self: Arc<Self>, ctx: Ctx) -> BoxFuture<'static, Result<(), ServiceError>> {
        Box::pin(self.follow(ctx))
    }
}
