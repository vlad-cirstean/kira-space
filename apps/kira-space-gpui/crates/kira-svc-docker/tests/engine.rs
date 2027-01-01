//! Reads, edits and the disk shapes against a fake engine.

#[cfg(test)]
#[path = "fake/client.rs"]
mod client;
#[cfg(test)]
mod fake;

#[cfg(test)]
mod cases {
    use crate::client::with_client;
    use crate::fake::{Answer, Fake, Seen, env};
    use kira_svc_docker::actions::{Claims, restart};
    use kira_svc_docker::edit::{edit_spec, recreate};
    use kira_svc_docker::engine::{CliContext, Client, Resolved, Target, resolve};
    use kira_svc_docker::{disk, resources};
    use kira_wire::docker::RecreateArgs;
    use serde_json::{Value, json};

    fn client_env(fake: &Fake) -> kira_svc_docker::engine::Env {
        env(&[("DOCKER_HOST", format!("tcp://127.0.0.1:{}", fake.port))])
    }

    fn ok(value: Value) -> Answer {
        (200, value.to_string())
    }

    #[test]
    fn lists_survive_unknown_values_nulls_and_a_bad_row() {
        let fake = Fake::start(|_| {
            ok(json!([
                {"Id": "a", "Names": ["/web"], "State": "hibernating", "Ports": null, "Labels": null},
                {"Id": 7},
            ]))
        });
        let rows = with_client(client_env(&fake), |client, _| async move {
            resources::containers(&client, true).await.unwrap()
        });
        assert_eq!(rows.len(), 1);
        assert_eq!(
            (rows[0].name.as_str(), rows[0].state.as_str()),
            ("web", "hibernating")
        );
    }

    #[test]
    fn disk_use_reads_both_answer_shapes() {
        let old = disk::from_answer(&json!({
            "LayersSize": 100,
            "Images": [
                {"Containers": 1, "Size": 60, "SharedSize": 10},
                {"Containers": 0, "Size": 50, "SharedSize": 10},
            ],
            "Containers": [{"SizeRw": 5, "State": "running"}, {"SizeRw": 7, "State": "exited"}],
            "Volumes": [{"Name": "v", "UsageData": {"Size": 30, "RefCount": 0}}, {"Name": "w"}],
            "BuildCache": [{"Size": 9, "InUse": false, "Shared": false}],
        }));
        assert_eq!(
            (old.images.size, old.images.reclaimable, old.images.active),
            (100, 40, 1)
        );
        assert_eq!((old.containers.size, old.containers.reclaimable), (12, 7));
        assert_eq!((old.volumes.size, old.volumes.reclaimable), (30, 30));
        assert_eq!(old.total, 100 + 12 + 30 + 9);
        assert_eq!(old.volume_sizes[1].size, -1);

        let new = disk::from_answer(&json!({
            "ImageUsage": {"TotalCount": 2, "ActiveCount": 1, "TotalSize": 100, "Reclaimable": 40},
            "VolumeUsage": {"TotalSize": 30, "Items": [{"Name": "v", "UsageData": {"Size": 30}}]},
        }));
        assert_eq!(
            (new.images.count, new.images.reclaimable, new.total),
            (2, 40, 130)
        );
        assert_eq!(new.volume_sizes[0].name, "v");
    }

    #[test]
    fn a_second_restart_of_one_container_is_refused() {
        let claims = Claims::default();
        let _first = claims.claim("a").unwrap();
        let fake = Fake::start(|_| (204, String::new()));
        let code = with_client(client_env(&fake), |client, env| async move {
            let claims = Claims::default();
            let _held = claims.claim("a").unwrap();
            let refused = restart(&client, &claims, "a").await.unwrap_err();
            refused.into_service(client.endpoint(), &env).code
        });
        assert_eq!(code, "E_CONFLICT");
        assert!(fake.calls().is_empty());
    }

    fn inspect() -> Value {
        json!({
            "Id": "0123456789abcdef", "Name": "/web", "Image": "sha256:one",
            "State": {"Status": "running", "Running": true},
            "Config": {"Image": "nginx", "Hostname": "0123456789ab", "Env": ["A=1"],
                       "FutureSetting": {"x": 1}},
            "HostConfig": {"NetworkMode": "bridge", "Binds": ["data:/data:z"], "FutureLimit": 3},
            "NetworkSettings": {"Networks": {"bridge": {"IPAddress": "172.17.0.2"}}},
        })
    }

