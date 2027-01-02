//! `PromptsService`: the popups of the windows.

use std::sync::Arc;

use kira_messages::text::backend::PromptUpdateTitle;
use kira_service::{BoxFuture, Ctx, Registry, Service, ServiceError};
use kira_wire::bridge::{
    PROMPTS_SERVICE_CLAIM, PROMPTS_SERVICE_DISMISS, PROMPTS_SERVICE_LIST,
    PROMPTS_SERVICE_MAIN_WINDOW, PROMPTS_SERVICE_RAISE, PROMPTS_SERVICE_SEND_TEST,
};
use kira_wire::prompts::{Kind, RaiseArgs};

use crate::router::{APP, Opened, Router};

/// A version or another reference a window names.
const MAX_REF_BYTES: usize = 64;

pub struct PromptsService {
    router: Arc<Router>,
}

impl PromptsService {
    pub fn new(router: Arc<Router>) -> Arc<Self> {
        Arc::new(Self { router })
    }

    /// Makes a change and answers once the notes it posted or cleared reached the host.
    async fn posted(
        &self,
        change: impl FnOnce(&Self) -> Result<(), ServiceError>,
    ) -> Result<(), ServiceError> {
        change(self)?;
        self.router.notes_sent().await;
        Ok(())
    }

    /// Only the update popup is opened from a window; idempotent per reference.
    fn raise(&self, args: RaiseArgs) -> Result<(), ServiceError> {
        if args.kind != Kind::UPDATE {
            return Err(ServiceError::contract(
                "only the update prompt is raised from the window",
            ));
        }
        if args.r#ref.is_empty() || args.r#ref.len() > MAX_REF_BYTES {
            return Err(ServiceError::contract(
                "ref is required and at most 64 bytes",
            ));
        }
        let title = PromptUpdateTitle {
            app: &APP,
            version: &args.r#ref,
        }
        .to_string();
        self.router.open(Opened {
            kind: Kind::UPDATE,
            reference: args.r#ref,
            origin: String::new(),
            title,
            created_at: None,
        });
        Ok(())
    }

    fn dismiss(&self, id: &str) -> Result<(), ServiceError> {
        if id.is_empty() {
            return Err(ServiceError::required("id"));
        }
        let Some(reference) = id
            .strip_prefix(&*Kind::UPDATE.0)
            .and_then(|rest| rest.strip_prefix(':'))
        else {
            return Err(ServiceError::contract(
                "only the update prompt is dismissed from the window",
            ));
        };
        self.router.close(&Kind::UPDATE, reference);
        Ok(())
    }
}

impl Service for PromptsService {
    fn name(&self) -> &'static str {
        "prompts"
    }

    fn register(self: Arc<Self>, to: &mut Registry) {
        to.method(
            PROMPTS_SERVICE_LIST,
            |service: Arc<Self>, _, _| async move { Ok(service.router.list()) },
        );
        to.method(
            PROMPTS_SERVICE_MAIN_WINDOW,
            |service: Arc<Self>, _, _| async move {
                Ok(service.router.main_window().unwrap_or_default())
            },
        );
        to.method(
            PROMPTS_SERVICE_CLAIM,
            |service: Arc<Self>, _, (args,)| async move {
                service.router.claim(&args.id, &args.window_key)
            },
        );
        to.method(
            PROMPTS_SERVICE_RAISE,
            |service: Arc<Self>, _, (args,)| async move { service.posted(|s| s.raise(args)).await },
        );
        to.method(
            PROMPTS_SERVICE_DISMISS,
            |service: Arc<Self>, _, (args,)| async move {
                service.posted(|s| s.dismiss(&args.id)).await
            },
        );
        to.method(
            PROMPTS_SERVICE_SEND_TEST,
            |service: Arc<Self>, _, _| async move {
                service
                    .posted(|s| {
                        s.router.send_test();
                        Ok(())
                    })
                    .await
            },
        );
    }

    fn start(self: Arc<Self>, ctx: Ctx) -> BoxFuture<'static, Result<(), ServiceError>> {
        self.router.start(ctx);
        Box::pin(async { Ok(()) })
    }
}
