//! Where a window goes: its size by kind, the cascade and keeping it on a screen. Rectangles and
//! screens share one space whose origin is the top left of the primary screen.

use gpui::{Bounds, DisplayId, Pixels, Point, Size, point, px, size};
use kira_ui::scale;
use kira_wire::hostcall::WindowKind;

const DEFAULT: Size<Pixels> = size(px(scale::WINDOW_W), px(scale::WINDOW_H));
pub(crate) const MINIMUM: Size<Pixels> = size(px(scale::WINDOW_MIN_W), px(scale::WINDOW_MIN_H));
const PROOF: Size<Pixels> = size(px(scale::PROOF_W), px(scale::PROOF_H));
/// For a popup the backend sent no size for.
const POPUP: Size<Pixels> = size(px(scale::POPUP_W), px(scale::POPUP_H));
/// What a default size leaves free of the work area.
const MARGIN: Pixels = px(scale::WINDOW_MARGIN);
const CASCADE: Pixels = px(scale::WINDOW_CASCADE);
/// The title bar's height and how much of its width must show for a window to be draggable.
const TITLE_BAR: Pixels = px(scale::WINDOW_TITLE_BAR);
const GRIP: Pixels = px(scale::WINDOW_GRIP);

/// One screen. The primary one comes first in a list.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Screen {
    pub(crate) id: DisplayId,
    /// What GPUI measures this screen's window positions from; zero where positions are global.
    pub(crate) origin: Point<Pixels>,
    /// The part system bars leave free.
    pub(crate) visible: Bounds<Pixels>,
}

impl Screen {
    /// A screen whose `visible` part is measured from its own corner, at `origin`.
    pub(crate) fn new(id: DisplayId, origin: Point<Pixels>, visible: Bounds<Pixels>) -> Self {
        Self {
            id,
            origin,
            visible: global(visible, origin),
        }
    }
}

/// `local`, measured from a screen's corner at `origin`, in the shared space.
pub(crate) fn global(local: Bounds<Pixels>, origin: Point<Pixels>) -> Bounds<Pixels> {
    Bounds::new(local.origin + origin, local.size)
}

/// The screen and the rectangle to open a window with, the rectangle in GPUI's terms.
/// `stored` is what the backend keeps for it; `focused` is the window in front, if any.
pub(crate) fn place(
    kind: &WindowKind,
    stored: Option<Bounds<Pixels>>,
    focused: Option<Bounds<Pixels>>,
    screens: &[Screen],
) -> (Option<DisplayId>, Bounds<Pixels>) {
    let wanted = if *kind == WindowKind::PROOF {
        PROOF
    } else {
        DEFAULT
    };
    let Some(primary) = screens.first() else {
        let bounds = stored.unwrap_or_else(|| Bounds::new(Point::default(), wanted));
        return (None, bounds);
    };
    let front = focused.map(|bounds| screens[screen_of(bounds, screens)]);
    let (screen, bounds) = if *kind == WindowKind::POPUP {
        // A popup's stored rectangle gives its size only.
        let screen = front.unwrap_or(*primary);
        let size = stored.map_or(POPUP, |bounds| bounds.size);
        (screen, centred(size, screen.visible))
    } else if let Some(stored) = stored {
        keep_on_screen(stored, screens)
    } else if let (Some(from), Some(screen)) = (focused, front) {
        // A proof window keeps its own size; any other takes the size of the window in front.
        let size = if *kind == WindowKind::PROOF {
            fit(PROOF, screen.visible)
        } else {
            from.size
        };
        (screen, cascade(from, size, screen.visible))
    } else {
        (
            *primary,
            centred(fit(wanted, primary.visible), primary.visible),
        )
    };
    let local = Bounds::new(bounds.origin - screen.origin, bounds.size);
    (Some(screen.id), local)
}

