//! The doors: calls both ways, and notices in the order the Go program sent them.

#[cfg(test)]
mod cases {
    use std::sync::{Arc, Mutex, mpsc};
    use std::time::Duration;

    use kira_backend::fake::Fake;
    use kira_backend::message::{Event, Events};
    use kira_backend::relay::{DATA_LOST, DATA_RESTARTED, RESTARTED};
    use kira_backend::{Backend, DoorCalls, HostCancel, codes};
    use kira_service::{
        BoxFuture, BuildError, Config, Ctx, Doors, Loss, Registry, Service, ServiceError, Upstream,
        start,
    };
    use kira_wire::door_out::{DOOR_GIT_RUN, DOOR_PROCESSES_TRACK, DOOR_SETTINGS_GET};
    use kira_wire::{Json, Method, door};
    use serde_json::json;

    use async_channel as _;
    use futures_util as _;
    use jiff as _;
    use kira_base as _;
    use kira_log as _;
    use kira_messages as _;
    use serde as _;
    use serde_ignored as _;
    use serde_path_to_error as _;
    use tokio as _;
    use tokio_util as _;
    use tracing as _;
    use tracing_subscriber as _;

    const ASK: Method<[(); 0], String> = Method::new("Probe.Ask");
    /// What the program answers, under the door's name.
    const DENY: Method<[door::ApprovalRef; 1], String> = Method::new("DoorApprovals.Deny");
    const WAIT: Duration = Duration::from_secs(5);

    /// Never ends its start when `stuck`, as while the program's start is pending.
    struct Probe {
        stuck: bool,
        heard: Mutex<mpsc::Sender<i64>>,
    }

    impl Probe {
        fn new(stuck: bool) -> (Arc<Self>, mpsc::Receiver<i64>) {
            let (heard, hears) = mpsc::channel();
            let probe = Self {
                stuck,
                heard: Mutex::new(heard),
            };
            (Arc::new(probe), hears)
        }
    }

    impl Service for Probe {
        fn name(&self) -> &'static str {
            "Probe"
        }

        fn register(self: Arc<Self>, to: &mut Registry) {
            to.door(
                DOOR_SETTINGS_GET,
                |_: Arc<Self>, _, _: kira_wire::Empty| async move { Ok(door::Settings::default()) },
            );
            to.door_channel(
                DOOR_PROCESSES_TRACK,
                |probe: Arc<Self>, _, process: door::Process| async move {
                    probe.heard.lock().unwrap().send(process.pid).unwrap();
                    Ok(())
                },
            );
            to.program_lost(|probe: Arc<Self>, _, loss| async move {
                let mark = match loss {
                    Loss::Restarted => -1,
                    Loss::GaveUp => -2,
                };
                probe.heard.lock().unwrap().send(mark).unwrap();
            });
            to.method(ASK, |_: Arc<Self>, ctx: Ctx, _: [(); 0]| async move {
                let approval = door::ApprovalRef { id: "db:1".into() };
                let method = Method::<door::ApprovalRef, String>::new(DENY.name());
                ctx.door(method, approval).await
            });
        }

