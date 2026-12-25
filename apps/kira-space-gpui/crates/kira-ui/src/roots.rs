//! Elements placed by boxes known only after layout.

use gpui::{AnyElement, App, AvailableSpace, Bounds, Canvas, Pixels, Window, canvas, size};

/// Paints what `build` returns after layout, each element as its own root filling its box.
pub fn roots_at(
    build: impl 'static
    + FnOnce(Bounds<Pixels>, &mut Window, &mut App) -> Vec<(AnyElement, Bounds<Pixels>)>,
) -> Canvas<Vec<AnyElement>> {
    canvas(
        move |area, window, cx| {
            build(area, window, cx)
                .into_iter()
                .map(|(mut element, within)| {
                    let space = size(
                        AvailableSpace::Definite(within.size.width),
                        AvailableSpace::Definite(within.size.height),
                    );
                    element.prepaint_as_root(within.origin, space, window, cx);
                    element
                })
                .collect::<Vec<_>>()
        },
        |_, elements, window, cx| {
            for mut element in elements {
                element.paint(window, cx);
            }
        },
    )
}
