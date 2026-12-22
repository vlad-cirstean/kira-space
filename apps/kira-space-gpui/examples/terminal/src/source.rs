//! Where the terminal's bytes come from. The shipped app keeps the PTY in Go
//! (`internal/terminal.Backend`: pump, write, resize), so the view only sees this seam.

use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::time::Duration;

use alacritty_terminal::event::{OnResize, WindowSize};
use alacritty_terminal::tty::{self, Options, Shell};
use anyhow::{Context as _, Result};

#[derive(Default)]
pub(crate) struct Command {
    pub program: Option<String>,
    pub args: Vec<String>,
    pub cwd: Option<PathBuf>,
    pub env: HashMap<String, String>,
}

/// Size the source starts with; the first layout resizes it.
pub(crate) const START: WindowSize = WindowSize {
    num_lines: 24,
    num_cols: 80,
    cell_width: 8,
    cell_height: 17,
};

pub(crate) struct Source {
    pub reader: Reader,
    pub writer: Option<Writer>,
    pub resizer: Box<dyn FnMut(WindowSize)>,
}

pub(crate) struct Reader(File);
pub(crate) struct Writer(File);

/// Waits for `events` on `file`; false when `timeout` ran out.
fn wait(file: &File, events: libc::c_short, timeout: Option<Duration>) -> io::Result<bool> {
    let mut fd = libc::pollfd {
        fd: file.as_raw_fd(),
        events,
        revents: 0,
    };
    let millis = timeout.map_or(-1, |t| i32::try_from(t.as_millis()).unwrap_or(i32::MAX));
    loop {
        // SAFETY: one valid pollfd that lives for the call.
        match unsafe { libc::poll(&mut fd, 1, millis) } {
            0 => return Ok(false),
            n if n > 0 => return Ok(true),
            _ => {
                let err = io::Error::last_os_error();
                if err.kind() != io::ErrorKind::Interrupted {
                    return Err(err);
                }
            }
        }
    }
}

impl Reader {
    /// `None` when `timeout` ran out, `Some(0)` at the end of the stream.
    pub(crate) fn read(
        &mut self,
        buf: &mut [u8],
        timeout: Option<Duration>,
    ) -> io::Result<Option<usize>> {
        loop {
            if !wait(&self.0, libc::POLLIN, timeout)? {
                return Ok(None);
            }
            match self.0.read(buf) {
                Ok(n) => return Ok(Some(n)),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
                // Linux answers EIO once the child side of a PTY is closed.
                Err(e) if e.raw_os_error() == Some(libc::EIO) => return Ok(Some(0)),
                Err(e) => return Err(e),
            }
        }
    }
}

impl Writer {
    pub(crate) fn write_all(&mut self, mut bytes: &[u8]) -> io::Result<()> {
        while !bytes.is_empty() {
            match self.0.write(bytes) {
                Ok(n) => bytes = &bytes[n..],
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    wait(&self.0, libc::POLLOUT, None)?;
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }
}

impl Source {
    pub(crate) fn pty(command: Command) -> Result<Self> {
        let mut env = HashMap::from([
            ("TERM".to_owned(), "xterm-256color".to_owned()),
            ("COLORTERM".to_owned(), "truecolor".to_owned()),
        ]);
        env.extend(command.env);
        let options = Options {
            shell: command.program.map(|p| Shell::new(p, command.args)),
            working_directory: command.cwd,
            drain_on_exit: false,
            env,
        };
        let mut pty = tty::new(&options, START, 0).context("open PTY")?;
        let reader = Reader(pty.file().try_clone()?);
        let writer = Writer(pty.file().try_clone()?);
        // The closure owns the PTY: dropping it hangs the child up.
        Ok(Self {
            reader,
            writer: Some(writer),
            resizer: Box::new(move |size| pty.on_resize(size)),
        })
    }

    pub(crate) fn replay(path: &Path) -> Result<Self> {
        let file = File::open(path).with_context(|| format!("open {}", path.display()))?;
        Ok(Self {
            reader: Reader(file),
            writer: None,
            resizer: Box::new(|_| {}),
        })
    }
}
