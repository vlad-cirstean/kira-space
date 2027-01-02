//! The editor: what an inspect shows, what a recreate creates, and a re-attach that fails.

#[cfg(test)]
#[path = "fake/client.rs"]
mod client;
#[cfg(test)]
mod fake;

#[cfg(test)]
mod cases {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use kira_svc_docker::actions::Claims;
    use kira_svc_docker::edit::{ImageDefaults, build, spec_from_inspect, update};
    use kira_svc_docker::raw::{self, Inspect};
    use kira_wire::docker::{EditMount, EditSpec, RecreateSpec, UpdateArgs};
    use serde_json::{Value, json};

    use crate::client::with_client;
    use crate::fake::{Fake, Seen, env};

    const ID: &str = "0123456789abcdef0123456789abcdef";

    fn base() -> Value {
        json!({
            "Id": ID, "Name": "/web",
            "Config": {
                "Hostname": &ID[..12], "Image": "img:1", "Env": ["PATH=/bin", "A=1"], "Cmd": ["run"],
                "Labels": {"img": "yes", "own": "1"}, "WorkingDir": "/app", "User": "app",
                "Volumes": {"/anon": {}}, "ExposedPorts": {"80/tcp": {}},
            },
            "HostConfig": {
                "Binds": ["/host/a:/a:z", "vol1:/v"],
                "Mounts": [{"Type": "volume", "Target": "/anon"}, {"Type": "tmpfs", "Target": "/t"}],
                "Links": ["/db:/web/database"],
                "PortBindings": {"80/tcp": [{"HostPort": "8080"}]},
                "NetworkMode": "appnet",
            },
            "NetworkSettings": {"Networks": {
                "appnet": {"Aliases": [&ID[..12], "web", "svc"], "IPAMConfig": {"IPv4Address": "10.0.0.5"}},
                "other": {"Aliases": [&ID[..12]]},
            }},
            "Mounts": [
                {"Type": "volume", "Name": "anonvol", "Destination": "/anon"},
                {"Type": "volume", "Name": "vol1", "Destination": "/v"},
            ],
        })
    }

    fn spec(value: &Value) -> EditSpec {
        let inspect: Inspect = raw::read(value.clone()).unwrap();
        spec_from_inspect(&inspect)
    }