        fn start(self: Arc<Self>, ctx: Ctx) -> BoxFuture<'static, Result<(), ServiceError>> {
            Box::pin(async move {
                if self.stuck {
                    ctx.cancelled().await;
                }
                Ok(())
            })
        }
    }

    fn backend(probe: Arc<Probe>, upstream: Option<Upstream>, doors: Doors) -> Arc<dyn Backend> {
        start(Config {
            services: vec![probe],
            upstream,
            doors,
            ..Config::default()
        })
        .unwrap()
    }

    /// A backend over a fake data program, and what its probe hears.
    fn over_a_program() -> (mpsc::Receiver<i64>, Arc<Fake>, Arc<dyn Backend>, Events) {
        let (probe, heard) = Probe::new(false);
        let program = Fake::new();
        let upstream = Some(Upstream::new(program.clone()));
        let backend = backend(probe, upstream, Doors::default());
        let events = backend.events();
        (heard, program, backend, events)
    }

    fn ask(backend: &Arc<dyn Backend>) -> Result<Json, String> {
        let call = backend.call_raw(ASK.name(), json!([]));
        call.wait_blocking().map_err(|error| match error {
            kira_backend::CallError::Remote(error) => error.code,
            other => other.to_string(),
        })
    }

    #[test]
    fn a_door_call_is_answered_while_the_services_start() {
        let (probe, _heard) = Probe::new(true);
        let doors = Doors::default();
        let backend = backend(probe, None, doors.clone());
        let answer = doors
            .answer(DOOR_SETTINGS_GET.name(), json!({}), &HostCancel::default())
            .unwrap();
        assert!(answer.is_object(), "{answer}");
        let unknown = doors
            .answer("DoorSettings.Gone", json!({}), &HostCancel::default())
            .unwrap_err();
        assert_eq!(unknown.code, codes::UNKNOWN_METHOD);
        // The app cannot call what the program calls.
        let refused = backend.call_raw(DOOR_SETTINGS_GET.name(), json!([{}]));
        assert!(refused.wait_blocking().is_err());
        backend.shutdown();
    }

    #[test]
    fn notices_are_heard_in_wire_order_and_reach_no_window() {
        let (heard, program, backend, events) = over_a_program();
        let event = |channel: &str, payload| Event {
            channel: channel.into(),
            window: None,
            focused: false,
            payload,
        };
        for pid in 1..=20 {
            program.emit(event(
                DOOR_PROCESSES_TRACK.name(),
                json!({ "pid": pid, "alive": true }),
            ));
        }
        program.emit(event("DoorPrompts.Close", json!({})));
        program.emit(event("kira:probe", json!(1)));

        let pids: Vec<i64> = (0..20).map(|_| heard.recv_timeout(WAIT).unwrap()).collect();
        assert_eq!(pids, (1..=20).collect::<Vec<_>>());
        let passed = events.recv_blocking().unwrap();
        assert_eq!(passed.channel, "kira:probe");
        backend.shutdown();
    }

    #[test]
    fn a_loss_is_heard_between_the_notices_of_the_two_programs() {
        let (heard, program, backend, events) = over_a_program();
        let notice = |pid: i64| {
            program.emit(Event {
                channel: DOOR_PROCESSES_TRACK.name().into(),
                window: None,
                focused: false,
                payload: json!({ "pid": pid, "alive": true }),
            });
        };
        notice(1);
        program.publish(RESTARTED, &()).unwrap();
        notice(2);
        let order: Vec<i64> = (0..3).map(|_| heard.recv_timeout(WAIT).unwrap()).collect();
        assert_eq!(order, [1, -1, 2]);
        assert_eq!(
            events.recv_blocking().unwrap().channel,
            DATA_RESTARTED.name()
        );

        program.exit("gave up");
        assert_eq!(heard.recv_timeout(WAIT).unwrap(), -2);
        assert_eq!(events.recv_blocking().unwrap().channel, DATA_LOST.name());
        // The backend goes on.
        assert!(!backend.is_gone());
        backend.shutdown();
    }

    #[test]
    fn a_call_to_the_program_takes_its_one_argument() {
        let program = Fake::new();
        program.on(
            Method::<[door::ApprovalRef; 1], String>::new(DENY.name()),
            |[approval]| Ok(approval.id),
        );
        let (probe, _heard) = Probe::new(false);
        let backend_with = backend(probe, Some(Upstream::new(program)), Doors::default());
        assert_eq!(ask(&backend_with), Ok(json!("db:1")));
        backend_with.shutdown();

        let (probe, _heard) = Probe::new(false);
        let without = backend(probe, None, Doors::default());
        assert_eq!(ask(&without), Err(codes::UNAVAILABLE.to_owned()));
        without.shutdown();
    }

    #[test]
    fn a_cancelled_door_call_ends_its_handler_and_keeps_its_answer() {
        struct Git(Mutex<mpsc::Sender<()>>);
        impl Service for Git {
            fn name(&self) -> &'static str {
                "Git"
            }
            fn register(self: Arc<Self>, to: &mut Registry) {
                to.door(DOOR_GIT_RUN, |git: Arc<Self>, ctx: Ctx, _| async move {
                    git.0.lock().unwrap().send(()).unwrap();
                    ctx.cancelled().await;
                    Ok(door::GitOutcome {
                        stderr: "Permission denied".into(),
                        ..door::GitOutcome::default()
                    })
                });
            }
        }
        let (started, starts) = mpsc::channel();
        let doors = Doors::default();
        let backend = start(Config {
            services: vec![Arc::new(Git(Mutex::new(started)))],
            doors: doors.clone(),
            ..Config::default()
        })
        .unwrap();
        let cancel = HostCancel::default();
        let (done, answered) = mpsc::channel();
        let given = cancel.clone();
        let args = serde_json::to_value(door::GitRunArgs::default()).unwrap();
        std::thread::spawn(move || done.send(doors.answer(DOOR_GIT_RUN.name(), args, &given)));
        starts.recv_timeout(WAIT).unwrap();
        cancel.cancel();
        let answer = answered.recv_timeout(WAIT).unwrap().unwrap();
        assert_eq!(answer["stderr"], "Permission denied");
        backend.shutdown();
    }

    #[test]
    fn a_door_handler_takes_only_a_door_name() {
        struct Wrong;
        impl Service for Wrong {
            fn name(&self) -> &'static str {
                "Wrong"
            }
            fn register(self: Arc<Self>, to: &mut Registry) {
                to.door(
                    Method::<kira_wire::Empty, ()>::new("Wrong.Call"),
                    |_: Arc<Self>, _, _| async { Ok(()) },
                );
            }
        }
        let built = start(Config {
            services: vec![Arc::new(Wrong)],
            ..Config::default()
        });
        assert!(matches!(built, Err(BuildError::Door(_))));
    }
}
