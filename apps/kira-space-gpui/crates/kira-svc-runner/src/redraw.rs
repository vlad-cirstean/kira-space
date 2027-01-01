//! A reattached terminal has no screen state, so its first resize goes out one column narrow and
//! then settles at the real size, and a full-screen program draws itself again.

use std::time::Duration;

/// How long the session stays one column narrow.
pub const DELAY: Duration = Duration::from_millis(150);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size {
    pub cols: u16,
    pub rows: u16,
}

/// What to do for one asked size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    /// Send this now.
    pub send: Option<Size>,
    /// Then call [`Redraw::settle`] after this long.
    pub settle_after: Option<Duration>,
}

#[derive(Default)]
enum Phase {
    #[default]
    Plain,
    Armed,
    /// Holds the latest asked size.
    Narrow(Size),
}

#[derive(Default)]
pub struct Redraw(Phase);

impl Redraw {
    /// For a session this process reattached; a started one takes the default.
    pub fn reattached() -> Self {
        Self(Phase::Armed)
    }

    pub fn resize(&mut self, size: Size) -> Step {
        let mut step = Step {
            send: Some(size),
            settle_after: None,
        };
        match &mut self.0 {
            Phase::Narrow(latest) => {
                *latest = size;
                step.send = None;
            }
            Phase::Armed if size.cols > 1 => {
                self.0 = Phase::Narrow(size);
                step.send = Some(Size {
                    cols: size.cols - 1,
                    ..size
                });
                step.settle_after = Some(DELAY);
            }
            Phase::Armed | Phase::Plain => {}
        }
        step
    }

    /// The size to send once the narrow time is over, or before a detach; `None` when none is.
    pub fn settle(&mut self) -> Option<Size> {
        match self.0 {
            Phase::Narrow(latest) => {
                self.0 = Phase::Plain;
                Some(latest)
            }
            Phase::Plain | Phase::Armed => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_resize_inside_the_delay_waits_for_the_settle() {
        let size = |cols| Size { cols, rows: 24 };
        let mut redraw = Redraw::reattached();
        assert_eq!(redraw.resize(size(80)).send, Some(size(79)));
        assert_eq!(redraw.resize(size(100)).send, None);
        assert_eq!(redraw.settle(), Some(size(100)));
        assert_eq!(redraw.settle(), None);
        assert_eq!(redraw.resize(size(90)).send, Some(size(90)));
    }
}