    fn swap_engine(fail_start: bool) -> Fake {
        Fake::start(move |seen: &Seen| match seen.call().as_str() {
            "GET /containers/0123456789abcdef/json" => ok(inspect()),
            "GET /containers/json?all=1" => ok(json!([])),
            "GET /images/nginx/json" => ok(json!({"Config": {}})),
            call if call.starts_with("POST /containers/create?") => ok(json!({"Id": "fresh"})),
            "POST /containers/fresh/start" if fail_start => {
                (500, r#"{"message":"boom"}"#.to_owned())
            }
            _ => (204, String::new()),
        })
    }

    fn run_recreate(fake: &Fake) -> Result<String, (String, Value)> {
        with_client(client_env(fake), |client, env| async move {
            let spec = edit_spec(&client, "0123456789abcdef").await.unwrap();
            let args = RecreateArgs {
                id: spec.id,
                base_hash: spec.base_hash,
                in_place: spec.in_place,
                recreate: spec.recreate,
            };
            match recreate(&client, &env, &Claims::default(), args).await {
                Ok(done) => Ok(done.id),
                Err(error) => {
                    let error = error.into_service(client.endpoint(), &env);
                    Err((error.code, error.details.map(|d| *d).unwrap_or_default()))
                }
            }
        })
    }

    /// The calls that change something, with the generated names cut to their tag.
    fn writes(fake: &Fake) -> Vec<String> {
        let cut = |call: &String| match call.split_once("-kira-") {
            Some((head, tail)) => format!("{head}-kira-{}", &tail[..3]),
            None => call.clone(),
        };
        let calls = fake.calls();
        calls
            .iter()
            .filter(|call| !call.starts_with("GET"))
            .map(cut)
            .collect()
    }

    #[test]
    fn a_recreate_keeps_unknown_settings_and_swaps_the_names() {
        let fake = swap_engine(false);
        assert_eq!(run_recreate(&fake), Ok("fresh".to_owned()));
        let seen = fake.seen();
        let create = seen
            .iter()
            .find(|seen| seen.call().contains("create"))
            .unwrap();
        assert_eq!(create.body["FutureSetting"], json!({"x": 1}));
        assert_eq!(create.body["HostConfig"]["FutureLimit"], 3);
        assert_eq!(create.body["HostConfig"]["Binds"], json!(["data:/data:z"]));
        assert_eq!(
            writes(&fake),
            [
                "POST /containers/create?name=web-kira-new",
                "POST /containers/0123456789abcdef/stop",
                "POST /containers/0123456789abcdef/rename?name=web-kira-old",
                "POST /containers/fresh/rename?name=web",
                "POST /containers/fresh/start",
                "DELETE /containers/0123456789abcdef",
            ]
        );
    }

    #[test]
    fn a_failed_start_puts_the_old_container_back() {
        let fake = swap_engine(true);
        let (code, details) = run_recreate(&fake).unwrap_err();
        assert_eq!(code, "E_RECREATE_FAILED");
        assert_eq!(details, json!({"step": "start", "restored": true}));
        assert_eq!(
            writes(&fake)[5..],
            [
                "DELETE /containers/fresh?force=true",
                "POST /containers/0123456789abcdef/rename?name=web",
                "POST /containers/0123456789abcdef/start",
            ]
        );
    }

    fn resolved(host: &str) -> Resolved {
        let env = env(&[("DOCKER_HOST", host.to_owned())]);
        let (_backend, ctx) = kira_service::testkit::start(Vec::new()).unwrap();
        let cli = CliContext::default();
        kira_service::testkit::wait(&ctx, async move { resolve(&env, "", &cli).await.unwrap() })
            .unwrap()
    }

    /// ssh joins its words for the remote shell, which reads them again.
    #[test]
    fn an_ssh_path_stays_one_word_on_the_far_side() {
        let found = resolved("ssh://us%40er@box/run/my%20socket;touch%20x");
        let Target::Ssh { argv } = found.target else {
            panic!("not ssh");
        };
        let words = [
            "ssh",
            "-o",
            "ConnectTimeout=30",
            "-T",
            "-l",
            "us@er",
            "--",
            "box",
            "'docker'",
            "'--host=unix:///run/my socket;touch x'",
            "'system'",
            "'dial-stdio'",
        ];
        assert_eq!(argv, words);
    }

    #[test]
    fn a_tcp_host_gets_a_port_and_keeps_its_path() {
        let found = resolved("tcp://engine.invalid/behind/a/gateway/");
        let Target::Tcp { authority } = found.target else {
            panic!("not plain tcp");
        };
        assert_eq!(authority, "engine.invalid:80");
        assert_eq!(found.prefix, "/behind/a/gateway");
    }

    #[test]
    fn a_link_that_ends_says_what_it_wrote_to_stderr() {
        let mut found = resolved("ssh://box");
        found.target = Target::Ssh {
            argv: ["sh", "-c", "echo 'host key refused' >&2; exit 255"]
                .map(str::to_owned)
                .into(),
        };
        let (_backend, ctx) = kira_service::testkit::start(Vec::new()).unwrap();
        let inner = ctx.clone();
        let failed = kira_service::testkit::wait(&ctx, async move {
            let env = env(&[]);
            Client::connect(&inner, &env, found).await.err()
        })
        .unwrap();
        let text = failed.expect("no engine").to_string();
        assert!(text.contains("ssh: host key refused"), "{text}");
    }
}
