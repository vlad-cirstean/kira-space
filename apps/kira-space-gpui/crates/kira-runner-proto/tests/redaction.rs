//! Printing a message, a payload or a spawn spec shows none of what it carries for a child: every
//! text and byte field that may hold an environment value, file content or output is planted with
//! a fake value, which the printed form must not hold.

use std::fmt::Debug;

use kira_runner_proto::Message;
use kira_runner_proto::message::*;
use kira_runner_proto::payload::{ExitPayload, HookPayload, LinePayload, MetaPayload};

const PLANT: &str = "planted-fake-value";

fn text() -> String {
    PLANT.to_owned()
}

fn bytes() -> Vec<u8> {
    PLANT.as_bytes().to_vec()
}

/// Both spellings an entry may have: a named one and one that is all value.
fn entries() -> Vec<String> {
    vec![format!("GIT_NAMED={PLANT}"), text()]
}

fn tag() -> Tag {
    Tag {
        kind: "agent".into(),
        owner: "task".into(),
        title: text(),
    }
}

fn spec() -> SpawnSpec {
    SpawnSpec {
        argv: vec![text()],
        env: entries(),
        add_env: entries(),
        stdin: bytes(),
        tag: tag(),
        ..SpawnSpec::default()
    }
}

fn hidden(what: &str, value: &impl Debug) {
    for printed in [format!("{value:?}"), format!("{value:#?}")] {
        let listed = format!("{:?}", PLANT.as_bytes());
        let listed = listed.trim_matches(['[', ']']);
        let flat: String = printed.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(
            !flat.contains(PLANT) && !flat.contains(listed),
            "{what} prints its content: {flat}"
        );
    }
}

fn message<T: Debug + Clone + Into<Message>>(what: &str, value: T) -> Message {
    hidden(what, &value);
    value.into()
}

/// One message of the type `name`, with the fake value wherever content may travel. A type that
/// carries none is built empty; a new type needs its line here.
fn planted(name: &str) -> Message {
    match name {
        "Spawn" => message(name, Spawn::new(1, spec())),
        "Input" => message(
            name,
            Input {
                data: bytes(),
                ..Input::default()
            },
        ),
        "Record" => message(
            name,
            Record {
                payload: bytes(),
                ..Record::default()
            },
        ),
        "SessionList" => {
            let session = SessionInfo {
                tag: tag(),
                ..SessionInfo::default()
            };
            message(
                name,
                SessionList {
                    sessions: vec![session],
                    ..SessionList::default()
                },
            )
        }
        "HookReply" => message(
            name,
            HookReply {
                body: bytes(),
                ..HookReply::default()
            },
        ),
        "HookEnvReply" => message(
            name,
            HookEnvReply {
                token: text(),
                ..HookEnvReply::default()
            },
        ),
        "FileData" => message(
            name,
            FileData {
                data: bytes(),
                ..FileData::default()
            },
        ),
        "FileWrite" => message(
            name,
            FileWrite {
                data: bytes(),
                ..FileWrite::default()
            },
        ),
        "GitExec" => message(
            name,
            GitExec {
                args: vec![text()],
                stdin: bytes(),
                env: entries(),
                ..GitExec::default()
            },
        ),
        "GitResult" => message(
            name,
            GitResult {
                stdout: bytes(),
                stderr: bytes(),
                ..GitResult::default()
            },
        ),
        "OpStep" => message(
            name,
            OpStep {
                line: text(),
                ..OpStep::default()
            },
        ),
        "OpList" => {
            let op = OpInfo {
                lines: vec![text()],
                ..OpInfo::default()
            };
            message(
                name,
                OpList {
                    ops: vec![op],
                    ..OpList::default()
                },
            )
        }
        "Hello" => Hello::default().into(),
        "HelloAck" => HelloAck::default().into(),
        "HelloReject" => HelloReject::default().into(),
        "Error" => Error::default().into(),
        "Spawned" => Spawned::default().into(),
        "Attach" => Attach::default().into(),
        "Detach" => Detach::default().into(),
        "Ack" => Ack::default().into(),
        "Resize" => Resize::default().into(),
        "Signal" => Signal::default().into(),
        "List" => List::default().into(),
        "Detached" => Detached::default().into(),
        "HookEnv" => HookEnv::default().into(),
        "Forget" => Forget::default().into(),
        "Forgotten" => Forgotten::default().into(),
        "Debug" => kira_runner_proto::message::Debug::default().into(),
        "DebugInfo" => DebugInfo::default().into(),
        "FileStat" => FileStat::default().into(),
        "FileStatus" => FileStatus::default().into(),
        "FileRead" => FileRead::default().into(),
        "FileList" => FileList::default().into(),
        "FileEntries" => FileEntries::default().into(),
        "FileRemove" => FileRemove::default().into(),
        "FileRename" => FileRename::default().into(),
        "FileDone" => FileDone::default().into(),
        "FileWatch" => FileWatch::default().into(),
        "FileWatching" => FileWatching::default().into(),
        "FileChange" => FileChange::default().into(),
        "PackStream" => PackStream::default().into(),
        "PackReady" => PackReady::default().into(),
        "BridgeOpen" => BridgeOpen::default().into(),
        "Serve" => Serve::default().into(),
        "Served" => Served::default().into(),
        "RoutedOp" => RoutedOp::default().into(),
        "OpDone" => OpDone::default().into(),
        "OpStatus" => OpStatus::default().into(),
        "McpEnv" => McpEnv::default().into(),
        "McpEnvReply" => McpEnvReply::default().into(),
        "McpDial" => McpDial::default().into(),
        "McpReady" => McpReady::default().into(),
        "StopAll" => StopAll::default().into(),
        "StoppedAll" => StoppedAll::default().into(),
        other => panic!("no entry for the message {other}"),
    }
}

#[test]
fn no_message_prints_what_it_carries() {
    for (id, name) in Message::TYPES {
        let message = planted(name);
        assert_eq!(message.type_id(), *id, "{name}");
        hidden(name, &message);
    }
}

#[test]
fn no_spec_or_payload_prints_what_it_carries() {
    hidden("SpawnSpec", &spec());
    hidden(
        "LinePayload",
        &LinePayload {
            text: bytes(),
            ..LinePayload::default()
        },
    );
    hidden(
        "HookPayload",
        &HookPayload {
            body: bytes(),
            ..HookPayload::default()
        },
    );
    hidden("ExitPayload", &ExitPayload::default());
    hidden("MetaPayload", &MetaPayload::default());
}

#[test]
fn environment_names_still_print() {
    let printed = format!("{:?}", spec());
    assert!(printed.contains(r#""GIT_NAMED", "?""#), "{printed}");
}
