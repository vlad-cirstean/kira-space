//! The terminal model and its two threads: one parses the source's bytes, one writes to it.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::time::Instant;

use alacritty_terminal::Term;
use alacritty_terminal::event::{Event, EventListener, WindowSize};
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::test::TermSize;
use alacritty_terminal::term::{self, Config};
use alacritty_terminal::vte::ansi::{Processor, Rgb, StdSyncHandler};

use crate::palette;
use crate::source::{Reader, START, Source};

/// Largest batch parsed under one lock.
const BATCH: usize = 64 * 1024;

/// Sends the model's replies (cursor reports, colour queries) back to the source.
#[derive(Clone)]
pub(crate) struct Proxy {
    input: mpsc::Sender<Vec<u8>>,
    size: Arc<Mutex<WindowSize>>,
}

impl EventListener for Proxy {
    fn send_event(&self, event: Event) {
        let reply = match event {
            Event::PtyWrite(text) => text,
            Event::ColorRequest(index, format) => {
                let c = palette::rgb(index);
                format(Rgb {
                    r: c.0,
                    g: c.1,
                    b: c.2,
                })
            }
            Event::TextAreaSizeRequest(format) => {
                format(*self.size.lock().unwrap_or_else(PoisonError::into_inner))
            }
            _ => return,
        };
        self.input.send(reply.into_bytes()).ok();
    }
}

pub(crate) struct Session {
    pub term: Arc<FairMutex<term::Term<Proxy>>>,
    pub input: mpsc::Sender<Vec<u8>>,
    pub parsed: Arc<AtomicU64>,
    pub ended: Arc<AtomicBool>,
    size: Arc<Mutex<WindowSize>>,
    resizer: Box<dyn FnMut(WindowSize)>,
}

fn parse(
    mut reader: Reader,
    term: &FairMutex<Term<Proxy>>,
    wake: &async_channel::Sender<()>,
    parsed: &AtomicU64,
) -> std::io::Result<()> {
    let mut parser: Processor<StdSyncHandler> = Processor::new();
    let mut buf = vec![0; BATCH];
    loop {
        let timeout = parser
            .sync_timeout()
            .sync_timeout()
            .map(|at| at.saturating_duration_since(Instant::now()));
        match reader.read(&mut buf, timeout)? {
            // A synchronized update that was never closed: apply what it held.
            None => parser.stop_sync(&mut *term.lock()),
            Some(0) => return Ok(()),
            Some(n) => {
                let _lease = term.lease();
                parser.advance(&mut *term.lock_unfair(), &buf[..n]);
                parsed.fetch_add(n as u64, Ordering::Relaxed);
            }
        }
        // One pending wake is enough: the view reads the newest state when it draws.
        wake.try_send(()).ok();
    }
}

impl Session {
    pub(crate) fn start(
        source: Source,
        scrollback: usize,
        wake: async_channel::Sender<()>,
    ) -> Self {
        let (input, outgoing) = mpsc::channel::<Vec<u8>>();
        let size = Arc::new(Mutex::new(START));
        let config = Config {
            scrolling_history: scrollback,
            ..Default::default()
        };
        let dimensions = TermSize::new(START.num_cols.into(), START.num_lines.into());
        let proxy = Proxy {
            input: input.clone(),
            size: size.clone(),
        };
        let term = Arc::new(FairMutex::new(Term::new(config, &dimensions, proxy)));
        let parsed = Arc::new(AtomicU64::new(0));
        let ended = Arc::new(AtomicBool::new(false));

        if let Some(mut writer) = source.writer {
            std::thread::spawn(move || {
                for bytes in outgoing {
                    if let Err(e) = writer.write_all(&bytes) {
                        eprintln!("terminal: write: {e}");
                        break;
                    }
                }
            });
        }
        let (model, count, done) = (term.clone(), parsed.clone(), ended.clone());
        std::thread::spawn(move || {
            if let Err(e) = parse(source.reader, &model, &wake, &count) {
                eprintln!("terminal: read: {e}");
            }
            done.store(true, Ordering::Relaxed);
            wake.send_blocking(()).ok();
        });
        Self {
            term,
            input,
            parsed,
            ended,
            size,
            resizer: source.resizer,
        }
    }

    pub(crate) fn resize(&mut self, size: WindowSize) {
        *self.size.lock().unwrap_or_else(PoisonError::into_inner) = size;
        let dimensions = TermSize::new(size.num_cols.into(), size.num_lines.into());
        self.term.lock().resize(dimensions);
        (self.resizer)(size);
    }
}
