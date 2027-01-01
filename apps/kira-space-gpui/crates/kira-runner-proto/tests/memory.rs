//! A counting allocator, so this test binary holds nothing else.

#[cfg(test)]
mod common {
    pub(crate) mod peer;
}

#[cfg(test)]
mod cases {
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    use super::common::peer::peer;
    use kira_runner_proto::mux::{Config, Session};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::UnixListener;

    struct Counting;

    static LIVE: AtomicUsize = AtomicUsize::new(0);

    // SAFETY: every call goes to the system allocator unchanged.
    unsafe impl GlobalAlloc for Counting {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            LIVE.fetch_add(layout.size(), Ordering::Relaxed);
            unsafe { System.alloc(layout) }
        }
        unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
            LIVE.fetch_sub(layout.size(), Ordering::Relaxed);
            unsafe { System.dealloc(ptr, layout) }
        }
    }

    #[global_allocator]
    static ALLOCATOR: Counting = Counting;

    /// The Go side offers 10 MiB in 40 streams nobody reads.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn receive_memory_stays_under_the_session_bound() {
        let path = std::env::temp_dir().join(format!("mux-mem-{}.sock", std::process::id()));
        let listener = UnixListener::bind(&path).expect("bind");
        let _peer = peer(&path)
            .await
            .args(["-role", "server"])
            .spawn()
            .expect("spawn muxpeer");
        let (conn, _) = listener.accept().await.expect("accept");
        std::fs::remove_file(&path).ok();
        let (session, driver) = Session::client(conn, Config::default());
        tokio::spawn(driver);
        let mut control = session.open().expect("open");

        let before = LIVE.load(Ordering::Relaxed);
        control
            .write_all(b"flood 40 262144\n")
            .await
            .expect("command");
        let mut ok = [0u8; 3];
        control.read_exact(&mut ok).await.expect("reply");
        tokio::time::sleep(Duration::from_secs(2)).await;
        let grown = LIVE.load(Ordering::Relaxed) - before;
        let buffered = session.buffered();
        println!("buffered {buffered}, heap growth {grown}");
        let bound = (4 << 20) + (32 << 10);
        assert!(
            buffered >= 4 << 20,
            "the flood did not fill the buffer: {buffered}"
        );
        assert!(buffered <= bound, "{buffered}");
        assert!(grown <= bound + (512 << 10), "{grown}");

        let mut total = 0;
        let mut readers = Vec::new();
        for _ in 0..40 {
            let mut s = session.accept().await.expect("accept");
            readers.push(tokio::spawn(async move {
                let mut all = Vec::new();
                s.read_to_end(&mut all).await.expect("read");
                all.len()
            }));
        }
        for r in readers {
            total += r.await.expect("reader");
        }
        assert_eq!(total, 40 * 262_144);
        assert_eq!(session.buffered(), 0);
    }
}
