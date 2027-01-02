//! What the assembled backend asks of its data program and takes from it, with a stand-in for that
//! program.

#[cfg(test)]
mod cases {
    use std::fs;
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use kira_assembly::{KeyPlace, Keyring, Options, Seams, Upstream};
    use kira_backend::Backend;
    use kira_backend::fake::{Fake, OpenCall};
    use kira_backend::message::Event;
    use kira_backend::relay::RESTARTED;
    use kira_wire::door;
    use kira_wire::{Json, Method};
    use serde_json::json;

    const LIMIT: Duration = Duration::from_secs(20);

    /// The next call of `method` the program got; others stay unanswered.
    fn call(program: &Fake, held: &mut Vec<OpenCall>, method: &str) -> OpenCall {
        let end = Instant::now() + LIMIT;
        loop {
            held.extend(program.take_calls());
            if let Some(at) = held.iter().position(|call| call.method == method) {
                return held.remove(at);
            }
            assert!(Instant::now() < end, "no call of {method}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn notice<A: serde::Serialize>(program: &Fake, channel: Method<A, ()>, payload: &A) {
        program.emit(Event {
            channel: channel.name().into(),
            window: None,
            focused: false,
            payload: serde_json::to_value(payload).unwrap(),
        });
    }

    fn ask(backend: &Arc<dyn Backend>, method: &str, args: Json) -> Json {
        backend.call_raw(method, args).wait_blocking().unwrap()
    }

    fn ids(backend: &Arc<dyn Backend>) -> Vec<String> {
        let list = ask(backend, "ApprovalsService.List", json!([]));
        let items = list.as_array().unwrap();
        items
            .iter()
            .map(|item| item["id"].as_str().unwrap().to_owned())
            .collect()
    }

    fn eventually(what: &str, done: impl Fn() -> bool) {
        let end = Instant::now() + LIMIT;
        while !done() {
            assert!(Instant::now() < end, "{what}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn overrides(text: &str) -> String {
        json!({"version": 1, "revision": 3, "overrides": {
            "dbmcp.tool.list": {"text": text, "defaultHash": "h", "updatedAt": 1},
        }})
        .to_string()
    }

    fn text_of(arg: &Json) -> &str {
        arg["overrides"]["dbmcp.tool.list"]
            .as_str()
            .unwrap_or_default()
    }

    #[test]
    fn the_data_program_gets_the_texts_and_its_approvals_end_with_it() {
        let home = tempfile::tempdir().unwrap();
        let folder = home.path().join("config/prompts");
        fs::create_dir_all(&folder).unwrap();
        let file = folder.join("llm-prompts.json");
        fs::write(&file, overrides("first")).unwrap();

        let program = Fake::new();
        program.answer_later();
        let seams = Seams {
            keyring: KeyPlace::Fixed(Keyring::insecure(true)),
            ..Seams::default()
        };
        let opened = kira_assembly::open(home.path(), "0.0.0", &seams).unwrap();
        let backend = kira_assembly::start(Options {
            upstream: Some(Upstream::new(program.clone())),
            seams,
            ..Options::new(opened)
        })
        .unwrap();
        let mut held = Vec::new();

        let start = call(&program, &mut held, "DoorLife.Start");
        assert_eq!(text_of(&start.args[0]["texts"]), "first");
        assert!(program.answer(start.id, Ok(json!({"go": "go0"}))));

        // A hand edit, which no save announces.
        fs::write(&file, overrides("by hand")).unwrap();
        let changed = call(&program, &mut held, "DoorTexts.Changed");
        assert_eq!(text_of(&changed.args[0]), "by hand");
        assert!(program.answer(changed.id, Ok(json!({}))));

        let approval = door::Approval {
            id: format!("{}:1", door::APPROVAL_KINDS[0]),
            kind: door::APPROVAL_KINDS[0].into(),
            title: "one".into(),
            ..door::Approval::default()
        };
        let id = approval.id.clone();
        notice(&program, kira_wire::door_out::DOOR_APPROVALS_PUT, &approval);
        eventually("the approval is listed", || ids(&backend) == [id.as_str()]);

        let answer = backend.call_raw(
            "ApprovalsService.Answer",
            json!([{ "ids": [id], "approve": true, "options": {} }]),
        );
        let asked = call(&program, &mut held, "DoorApprovals.Answer");
        assert_eq!(asked.args[0]["ref"], "1");
        assert!(program.answer(asked.id, Ok(json!({}))));
        assert_eq!(answer.wait_blocking().unwrap()[0]["code"], "");

        program.publish(RESTARTED, &()).unwrap();
        eventually("the loss clears the approval", || ids(&backend).is_empty());
        // The next program starts with the newest texts.
        let again = call(&program, &mut held, "DoorLife.Start");
        assert_eq!(text_of(&again.args[0]["texts"]), "by hand");
        assert!(program.answer(again.id, Ok(json!({"go": "go0"}))));

        backend.shutdown();
    }
}
