//! The queue over a real backend, with a fake data program: its door notices, its answers and its
//! loss.

#[cfg(test)]
mod cases {
    use std::sync::Arc;
    use std::sync::mpsc;
    use std::time::Duration;

    use kira_backend::fake::Fake;
    use kira_backend::{Backend, codes};
    use kira_service::{BoxFuture, Config, Service, ServiceError, Upstream, start};
    use kira_svc_approvals::{ApprovalsService, Owner};
    use kira_svc_prompts::{Notes, PromptsService, Router, Windows};
    use kira_svc_settings::{Block, SettingsService};
    use kira_svc_store::{Db, steps, testkit as store};
    use kira_wire::{Json, door};
    use serde_json::json;

    use kira_base as _;
    use tracing as _;

    const WAIT: Duration = Duration::from_secs(5);

    struct NoBlock;

    impl Block for NoBlock {
        fn check<'a>(
            &'a self,
            _: &'a kira_service::Ctx,
            _: door::ExecSettings,
        ) -> BoxFuture<'a, Result<door::ExecVerdict, ServiceError>> {
            Box::pin(async { Ok(door::ExecVerdict::default()) })
        }

        fn changed<'a>(
            &'a self,
            _: &'a kira_service::Ctx,
            _: door::Settings,
        ) -> BoxFuture<'a, Result<(), ServiceError>> {
            Box::pin(async { Ok(()) })
        }
    }

    struct NoWindows;

    impl Windows for NoWindows {
        fn registered(&self, _: &str) -> bool {
            false
        }
        fn main(&self) -> Option<String> {
            None
        }
        fn focused(&self, _: &str) -> bool {
            false
        }
        fn focus(&self, _: &str) {}
        fn reopen(&self) -> BoxFuture<'static, Option<String>> {
            Box::pin(async { None })
        }
    }

    /// An owner outside the data program, as the later ADE kinds are.
    struct Local(mpsc::Sender<(String, bool, Json)>);

    impl Owner for Local {
        fn answer(
            &self,
            reference: String,
            approve: bool,
            options: Json,
        ) -> BoxFuture<'static, Result<(), ServiceError>> {
            self.0.send((reference, approve, options)).ok();
            Box::pin(async { Ok(()) })
        }
    }

    struct Rig {
        backend: Arc<dyn Backend>,
        program: Arc<Fake>,
        approvals: Arc<ApprovalsService>,
        router: Arc<Router>,
    }

    impl Rig {
        fn new() -> Self {
            let db = Db::new(store::fresh(steps::KIRA).unwrap());
            let loaded = db.blocking_read(kira_svc_settings::load).unwrap();
            let settings = SettingsService::new(db, loaded, Arc::new(NoBlock));
            let router = Router::new(
                Arc::new(NoWindows),
                Notes::new(),
                settings.clone(),
                Arc::new(kira_base::clock::SystemClock),
            );
            let approvals = ApprovalsService::new(router.clone());
            let program = Fake::new();
            let backend = start(Config {
                services: vec![
                    settings as Arc<dyn Service>,
                    PromptsService::new(router.clone()),
                    approvals.clone(),
                ],
                upstream: Some(Upstream::new(program.clone())),
                ..Config::default()
            })
            .unwrap();
            // Waits until the services started, so the notices that follow are heard.
            backend
                .call_raw("ApprovalsService.List", json!([]))
                .wait_blocking()
                .unwrap();
            Self {
                backend,
                program,
                approvals,
                router,
            }
        }

        fn notice(&self, channel: &str, payload: Json) {
            self.program.emit(kira_backend::message::Event {
                channel: channel.to_owned(),
                window: None,
                focused: false,
                payload,
            });
        }

        fn put(&self, kind: &str, reference: &str, reason: &str) {
            let approval = door::Approval {
                id: format!("{kind}:{reference}"),
                kind: kind.to_owned(),
                created_at: 1,
                reason: reason.to_owned(),
                title: "t".to_owned(),
                ..door::Approval::default()
            };
            self.notice("DoorApprovals.Put", serde_json::to_value(approval).unwrap());
        }

        /// Ids and reasons once every notice before this one is handled.
        fn settled(&self) -> Vec<(String, String)> {
            self.notice("DoorApprovals.Put", json!({}));
            // Notices run one at a time: wait for a marker item.
            self.put("db.query", "marker", "marker");
            loop {
                let list = self.approvals.list();
                if list.iter().any(|item| item.id == "db.query:marker") {
                    break;
                }
                std::thread::yield_now();
            }
            self.approvals.remove("db.query:marker");
            let list = self.approvals.list();
            list.into_iter().map(|i| (i.id, i.reason)).collect()
        }

        fn open(&self, kind: &str, reference: &str) {
            let prompt = door::PromptOpen {
                kind: kind.to_owned(),
                r#ref: reference.to_owned(),
                title: "t".to_owned(),
                created_at: 2,
            };
            self.notice("DoorPrompts.Open", serde_json::to_value(prompt).unwrap());
        }

        fn prompts(&self) -> Vec<String> {
            self.router.list().into_iter().map(|p| p.id).collect()
        }

        fn answer(&self, ids: &[&str]) -> kira_backend::Call<Json> {
            self.backend.call_raw(
                "ApprovalsService.Answer",
                json!([{ "ids": ids, "approve": true, "options": { ids[0]: { "x": 1 } } }]),
            )
        }

        fn codes(call: kira_backend::Call<Json>) -> Vec<String> {
            let results = call.wait_blocking().unwrap();
            results
                .as_array()
                .unwrap()
                .iter()
                .map(|one| one["code"].as_str().unwrap().to_owned())
                .collect()
        }
    }

    #[test]
    fn only_the_programs_kinds_come_through_the_door() {
        let rig = Rig::new();
        rig.put("db.query", "1", "first");
        rig.put("task.create", "2", "foreign kind");
        rig.notice(
            "DoorApprovals.Put",
            json!({ "id": "task.create:9", "kind": "db.query" }),
        );
        rig.put("db.query", "", "no reference");
        rig.put("db.query", "1", "replaced");
        rig.open("git-credential", "g");
        rig.open("masking", "m");
        assert_eq!(
            rig.settled(),
            [("db.query:1".to_owned(), "replaced".to_owned())]
        );
        assert_eq!(rig.prompts(), ["approval:db.query:1", "masking:m"]);
        // A notice for a foreign id removes nothing.
        let (to, _from) = mpsc::channel();
        rig.approvals
            .register_owner("task.create", Arc::new(Local(to)));
        rig.approvals.put(
            kira_wire::approvals::Item {
                id: "task.create:t".to_owned(),
                kind: "task.create".to_owned(),
                ..Default::default()
            },
            "t".to_owned(),
        );
        rig.notice("DoorApprovals.Remove", json!({ "id": "task.create:t" }));
        assert_eq!(rig.settled().len(), 2);
        rig.backend.shutdown();
    }

    #[test]
    fn each_id_is_answered_by_its_owner() {
        let rig = Rig::new();
        rig.program.answer_later();
        // Put and answer at once: the prompt is closed by the removal, not before it opened.
        rig.put("exec.run", "1", "r");
        rig.settled();
        let (to, local) = mpsc::channel();
        rig.approvals
            .register_owner("task.create", Arc::new(Local(to)));
        rig.approvals.put(
            kira_wire::approvals::Item {
                id: "task.create:t".to_owned(),
                kind: "task.create".to_owned(),
                ..Default::default()
            },
            "t".to_owned(),
        );
        let first = rig.answer(&["exec.run:1", "exec.run:gone", "task.create:t"]);
        let second = rig.answer(&["exec.run:1"]);
        let mut calls = Vec::new();
        while calls.len() < 2 {
            calls.extend(rig.program.take_calls());
            std::thread::yield_now();
        }
        assert_eq!(calls[0].args[0]["ref"], "1");
        // The data program's own broker takes one of two answers.
        rig.program.answer(calls[0].id, Ok(json!({})));
        rig.program.answer(
            calls[1].id,
            Err(kira_backend::message::WireError {
                code: codes::NOT_FOUND.to_owned(),
                message: "gone".to_owned(),
                details: None,
            }),
        );
        let mut all = [Rig::codes(first), Rig::codes(second)];
        all.sort_by_key(Vec::len);
        assert_eq!(all[0].len(), 1);
        assert_eq!(all[1][1..], [codes::NOT_FOUND.to_owned(), String::new()]);
        let (reference, approve, options) = local.recv_timeout(WAIT).unwrap();
        assert_eq!(
            (reference.as_str(), approve, options),
            ("t", true, Json::Null)
        );
        // An answer leaves the item; its owner removes it.
        assert_eq!(rig.approvals.list().len(), 2);
        rig.approvals.remove("exec.run:1");
        assert_eq!(rig.prompts(), ["approval:task.create:t"]);
        rig.backend.shutdown();
    }

    #[test]
    fn a_lost_program_takes_its_items_and_prompts() {
        let rig = Rig::new();
        rig.program.answer_later();
        rig.put("db.exemption", "1", "r");
        rig.open("mcp-held", "h");
        rig.settled();
        rig.approvals.put(
            kira_wire::approvals::Item {
                id: "task.create:t".to_owned(),
                kind: "task.create".to_owned(),
                ..Default::default()
            },
            "t".to_owned(),
        );
        let under_way = rig.answer(&["db.exemption:1"]);
        while rig.program.take_calls().is_empty() {
            std::thread::yield_now();
        }
        rig.approvals.program_lost();
        rig.program.exit("lost");
        assert_eq!(Rig::codes(under_way), [codes::UNAVAILABLE]);
        assert_eq!(rig.approvals.list().len(), 1);
        assert_eq!(rig.prompts(), ["approval:task.create:t"]);
        rig.backend.shutdown();
    }
}
