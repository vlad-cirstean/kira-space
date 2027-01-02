//! Calls that prove the base over the wire. Not an API for flow tests.

use std::pin::pin;
use std::sync::Arc;

use futures_util::future::{Either, select};
use kira_assembly::GitCredentials;
use kira_backend::HostCancel;
use kira_service::{Ctx, Registry, Service, ServiceError, codes};
use kira_wire::{Channel, Json, Method};

use crate::git;
use crate::late_host::LateHost;

const ECHO: Method<(Json,), Json> = Method::new("RustTest.Echo");
const HOLD: Method<[(); 0], ()> = Method::new("RustTest.Hold");
const PANIC: Method<[(); 0], ()> = Method::new("RustTest.Panic");
const PANIC_TASK: Method<[(); 0], ()> = Method::new("RustTest.PanicTask");
const EMIT: Method<(String,), ()> = Method::new("RustTest.Emit");
/// Gives the clipboard text the client answers with.
const HOST_ECHO: Method<[(); 0], String> = Method::new("RustTest.HostEcho");
/// Makes the host call it is given the name and arguments of.
const TEST_CALL: Method<(String, Json), Json> = Method::new("RustTest.TestCall");
const LS_REMOTE: Method<(String,), String> = Method::new("RustTest.LsRemote");
const EMITTED: Channel<String> = Channel::new("kira:rustTest:emitted");

pub(crate) struct RustTest {
    pub(crate) host: LateHost,
    pub(crate) credentials: GitCredentials,
}

impl Service for RustTest {
    fn name(&self) -> &'static str {
        "RustTest"
    }

    fn register(self: Arc<Self>, to: &mut Registry) {
        to.method(ECHO, |_: Arc<Self>, _, (value,): (Json,)| async move {
            Ok(value)
        });
        to.method(HOLD, |_: Arc<Self>, ctx: Ctx, _| async move {
            ctx.cancelled().await;
            Err(ServiceError::new(
                codes::CANCELLED,
                "RustTest.Hold: cancelled",
            ))
        });
        to.method(PANIC, |_: Arc<Self>, _, _| async { panicking() });
        to.method(PANIC_TASK, |_: Arc<Self>, ctx: Ctx, _| async move {
            ctx.spawn("RustTest task", async { panicking() });
            Ok(())
        });
        to.method(
            EMIT,
            |_: Arc<Self>, ctx: Ctx, (text,): (String,)| async move {
                ctx.events().emit(EMITTED, text);
                Ok(())
            },
        );
        to.method(HOST_ECHO, |_: Arc<Self>, ctx: Ctx, _| async move {
            let clipboard = ctx
                .host()
                .call("clipboard.text", |host| {
                    host.clipboard_text(Default::default())
                })
                .await?;
            Ok(clipboard.text)
        });
        to.method(
            LS_REMOTE,
            |this: Arc<Self>, ctx: Ctx, (url,): (String,)| async move {
                git::ls_remote(&this.credentials, ctx, url).await
            },
        );
        to.method(
            TEST_CALL,
            |this: Arc<Self>, ctx: Ctx, (method, args): (String, Json)| async move {
                let cancel = HostCancel::default();
                let (host, ending) = (this.host.clone(), cancel.clone());
                let work = ctx.blocking(move || host.get().until(&ending).call_raw(&method, args));
                let (work, cancelled) = (pin!(work), pin!(ctx.cancelled()));
                let answer = match select(work, cancelled).await {
                    Either::Left((answer, _)) => answer,
                    Either::Right((_, work)) => {
                        cancel.cancel();
                        work.await
                    }
                };
                answer?.map_err(ServiceError::from_wire)
            },
        );
    }
}

fn panicking<T>() -> T {
    panic!("asked for")
}
