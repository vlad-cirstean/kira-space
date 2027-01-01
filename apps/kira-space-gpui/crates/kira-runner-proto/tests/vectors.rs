//! What the Go protocol recorded, decoded and encoded again to the same bytes.

#[cfg(test)]
mod cases {
    use std::collections::BTreeSet;

    use kira_runner_proto::message::{HookEnvReply, Message, Spawn};
    use kira_runner_proto::payload::{self, ExitPayload, HookPayload, LinePayload, MetaPayload};
    use kira_runner_proto::{ProtoError, encode_frame, read_frame};
    use serde::{Deserialize, Serialize, de::DeserializeOwned};

    #[derive(Deserialize)]
    struct Vectors {
        messages: Vec<Vector>,
        payloads: Vec<Vector>,
        refused: Vec<Refused>,
        digests: Vec<Digest>,
    }

    #[derive(Deserialize)]
    struct Vector {
        name: String,
        hex: String,
    }

    #[derive(Deserialize)]
    struct Refused {
        name: String,
        hex: String,
        want: String,
    }

    #[derive(Deserialize)]
    struct Digest {
        name: String,
        frame: String,
        digest: String,
    }

    fn vectors() -> Vectors {
        serde_json::from_str(include_str!("../testdata/messages.json")).unwrap()
    }

    fn bytes(hex: &str) -> Vec<u8> {
        (0..hex.len())
            .step_by(2)
            .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).unwrap())
            .collect()
    }

    async fn message(hex: &str) -> Message {
        read_frame(&mut bytes(hex).as_slice()).await.unwrap()
    }

    #[tokio::test]
    async fn every_message_keeps_its_bytes() {
        let mut seen = BTreeSet::new();
        for case in vectors().messages {
            let read = message(&case.hex).await;
            assert_eq!(
                encode_frame(&read).unwrap(),
                bytes(&case.hex),
                "{}",
                case.name
            );
            seen.insert((read.type_id(), case.name));
        }
        // A full and a zero vector of every registered type, under its Go name.
        let registered: BTreeSet<_> = Message::TYPES
            .iter()
            .flat_map(|(id, name)| {
                let go = name.replace("Mcp", "MCP");
                ["full", "zero"].map(|case| (*id, format!("{go}/{case}")))
            })
            .collect();
        assert_eq!(seen, registered);
    }

    fn again<T: Serialize + DeserializeOwned>(wire: &[u8]) -> Vec<u8> {
        payload::encode(&payload::decode::<T>(wire).unwrap()).unwrap()
    }

    #[test]
    fn every_payload_keeps_its_bytes() {
        for case in vectors().payloads {
            let wire = bytes(&case.hex);
            let out = match case.name.split_once('/').unwrap().0 {
                "ExitPayload" => again::<ExitPayload>(&wire),
                "HookPayload" => again::<HookPayload>(&wire),
                "LinePayload" => again::<LinePayload>(&wire),
                "MetaPayload" => again::<MetaPayload>(&wire),
                other => panic!("payload {other}"),
            };
            assert_eq!(out, wire, "{}", case.name);
        }
    }

    #[tokio::test]
    async fn frames_are_refused_where_go_refuses_them() {
        for case in vectors().refused {
            let got = match read_frame(&mut bytes(&case.hex).as_slice()).await {
                Ok(_) => "ok",
                Err(ProtoError::Closed) => "closed",
                Err(ProtoError::Truncated) => "truncated",
                Err(ProtoError::TooLarge) => "tooLarge",
                Err(ProtoError::Malformed(_)) => "malformed",
                Err(ProtoError::UnknownType(_)) => "unknown",
                Err(ProtoError::Io(error)) => panic!("{}: {error}", case.name),
            };
            assert_eq!(got, case.want, "{}", case.name);
        }
    }

    #[tokio::test]
    async fn an_unknown_type_is_consumed_and_answered() {
        let refused = vectors().refused;
        let unknown = refused.iter().find(|c| c.want == "unknown").unwrap();
        let mut link = bytes(&unknown.hex);
        let next = vectors().messages;
        link.extend(bytes(&next[0].hex));
        let mut link = link.as_slice();

        let error = read_frame(&mut link).await.unwrap_err();
        assert_eq!(error.reply().unwrap().code, "unsupported");
        assert!(read_frame(&mut link).await.is_ok());
        assert!(matches!(
            read_frame(&mut link).await,
            Err(ProtoError::Closed)
        ));
    }

    #[tokio::test]
    async fn the_spec_digest_matches() {
        for case in vectors().digests {
            let Message::Spawn(spawn) = message(&case.frame).await else {
                panic!("{}: not a Spawn", case.name);
            };
            assert_eq!(spawn.spec().digest().unwrap(), case.digest, "{}", case.name);
            assert_eq!(Spawn::new(spawn.req, spawn.spec()), spawn, "{}", case.name);
        }
    }

    #[test]
    fn printing_a_hook_env_reply_hides_the_token() {
        let reply = HookEnvReply {
            token: "made-up-hook-token".into(),
            ..Default::default()
        };
        for shown in [format!("{reply:?}"), format!("{:#?}", Message::from(reply))] {
            assert!(!shown.contains("made-up-hook-token"));
        }
    }
}
