//! The relay over a real backend: fake windows, real router and prompt events.

use std::error::Error;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use std::{sync::Arc, thread};

use kira_backend::Backend;
use kira_service::{Ctx, Service, testkit};
use kira_svc_gitcred::{Answer, GitCredentialService, Relay, Request};
use kira_svc_prompts::testkit::rig;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use futures_util as _;
use kira_base as _;
use kira_files as _;
use kira_messages as _;
use kira_process as _;
use kira_wire as _;
use serde as _;
use subtle as _;
use tempfile as _;
use tracing as _;

const WAIT: Duration = Duration::from_secs(5);

struct Rig {
    backend: Arc<dyn Backend>,
    ctx: Ctx,
    relay: Arc<Relay>,
}

fn start() -> Result<Rig, Box<dyn Error>> {
    let prompts = rig()?;
    let relay = Relay::new(prompts.router);
    let (backend, ctx) = testkit::start(vec![
        prompts.settings as Arc<dyn Service>,
        GitCredentialService::new(relay.clone()),
    ])?;
    Ok(Rig {
        backend,
        ctx,
        relay,
    })
}

impl Rig {
    fn ask(&self, cancel: CancellationToken) -> mpsc::Receiver<Option<Answer>> {
        let (to, from) = mpsc::channel();
        let relay = self.relay.clone();
        self.ctx.spawn("test ask", async move {
            let request = Request {
                prompt: "Password:".to_owned(),
                masked: true,
                ..Request::default()
            };
            let answer = tokio::select! {
                () = cancel.cancelled() => None,
                answer = relay.ask("", "ade", request) => answer,
            };
            to.send(answer).ok();
            Ok(())
        });
        from
    }

    fn pending(&self, count: usize) -> Vec<Value> {
        let until = Instant::now() + WAIT;
        loop {
            let call = self
                .backend
                .call_raw("GitCredentialService.Pending", json!([]));
            let list = call.wait_blocking().unwrap();
            let list = list.as_array().unwrap().clone();
            if list.len() == count {
                return list;
            }
            assert!(Instant::now() < until, "never {count} pending: {list:?}");
            thread::sleep(Duration::from_millis(1));
        }
    }

    fn sent_sizes(&self) -> Vec<usize> {
        let events = self.backend.events();
        std::iter::from_fn(|| events.try_recv().ok())
            .filter(|event| event.channel == "kira:git:credential")
            .map(|event| event.payload.as_array().map_or(0, Vec::len))
            .collect()
    }
}

#[test]
fn cancel_withdraws_and_emits() {
    let rig = start().unwrap();
    let cancel = CancellationToken::new();
    let answer = rig.ask(cancel.clone());
    rig.pending(1);
    cancel.cancel();
    assert!(answer.recv_timeout(WAIT).unwrap().is_none());
    rig.pending(0);
    assert_eq!(rig.sent_sizes(), [1, 0]);
    rig.backend.shutdown();
}

#[test]
fn concurrent_asks_all_resolve() {
    let rig = start().unwrap();
    let asks: Vec<_> = (0..20).map(|_| rig.ask(CancellationToken::new())).collect();
    for prompt in rig.pending(20) {
        let args = json!([{ "requestId": prompt["requestId"], "secret": "s" }]);
        let call = rig.backend.call_raw("GitCredentialService.Provide", args);
        assert_eq!(call.wait_blocking().unwrap(), json!(true));
    }
    for answer in asks {
        assert_eq!(
            answer
                .recv_timeout(WAIT)
                .unwrap()
                .as_deref()
                .map(String::as_str),
            Some("s")
        );
    }
    rig.pending(0);
    rig.backend.shutdown();
}
