#![cfg(test)]

#[path = "support/clock.rs"]
mod clock;
#[path = "support/replan.rs"]
mod replan;
#[path = "support/scripts.rs"]
mod scripts;
#[path = "support/store.rs"]
mod store;

use std::collections::{BTreeMap, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use jiff::ZonedDateTime;
use kira_agent_texts::Defaults;
use kira_base::mask::MASK;
use kira_svc_agents::claude::Claude;
use kira_svc_agents::lookup::{LoginShell, Lookup};
use kira_svc_agents::registry::{Registry, Selector};
use kira_svc_scriptruns::error::ErrorKind;
use kira_svc_scriptruns::launches::{Bound, Launches, TTL};
use kira_svc_scriptruns::model::{Planned, RunMode, Secrets};
use kira_svc_scriptruns::offer::Offer;
use kira_svc_scriptruns::resume::Resume;
use kira_svc_scriptruns::seams::RunStore;
use kira_wire::scriptruns::{Preview, RestoreArgs, RestoreChoice, Run, RunArgs, RunParam, Trigger};
use kira_wire::scripts::{CustomScript, Dir, Param, Smart};
use tokio_util::sync::CancellationToken;

use clock::FakeClock;
use replan::FakeReplan;
use scripts::MemScripts;
use store::MemStore;

fn start_time() -> ZonedDateTime {
    match "2026-06-01T08:00:00[UTC]".parse() {
        Ok(at) => at,
        Err(error) => panic!("{error}"),
    }
}

fn param(name: &str, kind: &str, secret: bool) -> Param {
    Param {
        name: name.to_owned(),
        r#type: kind.to_owned(),
        secret,
        ..Param::default()
    }
}

fn script(id: &str) -> CustomScript {
    CustomScript {
        id: id.to_owned(),
        name: id.to_owned(),
        params: vec![
            param("note", "text", false),
            param("envs", "multi", false),
            param("saved", "text", true),
            param("typed", "text", true),
        ],
        saved_secrets: vec!["saved".to_owned()],
        ..CustomScript::default()
    }
}

fn run(id: &str, script_id: &str, ended: i64) -> Run {
    Run {
        id: id.to_owned(),
        script_id: script_id.to_owned(),
        kind: "script".to_owned(),
        trigger: Trigger::MANUAL,
        finished_at: Some(ended),
        ..Run::default()
    }
}

fn planned(hash: &str) -> Planned {
    Planned {
        script: script("s1"),
        dir: Dir::default(),
        params: Vec::new(),
        env: Vec::new(),
        secrets: Secrets::default(),
        sent: String::new(),
        smart: Smart::default(),
        mcp: Vec::new(),
        preview: Preview {
            hash: hash.to_owned(),
            ..Preview::default()
        },
        claim: None,
        args: RunArgs::default(),
        mode: RunMode::default(),
        trigger: Trigger::default(),
        resume: String::new(),
        resumed_from: String::new(),
        agent: None,
        provider: String::new(),
        timeout: Duration::ZERO,
        timeout_text: String::new(),
    }
}

struct Rig {
    store: Arc<MemStore>,
    replan: Arc<FakeReplan>,
    offer: Offer,
}

fn rig(runs: &[Run], plans: usize, fails_resume: bool) -> Rig {
    let store = Arc::new(MemStore::default());
    for one in runs {
        assert!(store.insert(one).is_ok());
    }
    let replan = Arc::new(FakeReplan {
        plans: Mutex::new(
            (0..plans)
                .map(|_| Ok(planned("h")))
                .collect::<VecDeque<_>>(),
        ),
        fails_resume,
        ..FakeReplan::default()
    });
    let lookup = Lookup::new(Arc::new(Default::default), Arc::new(LoginShell));
    let registry = Registry::new(vec![Arc::new(Claude::new(Arc::new(lookup), Vec::new()))]);
    let scripts = MemScripts(Mutex::new(vec![script("s1"), script("s2")]));
    let clock = Arc::new(FakeClock::at(start_time()));
    let resume = Resume {
        store: store.clone(),
        scripts: Arc::new(scripts),
        replan: replan.clone(),
        agents: Selector::new(Arc::new(registry), Arc::new(String::new)),
        texts: Arc::new(Defaults),
        config: None,
        context: None,
        launches: Arc::new(Launches::new(clock)),
        hermetic: Box::new(|| false),
        environ: Vec::new(),
        home: PathBuf::from("/nonexistent"),
        app: "Space".to_owned(),
        closing: CancellationToken::new(),
    };
    let offer = Offer::new(Arc::new(resume), Arc::default());
    offer.set(runs.iter().map(|one| one.id.clone()).collect());
    Rig {
        store,
        replan,
        offer,
    }
}

fn choose(ids: &[&str]) -> RestoreArgs {
    RestoreArgs {
        items: ids
            .iter()
            .map(|id| RestoreChoice {
                run_id: (*id).to_owned(),
                hash: "h".to_owned(),
            })
            .collect(),
    }
}

fn locked<T>(value: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

#[tokio::test]
async fn offers_the_newest_run_per_key_and_refuses_ids_outside() {
    let recorded = |name: &str, value: &str| RunParam {
        name: name.to_owned(),
        value: value.to_owned(),
    };
    let mut newest = run("new", "s1", 20);
    newest.params = vec![
        recorded("note", "a\nb"),
        recorded("envs", "x\ny"),
        recorded("saved", MASK),
        recorded("typed", MASK),
    ];
    let mut agent = run("agent", "s2", 30);
    agent.trigger = Trigger::MCP;
    let rig = rig(&[run("old", "s1", 10), newest, agent], 2, false);

    let state = match rig.offer.state().await {
        Ok(state) => state,
        Err(error) => panic!("{error}"),
    };
    let [item] = state.items.as_slice() else {
        panic!("{:?}", state.items);
    };
    assert_eq!(
        (item.run_id.as_str(), item.status.as_str()),
        ("new", "needsInput")
    );
    let want = BTreeMap::from([
        ("note".to_owned(), vec!["a\nb".to_owned()]),
        ("envs".to_owned(), vec!["x".to_owned(), "y".to_owned()]),
    ]);
    assert_eq!(locked(&rig.replan.asked)[0].0.params, want);

    let refused = rig.offer.restore(choose(&["new", "other"])).await;
    assert_eq!(refused.map_err(|e| e.kind), Err(ErrorKind::BadRequest));
    assert!(locked(&rig.replan.started).is_empty());

    // The secret typed at the time is gone, so this one stays offered.
    let failed = rig.offer.restore(choose(&["new"])).await;
    assert!(failed.is_ok_and(|result| result.items[0].started.is_none()));

    let started = rig.offer.restore(choose(&["old"])).await;
    assert!(started.is_ok_and(|result| result.items[0].started.is_some()));
    // Its key is gone from the offer with it.
    assert!(rig.offer.restore(choose(&["new"])).await.is_err());
}

#[tokio::test]
async fn a_resume_is_taken_once_and_a_failed_launch_gives_it_back() {
    for fails in [true, false] {
        let mut smart = run("r", "s1", 10);
        smart.kind = "smart".to_owned();
        smart.resumable = true;
        let rig = rig(&[smart], 2, fails);
        locked(&rig.store.0)
            .resume
            .insert("r".to_owned(), "session".to_owned());

        let first = rig.offer.restore(choose(&["r"])).await;
        let first = first.map(|result| result.items[0].started.is_some());
        assert_eq!(first, Ok(!fails));
        assert_eq!(*locked(&rig.replan.resumed), ["session"]);
        assert_eq!(locked(&rig.store.0).resume.contains_key("r"), fails);
    }
}

#[test]
fn a_token_works_once_for_its_own_binding_within_its_time() {
    let clock = Arc::new(FakeClock::at(start_time()));
    let launches = Launches::new(clock.clone());
    let script = Bound::Script("s1".to_owned());
    let put = |value: u8| match launches.put(script.clone(), value) {
        Ok(token) => token,
        Err(error) => panic!("{error}"),
    };

    let token = put(1);
    assert_eq!(launches.take(&token, &script), Some(1));
    assert_eq!(launches.take(&token, &script), None);

    let token = put(2);
    assert_eq!(
        launches.take(&token, &Bound::Command("s1".to_owned())),
        None
    );
    assert_eq!(launches.take(&token, &script), None);

    let token = put(3);
    let later = start_time().checked_add(TTL + Duration::from_secs(1));
    match later {
        Ok(later) => clock.set(later),
        Err(error) => panic!("{error}"),
    }
    assert_eq!(launches.take(&token, &script), None);
}
