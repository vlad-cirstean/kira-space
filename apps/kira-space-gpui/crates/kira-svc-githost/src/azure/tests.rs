use std::time::Duration;

use serde::de::DeserializeOwned;

use super::discovery::{parse_defaults, parse_version};
use super::errors::{REASON_EXTENSION, classify};
use super::map::{self, RawPolicy, RawPr, RestPr};
use super::runner::Failed;
use crate::{ChangeRequest, Kind, Repo};

fn fixture(name: &str) -> Vec<u8> {
    let path = format!("{}/testdata/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read(path).expect("a testdata file")
}

fn parsed<T: DeserializeOwned>(text: &str) -> T {
    serde_json::from_str(text).expect("valid json")
}

fn repo() -> Repo {
    Repo {
        host: "dev.azure.com".into(),
        owner: "acme/Web App".into(),
        name: "api".into(),
    }
}

#[test]
fn a_listed_pull_request_maps_to_the_neutral_shape() {
    let raw: Vec<RawPr> = serde_json::from_slice(&fixture("pr_list.json")).expect("pull requests");
    let all: Vec<ChangeRequest> = raw
        .into_iter()
        .map(|p| map::change_request(&repo(), p))
        .collect();
    let by = |number| {
        all.iter()
            .find(|c| c.number == number)
            .expect("in the fixture")
    };
    let open = by(12);
    assert_eq!((open.state.as_str(), open.draft), ("open", false));
    assert_eq!(
        (open.head_ref.as_str(), open.base_ref.as_str()),
        ("feature/login", "main")
    );
    assert_eq!(open.head_owner, "acme/Web App");
    assert_eq!(open.node_id, "12");
    assert_eq!(open.head_sha, "a".repeat(40));
    assert_eq!(
        open.url,
        "https://dev.azure.com/acme/Web%20App/_git/api/pullrequest/12"
    );
    let created = "2024-05-03T10:00:00Z"
        .parse::<jiff::Timestamp>()
        .expect("a time");
    assert_eq!(open.updated_at, created.as_millisecond());
    assert_eq!((by(11).state.as_str(), by(11).draft), ("draft", true));
    assert_eq!((by(9).state.as_str(), by(9).draft), ("merged", false));
    assert_eq!(by(8).state, "closed");
    let fork = by(15);
    assert_eq!(fork.head_owner, "acme/Sandbox/api-fork");
    assert_ne!(fork.updated_at, 0, "a 7 digit fraction parses");
}

#[test]
fn the_rest_shape_maps_like_the_projection() {
    #[derive(serde::Deserialize)]
    struct Found {
        results: Vec<std::collections::BTreeMap<String, Vec<RestPr>>>,
    }
    let found: Found = serde_json::from_slice(&fixture("pr_query.json")).expect("a result");
    let fork = found
        .results
        .into_iter()
        .flat_map(|m| m.into_values().flatten())
        .find(|p| p.pull_request_id == 15)
        .expect("the fork's pull request");
    let request = map::change_request(&repo(), fork.into());
    assert_eq!(request.head_owner, "acme/Sandbox/api-fork");
    assert_eq!(request.head_sha, "f0".repeat(20));
    assert_eq!(request.head_ref, "feature/login");
}

#[test]
fn the_review_decision_orders_the_votes() {
    for (votes, want) in [
        (&[][..], ""),
        (&[(0, false)][..], ""),
        (&[(10, true)][..], "APPROVED"),
        (&[(5, false)][..], "APPROVED"),
        (&[(10, true), (-5, false)][..], "CHANGES_REQUESTED"),
        (&[(0, true), (-10, false)][..], "CHANGES_REQUESTED"),
        (&[(10, false), (0, true)][..], "REVIEW_REQUIRED"),
        (&[(10, true), (0, false)][..], "APPROVED"),
    ] {
        let reviewers: Vec<String> = votes
            .iter()
            .map(|(vote, required)| format!(r#"{{"vote":{vote},"required":{required}}}"#))
            .collect();
        let raw: RawPr = parsed(&format!(r#"{{"reviewers":[{}]}}"#, reviewers.join(",")));
        let got = map::change_request(&repo(), raw).review_decision;
        assert_eq!(got, want, "{votes:?}");
    }
}

#[test]
fn only_build_and_status_policies_are_checks() {
    let all: Vec<RawPolicy> =
        serde_json::from_slice(&fixture("policy_list.json")).expect("policies");
    assert_eq!(map::checks_state(&all), "FAILURE");
    for (policies, want) in [
        (&[][..], ""),
        (&[("rejected", "Minimum number of reviewers")][..], ""),
        (&[("notApplicable", "Build")][..], ""),
        (
            &[("approved", "Build"), ("approved", "Status")][..],
            "SUCCESS",
        ),
        (
            &[("approved", "Build"), ("running", "Status")][..],
            "PENDING",
        ),
        (&[("queued", "Build")][..], "PENDING"),
        (&[("running", "Build"), ("broken", "Status")][..], "ERROR"),
        (
            &[("broken", "Build"), ("rejected", "Status")][..],
            "FAILURE",
        ),
    ] {
        let list: Vec<String> = policies
            .iter()
            .map(|(status, kind)| format!(r#"{{"status":"{status}","type":"{kind}"}}"#))
            .collect();
        let raw: Vec<RawPolicy> = parsed(&format!("[{}]", list.join(",")));
        assert_eq!(map::checks_state(&raw), want, "{policies:?}");
    }
}

#[test]
fn each_az_failure_has_its_status() {
    let org = "https://dev.azure.com/acme";
    let exit = |stderr: &str| Failed::Exit {
        code: 1,
        stderr: stderr.into(),
    };
    let text = |name: &str| exit(&String::from_utf8_lossy(&fixture(name)));
    let after = Duration::from_secs(30);
    let rows: Vec<(Failed, bool, Kind, &str, bool, bool)> = vec![
        (
            Failed::Cancelled,
            false,
            Kind::NotFound,
            "cancelled",
            false,
            false,
        ),
        (
            Failed::Timeout(after),
            false,
            Kind::NotFound,
            "az did not respond within 30s",
            false,
            false,
        ),
        (
            Failed::Timeout(after),
            true,
            Kind::NotFound,
            "may have been recorded",
            false,
            false,
        ),
        (
            Failed::TooLarge,
            false,
            Kind::Forbidden,
            "too large",
            false,
            false,
        ),
        (
            Failed::Start("no such file".into()),
            false,
            Kind::NotFound,
            "az could not be started: no such file",
            false,
            false,
        ),
        (
            text("stderr_logged_out.txt"),
            false,
            Kind::Unauthenticated,
            "az login",
            false,
            false,
        ),
        (
            text("stderr_account.txt"),
            false,
            Kind::Unauthenticated,
            "az login",
            false,
            false,
        ),
        (
            exit("ERROR: TF400813: not authorized"),
            false,
            Kind::Unauthenticated,
            "",
            false,
            false,
        ),
        (
            exit("ERROR: Request failed with status 401"),
            false,
            Kind::Unauthenticated,
            "",
            false,
            false,
        ),
        (
            exit("ERROR: 'repos' is misspelled or not recognized by the system."),
            false,
            Kind::NotFound,
            REASON_EXTENSION,
            false,
            false,
        ),
        (
            exit("ERROR: TF400733: blocked due to exceeding usage of resource"),
            false,
            Kind::Forbidden,
            "throttled",
            false,
            true,
        ),
        (
            exit("ERROR: 429 Too Many Requests"),
            false,
            Kind::Forbidden,
            "throttled",
            false,
            true,
        ),
        (
            exit("ERROR: TF401019: repository api does not exist or you do not have permissions"),
            false,
            Kind::Forbidden,
            "not found",
            true,
            false,
        ),
        (
            exit("ERROR: TF401180: The requested pull request was not found."),
            false,
            Kind::Forbidden,
            "",
            true,
            false,
        ),
        (
            exit("ERROR: 404 Not Found"),
            false,
            Kind::Forbidden,
            "",
            true,
            false,
        ),
        (
            exit("ERROR: TF401027: You need the 'PullRequestContribute' permission"),
            false,
            Kind::Forbidden,
            "permission",
            false,
            false,
        ),
        (
            exit("ERROR: 403 Forbidden"),
            false,
            Kind::Forbidden,
            "permission",
            false,
            false,
        ),
        (
            exit("ERROR: something odd"),
            false,
            Kind::Forbidden,
            "something odd",
            false,
            false,
        ),
        (
            Failed::Exit {
                code: 2,
                stderr: String::new(),
            },
            false,
            Kind::Forbidden,
            "az exited with code 2",
            false,
            false,
        ),
    ];
    for (failed, write, kind, reason, gone, limited) in rows {
        let status = classify(org, &failed, write);
        assert_eq!(
            (status.kind, status.gone, status.rate_limited),
            (kind, gone, limited),
            "{failed:?}: {status:?}"
        );
        assert!(
            status.reason.contains(reason),
            "{failed:?}: {}",
            status.reason
        );
        assert_eq!(
            (status.host.as_str(), status.site.as_str()),
            ("dev.azure.com", org)
        );
    }
}

#[test]
fn version_and_defaults_are_read() {
    let (version, extension) = parse_version(&fixture("version.json")).expect("a version");
    assert_eq!(
        (version.as_str(), extension.as_deref()),
        ("2.91.0", Some("1.0.10"))
    );
    let (version, extension) = parse_version(&fixture("version_noext.json")).expect("a version");
    assert_eq!((version.as_str(), extension), ("2.91.0", None));
    assert!(parse_version(b"not json").is_none());

    let read = |name: &str| parse_defaults(&String::from_utf8_lossy(&fixture(name))).org_url;
    assert_eq!(read("configure_list.txt"), "https://dev.azure.com/acme");
    assert_eq!(read("configure_list_empty.txt"), "");
    let legacy = parse_defaults("[defaults]\norganization = https://acme.visualstudio.com/\n");
    assert_eq!(legacy.org_url, "https://dev.azure.com/acme");
}