    #[test]
    fn a_spec_shows_what_the_user_set() {
        let shown = spec(&base());
        assert_eq!(shown.recreate.hostname, "", "the short id is the default");
        let appnet = &shown.in_place.networks[0];
        assert_eq!(appnet.name, "appnet");
        assert_eq!(appnet.aliases, ["svc"]);
        assert_eq!(appnet.ipv4, "10.0.0.5");
        let anonymous: Vec<&str> = shown
            .anonymous_volumes
            .iter()
            .map(|v| v.name.as_str())
            .collect();
        assert_eq!(anonymous, ["anonvol"]);
        let mounts: Vec<(&str, &str)> = shown
            .recreate
            .mounts
            .iter()
            .map(|m| (m.key.as_str(), m.r#type.as_str()))
            .collect();
        assert_eq!(mounts, [("bind:0", "bind"), ("bind:1", "volume")]);
        assert_eq!(shown.base_hash.len(), 64);
        assert_eq!(shown.base_hash, spec(&base()).base_hash);
        for kept in ["links", "network mode appnet"] {
            assert!(
                shown.preserved.iter().any(|p| p == kept),
                "{:?}",
                shown.preserved
            );
        }
    }

    fn old_image() -> ImageDefaults {
        ImageDefaults(json!({
            "Env": ["PATH=/bin"], "Cmd": ["run"], "Labels": {"img": "yes"},
            "Volumes": {"/anon": {}}, "ExposedPorts": {"80/tcp": {}},
            "WorkingDir": "/app", "User": "app",
        }))
    }

    fn created(inspect: &Value, edit: impl FnOnce(&mut RecreateSpec)) -> Value {
        let shown = spec(inspect);
        let mut recreate = shown.recreate;
        edit(&mut recreate);
        build(inspect, Some(&old_image()), &shown.in_place, &recreate).body
    }

    #[test]
    fn a_recreate_body_keeps_overrides_and_drops_old_image_defaults() {
        let same = created(&base(), |_| {});
        assert_eq!(same["Env"], json!(["PATH=/bin", "A=1"]));
        assert_eq!(same["WorkingDir"], "/app");
        assert_eq!(same["Labels"]["img"], "yes");
        assert_eq!(same["HostConfig"]["Links"], json!(["db:database"]));
        assert_eq!(same["Hostname"], "");

        let changed = created(&base(), |r| r.image = "img:2".to_owned());
        assert_eq!(changed["Env"], json!(["A=1"]));
        for gone in ["Cmd", "WorkingDir", "User"] {
            assert!(changed.get(gone).is_none(), "{gone}: {changed}");
        }
        assert_eq!(changed["Labels"], json!({"own": "1"}));
        assert!(changed["Volumes"].get("/anon").is_none());
        // A bound port stays exposed.
        assert!(changed["ExposedPorts"].get("80/tcp").is_some());
    }

    #[test]
    fn a_recreate_keeps_unchanged_mounts_verbatim_and_rebuilds_the_rest() {
        let body = created(&base(), |r| {
            let kept = r.mounts[0].clone();
            r.mounts = vec![
                kept,
                EditMount {
                    key: "bind:1".to_owned(),
                    r#type: "volume".to_owned(),
                    source: "vol2".to_owned(),
                    target: "/v".to_owned(),
                    read_only: false,
                },
                EditMount {
                    key: String::new(),
                    r#type: "bind".to_owned(),
                    source: "/n".to_owned(),
                    target: "/n".to_owned(),
                    read_only: true,
                },
            ];
        });
        assert_eq!(body["HostConfig"]["Binds"], json!(["/host/a:/a:z"]));
        assert_eq!(
            body["HostConfig"]["Mounts"],
            json!([
                {"Type": "volume", "Target": "/anon"},
                {"Type": "tmpfs", "Target": "/t"},
                {"Type": "volume", "Source": "vol2", "Target": "/v", "ReadOnly": false},
                {"Type": "bind", "Source": "/n", "Target": "/n", "ReadOnly": true},
            ])
        );
    }

    #[test]
    fn a_recreate_creates_on_the_primary_network_and_none_in_host_mode() {
        let shown = spec(&base());
        let built = build(&base(), None, &shown.in_place, &shown.recreate);
        let endpoints = &built.body["NetworkingConfig"]["EndpointsConfig"];
        assert_eq!(endpoints["appnet"]["Aliases"], json!(["svc"]));
        assert_eq!(endpoints["appnet"]["IPAMConfig"]["IPv4Address"], "10.0.0.5");
        assert_eq!(built.extra.keys().collect::<Vec<_>>(), ["other"]);

        let mut host = base();
        host["HostConfig"]["NetworkMode"] = json!("host");
        host["NetworkSettings"]["Networks"] = json!({"host": {}});
        let shown = spec(&host);
        let built = build(&host, None, &shown.in_place, &shown.recreate);
        assert!(built.body.get("NetworkingConfig").is_none());
        assert!(built.extra.is_empty());
    }

    #[test]
    fn a_failed_alias_change_attaches_the_old_endpoint_again() {
        let inspect = json!({
            "Id": ID, "Name": "/web", "Config": {"Image": "img:1"},
            "HostConfig": {"NetworkMode": "n"},
            "NetworkSettings": {"Networks": {"n": {"Aliases": ["old"]}}},
        });
        let shown = spec(&inspect);
        let connects = AtomicUsize::new(0);
        let fake = Fake::start(move |seen: &Seen| {
            let call = seen.call();
            if call.starts_with("GET") {
                (200, inspect.to_string())
            } else if call.ends_with("/connect") && connects.fetch_add(1, Ordering::SeqCst) == 0 {
                (409, r#"{"message":"address already in use"}"#.to_owned())
            } else {
                (200, String::new())
            }
        });
        let mut wanted = shown.in_place.clone();
        wanted.networks[0].aliases = vec!["new".to_owned()];
        let args = UpdateArgs {
            id: ID.to_owned(),
            base_hash: shown.base_hash,
            spec: wanted,
        };
        let url = format!("tcp://127.0.0.1:{}", fake.port);
        let details = with_client(env(&[("DOCKER_HOST", url)]), |client, env| async move {
            let error = update(&client, &env, &Claims::default(), args)
                .await
                .unwrap_err();
            error.into_service(client.endpoint(), &env).details
        });
        assert_eq!(details.unwrap()["restored"], true);
        let writes: Vec<String> = fake
            .calls()
            .into_iter()
            .filter_map(|call| {
                let (method, path) = call.split_once(' ')?;
                (method == "POST").then(|| path.rsplit('/').next().unwrap_or_default().to_owned())
            })
            .collect();
        assert_eq!(writes, ["disconnect", "connect", "connect"]);
        let last = fake.seen().pop().unwrap();
        assert_eq!(last.body["EndpointConfig"]["Aliases"], json!(["old"]));
    }
}
