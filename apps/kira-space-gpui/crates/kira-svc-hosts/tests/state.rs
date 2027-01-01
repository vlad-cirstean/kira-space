//! Every event in every state, and any order of events.

use kira_svc_hosts::state::{ContainerStatus, Event, Failure, Info, Link, State};
use proptest::prelude::*;

const STATES: [State; 8] = [
    State::Absent,
    State::Building,
    State::Stopped,
    State::Starting,
    State::Connected,
    State::Reconnecting,
    State::Offline,
    State::Error,
];

fn events() -> Vec<Event> {
    let before = Info {
        state: State::Stopped,
        ..Info::default()
    };
    vec![
        Event::BuildStarted,
        Event::BuildFailed {
            before,
            failure: Failure::Other("build image: no".to_owned()),
        },
        Event::Built {
            image: "kira-host:2".to_owned(),
            before: State::Connected,
            container: ContainerStatus {
                exists: true,
                running: true,
                image: "kira-host:1".to_owned(),
            },
        },
        Event::StartRequested,
        Event::Started {
            image: "kira-host:2".to_owned(),
            runner_version: "0.4.11".to_owned(),
            container_image: "kira-host:1".to_owned(),
        },
        Event::StartUnanswered,
        Event::Failed(Failure::EngineDown),
        Event::Failed(Failure::Other("image has no git".to_owned())),
        Event::Link(Link::Connected),
        Event::Link(Link::Reconnecting),
        Event::Link(Link::Offline),
        Event::Link(Link::Failed("refused".to_owned())),
        Event::Stopped,
    ]
}

/// The state each event of `events()` leads to, from `from`.
fn expected(from: State) -> [State; 13] {
    use State::*;
    let unanswered = if from == Starting { Offline } else { from };
    [
        Building,
        Error,
        Connected,
        Starting,
        Connected,
        unanswered,
        Offline,
        Error,
        Connected,
        Reconnecting,
        Offline,
        Error,
        Stopped,
    ]
}

#[test]
fn every_event_in_every_state() {
    for from in STATES {
        for (event, want) in events().into_iter().zip(expected(from)) {
            let mut info = Info {
                state: from,
                ..Info::default()
            };
            let before = info.clone();
            let told = info.apply(event.clone());
            assert_eq!(info.state, want, "{from:?} {event:?}");
            assert_eq!(told, info != before, "{from:?} {event:?}");
        }
    }
}

/// One step as a caller runs it, link news arriving meanwhile, or link news alone. Values index
/// `events()`.
fn step() -> impl Strategy<Value = Vec<usize>> {
    let links = || prop::collection::vec(8..12usize, 0..3);
    let run = move |begin: usize, ends: &'static [usize]| {
        (links(), prop::sample::select(ends)).prop_map(move |(links, end)| {
            let mut step = vec![begin];
            step.extend(links);
            step.push(end);
            step
        })
    };
    prop_oneof![
        run(0, &[1, 2, 6, 7]),
        run(3, &[4, 5, 6, 7]),
        prop::sample::select(&[6, 7, 12][..]).prop_map(|end| vec![end]),
        links(),
    ]
}

proptest! {
    #[test]
    fn no_order_of_steps_leaves_a_host_busy(steps in prop::collection::vec(step(), 0..20)) {
        let all = events();
        let mut info = Info::default();
        for step in steps {
            for &pick in &step {
                info.apply(all[pick].clone());
            }
            let busy = matches!(info.state, State::Building | State::Starting);
            prop_assert!(!busy, "{step:?} {info:?}");
        }
    }
}
