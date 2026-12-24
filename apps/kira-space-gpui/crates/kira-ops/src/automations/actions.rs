//! What another surface asks of a script run: stop it, resume it, run it again.

use gpui::App;
use kira_core::actions::{RunAction, RunVerb};
use kira_core::announce::announce;
use kira_core::text::t;
use kira_i18n::messages::catalog::automations as msg;
use kira_query::client;
use kira_query::error::error_text;
use kira_query::key::Prefix;
use kira_wire::bridge as b;
use kira_wire::scriptruns::{IdArgs, Run};

use super::data::Automations;
use super::flow::{self, TabKey, Win};
use super::outcome::rerun_request;

pub(crate) fn run_action(win: &Win, action: &RunAction, cx: &mut App) {
    let run = Automations::of(cx)
        .read(cx)
        .runs()
        .iter()
        .find(|r| r.id == action.run_id)
        .cloned();
    let Some(run) = run else { return };
    match action.verb {
        RunVerb::Stop => stop(&run, cx),
        RunVerb::Resume => resume(win, &run, cx),
        RunVerb::Rerun => rerun(win, &run, cx),
    }
}

fn stop(run: &Run, cx: &mut App) {
    let method = match run.state.as_str() {
        "waiting" => b::SCRIPT_RUNS_SERVICE_CONFIRM_DECLINE,
        "running" => b::SCRIPT_RUNS_SERVICE_STOP,
        _ => return,
    };
    let call = client::call(method, (IdArgs { id: run.id.clone() },), cx);
    cx.spawn(async move |cx| {
        let answer = call.wait().await;
        cx.update(|cx| match answer {
            Ok(()) => client::invalidate(&Prefix::service("ScriptRunsService"), cx),
            Err(error) => announce(error_text(&error), cx),
        });
    })
    .detach();
}

fn resume(win: &Win, run: &Run, cx: &mut App) {
    win.show_automations(cx);
    let args = (IdArgs { id: run.id.clone() },);
    let call = client::call(b::SCRIPT_RUNS_SERVICE_RESUME, args, cx);
    let (win, key, label) = (win.clone(), TabKey::of(run), run.script_name.clone());
    cx.spawn(async move |cx| {
        let answer = call.wait().await;
        cx.update(|cx| match answer {
            Ok(started) if !started.run_id.is_empty() => {
                flow::open_run(&win, &key, &started.run_id, &label, cx);
            }
            Ok(_) => {}
            Err(error) => announce(error_text(&error), cx),
        });
    })
    .detach();
}

fn rerun(win: &Win, run: &Run, cx: &mut App) {
    win.show_automations(cx);
    let script = Automations::of(cx)
        .read(cx)
        .script(&run.script_id, cx)
        .cloned();
    let Some(script) = script else {
        let gone = t(cx, msg::SCRIPT_GONE_ERROR, &[]);
        announce(gone, cx);
        return;
    };
    let request = rerun_request(&script, run);
    let task = flow::run_script(win, &script, request, cx);
    cx.spawn(async move |cx| {
        if let Err(error) = task.await {
            cx.update(|cx| announce(error, cx));
        }
    })
    .detach();
}
