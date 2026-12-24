//! The relay over real processes.

use std::process::Command;
use std::sync::Arc;

use kira_backend::fake::FakeHost;
use kira_backend::message::StreamName;
use kira_backend::relay::{Policy, RESTARTED, Relay};
use kira_backend::{Backend, start};

use crate::common::{Home, TestResult, shared};

#[test]
fn a_killed_backend_is_replaced_and_its_streams_end() -> TestResult {
    let _machine = shared();
    let home = Home::new()?;
    let host = Arc::new(FakeHost::default());
    let first = start(home.options(host.clone())?)?;
    let again = home.options(host)?;
    let (program, args, version) = (again.program, again.args, again.app_version);
    let calls = again.host;
    let relay = Relay::new(first, Arc::default(), Policy::default(), move || {
        let mut options = kira_backend::StartOptions::new(&program, &*version);
        options.args.clone_from(&args);
        options.args.push("--restarted".into());
        options.host.clone_from(&calls);
        start(options)
    })?;
    let stream = relay.open_stream(StreamName::Engine)?;
    for process in home.processes()? {
        let pid = process.trim_start_matches("/proc/").to_owned();
        Command::new("kill").args(["-9", &pid]).status()?;
    }
    assert_eq!(stream.recv_blocking(), None);
    let events = relay.events();
    while events.recv_blocking()?.channel != RESTARTED.name() {}
    let relay: &dyn Backend = &relay;
    relay
        .call_raw("AppService.Info", serde_json::json!([]))
        .wait_blocking()?;
    relay.shutdown();
    assert_eq!(home.processes()?, Vec::<String>::new());
    Ok(())
}
