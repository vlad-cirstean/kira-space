//! The client against a scripted runner in memory.

#[cfg(test)]
mod cases {
    use std::io;
    use std::sync::{Arc, Mutex};

    use futures_util::future::BoxFuture;
    use kira_runner_client::{
        BoxError, Client, Config, Conn, Error, Handler, Options, SeqStore, drive,
    };
    use kira_runner_proto::message::{self, Message, Record};
    use kira_runner_proto::mux::{self, Stream};
    use kira_runner_proto::transport::{Dial, Dialed, Transport};
    use kira_runner_proto::{ServerInfo, encode_frame, read_frame, server_handshake, write_frame};
    use tokio::io::{AsyncWriteExt as _, DuplexStream, duplex};
    use tokio_util::sync::CancellationToken;

    /// Hands out one prepared link.
    struct Once(Mutex<Option<DuplexStream>>);

    impl Transport for Once {
        fn dial<'a>(&'a self, _: &'a CancellationToken) -> Dial<'a> {
            Box::pin(async move {
                let link = self.0.lock().unwrap().take();
                let link = link.ok_or_else(|| io::Error::other("no more links"))?;
                Ok(Dialed {
                    link: Box::new(link),
                    driver: Box::pin(std::future::ready(())),
                })
            })
        }

        fn name(&self) -> &str {
            "scripted"
        }
    }

    /// The runner's end of a link: its session and the control stream.
    async fn accept(link: DuplexStream) -> (mux::Session, Stream) {
        let info = ServerInfo {
            proto: 1,
            ..ServerInfo::default()
        };
        let (_, link) = server_handshake(link, &info).await.unwrap();
        let (session, driver) = mux::Session::server(link, mux::Config::default());
        tokio::spawn(driver);
        let control = mux::accept_control(&session).await.unwrap();
        (session, control)
    }

    #[tokio::test]
    async fn a_link_cut_inside_a_control_frame_fails_every_waiting_call() {
        let (ours, theirs) = duplex(4096);
        let peer = tokio::spawn(async move {
            let (session, mut control) = accept(theirs).await;
            for _ in 0..2 {
                read_frame(&mut control).await.unwrap();
            }
            let frame = encode_frame(&message::SessionList::default().into()).unwrap();
            control.write_all(&frame[..frame.len() - 1]).await.unwrap();
            control.flush().await.unwrap();
            session.close();
        });
        let cancel = CancellationToken::new();
        let transport = Once(Mutex::new(Some(ours)));
        let (conn, driver) = Conn::dial(&cancel, &transport, Options::default())
            .await
            .unwrap();
        let (first, second) = drive(driver, async move {
            let answers = tokio::join!(conn.list(), conn.list());
            conn.done().await;
            answers
        })
        .await;
        assert!(matches!(first, Err(Error::LinkLost)));
        assert!(matches!(second, Err(Error::LinkLost)));
        peer.await.unwrap();
    }

    #[derive(Default)]
    struct Seen {
        applied: Mutex<Vec<u64>>,
        repainted: Mutex<Vec<u64>>,
        stored: Mutex<u64>,
    }

    impl Handler for Seen {
        fn apply<'a>(&'a self, record: &'a Record) -> BoxFuture<'a, Result<(), BoxError>> {
            self.applied.lock().unwrap().push(record.seq);
            Box::pin(std::future::ready(Ok(())))
        }

        fn repaint<'a>(&'a self, record: &'a Record) -> BoxFuture<'a, Result<(), BoxError>> {
            self.repainted.lock().unwrap().push(record.seq);
            Box::pin(std::future::ready(Ok(())))
        }
    }

    impl SeqStore for Seen {
        fn last_seq<'a>(&'a self, _: &'a str) -> BoxFuture<'a, Result<u64, BoxError>> {
            let last = *self.stored.lock().unwrap();
            Box::pin(std::future::ready(Ok(last)))
        }

        fn set_last_seq<'a>(&'a self, _: &'a str, seq: u64) -> BoxFuture<'a, Result<(), BoxError>> {
            *self.stored.lock().unwrap() = seq;
            Box::pin(std::future::ready(Ok(())))
        }
    }

    #[tokio::test]
    async fn acks_are_batched_and_replayed_records_are_applied_once() {
        let (ours, theirs) = duplex(1 << 20);
        let peer = tokio::spawn(async move {
            let (session, _control) = accept(theirs).await;
            let mut stream = session.accept().await.unwrap();
            let Message::Attach(attach) = read_frame(&mut stream).await.unwrap() else {
                panic!("no attach");
            };
            assert_eq!(attach.from_seq, 1);
            let mut frames = Vec::new();
            for seq in (1..=4).chain(2..=5).chain(6..=200) {
                let record = Record {
                    session: "s".into(),
                    seq,
                    ..Record::default()
                };
                frames.extend(encode_frame(&record.into()).unwrap());
            }
            stream.write_all(&frames).await.unwrap();
            let detached = message::Detached {
                session: "s".into(),
                reason: message::DETACH_EXITED.into(),
                ..message::Detached::default()
            };
            write_frame(&mut stream, &detached.into()).await.unwrap();
            let mut acks = Vec::new();
            while let Ok(Message::Ack(ack)) = read_frame(&mut stream).await {
                acks.push(ack.seq);
            }
            session.close();
            acks
        });
        let seen = Arc::new(Seen {
            stored: Mutex::new(3),
            ..Seen::default()
        });
        let (client, driver) = Client::new(Config {
            transport: Arc::new(Once(Mutex::new(Some(ours)))),
            options: Options::default(),
            store: seen.clone(),
            backoff: None,
            offline_after: 0,
            on_state: None,
            intercept: None,
        });
        let driver = tokio::spawn(driver);
        let session = client.open_repaint("s", seen.clone()).await.unwrap();
        session.done().await;
        assert!(session.error().is_none());
        let acks = peer.await.unwrap();
        client.close().await;
        driver.await.unwrap();

        assert_eq!(*seen.applied.lock().unwrap(), (4..=200).collect::<Vec<_>>());
        // A record at or below the cursor is repainted, a repeat in the stream included.
        assert_eq!(*seen.repainted.lock().unwrap(), [1, 2, 3, 2, 3, 4]);
        assert_eq!(*seen.stored.lock().unwrap(), 200);
        assert_eq!(acks.last(), Some(&200));
        assert!(acks.len() < 20, "acks are not batched: {}", acks.len());
        let mut last = 3;
        for ack in acks {
            assert!(ack >= last && ack - last <= 64, "gap from {last} to {ack}");
            last = ack;
        }
    }
}
