//! Where a dragged tab was let go, from the window frames the app reports.

use kira_svc_tabs::DropAt;
use kira_wire::appstorage::WindowBounds;
use kira_wire::bridge::TabDrop;

use crate::registry::Listed;

/// The client area's place inside the frame. A frame equal to the viewport, as with macOS
/// full-size content, gives zero.
fn client_origin(frame: &WindowBounds, drop: &TabDrop) -> (f64, f64) {
    let x = ((frame.width - drop.inner_width) / 2.0).max(0.0);
    let y = (frame.height - drop.inner_height - x).max(0.0);
    (x, y)
}

fn contains(b: &WindowBounds, x: f64, y: f64) -> bool {
    x >= b.x && x < b.x + b.width && y >= b.y && y < b.y + b.height
}

/// The source's own frame wins, as for a drop on its title bar. Else the last focused window
/// under the point that a drop may reach, else a new window of the source's size, with the grabbed
/// point under the pointer.
pub(crate) fn drop_at<'a>(
    source: &str,
    windows: impl Iterator<Item = (&'a str, &'a Listed)>,
    drop: &TabDrop,
) -> DropAt {
    let windows: Vec<(&str, &Listed)> = windows.collect();
    let frame = windows
        .iter()
        .find(|(key, _)| *key == source)
        .map(|(_, e)| e.bounds.clone())
        .unwrap_or_default();
    let (ox, oy) = client_origin(&frame, drop);
    let (x, y) = (frame.x + ox + drop.client_x, frame.y + oy + drop.client_y);
    if contains(&frame, x, y) {
        return DropAt::Source;
    }
    windows
        .iter()
        .filter(|(key, e)| *key != source && !e.ephemeral && !e.hidden && contains(&e.bounds, x, y))
        .max_by_key(|(_, e)| e.focus_seq)
        .map(|(key, _)| DropAt::Window((*key).to_owned()))
        .unwrap_or_else(|| {
            DropAt::Outside(WindowBounds {
                x: x - ox - drop.grab_x,
                y: y - oy - drop.grab_y,
                width: frame.width,
                height: frame.height,
            })
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f64, y: f64, hidden: bool, focus_seq: u64) -> Listed {
        Listed {
            bounds: WindowBounds {
                x,
                y,
                width: 800.0,
                height: 600.0,
            },
            hidden,
            focus_seq,
            ..Listed::default()
        }
    }

    fn drop_of(client_x: f64, client_y: f64) -> TabDrop {
        TabDrop {
            client_x,
            client_y,
            grab_x: 10.0,
            grab_y: 8.0,
            inner_width: 780.0,
            inner_height: 550.0,
        }
    }

    #[test]
    fn the_source_wins_then_the_last_focused_window_else_a_torn_one() {
        let windows = [
            ("source", at(0.0, 0.0, false, 9)),
            ("under", at(1000.0, 0.0, false, 1)),
            ("top", at(1000.0, 0.0, false, 2)),
            ("hidden", at(1000.0, 0.0, true, 3)),
        ];
        let place = |drop: TabDrop| drop_at("source", windows.iter().map(|(k, e)| (*k, e)), &drop);
        assert_eq!(place(drop_of(5.0, 5.0)), DropAt::Source);
        assert_eq!(place(drop_of(1090.0, 100.0)), DropAt::Window("top".into()));
        // A frame 20 wider and 50 taller than the viewport: client origin is (10, 40).
        assert_eq!(
            place(drop_of(500.0, 900.0)),
            DropAt::Outside(WindowBounds {
                x: 490.0,
                y: 892.0,
                width: 800.0,
                height: 600.0,
            })
        );
    }
}
