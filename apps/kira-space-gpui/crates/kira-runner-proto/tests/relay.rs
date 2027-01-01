//! The relay between two half-closable streams.

#[cfg(test)]
mod cases {
    use std::io;
    use std::time::Duration;

    use kira_runner_proto::relay;
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _, DuplexStream};
    use tokio::time::{Instant, timeout};
    use tokio_util::sync::CancellationToken;

    /// The far ends of both sides, and the running relay.
    fn start(
        grace: Duration,
        cancel: CancellationToken,
    ) -> (
        DuplexStream,
        DuplexStream,
        tokio::task::JoinHandle<io::Result<()>>,
    ) {
        let (a, mut a_near) = tokio::io::duplex(1 << 10);
        let (b, mut b_near) = tokio::io::duplex(1 << 10);
        let task =
            tokio::spawn(async move { relay(&mut a_near, &mut b_near, grace, &cancel).await });
        (a, b, task)
    }

    async fn read_all(from: &mut DuplexStream) -> Vec<u8> {
        let mut out = Vec::new();
        timeout(Duration::from_secs(60), from.read_to_end(&mut out))
            .await
            .expect("no end of input")
            .unwrap();
        out
    }

    #[tokio::test]
    async fn an_end_of_input_half_closes_the_other_side() {
        let (mut a, mut b, task) = start(Duration::ZERO, CancellationToken::new());
        let request = vec![7; 64 << 10];
        let send = async {
            a.write_all(&request).await.unwrap();
            a.shutdown().await.unwrap();
        };
        // The answer starts only after the request ended.
        let serve = async {
            assert_eq!(read_all(&mut b).await, request);
            b.write_all(b"answer").await.unwrap();
            b.shutdown().await.unwrap();
        };
        tokio::join!(send, serve);
        assert_eq!(read_all(&mut a).await, b"answer");
        task.await.unwrap().unwrap();
    }

    #[tokio::test(start_paused = true)]
    async fn a_client_that_never_hangs_up_gets_grace_and_no_more() {
        let grace = Duration::from_secs(3);
        let (mut a, mut b, task) = start(grace, CancellationToken::new());
        let start = Instant::now();
        b.write_all(b"tail").await.unwrap();
        b.shutdown().await.unwrap();
        assert_eq!(read_all(&mut a).await, b"tail");
        task.await.unwrap().unwrap();
        assert_eq!(start.elapsed(), grace);
        assert!(read_all(&mut b).await.is_empty());
    }

    #[tokio::test]
    async fn cancel_ends_an_idle_relay() {
        let cancel = CancellationToken::new();
        let (_a, _b, task) = start(Duration::ZERO, cancel.clone());
        cancel.cancel();
        let ended = timeout(Duration::from_secs(5), task).await.unwrap();
        assert_eq!(
            ended.unwrap().unwrap_err().kind(),
            io::ErrorKind::Interrupted
        );
    }
}
