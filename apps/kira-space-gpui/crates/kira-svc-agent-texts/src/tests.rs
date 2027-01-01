use std::fs;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use kira_agent_texts::{FILE, FOLDER, hash};
use kira_service::testkit::{start, wait};
use kira_service::{Ctx, ServiceError, codes};
use kira_wire::llmprompts::{Change, PreviewArgs, PromptList, PromptPreview};
use serde_json::{Value as Json, json};

use super::service::LlmPromptsService;

const LINE: &str = "ade.step.sentBack";
const TEXT: &str = "{{.Step}} {{.Reason}}!";

struct Rig {
    home: tempfile::TempDir,
    service: Arc<LlmPromptsService>,
    backend: Arc<dyn kira_backend::Backend>,
    ctx: Ctx,
}

fn rig_with(sent_wait: Duration, file: Option<&str>) -> Rig {
    let home = tempfile::tempdir().unwrap();
    let folder = home.path().join("config").join(FOLDER);
    fs::create_dir_all(&folder).unwrap();
    if let Some(file) = file {
        fs::write(folder.join(FILE), file).unwrap();
    }
    let service = LlmPromptsService::waiting(home.path(), sent_wait);
    let (backend, ctx) = start(vec![service.clone()]).unwrap();
    Rig {
        home,
        service,
        backend,
        ctx,
    }
}

fn rig(sent_wait: Duration) -> Rig {
    rig_with(sent_wait, None)
}

fn overrides_file(text: &str) -> String {
    json!({"version": 1, "revision": 7, "overrides": {LINE: {"text": text}}}).to_string()
}

impl Rig {
    fn save(&self, id: &str, text: &str) -> Result<PromptList, ServiceError> {
        let list = self.list();
        let base = list.prompts.iter().find(|p| p.id == id);
        let change = Change {
            id: id.into(),
            text: text.into(),
            base_hash: base.map_or_else(String::new, |p| p.hash.clone()),
        };
        self.save_change(change)
    }

    fn save_change(&self, change: Change) -> Result<PromptList, ServiceError> {
        let (service, ctx) = (self.service.clone(), self.ctx.clone());
        wait(
            &self.ctx,
            async move { service.save(&ctx, vec![change]).await },
        )
        .unwrap()
    }

    fn list(&self) -> PromptList {
        let (service, ctx) = (self.service.clone(), self.ctx.clone());
        wait(&self.ctx, async move { service.list(&ctx).await })
            .unwrap()
            .unwrap()
    }

    fn preview(&self, args: PreviewArgs) -> Result<PromptPreview, ServiceError> {
        let (service, ctx) = (self.service.clone(), self.ctx.clone());
        wait(&self.ctx, async move { service.preview(&ctx, args).await }).unwrap()
    }
}

/// Waits for the watched value to have the override of [`LINE`] as `text`.
fn until_text(
    rig: &Rig,
    mut texts: tokio::sync::watch::Receiver<crate::Versioned<kira_wire::door::Texts>>,
    text: &'static str,
) {
    wait(&rig.ctx, async move {
        let seen = texts.wait_for(|t| t.value.overrides.get(LINE).is_some_and(|v| v == text));
        tokio::time::timeout(Duration::from_secs(10), seen)
            .await
            .map(|seen| seen.is_ok())
    })
    .unwrap()
    .unwrap();
}

#[test]
fn a_save_without_a_program_answers_at_once_and_tells_the_windows() {
    let rig = rig(Duration::from_secs(60));
    let events = rig.backend.events();
    let began = Instant::now();
    let list = rig.save(LINE, TEXT).unwrap();
    assert!(began.elapsed() < Duration::from_secs(30));
    assert_eq!(list.revision, 1);
    let event = events.recv_blocking().unwrap();
    assert_eq!(event.channel, "kira:llmPrompts:changed");
    assert_eq!(event.payload, json!({"revision": 1}));
}

#[test]
fn a_save_waits_until_the_program_has_the_texts() {
    let rig = rig(Duration::from_secs(60));
    let texts = rig.service.texts();
    let reported = Arc::new(AtomicBool::new(false));
    let program = {
        let (service, reported) = (rig.service.clone(), reported.clone());
        let mut texts = texts.clone();
        thread::spawn(move || {
            loop {
                let current = texts.borrow_and_update().clone();
                if current.value.overrides.contains_key(LINE) {
                    thread::sleep(Duration::from_millis(100));
                    reported.store(true, Ordering::SeqCst);
                    service.sent(current.version);
                    return;
                }
                thread::sleep(Duration::from_millis(5));
            }
        })
    };
    rig.save(LINE, TEXT).unwrap();
    assert!(reported.load(Ordering::SeqCst));
    program.join().unwrap();
}