/// Shrinks to the work area less the margin, never under the minimum or grown.
fn fit(wanted: Size<Pixels>, work: Bounds<Pixels>) -> Size<Pixels> {
    let side = |wanted: Pixels, work: Pixels, floor: Pixels| {
        if work <= Pixels::ZERO {
            wanted
        } else {
            wanted.min(work - MARGIN).max(floor).min(wanted)
        }
    };
    size(
        side(wanted.width, work.size.width, MINIMUM.width),
        side(wanted.height, work.size.height, MINIMUM.height),
    )
}

fn centred(size: Size<Pixels>, work: Bounds<Pixels>) -> Bounds<Pixels> {
    let origin = point(
        work.origin.x + ((work.size.width - size.width) / 2.).max(Pixels::ZERO),
        work.origin.y + ((work.size.height - size.height) / 2.).max(Pixels::ZERO),
    );
    Bounds::new(origin, size)
}

/// Offset from `from`; back at the work area's corner once it would leave the area.
fn cascade(from: Bounds<Pixels>, size: Size<Pixels>, work: Bounds<Pixels>) -> Bounds<Pixels> {
    let mut origin = from.origin + point(CASCADE, CASCADE);
    if origin.x + size.width > work.right() || origin.y + size.height > work.bottom() {
        origin = work.origin;
    }
    origin = point(origin.x.max(work.origin.x), origin.y.max(work.origin.y));
    Bounds::new(origin, size)
}

fn overlap(a: Bounds<Pixels>, b: Bounds<Pixels>) -> f32 {
    let width = (a.right().min(b.right()) - a.left().max(b.left())).max(Pixels::ZERO);
    let height = (a.bottom().min(b.bottom()) - a.top().max(b.top())).max(Pixels::ZERO);
    f32::from(width) * f32::from(height)
}

/// The screen holding most of `bounds`; the primary one when none holds any.
fn screen_of(bounds: Bounds<Pixels>, screens: &[Screen]) -> usize {
    let mut best = (0, 0.);
    for (index, screen) in screens.iter().enumerate() {
        let area = overlap(bounds, screen.visible);
        if area > best.1 {
            best = (index, area);
        }
    }
    best.0
}

fn title_bar_reachable(bounds: Bounds<Pixels>, screen: &Screen) -> bool {
    let work = screen.visible;
    let shown = bounds.right().min(work.right()) - bounds.left().max(work.left());
    shown >= GRIP.min(bounds.size.width)
        && bounds.top() >= work.top()
        && bounds.top() + TITLE_BAR <= work.bottom()
}

