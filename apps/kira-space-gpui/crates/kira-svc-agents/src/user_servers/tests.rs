use kira_base::clock::ManualClock;

use super::*;

fn server(name: &str) -> UserServer {
    UserServer {
        name: name.to_owned(),
        status: "connected".to_owned(),
        ..UserServer::default()
    }
}

#[test]
fn a_list_ages_out_of_the_picker_before_the_presence_check() {
    let clock = ManualClock::new();
    let lists = UserServers::new(clock.clone(), LIST_TTL, PRESENCE_TTL);
    let dir = Path::new("/w");
    let want = ["a".to_owned()];
    let missing = ["b".to_owned()];
    lists.store(dir, vec![server("a")]);
    assert!(lists.fresh(dir).is_some());

    clock.advance(LIST_TTL);
    assert!(lists.fresh(dir).is_none());
    assert!(lists.present(dir, &want).is_some());
    assert!(lists.present(dir, &missing).is_none());

    clock.advance(PRESENCE_TTL);
    assert!(lists.present(dir, &want).is_none());
    assert!(lists.complete(dir, &want).is_some());
    let kept = lists.failed(dir).expect("old names");
    assert_eq!(kept[0].status, "unknown");
    // A failure does not make the old list trusted again.
    assert!(lists.fresh(dir).is_none());
    assert!(lists.failed(Path::new("/other")).is_none());
}