#[test]
fn a_silent_program_delays_a_save_and_does_not_fail_it() {
    let limit = Duration::from_millis(300);
    let rig = rig(limit);
    let _texts = rig.service.texts();
    let began = Instant::now();
    assert_eq!(rig.save(LINE, TEXT).unwrap().revision, 1);
    assert!(began.elapsed() >= limit);
}

#[test]
fn a_program_lost_during_a_push_ends_the_wait_and_the_next_starts_with_the_newest() {
    let rig = rig(Duration::from_secs(60));
    let texts = rig.service.texts();
    let lost = thread::spawn(move || {
        while !texts.borrow().value.overrides.contains_key(LINE) {
            thread::sleep(Duration::from_millis(5));
        }
        drop(texts);
    });
    let began = Instant::now();
    rig.save(LINE, TEXT).unwrap();
    assert!(began.elapsed() < Duration::from_secs(30));
    lost.join().unwrap();
    let next = rig.service.texts();
    assert_eq!(next.borrow().value.overrides[LINE], TEXT);
}

#[test]
fn a_change_before_the_program_reads_is_not_lost() {
    let rig = rig_with(Duration::ZERO, Some(&overrides_file(TEXT)));
    let mut texts = rig.service.texts();
    until_text(&rig, texts.clone(), TEXT);
    assert_eq!(texts.borrow_and_update().value.revision, 7);
    rig.save(LINE, "{{.Step}} {{.Reason}}?").unwrap();
    assert!(texts.has_changed().unwrap());
    assert_eq!(texts.borrow().value.revision, 8);
}

#[test]
fn an_edit_by_hand_reaches_the_program_and_no_window() {
    let rig = rig(Duration::ZERO);
    let events = rig.backend.events();
    let texts = rig.service.texts();
    let file = rig.home.path().join("config").join(FOLDER).join(FILE);
    fs::write(file, overrides_file(TEXT)).unwrap();
    until_text(&rig, texts, TEXT);
    assert!(events.is_empty());
}

#[test]
fn a_refused_save_says_why() {
    let rig = rig(Duration::ZERO);
    let stale = rig.save_change(Change {
        id: LINE.into(),
        text: TEXT.into(),
        base_hash: hash("stale"),
    });
    assert_eq!(stale.unwrap_err().code, codes::CONFLICT);
    for (id, text) in [("gone", "x"), (LINE, "{{.Nope}}")] {
        let error = rig.save(id, text).unwrap_err();
        assert_eq!(error.code, codes::BAD_REQUEST);
        let details = error.details.unwrap();
        assert_eq!(details["problems"][0]["id"], id);
    }
}

#[test]
fn a_preview_renders_a_draft_over_given_values() {
    let rig = rig(Duration::ZERO);
    let args = |id: &str, text: &str, vars: Json| PreviewArgs {
        id: id.into(),
        text: Some(text.into()),
        vars,
    };
    let vars = json!({"step": "Build", "reason": "red"});
    let preview = rig.preview(args(LINE, TEXT, vars)).unwrap();
    assert!(preview.errors.is_empty());
    assert_eq!(preview.parts[0].value, "Build");

    let invalid = rig.preview(args(LINE, "{{.Nope}}", Json::Null)).unwrap();
    assert!(!invalid.errors.is_empty() && invalid.parts.is_empty());

    let bad = rig.preview(args(LINE, TEXT, json!({"other": 1})));
    assert_eq!(bad.unwrap_err().code, codes::BAD_REQUEST);
    let unknown = rig.preview(args("gone", TEXT, Json::Null));
    assert_eq!(unknown.unwrap_err().code, codes::NOT_FOUND);
}

#[test]
fn the_listed_examples_are_as_go_gave_them() {
    let rig = rig(Duration::ZERO);
    let recorded: Vec<Json> = serde_json::from_str(include_str!(
        "../../kira-agent-texts/testdata/go/registry.json"
    ))
    .unwrap();
    let list = rig.list();
    assert_eq!(list.prompts.len(), recorded.len());
    for (view, want) in list.prompts.iter().zip(&recorded) {
        assert_eq!(
            serde_json::to_value(&view.vars).unwrap(),
            want["vars"],
            "{}",
            view.id
        );
    }
}