/// `bounds` as they are while the title bar can be grabbed; else moved, and shrunk if too big,
/// into the screen holding most of them.
fn keep_on_screen(bounds: Bounds<Pixels>, screens: &[Screen]) -> (Screen, Bounds<Pixels>) {
    let screen = screens[screen_of(bounds, screens)];
    if screens.iter().any(|s| title_bar_reachable(bounds, s)) {
        return (screen, bounds);
    }
    let work = screen.visible;
    let fitted = size(
        bounds.size.width.min(work.size.width),
        bounds.size.height.min(work.size.height),
    );
    let origin = point(
        bounds
            .origin
            .x
            .min(work.right() - fitted.width)
            .max(work.left()),
        bounds
            .origin
            .y
            .min(work.bottom() - fitted.height)
            .max(work.top()),
    );
    (screen, Bounds::new(origin, fitted))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f32, y: f32, width: f32, height: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(x), px(y)), size(px(width), px(height)))
    }

    /// A laptop screen under a menu bar, and a larger one to its right.
    fn screens() -> [Screen; 2] {
        [
            Screen {
                id: DisplayId::new(1),
                origin: Point::default(),
                visible: rect(0., 25., 1440., 875.),
            },
            Screen {
                id: DisplayId::new(2),
                origin: point(px(1440.), px(0.)),
                visible: rect(1440., 0., 1920., 1080.),
            },
        ]
    }

    fn placed(
        kind: WindowKind,
        stored: Option<Bounds<Pixels>>,
        focused: Option<Bounds<Pixels>>,
    ) -> (u64, Bounds<Pixels>) {
        let screens = screens();
        let (id, bounds) = place(&kind, stored, focused, &screens);
        let screen = screens.iter().find(|s| Some(s.id) == id).copied();
        (
            screen.map_or(0, |s| u64::from(s.id)),
            screen.map_or(bounds, |s| {
                Bounds::new(bounds.origin + s.origin, bounds.size)
            }),
        )
    }

    #[test]
    fn a_screen_left_of_and_above_the_primary_places_and_reads_back_a_window() {
        let above = point(px(-1920.), px(-1080.));
        let screens = [
            Screen::new(
                DisplayId::new(1),
                Point::default(),
                rect(0., 25., 1440., 875.),
            ),
            Screen::new(DisplayId::new(2), above, rect(0., 0., 1920., 1080.)),
        ];
        assert_eq!(screens[1].visible, rect(-1920., -1080., 1920., 1080.));
        let stored = rect(-1800., -900., 1200., 700.);
        let (id, local) = place(&WindowKind::NORMAL, Some(stored), None, &screens);
        assert_eq!(
            (id, local),
            (Some(DisplayId::new(2)), rect(120., 180., 1200., 700.))
        );
        assert_eq!(global(local, above), stored);
    }

    #[test]
    fn a_first_window_fits_the_work_area_and_is_centred() {
        assert_eq!(
            placed(WindowKind::NORMAL, None, None),
            (1, rect(80., 62.5, 1280., 800.))
        );
        let small = [Screen {
            id: DisplayId::new(1),
            origin: Point::default(),
            visible: rect(0., 0., 1100., 600.),
        }];
        // Less the margin across; the minimum height wins over a shorter screen.
        let (_, bounds) = place(&WindowKind::NORMAL, None, None, &small);
        assert_eq!(bounds.size, size(px(1060.), px(640.)));
    }

    #[test]
    fn a_new_window_cascades_from_the_one_in_front_on_its_screen() {
        let front = rect(1500., 100., 1100., 700.);
        assert_eq!(
            placed(WindowKind::NORMAL, None, Some(front)),
            (2, rect(1524., 124., 1100., 700.))
        );
        assert_eq!(
            placed(WindowKind::PROOF, None, Some(front)),
            (2, rect(1524., 124., 1152., 720.))
        );
        // Past the far edge it starts again at the corner.
        let edge = rect(2250., 370., 1100., 700.);
        assert_eq!(
            placed(WindowKind::NORMAL, None, Some(edge)),
            (2, rect(1440., 0., 1100., 700.))
        );
    }

    #[test]
    fn a_popup_takes_the_screen_in_front_and_only_its_size_from_the_record() {
        let stored = Some(rect(9., 9., 560., 320.));
        assert_eq!(
            placed(
                WindowKind::POPUP,
                stored,
                Some(rect(1500., 100., 1100., 700.))
            ),
            (2, rect(2120., 380., 560., 320.))
        );
        assert_eq!(placed(WindowKind::POPUP, stored, None).0, 1);
    }

    #[test]
    fn stored_bounds_stay_while_the_title_bar_can_be_grabbed() {
        for stored in [
            rect(100., 100., 1200., 700.),
            rect(2000., 50., 1500., 900.),
            // Mostly off the right of the far screen, the grip still shows.
            rect(3250., 500., 1200., 700.),
        ] {
            assert_eq!(placed(WindowKind::NORMAL, Some(stored), None).1, stored);
        }
    }

    #[test]
    fn stored_bounds_nobody_could_grab_move_onto_a_screen() {
        // Above the menu bar.
        assert_eq!(
            placed(WindowKind::TORN, Some(rect(100., -10., 1200., 700.)), None),
            (1, rect(100., 25., 1200., 700.))
        );
        // Its screen is gone: the primary one takes it, shrunk to fit.
        assert_eq!(
            placed(
                WindowKind::NORMAL,
                Some(rect(-3000., 200., 2000., 1000.)),
                None
            ),
            (1, rect(0., 25., 1440., 875.))
        );
        // Only a sliver is left on the far screen.
        assert_eq!(
            placed(
                WindowKind::NORMAL,
                Some(rect(3300., 200., 1200., 700.)),
                None
            ),
            (2, rect(2160., 200., 1200., 700.))
        );
    }
}
